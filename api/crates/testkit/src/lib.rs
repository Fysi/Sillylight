//! In-memory ports and a made-up country, for tests.
//!
//! Start with [`World::new`], hand [`World::ports`] to the code under test, then look at what it did.

mod db;
mod outlook;
mod region;

pub use outlook::{TestOutlook, weathernext_source};
pub use region::{TestScan, Testland, TestlandWords, testland_source};

use async_trait::async_trait;
use bytes::Bytes;
use sl_core::{
    Error, Fault, Job, Ports, Result, UnixTime,
    ports::{
        BlobStore, ByteStream, Cache, Clock, HttpClient, HttpReply, HttpRequest, IdSource, JobQueue, Method,
        Pace, RateLimiter, RequestRecord, Telemetry, Upload,
    },
};
use std::{
    collections::{BTreeMap, VecDeque},
    ops::Range,
    sync::{Arc, Mutex, MutexGuard},
};

type Stub = Box<dyn Fn(&HttpRequest) -> Result<HttpReply, Fault> + Send>;

/// Everything the fakes hold. Read it or change it through [`World::state`].
#[derive(Default)]
pub struct State {
    pub now_ms: i64,
    /// Added every time somebody looks at the clock.
    pub tick_ms: i64,
    next_id: u32,
    stubs: Vec<(String, Stub)>,
    /// Every outbound request, in order.
    pub requests: Vec<HttpRequest>,
    /// Requests that no stub answered. [`World::assert_no_strays`] fails on any.
    pub strays: Vec<String>,
    pub cache: BTreeMap<String, (Bytes, i64)>,
    pub blobs: BTreeMap<String, Bytes>,
    pub jobs: Vec<Job>,
    pub records: Vec<RequestRecord>,
    pub events: Vec<(&'static str, Vec<(&'static str, i64)>)>,
    pub faults: Vec<(&'static str, Error)>,
    /// `None` means no limit. A costly request takes ten.
    pub hits_left: Option<u32>,
    pub cache_down: bool,
    pub blobs_down: bool,
    pub db_down: bool,
    pub queue_down: bool,
    pub db: db::Tables,
}

#[derive(Clone, Default)]
pub struct World(Arc<Mutex<State>>);

/// 25 December 2026, 12:00 UTC.
pub const NOON: UnixTime = UnixTime(1_798_200_000);

impl World {
    pub fn new() -> Self {
        let world = Self::default();
        world.set_now(NOON);
        world
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap()
    }

    pub fn set_now(&self, now: UnixTime) {
        self.state().now_ms = now.0 * 1000;
    }

    pub fn advance(&self, secs: i64) {
        self.state().now_ms += secs * 1000;
    }

    pub fn ports(&self) -> Ports {
        Ports {
            clock: Box::new(self.clone()),
            ids: Box::new(self.clone()),
            http: Box::new(self.clone()),
            cache: Box::new(self.clone()),
            blobs: Box::new(Blobs(self.clone())),
            db: Box::new(self.clone()),
            queue: Box::new(Queue(self.clone())),
            limiter: Box::new(self.clone()),
            telemetry: Box::new(self.clone()),
        }
    }

    /// Answers requests whose URL starts with `prefix`. The latest match wins.
    pub fn on(
        &self,
        prefix: &str,
        answer: impl Fn(&HttpRequest) -> Result<HttpReply, Fault> + Send + 'static,
    ) {
        self.state().stubs.push((prefix.to_owned(), Box::new(answer)));
    }

    /// Always the same answer. A `range` header gets the matching part of a 200, as a 206.
    pub fn serve(&self, prefix: &str, status: u16, body: impl Into<Bytes>) {
        let body = body.into();
        self.on(prefix, move |request| Ok(ranged(request, status, &body)));
    }

    pub fn assert_no_strays(&self) {
        assert_eq!(self.state().strays, Vec::<String>::new(), "requests that no test stubbed");
    }

    /// Everything that left the building or was written down, as text: URLs, headers, request bodies, logs,
    /// cache keys, blob keys, queue messages and database rows. Privacy tests search it.
    pub fn everything_said(&self) -> String {
        use std::fmt::Write;
        let state = self.state();
        let mut all = String::new();
        for r in &state.requests {
            let body = match &r.method {
                Method::Get => String::new(),
                Method::Post(body) => String::from_utf8_lossy(body).into_owned(),
            };
            let _ = writeln!(all, "http {} {:?} {body}", r.url, r.headers);
        }
        let _ = writeln!(all, "{:?} {:?} {:?}", state.records, state.events, state.faults);
        for (key, (value, _)) in &state.cache {
            let _ = writeln!(all, "cache {key} {}", String::from_utf8_lossy(value));
        }
        let _ = writeln!(all, "blobs {:?}", state.blobs.keys());
        let _ = writeln!(all, "jobs {}", serde_json::to_string(&state.jobs).unwrap());
        let _ = writeln!(all, "db {:?}", state.db);
        all
    }
}

