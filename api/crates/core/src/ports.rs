//! What the application needs from the outside world.
//!
//! The Worker implements these with Cloudflare bindings and `sl-testkit` implements them in memory. Futures are
//! `Send` because axum needs that.

use crate::{Between, Cell, Error, Fault, Job, Result, UnixTime};
use async_trait::async_trait;
use bytes::Bytes;
use serde::{Deserialize, Serialize};
use std::ops::Range;

/// Everything the platform provides.
pub struct Ports {
    pub clock: Box<dyn Clock>,
    pub ids: Box<dyn IdSource>,
    pub http: Box<dyn HttpClient>,
    pub cache: Box<dyn Cache>,
    pub blobs: Box<dyn BlobStore>,
    pub db: Box<dyn Db>,
    pub queue: Box<dyn JobQueue>,
    pub limiter: Box<dyn RateLimiter>,
    pub telemetry: Box<dyn Telemetry>,
}

pub trait Clock: Send + Sync {
    /// Milliseconds since 1970. For durations; everything else takes [`Clock::now`].
    fn millis(&self) -> i64;

    fn now(&self) -> UnixTime {
        UnixTime(self.millis().div_euclid(1000))
    }
}

pub trait IdSource: Send + Sync {
    /// A random id, unique for practical purposes.
    fn new_id(&self) -> String;
    /// 32 bytes from a cryptographic source, in hex.
    fn new_secret(&self) -> String;
}

// ---- HTTP ----

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Method {
    Get,
    /// With a JSON body.
    Post(Bytes),
}

/// One outbound request. `Debug` hides the URL, because it can name a place.
#[derive(Clone, PartialEq, Eq)]
pub struct HttpRequest {
    pub method: Method,
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    /// Covers the whole exchange, body included.
    pub timeout_ms: u32,
    /// Reading stops with [`Fault::TooLarge`] beyond this.
    pub max_bytes: usize,
}

impl HttpRequest {
    pub fn get(url: impl Into<String>) -> Self {
        Self {
            method: Method::Get,
            url: url.into(),
            headers: Vec::new(),
            timeout_ms: 10_000,
            max_bytes: 8 * 1024 * 1024,
        }
    }

    pub fn post_json(url: impl Into<String>, body: impl Into<Bytes>) -> Self {
        let mut request = Self::get(url);
        request.method = Method::Post(body.into());
        request.header("content-type", "application/json")
    }

    #[must_use]
    pub fn header(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }

    /// Asks for part of a file, end not included. Servers may ignore it, so check the status for 206.
    #[must_use]
    pub fn range(self, range: &Range<u64>) -> Self {
        let last = range.end.saturating_sub(1);
        self.header("range", format!("bytes={}-{last}", range.start))
    }

    #[must_use]
    pub fn limits(mut self, timeout_ms: u32, max_bytes: usize) -> Self {
        (self.timeout_ms, self.max_bytes) = (timeout_ms, max_bytes);
        self
    }
}

impl std::fmt::Debug for HttpRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let host = self.url.split('/').nth(2).unwrap_or("?");
        write!(f, "HttpRequest({host})")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpReply {
    pub status: u16,
    /// Names in lower case.
    pub headers: Vec<(String, String)>,
    pub body: Bytes,
}

impl HttpReply {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }

    /// The body of a 2xx, or the fault that the status means.
    pub fn ok(self) -> Result<Bytes, Fault> {
        match self.status {
            200..=299 => Ok(self.body),
            429 => {
                let retry_after_secs = self.header("retry-after").and_then(|v| v.trim().parse().ok());
                Err(Fault::Limited { retry_after_secs })
            }
            status => Err(Fault::Status(status)),
        }
    }
}

/// Bytes as they arrive, for files too big to hold.
#[async_trait]
pub trait ByteStream: Send {
    /// `None` at the end. A connection that breaks early is a [`Fault::Network`], never a quiet end.
    async fn next(&mut self) -> Result<Option<Bytes>, Fault>;
}

#[async_trait]
pub trait HttpClient: Send + Sync {
    /// Any completed exchange is `Ok`, whatever its status.
    async fn send(&self, request: HttpRequest) -> Result<HttpReply, Fault>;

    /// Like `send`, with the body still arriving. `max_bytes` counts over the whole stream.
    async fn stream(&self, request: HttpRequest) -> Result<(u16, Box<dyn ByteStream>), Fault>;
}

// ---- Storage ----

/// Workers KV: fast to read everywhere, up to a minute behind. Only for things that can be made again.
#[async_trait]
pub trait Cache: Send + Sync {
    async fn get(&self, key: &str) -> Result<Option<Bytes>>;
    async fn put(&self, key: &str, value: Bytes, ttl_secs: u32) -> Result<()>;
    async fn delete(&self, key: &str) -> Result<()>;
    /// Keys that start with `prefix`, at most 1,000.
    async fn list(&self, prefix: &str) -> Result<Vec<String>>;
}

