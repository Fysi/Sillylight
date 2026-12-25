use async_trait::async_trait;
use bytes::Bytes;
use sl_core::{Error, Result, ports::Cache};
use worker::{Date, Env, KvStore, send::IntoSendFuture};

/// KV refuses to forget anything sooner.
const MIN_TTL_SECS: u32 = 60;
const MAX_KEYS: usize = 1000;

/// Workers KV. Each value carries the moment it expires, because KV keeps some longer than it was asked to.
pub struct Kv(pub Env);

impl Kv {
    fn open(&self) -> Result<KvStore> {
        self.0.kv("CACHE").map_err(|_| Error::Storage("no kv"))
    }
}

fn now_ms() -> u64 {
    Date::now().as_millis()
}

#[async_trait]
impl Cache for Kv {
    /// An entry without a readable expiry counts as missing, so whatever wrote it cannot break us for good.
    async fn get(&self, key: &str) -> Result<Option<Bytes>> {
        let read = self.open()?.get(key).bytes_with_metadata::<serde_json::Value>();
        let (value, expires_ms) = read.into_send().await.map_err(|_| Error::Storage("kv get"))?;
        let fresh = expires_ms.and_then(|at| at.as_u64()).is_some_and(|at| at > now_ms());
        Ok(value.filter(|_| fresh).map(Bytes::from))
    }

    async fn put(&self, key: &str, value: Bytes, ttl_secs: u32) -> Result<()> {
        let expires_ms = now_ms().saturating_add(u64::from(ttl_secs) * 1000);
        let write = self.open()?.put_bytes(key, &value).and_then(|put| put.metadata(expires_ms));
        let write = write.map_err(|_| Error::Storage("kv put"))?;
        let write = write.expiration_ttl(u64::from(ttl_secs.max(MIN_TTL_SECS))).execute();
        write.into_send().await.map_err(|_| Error::Storage("kv put"))
    }

    async fn delete(&self, key: &str) -> Result<()> {
        self.open()?.delete(key).into_send().await.map_err(|_| Error::Storage("kv delete"))
    }

    async fn list(&self, prefix: &str) -> Result<Vec<String>> {
        let kv = self.open()?;
        let mut keys = Vec::new();
        let mut cursor = None;
        // A page can come back short, even empty, with more to follow.
        loop {
            let mut ask = kv.list().prefix(prefix.to_owned());
            if let Some(cursor) = cursor {
                ask = ask.cursor(cursor);
            }
            let page = ask.execute().into_send().await.map_err(|_| Error::Storage("kv list"))?;
            keys.extend(page.keys.into_iter().map(|key| key.name));
            cursor = page.cursor.filter(|_| !page.list_complete && keys.len() < MAX_KEYS);
            if cursor.is_none() {
                keys.truncate(MAX_KEYS);
                return Ok(keys);
            }
        }
    }
}
