//! For the tests only: a made-up country, and a way to call each port in the real runtime.
//!
//! `POST /probe` takes a list of operations, starts them all at once and answers with what each gave back.

use async_trait::async_trait;
use axum::{Json, body::Body, response::IntoResponse};
use bytes::Bytes;
use futures_util::{TryStreamExt, future::join_all};
use http::{Request, Response};
use serde::Deserialize;
use serde_json::{Value, json};
use sl_api::{App, Parts};
use sl_core::{
    Between, Cell, Error, Fault, Job, LocalClock, NearForecast, Ports, Region, Result, UnixTime, Warnings,
    ports::{Caps, HttpRequest, Moment, MomentKind, Pace, Report, ReportKind, Spend},
    region::{Credited, Place, RegionInfo},
};
use sl_testkit::{TestOutlook, TestScan, Testland, TestlandWords};

pub const PROBE_PATH: &str = "/probe";

pub fn add(parts: &mut Parts) {
    let scan = Some(TestScan::default());
    parts.regions.push(Box::new(Testland { scan, ..Testland::default() }));
    parts.regions.push(Box::new(Probe));
    parts.books.push(Box::new(TestlandWords));
    parts.outlook = Box::new(TestOutlook { down: false });
}

pub async fn probe<B>(app: &App, request: Request<B>) -> Response<Body>
where
    B: axum::body::HttpBody<Data = Bytes, Error: Into<axum::BoxError>> + Send + 'static,
{
    let body = Body::new(request.into_body()).into_data_stream();
    let body: Vec<u8> = body.map_ok(|chunk| chunk.to_vec()).try_concat().await.unwrap_or_default();
    let ops = match serde_json::from_slice::<Vec<Op>>(&body) {
        Ok(ops) => ops,
        Err(error) => return error.to_string().into_response(),
    };
    let results = join_all(ops.into_iter().map(async |op| match run(&app.ports, op).await {
        Ok(value) => json!({ "ok": value }),
        Err(error) => json!({ "error": format!("{error:?}") }),
    }));
    Json(results.await).into_response()
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Op {
    Ids,
    Millis,
    Panic {
        message: String,
    },
    Fault {
        what: String,
    },
    Event {
        count: i64,
    },
    Allow {
        pace: String,
        key: String,
    },
    Send {
        jobs: Vec<Job>,
    },
    /// That many jobs, each about `bytes` long.
    SendMany {
        count: usize,
        bytes: usize,
    },

    Http {
        url: String,
        post: Option<String>,
        range: Option<(u64, u64)>,
        timeout_ms: u32,
        max_bytes: usize,
    },
    Stream {
        url: String,
        timeout_ms: u32,
        max_bytes: usize,
        stop_after: Option<usize>,
    },

    CacheGet {
        key: String,
    },
    CachePut {
        key: String,
        value: String,
        ttl_secs: u32,
    },
    CacheDelete {
        key: String,
    },
    CacheList {
        prefix: String,
    },

    BlobGet {
        key: String,
    },
    BlobRange {
        key: String,
        from: u64,
        to: u64,
    },
    BlobPut {
        key: String,
        value: String,
    },
    BlobDelete {
        keys: Vec<String>,
    },
    BlobList {
        prefix: String,
    },
    /// The first part is all `a`, the second all `b` and so on.
    BlobUpload {
        key: String,
        parts: Vec<usize>,
        finish: bool,
    },

    State {
        key: String,
    },
    States {
        prefix: String,
    },
    SetState {
        key: String,
        value: String,
        now: i64,
    },
    Lease {
        key: String,
        secs: u32,
        now: i64,
    },
    Release {
        key: String,
    },
    ForgetStates {
        prefix: String,
        before: i64,
    },
    ForgetLeases {
        before: i64,
    },

    Spend {
        account: String,
        cost: f64,
        minute: f64,
        hour: f64,
        day: f64,
        now: i64,
    },
    Hold {
        account: String,
        until: i64,
    },
    SpentToday {
        account: String,
        now: i64,
    },
    ForgetSpent {
        before: i64,
    },

    AddInstall {
        id: String,
        token_hash: String,
        now: i64,
    },
    InstallByToken {
        token_hash: String,
    },
    DeleteInstall {
        id: String,
    },
    ForgetIdleInstalls {
        made_before: i64,
    },

    AddMoment {
        id: String,
        install_id: String,
        from: i64,
        to: i64,
        created_at: i64,
        next_check_at: i64,
        limit: u32,
    },
    MomentsOf {
        install_id: String,
    },
    Moment {
        install_id: String,
        id: String,
    },
    DeleteMoment {
        install_id: String,
        id: String,
    },
    AnyMomentDue {
        now: i64,
    },
    ClaimMoment {
        now: i64,
        again_at: i64,
    },
    SaveProgress {
        id: String,
        progress: String,
        next_check_at: i64,
    },
    ForgetMoments {
        before: i64,
    },

    AddReport {
        id: String,
        install_id: String,
        made_at: i64,
        limit: u32,
        since: i64,
    },
    ForgetReports {
        before: i64,
    },
}

#[expect(clippy::panic, reason = "that is what the test asks for")]
async fn run(ports: &Ports, op: Op) -> Result<Value> {
    let Ports { cache, blobs, db, .. } = ports;
    let time = UnixTime;
    Ok(match op {
        Op::Ids => json!({ "id": ports.ids.new_id(), "secret": ports.ids.new_secret() }),
        Op::Millis => json!(ports.clock.millis()),
        Op::Panic { message } => panic!("{message}"),
        Op::Fault { what } => {
            ports.telemetry.fault("probe", &Error::Internal(if what == "a" { "first" } else { "second" }));
            Value::Null
        }
        Op::Event { count } => {
            ports.telemetry.event("probe", &[("zebras", count), ("apples", 1)]);
            Value::Null
        }
        Op::Allow { pace, key } => {
            let pace = if pace == "costly" { Pace::Costly } else { Pace::Ordinary };
            json!(ports.limiter.allow(pace, &key).await?)
        }
        Op::Send { jobs } => json!(ports.queue.send(&jobs).await?),
        Op::SendMany { count, bytes } => {
            let job = Job::Region { region: "probe".into(), job: json!({ "note": "x".repeat(bytes) }) };
            json!(ports.queue.send(&vec![job; count]).await?)
        }

        Op::Http { url, post, range, timeout_ms, max_bytes } => {
            let mut request = match post {
                Some(body) => HttpRequest::post_json(url, body),
                None => HttpRequest::get(url),
            };
            if let Some((from, to)) = range {
                request = request.range(&(from..to));
            }
            let request = request.header("x-test", "yes").limits(timeout_ms, max_bytes);
            let reply = ports.http.send(request).await.map_err(upstream)?;
            json!({ "status": reply.status, "headers": reply.headers, "body": shown(&reply.body) })
        }
        Op::Stream { url, timeout_ms, max_bytes, stop_after } => {
            let request = HttpRequest::get(url).limits(timeout_ms, max_bytes);
            let (status, mut body) = ports.http.stream(request).await.map_err(upstream)?;
            let (mut size, mut chunks) = (0, 0);
            while stop_after.is_none_or(|n| chunks < n) {
                let Some(chunk) = body.next().await.map_err(upstream)? else { break };
                (size, chunks) = (size + chunk.len(), chunks + 1);
            }
            json!({ "status": status, "size": size, "chunks": chunks })
        }

        Op::CacheGet { key } => json!(cache.get(&key).await?.as_ref().map(shown)),
        Op::CachePut { key, value, ttl_secs } => json!(cache.put(&key, value.into(), ttl_secs).await?),
        Op::CacheDelete { key } => json!(cache.delete(&key).await?),
        Op::CacheList { prefix } => json!(cache.list(&prefix).await?),

        Op::BlobGet { key } => json!(blobs.get(&key).await?.as_ref().map(shown)),
        Op::BlobRange { key, from, to } => json!(blobs.get_range(&key, from..to).await?.as_ref().map(shown)),
        Op::BlobPut { key, value } => json!(blobs.put(&key, value.into()).await?),
        Op::BlobDelete { keys } => json!(blobs.delete(&keys).await?),
        Op::BlobList { prefix } => json!(blobs.list(&prefix).await?),
        Op::BlobUpload { key, parts, finish } => {
            let mut upload = blobs.upload(&key).await?;
            for (letter, size) in (b'a'..).zip(parts) {
                upload.part(vec![letter; size].into()).await?;
            }
            json!(if finish { upload.finish().await? } else { upload.abort().await? })
        }

        Op::State { key } => json!(db.state(&key).await?.map(|s| (s.key, s.value, s.updated_at))),
        Op::States { prefix } => {
            json!(
                db.states(&prefix)
                    .await?
                    .into_iter()
                    .map(|s| (s.key, s.value, s.updated_at))
                    .collect::<Vec<_>>()
            )
        }
        Op::SetState { key, value, now } => json!(db.set_state(&key, &value, time(now)).await?),
        Op::Lease { key, secs, now } => json!(db.lease(&key, secs, time(now)).await?),
        Op::Release { key } => json!(db.release(&key).await?),
        Op::ForgetStates { prefix, before } => json!(db.forget_states(&prefix, time(before)).await?),
        Op::ForgetLeases { before } => json!(db.forget_leases(time(before)).await?),

        Op::Spend { account, cost, minute, hour, day, now } => {
            match db.spend(&account, cost, Caps { minute, hour, day }, time(now)).await? {
                Spend::Granted => json!("granted"),
                Spend::Refused { retry_at } => json!(retry_at),
            }
        }
        Op::Hold { account, until } => json!(db.hold(&account, time(until)).await?),
        Op::SpentToday { account, now } => json!(db.spent_today(&account, time(now)).await?),
        Op::ForgetSpent { before } => json!(db.forget_spent(time(before)).await?),

        Op::AddInstall { id, token_hash, now } => json!(db.add_install(&id, &token_hash, time(now)).await?),
        Op::InstallByToken { token_hash } => json!(db.install_by_token(&token_hash).await?),
        Op::DeleteInstall { id } => json!(db.delete_install(&id).await?),
        Op::ForgetIdleInstalls { made_before } => json!(db.forget_idle_installs(time(made_before)).await?),

        Op::AddMoment { id, install_id, from, to, created_at, next_check_at, limit } => {
            let moment = Moment {
                id,
                install_id,
                region: "xx".into(),
                cell: Cell::parse("42.5", "-35.5")?,
                window: Between::new(time(from), time(to)),
                kind: MomentKind::StaysDry,
                created_at: time(created_at),
                progress: "{}".into(),
                next_check_at: time(next_check_at),
            };
            json!(db.add_moment(&moment, limit).await?)
        }
        Op::MomentsOf { install_id } => {
            json!(db.moments_of(&install_id).await?.iter().map(moment).collect::<Vec<_>>())
        }
        Op::Moment { install_id, id } => json!(db.moment(&install_id, &id).await?.as_ref().map(moment)),
        Op::DeleteMoment { install_id, id } => json!(db.delete_moment(&install_id, &id).await?),
        Op::AnyMomentDue { now } => json!(db.any_moment_due(time(now)).await?),
        Op::ClaimMoment { now, again_at } => {
            json!(db.claim_moment(time(now), time(again_at)).await?.as_ref().map(moment))
        }
        Op::SaveProgress { id, progress, next_check_at } => {
            json!(db.save_progress(&id, &progress, time(next_check_at)).await?)
        }
        Op::ForgetMoments { before } => json!(db.forget_moments(time(before)).await?),

        Op::AddReport { id, install_id, made_at, limit, since } => {
            let report = Report {
                id,
                install_id,
                cell: Cell::parse("42.5", "-35.5")?,
                kind: ReportKind::FrostHere,
                at: time(made_at),
                made_at: time(made_at),
            };
            json!(db.add_report(&report, limit, time(since)).await?)
        }
        Op::ForgetReports { before } => json!(db.forget_reports(time(before)).await?),
    })
}

fn upstream(fault: Fault) -> Error {
    Error::upstream("probe", fault)
}

fn shown(bytes: &Bytes) -> Value {
    let start = bytes.get(..40).unwrap_or(bytes);
    json!({ "size": bytes.len(), "text": String::from_utf8_lossy(start) })
}

fn moment(moment: &Moment) -> Value {
    json!({
        "id": moment.id, "install_id": moment.install_id, "region": moment.region, "cell": moment.cell,
        "from": moment.window.from, "to": moment.window.to, "kind": moment.kind,
        "created_at": moment.created_at, "progress": moment.progress, "next_check_at": moment.next_check_at,
    })
}

/// A region with jobs that go wrong.
struct Probe;

static PROBE: RegionInfo = RegionInfo {
    id: "probe",
    name: "Probe",
    bounds: sl_core::Bounds { south: 0.0, west: 0.0, north: 0.0, east: 0.0 },
    time_zone: "Etc/UTC",
    default_locale: "en-x-test",
    warnings_url: "https://example.org/warnings",
};

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum ProbeJob {
    /// Leaves a row, to show that it ran.
    Note(String),
    Panic(String),
    Storage,
    Limited(u32),
    /// Somebody else is at it the first time.
    Busy(String),
    /// We hold ourselves back.
    Paced(u32),
    Hopeless,
}

impl LocalClock for Probe {
    fn offset_secs(&self, _: UnixTime) -> i64 {
        0
    }
}

#[async_trait]
impl Region for Probe {
    fn info(&self) -> &RegionInfo {
        &PROBE
    }

    fn covers(&self, _: Cell) -> bool {
        false
    }

    async fn find_places(&self, _: &Ports, _: &str) -> Result<Credited<Place>> {
        Err(Error::NotFound)
    }

    async fn forecast(&self, _: &Ports, _: Cell, _: UnixTime) -> Result<NearForecast> {
        Err(Error::NotFound)
    }

    async fn warnings(&self, ports: &Ports, cell: Cell, now: UnixTime) -> Warnings {
        Testland::default().warnings(ports, cell, now).await
    }

    #[expect(clippy::panic, reason = "that is what the test asks for")]
    async fn run_job(&self, ports: &Ports, job: Value, now: UnixTime) -> Result<()> {
        match serde_json::from_value(job).map_err(|_| Error::InvalidInput("no such job"))? {
            ProbeJob::Note(name) => ports.db.set_state(&format!("probe.{name}"), "ran", now).await,
            ProbeJob::Panic(message) => panic!("{message}"),
            ProbeJob::Storage => Err(Error::Storage("probe")),
            ProbeJob::Limited(secs) => Err(upstream(Fault::Limited { retry_after_secs: Some(secs) })),
            ProbeJob::Busy(name) => {
                let key = format!("probe.{name}");
                let again = ports.db.state(&key).await?.is_some();
                ports.db.set_state(&key, "ran", now).await?;
                if again { Ok(()) } else { Err(Error::Busy { retry_after_secs: 30 }) }
            }
            ProbeJob::Paced(secs) => Err(Error::RateLimited { retry_after_secs: secs }),
            ProbeJob::Hopeless => Err(Error::NotFound),
        }
    }
}