/// R2: big immutable objects. Write new ones under a new key, then switch the manifest that names them.
#[async_trait]
pub trait BlobStore: Send + Sync {
    async fn get(&self, key: &str) -> Result<Option<Bytes>>;
    async fn get_range(&self, key: &str, range: Range<u64>) -> Result<Option<Bytes>>;
    async fn put(&self, key: &str, value: Bytes) -> Result<()>;
    async fn delete(&self, keys: &[String]) -> Result<()>;
    /// Keys that start with `prefix`, at most 1,000.
    async fn list(&self, prefix: &str) -> Result<Vec<String>>;
    /// Starts an object that is written in parts.
    async fn upload(&self, key: &str) -> Result<Box<dyn Upload>>;
}

/// Every part but the last must be the same size, at least 5 MiB. Nothing is visible until `finish`.
#[async_trait]
pub trait Upload: Send {
    async fn part(&mut self, bytes: Bytes) -> Result<()>;
    async fn finish(self: Box<Self>) -> Result<()>;
    async fn abort(self: Box<Self>) -> Result<()>;
}

/// The database. Split up so that each piece says what it is for.
pub trait Db: States + Budgets + Installs + Moments + Reports {}
impl<T: States + Budgets + Installs + Moments + Reports> Db for T {}

/// Small named facts: heartbeats, which scans are copied, what was ingested last.
#[async_trait]
pub trait States: Send + Sync {
    async fn state(&self, key: &str) -> Result<Option<State>>;
    async fn states(&self, prefix: &str) -> Result<Vec<State>>;
    async fn set_state(&self, key: &str, value: &str, now: UnixTime) -> Result<()>;
    /// Takes `key` for `secs` seconds if nobody holds it. One caller wins, however many ask at once.
    async fn lease(&self, key: &str, secs: u32, now: UnixTime) -> Result<bool>;
    async fn release(&self, key: &str) -> Result<()>;
    /// Deletes rows under `prefix` last written before `before`. Returns how many.
    async fn forget_states(&self, prefix: &str, before: UnixTime) -> Result<u32>;
    /// Deletes leases that ran out before `before`. Returns how many.
    async fn forget_leases(&self, before: UnixTime) -> Result<u32>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct State {
    pub key: String,
    pub value: String,
    pub updated_at: UnixTime,
}

/// Allowance per clock minute, hour and UTC day.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Caps {
    pub minute: f64,
    pub hour: f64,
    pub day: f64,
}

impl Caps {
    /// Only the day counts.
    pub const fn daily(day: f64) -> Self {
        Self { minute: day, hour: day, day }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spend {
    Granted,
    Refused { retry_at: UnixTime },
}

/// Shared allowances. Spending is recorded before the work, so overlapping requests cannot both slip through.
#[async_trait]
pub trait Budgets: Send + Sync {
    /// All or nothing, in one step.
    async fn spend(&self, account: &str, cost: f64, caps: Caps, now: UnixTime) -> Result<Spend>;
    /// Refuses everything on `account` until `until`. Never shortens a longer wait.
    async fn hold(&self, account: &str, until: UnixTime) -> Result<()>;
    /// Spent so far in the UTC day.
    async fn spent_today(&self, account: &str, now: UnixTime) -> Result<f64>;
    /// Deletes counts and holds that ended before `before`. Returns how many.
    async fn forget_spent(&self, before: UnixTime) -> Result<u32>;
}

/// Phones, known only by a random secret.
#[async_trait]
pub trait Installs: Send + Sync {
    async fn add_install(&self, id: &str, token_hash: &str, now: UnixTime) -> Result<()>;
    async fn install_by_token(&self, token_hash: &str) -> Result<Option<String>>;
    /// With everything that belongs to it, in one step.
    async fn delete_install(&self, id: &str) -> Result<()>;
    /// Deletes installs made before `made_before` that own nothing. Returns how many. A phone whose token stops
    /// working asks for a new one.
    async fn forget_idle_installs(&self, made_before: UnixTime) -> Result<u32>;
}

/// What is being watched for.
///
/// - `stays_dry`: no rain in the whole window. A trace still counts as dry: less than 0.2 mm, or less than 0.5 mm in
///   six hours where the forecast has nothing finer.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MomentKind {
    StaysDry,
}

/// A place and time somebody cares about. No label: that stays on the phone.
#[derive(Debug, Clone, PartialEq)]
pub struct Moment {
    pub id: String,
    pub install_id: String,
    pub region: String,
    pub cell: Cell,
    pub window: Between,
    pub kind: MomentKind,
    pub created_at: UnixTime,
    /// The engine's own record of looks and notices, as JSON.
    pub progress: String,
    pub next_check_at: UnixTime,
}

#[async_trait]
pub trait Moments: Send + Sync {
    /// Adds it unless the install already watches the same thing or has `limit` moments; then the answer is false. In
    /// one step, so that requests that come at once cannot pass each other. [`Error::NotFound`] when the install was
    /// deleted in the meantime.
    async fn add_moment(&self, moment: &Moment, limit: u32) -> Result<bool>;
    /// Newest first.
    async fn moments_of(&self, install_id: &str) -> Result<Vec<Moment>>;
    /// `None` for somebody else's, exactly as for one that never existed.
    async fn moment(&self, install_id: &str, id: &str) -> Result<Option<Moment>>;
    async fn delete_moment(&self, install_id: &str, id: &str) -> Result<bool>;
    async fn any_moment_due(&self, now: UnixTime) -> Result<bool>;
    /// Takes the moment that is longest overdue and moves its next check to `again_at`, in one step. So two jobs
    /// never hold the same one, and one that kills its job does not come straight back.
    async fn claim_moment(&self, now: UnixTime, again_at: UnixTime) -> Result<Option<Moment>>;
    async fn save_progress(&self, id: &str, progress: &str, next_check_at: UnixTime) -> Result<()>;
    /// Deletes moments that ended before `before`. Returns how many.
    async fn forget_moments(&self, before: UnixTime) -> Result<u32>;
}

/// What somebody saw.
///
/// - `frost_here`: there was frost or ice.
/// - `no_frost_here`: there was none.
/// - `washing_dried`: the washing got dry.
/// - `washing_still_damp`: it did not.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportKind {
    FrostHere,
    NoFrostHere,
    WashingDried,
    WashingStillDamp,
}

