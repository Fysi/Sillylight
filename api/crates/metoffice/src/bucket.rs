//! The Met Office's public S3 buckets: downloads, and just enough of `ListObjectsV2` to page through a prefix.

use crate::time::UnixTime;
use crate::{Error, Result};
use bytes::Bytes;
use sl_core::{
    Fault,
    ports::{HttpClient, HttpRequest},
};

/// For one request, body included. The biggest file here is under 2 MB and normally takes well under a second. One
/// download that hangs must not hold its job until the 15-minute limit of the queue.
const TIMEOUT_MS: u32 = 20_000;
/// A page of 1,000 keys is about 0.4 MB.
const MAX_PAGE: usize = 2 << 20;
const LISTING: Error = Error::Corrupt { what: "S3 listing" };

/// One listed object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Object {
    /// Full key.
    pub key: String,
    /// When it could first be downloaded.
    pub published: UnixTime,
}

/// One page of a listing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Page {
    /// Objects under the prefix.
    pub objects: Vec<Object>,
    /// "Folders", when a delimiter was given.
    pub prefixes: Vec<String>,
    /// Token for the next page.
    pub next: Option<String>,
}

fn between<'a>(text: &'a str, open: &str, close: &str) -> Option<(&'a str, &'a str)> {
    let (_, rest) = text.split_once(open)?;
    rest.split_once(close)
}

fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_owned();
    }
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

impl Page {
    /// Parses a `ListBucketResult` document.
    pub fn parse(xml: &str) -> Result<Self> {
        if !xml.contains("<ListBucketResult") {
            return Err(LISTING);
        }
        let mut page = Self::default();
        let mut rest = xml;
        while let Some((item, tail)) = between(rest, "<Contents>", "</Contents>") {
            let (key, _) = between(item, "<Key>", "</Key>").ok_or(LISTING)?;
            let (time, _) = between(item, "<LastModified>", "</LastModified>").ok_or(LISTING)?;
            // `2026-12-25T08:59:17.000Z`
            let (seconds, _) = time.split_once('.').ok_or(LISTING)?;
            page.objects.push(Object { key: unescape(key), published: UnixTime::parse(seconds)? });
            rest = tail;
        }
        rest = xml;
        while let Some((item, tail)) = between(rest, "<CommonPrefixes><Prefix>", "</Prefix>") {
            page.prefixes.push(unescape(item));
            rest = tail;
        }
        page.next =
            between(xml, "<NextContinuationToken>", "</NextContinuationToken>").map(|(t, _)| unescape(t));
        Ok(page)
    }
}

/// Percent-encodes everything outside the unreserved set.
fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// What to list.
#[derive(Debug, Clone, Default)]
pub struct Query<'a> {
    /// Keys must start with this.
    pub prefix: &'a str,
    /// Group keys by `/`.
    pub folders: bool,
    /// Skip keys up to and including this one.
    pub start_after: Option<&'a str>,
}

/// Lists a prefix completely. Refuses to follow more than `max_pages` pages of 1,000.
pub async fn list(http: &dyn HttpClient, bucket: &str, query: &Query<'_>, max_pages: usize) -> Result<Page> {
    let mut all = Page::default();
    for _ in 0..max_pages {
        let mut url = address(bucket, "?list-type=2&prefix=") + &encode(query.prefix);
        if query.folders {
            url.push_str("&delimiter=%2F");
        }
        if let Some(after) = query.start_after {
            url.push_str(&format!("&start-after={}", encode(after)));
        }
        if let Some(token) = &all.next {
            url.push_str(&format!("&continuation-token={}", encode(token)));
        }
        let body = http.send(HttpRequest::get(url).limits(TIMEOUT_MS, MAX_PAGE)).await?.ok()?;
        let page = Page::parse(std::str::from_utf8(&body).map_err(|_| LISTING)?)?;
        all.objects.extend(page.objects);
        all.prefixes.extend(page.prefixes);
        all.next = page.next;
        if all.next.is_none() {
            return Ok(all);
        }
    }
    Err(Error::Unsupported { what: "listing longer than the page limit" })
}

/// Downloads an object of at most `max_bytes`. `Ok(None)` means it does not exist (yet, or any more).
pub async fn get(
    http: &dyn HttpClient,
    bucket: &str,
    key: &str,
    max_bytes: usize,
) -> Result<Option<Bytes>, Fault> {
    let request = HttpRequest::get(address(bucket, key)).limits(TIMEOUT_MS, max_bytes);
    match http.send(request).await?.ok() {
        Err(Fault::Status(404)) => Ok(None),
        other => other.map(Some),
    }
}

/// Met Office keys use only characters that need no escaping.
fn address(bucket: &str, key: &str) -> String {
    format!("https://{bucket}.s3.eu-west-2.amazonaws.com/{key}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_page() {
        let xml = r#"<?xml version="1.0"?><ListBucketResult xmlns="x"><Name>b</Name><Prefix></Prefix><NextContinuationToken>a+b/=</NextContinuationToken><Contents><Key>x/a&amp;b.nc</Key><LastModified>2026-12-25T08:59:17.000Z</LastModified><Size>19345</Size></Contents><Contents><Key>y</Key><LastModified>2026-12-25T09:00:00.000Z</LastModified><Size>1</Size></Contents><CommonPrefixes><Prefix>p1/</Prefix></CommonPrefixes><CommonPrefixes><Prefix>p2/</Prefix></CommonPrefixes></ListBucketResult>"#;
        let p = Page::parse(xml).unwrap();
        let published = |text| UnixTime::parse(text).unwrap();
        assert_eq!(
            p.objects,
            [
                Object { key: "x/a&b.nc".into(), published: published("2026-12-25T08:59:17Z") },
                Object { key: "y".into(), published: published("2026-12-25T09:00:00Z") }
            ]
        );
        assert_eq!(p.prefixes, ["p1/", "p2/"]);
        assert_eq!(p.next.as_deref(), Some("a+b/="));
    }

    #[test]
    fn an_error_page_is_not_an_empty_listing() {
        assert!(Page::parse("<Error><Code>SlowDown</Code></Error>").is_err());
    }

    #[test]
    fn tokens_are_escaped() {
        assert_eq!(encode("a+b/="), "a%2Bb%2F%3D");
    }
}