pub fn reply(status: u16, body: impl Into<Bytes>) -> HttpReply {
    HttpReply { status, headers: Vec::new(), body: body.into() }
}

fn ranged(request: &HttpRequest, status: u16, body: &Bytes) -> HttpReply {
    let asked = request.headers.iter().find(|(n, _)| *n == "range").and_then(|(_, v)| {
        let (from, to) = v.strip_prefix("bytes=")?.split_once('-')?;
        let to: usize = to.parse().ok()?;
        // `bytes=-10` is the last ten.
        let from = match from.parse::<usize>() {
            Ok(from) => from,
            Err(_) => return Some((body.len().saturating_sub(to), body.len())),
        };
        Some((from.min(body.len()), (to + 1).min(body.len())))
    });
    match asked {
        Some((from, to)) if status == 200 => HttpReply {
            status: 206,
            headers: vec![(
                "content-range".into(),
                format!("bytes {from}-{}/{}", to.saturating_sub(1), body.len()),
            )],
            body: body.slice(from..to),
        },
        _ => reply(status, body.clone()),
    }
}

impl Clock for World {
    fn millis(&self) -> i64 {
        let mut state = self.state();
        state.now_ms += state.tick_ms;
        state.now_ms
    }
}

impl IdSource for World {
    fn new_id(&self) -> String {
        let mut state = self.state();
        state.next_id += 1;
        format!("id-{}", state.next_id)
    }

    fn new_secret(&self) -> String {
        let mut state = self.state();
        state.next_id += 1;
        format!("{:064x}", state.next_id)
    }
}

#[async_trait]
impl HttpClient for World {
    async fn send(&self, request: HttpRequest) -> Result<HttpReply, Fault> {
        let mut state = self.state();
        let answer = state.stubs.iter().rev().find(|(p, _)| request.url.starts_with(p.as_str()));
        let answer = answer.map(|(_, stub)| stub(&request));
        if answer.is_none() {
            let url = request.url.clone();
            state.strays.push(url);
        }
        let max = request.max_bytes;
        state.requests.push(request);
        match answer {
            Some(Ok(reply)) if reply.body.len() > max => Err(Fault::TooLarge),
            Some(answer) => answer,
            None => Err(Fault::Network),
        }
    }

    async fn stream(&self, request: HttpRequest) -> Result<(u16, Box<dyn ByteStream>), Fault> {
        let reply = self.send(request).await?;
        let chunks = reply.body.chunks(64 * 1024).map(Bytes::copy_from_slice).collect();
        Ok((reply.status, Box::new(Chunks(chunks))))
    }
}

struct Chunks(VecDeque<Bytes>);

#[async_trait]
impl ByteStream for Chunks {
    async fn next(&mut self) -> Result<Option<Bytes>, Fault> {
        Ok(self.0.pop_front())
    }
}

fn up(down: bool, what: &'static str) -> Result<()> {
    if down { Err(Error::Storage(what)) } else { Ok(()) }
}

#[async_trait]
impl Cache for World {
    async fn get(&self, key: &str) -> Result<Option<Bytes>> {
        let state = self.state();
        up(state.cache_down, "cache")?;
        Ok(state.cache.get(key).filter(|(_, until)| *until > state.now_ms).map(|(value, _)| value.clone()))
    }

    async fn put(&self, key: &str, value: Bytes, ttl_secs: u32) -> Result<()> {
        let mut state = self.state();
        up(state.cache_down, "cache")?;
        let until = state.now_ms + i64::from(ttl_secs) * 1000;
        state.cache.insert(key.to_owned(), (value, until));
        Ok(())
    }

    async fn delete(&self, key: &str) -> Result<()> {
        self.state().cache.remove(key);
        Ok(())
    }

    async fn list(&self, prefix: &str) -> Result<Vec<String>> {
        Ok(self.state().cache.keys().filter(|k| k.starts_with(prefix)).take(1000).cloned().collect())
    }
}

/// Apart from [`World`] because their method names clash with the cache's and the HTTP client's.
struct Blobs(World);
struct Queue(World);

#[async_trait]
impl BlobStore for Blobs {
    async fn get(&self, key: &str) -> Result<Option<Bytes>> {
        let state = self.0.state();
        up(state.blobs_down, "blobs")?;
        Ok(state.blobs.get(key).cloned())
    }

    async fn get_range(&self, key: &str, range: Range<u64>) -> Result<Option<Bytes>> {
        let whole = self.get(key).await?;
        let at = |n: u64, len: usize| usize::try_from(n).unwrap().min(len);
        Ok(whole.map(|b| b.slice(at(range.start, b.len())..at(range.end, b.len()))))
    }

    async fn put(&self, key: &str, value: Bytes) -> Result<()> {
        let mut state = self.0.state();
        up(state.blobs_down, "blobs")?;
        state.blobs.insert(key.to_owned(), value);
        Ok(())
    }

    async fn delete(&self, keys: &[String]) -> Result<()> {
        let mut state = self.0.state();
        for key in keys {
            state.blobs.remove(key);
        }
        Ok(())
    }