/// Somebody told us what happened. For tuning in private, never for public scores.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub id: String,
    pub install_id: String,
    pub cell: Cell,
    pub kind: ReportKind,
    /// When it happened.
    pub at: UnixTime,
    pub made_at: UnixTime,
}

#[async_trait]
pub trait Reports: Send + Sync {
    /// Adds it unless the install already has `limit` reports newer than `since`; then the answer is false.
    /// Counted from the rows themselves, so deleting an install leaves nothing behind. [`Error::NotFound`] when
    /// the install was deleted in the meantime.
    async fn add_report(&self, report: &Report, limit: u32, since: UnixTime) -> Result<bool>;
    /// Deletes reports made before `before`. Returns how many.
    async fn forget_reports(&self, before: UnixTime) -> Result<u32>;
}

// ---- The rest ----

#[async_trait]
pub trait JobQueue: Send + Sync {
    async fn send(&self, jobs: &[Job]) -> Result<()>;
}

/// How often one address may ask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pace {
    /// Enough for every screen of the app.
    Ordinary,
    /// For requests that use up something shared: patches, new installs, new moments.
    Costly,
}

#[async_trait]
pub trait RateLimiter: Send + Sync {
    /// Counts one hit for `key` and says whether it is still within the limit for that pace.
    async fn allow(&self, pace: Pace, key: &str) -> Result<bool>;
}

/// One finished request. It has no URL, query or address, so nothing that names a place can reach the logs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestRecord {
    pub request_id: String,
    pub method: String,
    /// The template, such as `/v1/moments/{id}`.
    pub route: String,
    pub status: u16,
    pub duration_ms: i64,
    pub error: Option<Error>,
}

pub trait Telemetry: Send + Sync {
    fn request(&self, record: &RequestRecord);
    /// Something worth counting, such as `("spot.ingest", &[("hours", 120)])`. Numbers only.
    fn event(&self, name: &'static str, numbers: &[(&'static str, i64)]);
    /// A failure outside a request, or one the request survived.
    fn fault(&self, what: &'static str, error: &Error);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_hides_its_url() {
        let r = HttpRequest::get("https://example.org/v1?latitude=51.4779").range(&(10..20));
        assert_eq!(format!("{r:?}"), "HttpRequest(example.org)");
        assert_eq!(r.headers, [("range", "bytes=10-19".to_owned())]);
    }

    #[test]
    fn statuses_become_faults() {
        let reply = |status, headers: &[(&str, &str)]| HttpReply {
            status,
            headers: headers.iter().map(|(n, v)| ((*n).into(), (*v).into())).collect(),
            body: Bytes::from_static(b"x"),
        };
        assert!(reply(206, &[]).ok().is_ok());
        assert_eq!(reply(503, &[]).ok(), Err(Fault::Status(503)));
        let limited = reply(429, &[("retry-after", "30")]).ok();
        assert_eq!(limited, Err(Fault::Limited { retry_after_secs: Some(30) }));
    }
}
