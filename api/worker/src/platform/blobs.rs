use async_trait::async_trait;
use bytes::Bytes;
use sl_core::{
    Error, Result,
    ports::{BlobStore, Upload},
};
use worker::{
    Bucket, Env, MultipartUpload, Object, Range, UploadedPart,
    send::{IntoSendFuture, SendWrapper},
};

/// What R2 takes in one call, and what the port promises to list.
const MAX_KEYS: usize = 1000;
/// Above this a number is not exact in JavaScript, and the `worker` crate panics.
const MAX_OFFSET: u64 = (1 << 53) - 1;

pub struct R2(pub Env);

impl R2 {
    fn open(&self) -> Result<Bucket> {
        self.0.bucket("FILES").map_err(|_| Error::Storage("no r2"))
    }

    async fn size(&self, key: &str) -> Result<Option<u64>> {
        let head = async { self.open()?.head(key).await.map_err(|_| Error::Storage("r2 head")) };
        Ok(head.into_send().await?.map(|object| object.size()))
    }
}

async fn body(object: Object) -> worker::Result<Bytes> {
    match object.body() {
        Some(body) => body.bytes().await.map(Bytes::from),
        None => Err("no body".into()),
    }
}

#[async_trait]
impl BlobStore for R2 {
    async fn get(&self, key: &str) -> Result<Option<Bytes>> {
        let bucket = self.open()?;
        let read = async {
            match bucket.get(key).execute().await? {
                Some(object) => body(object).await.map(Some),
                None => Ok(None),
            }
        };
        read.into_send().await.map_err(|_: worker::Error| Error::Storage("r2 get"))
    }

    /// A range that reaches past the end is cut short, down to nothing.
    async fn get_range(&self, key: &str, range: std::ops::Range<u64>) -> Result<Option<Bytes>> {
        let bucket = self.open()?;
        let offset = range.start.min(MAX_OFFSET);
        let length = range.end.min(MAX_OFFSET).saturating_sub(offset);
        let read = async {
            if length == 0 {
                return Err("R2 refuses an empty range".into());
            }
            match bucket.get(key).range(Range::OffsetWithLength { offset, length }).execute().await? {
                Some(object) => body(object).await.map(Some),
                None => Ok(None),
            }
        };
        let found: worker::Result<_> = read.into_send().await;
        if let Ok(found) = found {
            return Ok(found);
        }
        // R2 also refuses a range that starts past the end. Only now is it worth asking for the size.
        match self.size(key).await? {
            Some(size) if length > 0 && offset < size => Err(Error::Storage("r2 get")),
            size => Ok(size.map(|_| Bytes::new())),
        }
    }

    async fn put(&self, key: &str, value: Bytes) -> Result<()> {
        let bucket = self.open()?;
        let write = bucket.put(key, Vec::from(value)).execute();
        write.into_send().await.map(|_| ()).map_err(|_| Error::Storage("r2 put"))
    }

    async fn delete(&self, keys: &[String]) -> Result<()> {
        let bucket = self.open()?;
        for keys in keys.chunks(MAX_KEYS) {
            let gone = bucket.delete_multiple(keys.iter().map(String::as_str).collect());
            gone.into_send().await.map_err(|_| Error::Storage("r2 delete"))?;
        }
        Ok(())
    }

    async fn list(&self, prefix: &str) -> Result<Vec<String>> {
        let bucket = self.open()?;
        let read = async {
            let mut keys = Vec::new();
            let mut cursor: Option<String> = None;
            // A page can come back short with more to follow.
            loop {
                let mut ask = bucket.list().prefix(prefix);
                if let Some(cursor) = cursor {
                    ask = ask.cursor(cursor);
                }
                let page = ask.execute().await?;
                keys.extend(page.objects().iter().map(Object::key));
                cursor = page.cursor().filter(|_| page.truncated() && keys.len() < MAX_KEYS);
                if cursor.is_none() {
                    keys.truncate(MAX_KEYS);
                    return Ok(keys);
                }
            }
        };
        read.into_send().await.map_err(|_: worker::Error| Error::Storage("r2 list"))
    }

    async fn upload(&self, key: &str) -> Result<Box<dyn Upload>> {
        let bucket = self.open()?;
        let start = async { bucket.create_multipart_upload(key).execute().await.map(SendWrapper) };
        let started = start.into_send().await.map_err(|_| Error::Storage("r2 upload"))?;
        Ok(Box::new(Parts { upload: started, done: SendWrapper(Vec::new()) }))
    }
}

/// One that is never finished costs nothing for long: R2 aborts it after a week.
struct Parts {
    upload: SendWrapper<MultipartUpload>,
    done: SendWrapper<Vec<UploadedPart>>,
}

#[async_trait]
impl Upload for Parts {
    async fn part(&mut self, bytes: Bytes) -> Result<()> {
        let number = u16::try_from(self.done.0.len() + 1).map_err(|_| Error::Storage("r2 too many parts"))?;
        let send = async { self.upload.0.upload_part(number, Vec::from(bytes)).await.map(SendWrapper) };
        let part = send.into_send().await.map_err(|_| Error::Storage("r2 upload part"))?;
        self.done.0.push(part.0);
        Ok(())
    }

    async fn finish(self: Box<Self>) -> Result<()> {
        let done = async { self.upload.0.complete(self.done.0).await.map(|_| ()) };
        done.into_send().await.map_err(|_| Error::Storage("r2 finish"))
    }

    async fn abort(self: Box<Self>) -> Result<()> {
        let gone = async { self.upload.0.abort().await };
        gone.into_send().await.map_err(|_| Error::Storage("r2 abort"))
    }
}