    async fn list(&self, prefix: &str) -> Result<Vec<String>> {
        Ok(self.0.state().blobs.keys().filter(|k| k.starts_with(prefix)).take(1000).cloned().collect())
    }

    async fn upload(&self, key: &str) -> Result<Box<dyn Upload>> {
        Ok(Box::new(Parts { world: self.0.clone(), key: key.to_owned(), parts: Vec::new() }))
    }
}

struct Parts {
    world: World,
    key: String,
    parts: Vec<Bytes>,
}

#[async_trait]
impl Upload for Parts {
    async fn part(&mut self, bytes: Bytes) -> Result<()> {
        self.parts.push(bytes);
        Ok(())
    }

    async fn finish(self: Box<Self>) -> Result<()> {
        // The same rules as R2, so that a test finds out before production does.
        if let Some((last, rest)) = self.parts.split_last() {
            let size = rest.first().map_or(last.len(), Bytes::len);
            assert!(rest.iter().all(|p| p.len() == size), "parts must be the same size");
            assert!(rest.is_empty() || size >= 5 * 1024 * 1024, "parts must be at least 5 MiB");
            assert!(last.len() <= size, "the last part must not be the biggest");
        }
        let whole = Bytes::from(self.parts.concat());
        self.world.state().blobs.insert(self.key.clone(), whole);
        Ok(())
    }

    async fn abort(self: Box<Self>) -> Result<()> {
        Ok(())
    }
}

#[async_trait]
impl JobQueue for Queue {
    async fn send(&self, jobs: &[Job]) -> Result<()> {
        let mut state = self.0.state();
        if state.queue_down {
            return Err(Error::Storage("queue"));
        }
        state.jobs.extend_from_slice(jobs);
        Ok(())
    }
}

#[async_trait]
impl RateLimiter for World {
    async fn allow(&self, pace: Pace, _key: &str) -> Result<bool> {
        let cost = if pace == Pace::Costly { 10 } else { 1 };
        Ok(match self.state().hits_left.as_mut() {
            None => true,
            Some(n) if *n < cost => false,
            Some(n) => {
                *n -= cost;
                true
            }
        })
    }
}

impl Telemetry for World {
    fn request(&self, record: &RequestRecord) {
        self.state().records.push(record.clone());
    }

    fn event(&self, name: &'static str, numbers: &[(&'static str, i64)]) {
        self.state().events.push((name, numbers.to_vec()));
    }

    fn fault(&self, what: &'static str, error: &Error) {
        self.state().faults.push((what, error.clone()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sl_core::ports::{Caps, Spend};

    #[tokio::test]
    async fn ranges_strays_and_expiry_behave_like_the_real_things() {
        let world = World::new();
        let ports = world.ports();
        world.serve("https://a.example/", 200, "0123456789");
        let part = ports.http.send(HttpRequest::get("https://a.example/x").range(&(2..5))).await.unwrap();
        assert_eq!((part.status, &part.body[..]), (206, &b"234"[..]));
        assert_eq!(ports.http.send(HttpRequest::get("https://b.example/")).await, Err(Fault::Network));
        assert_eq!(world.state().strays, ["https://b.example/"]);

        ports.cache.put("k", Bytes::from_static(b"v"), 60).await.unwrap();
        world.advance(59);
        assert!(ports.cache.get("k").await.unwrap().is_some());
        world.advance(1);
        assert!(ports.cache.get("k").await.unwrap().is_none());
    }

    #[tokio::test]
    async fn spending_is_all_or_nothing() {
        let world = World::new();
        let db = world.ports().db;
        let caps = Caps { minute: 10.0, hour: 15.0, day: 100.0 };
        let spend = |cost, now| db.spend("a", cost, caps, now);
        assert_eq!(spend(8.0, NOON).await.unwrap(), Spend::Granted);
        assert_eq!(spend(3.0, NOON).await.unwrap(), Spend::Refused { retry_at: NOON.plus(60) });
        assert_eq!(spend(7.0, NOON.plus(60)).await.unwrap(), Spend::Granted);
        assert_eq!(spend(1.0, NOON.plus(120)).await.unwrap(), Spend::Refused { retry_at: NOON.plus(3600) });
        assert_eq!(db.spent_today("a", NOON).await.unwrap(), 15.0, "refused costs are not counted");

        db.hold("a", NOON.plus(9000)).await.unwrap();
        db.hold("a", NOON.plus(8000)).await.unwrap();
        assert_eq!(spend(1.0, NOON.plus(8500)).await.unwrap(), Spend::Refused { retry_at: NOON.plus(9000) });
    }

    #[tokio::test]
    async fn one_caller_gets_the_lease() {
        let db = World::new().ports().db;
        assert!(db.lease("x", 60, NOON).await.unwrap());
        assert!(!db.lease("x", 60, NOON.plus(59)).await.unwrap());
        assert!(db.lease("x", 60, NOON.plus(60)).await.unwrap());
    }
}
