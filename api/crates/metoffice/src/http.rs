//! The one door to the network, so tests can run on recorded bytes.

use crate::{Error, Result};
use std::future::Future;

/// Part of an object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Range {
    /// `len` bytes from `offset`.
    At {
        /// First byte.
        offset: u64,
        /// Number of bytes, at least 1.
        len: u64,
    },
    /// The last `n` bytes.
    Last(u64),
}

impl Range {
    /// Value for the HTTP `Range` header.
    pub fn header(self) -> String {
        match self {
            Self::At { offset, len } => {
                format!("bytes={offset}-{}", offset.saturating_add(len.max(1)).saturating_sub(1))
            }
            Self::Last(n) => format!("bytes=-{n}"),
        }
    }
}

/// A finished response with a 2xx status.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Body {
    /// Payload.
    pub bytes: Vec<u8>,
    /// Offset of the payload and size of the whole object, from `Content-Range`. `None` for a full read.
    pub placed: Option<(u64, u64)>,
}

impl Body {
    /// Reads `bytes 0-99/1234` into (offset, total size).
    pub fn parse_content_range(value: &str) -> Option<(u64, u64)> {
        let (span, total) = value.strip_prefix("bytes ")?.split_once('/')?;
        let (first, _) = span.split_once('-')?;
        Some((first.parse().ok()?, total.parse().ok()?))
    }
}

/// Performs GET requests.
///
/// Implementations must turn any status outside 2xx into [`Error::Http`]. A ranged request answered
/// with 200 and the whole object must return `placed: None`; callers cope with that.
pub trait Fetch {
    /// Fetches `url`, or part of it.
    fn get(&self, url: &str, range: Option<Range>) -> impl Future<Output = Result<Body>>;
}

impl<T: Fetch + ?Sized> Fetch for &T {
    fn get(&self, url: &str, range: Option<Range>) -> impl Future<Output = Result<Body>> {
        (**self).get(url, range)
    }
}

/// Fetches an object that may not exist. `Ok(None)` means 404.
pub async fn get_optional<F: Fetch>(fetch: &F, url: &str, range: Option<Range>) -> Result<Option<Body>> {
    match fetch.get(url, range).await {
        Ok(body) => Ok(Some(body)),
        Err(Error::Http { status: 404, .. }) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Where a bucket lives. Tests and local runs point it at a mirror.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin(String);

impl Origin {
    /// A public bucket in the Met Office's region.
    pub fn bucket(name: &str) -> Self {
        Self(format!("https://{name}.s3.eu-west-2.amazonaws.com"))
    }

    /// Any base address without a trailing slash.
    pub fn at(base: impl Into<String>) -> Self {
        Self(base.into())
    }

    /// Address of an object. Met Office keys use only characters that need no escaping.
    pub fn url(&self, key: &str) -> String {
        format!("{}/{}", self.0, key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_headers() {
        assert_eq!(Range::At { offset: 8192, len: 4096 }.header(), "bytes=8192-12287");
        assert_eq!(Range::Last(400).header(), "bytes=-400");
    }

    #[test]
    fn content_range() {
        assert_eq!(Body::parse_content_range("bytes 100-199/1638040"), Some((100, 1_638_040)));
        assert_eq!(Body::parse_content_range("bytes */10"), None);
        assert_eq!(Body::parse_content_range("bytes 0-1/*"), None);
    }
}
