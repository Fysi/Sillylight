//! Reads pieces of scan files, from the public buckets and from our own copies.

use super::{england::EnglishFile, survey::Place};
use futures_util::{StreamExt, TryStreamExt, stream};
use sl_core::{
    Error, Fault, Ports, Result,
    ports::{HttpReply, HttpRequest},
};
use sl_patch::{PatchError, source::RangeSource, tiff::Tiff};
use std::{
    ops::Range,
    sync::atomic::{AtomicU64, Ordering::Relaxed},
};

pub const COPERNICUS_BUCKET: &str = "https://copernicus-dem-30m.s3.eu-central-1.amazonaws.com";
/// Names the publisher in errors, whichever bucket it was.
const PROVIDER: &str = "terrain files";
const AT_ONCE: usize = 4;
const TIMEOUT_MS: u32 = 10_000;
/// The most one request may read, with room to spare: the busiest place tried reads 38 MB, where a cliff and the sea
/// leave gaps for older surveys to fill. It is never all in memory: a file's pieces go once they are unpacked.
const MOST_BYTES: u64 = 96 * 1024 * 1024;

/// The files one request reads, and how much more it may.
pub struct Files<'a> {
    ports: &'a Ports,
    bytes_left: AtomicU64,
}

/// One file.
pub struct File<'a> {
    files: &'a Files<'a>,
    place: Place,
}

impl<'a> Files<'a> {
    pub fn new(ports: &'a Ports) -> Self {
        Self { ports, bytes_left: AtomicU64::new(MOST_BYTES) }
    }

    /// [`Error::NotFound`] when there is no such file.
    pub async fn open(&'a self, place: Place) -> Result<Tiff<File<'a>>> {
        Tiff::open(File { files: self, place }).await.map_err(|e| e.from_provider(PROVIDER))
    }

    fn count(&self, range: &Range<u64>) -> Result<()> {
        let size = range.end.saturating_sub(range.start);
        let taken = self.bytes_left.fetch_update(Relaxed, Relaxed, |left| left.checked_sub(size));
        taken.map(|_| ()).map_err(|_| Error::upstream(PROVIDER, Fault::TooLarge))
    }
}

/// What a read of a scan went wrong with, in the words of the rest of the service.
pub fn unreadable(error: PatchError) -> Error {
    error.from_provider(PROVIDER)
}

impl File<'_> {
    async fn piece(&self, range: Range<u64>) -> Result<Vec<u8>, PatchError> {
        self.files.count(&range)?;
        match &self.place {
            Place::Public(url) => Ok(public(self.files.ports, url, &range).await?),
            Place::Copied(file) => Ok(copied(self.files.ports, file, range).await?),
        }
    }
}

impl RangeSource for File<'_> {
    async fn read(&self, ranges: Vec<Range<u64>>) -> Result<Vec<Vec<u8>>, PatchError> {
        stream::iter(ranges.into_iter().map(|range| self.piece(range))).buffered(AT_ONCE).try_collect().await
    }
}

async fn copied(ports: &Ports, file: &EnglishFile, range: Range<u64>) -> Result<Vec<u8>> {
    let piece = ports.blobs.get_range(&file.blob_key(), range).await?;
    piece.map(Vec::from).ok_or(Error::NotFound)
}

async fn public(ports: &Ports, url: &str, range: &Range<u64>) -> Result<Vec<u8>> {
    let size = usize::try_from(range.end.saturating_sub(range.start)).unwrap_or(usize::MAX);
    let ask = || ports.http.send(HttpRequest::get(url).range(range).limits(TIMEOUT_MS, size));
    let reply = match ask().await {
        // Buckets refuse the odd request under load, and one more try is cheaper than a lost patch.
        Err(Fault::Network | Fault::Timeout) | Ok(HttpReply { status: 500..=599, .. }) => ask().await,
        other => other,
    };
    let reply = reply.map_err(|fault| Error::upstream(PROVIDER, fault))?;
    match reply.status {
        206 => Ok(Vec::from(reply.body)),
        // The server ignored the range and may be sending the whole file.
        200 => Err(Error::upstream(PROVIDER, Fault::Unreadable("no partial answers"))),
        404 if contains(&reply.body, b"NoSuchKey") => Err(Error::NotFound),
        _ => Err(Error::upstream(PROVIDER, reply.ok().err().unwrap_or(Fault::Unreadable("status")))),
    }
}

fn contains(body: &[u8], text: &[u8]) -> bool {
    body.windows(text.len()).any(|w| w == text)
}
