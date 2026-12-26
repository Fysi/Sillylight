//! Every request to Open-Meteo goes through here: allowance first, then the request, then a pause if it failed.

use crate::{dataset::Dataset, model::Model, store, table::Table};
use bytes::Bytes;
use serde::{Deserialize, Serialize};
use sl_core::{
    Cell, Error, Fault, Ports, Result, UnixTime,
    ports::{Caps, HttpRequest, Spend, State},
    time::{DAY, HOUR, MINUTE},
};

pub(crate) const PROVIDER: &str = "open-meteo";
const FREE_HOST: &str = "ensemble-api.open-meteo.com";

/// The account that every unit is booked on.
const UNITS: &str = "open-meteo";
/// Half of the free limits, which are 600, 5,000 and 10,000. They are counted per address, and Workers share theirs
/// with strangers.
const CAPS: Caps = Caps { minute: 300.0, hour: 2_500.0, day: 5_000.0 };

const TIMEOUT_MS: u32 = 10_000;
/// The biggest answer, every rain member, is under 60 kB.
const MAX_BYTES: usize = 1024 * 1024;

/// Open-Meteo runs several servers that update at slightly different moments, and an answer from in between can
/// mix two runs. This long after a run is announced they agree.
const SETTLE_SECS: i64 = 10 * MINUTE;
/// How long what we know about the newest run holds, for every place at once.
const RUN_KEEP_SECS: u32 = 600;

/// Where requests go. A key only ever goes to the host that was named with it.
pub(crate) struct Endpoint {
    host: String,
    key: Option<String>,
}

impl Endpoint {
    /// Both: the commercial service. Neither: the free one. One of them is a mistake, not a guess.
    pub fn new(host: Option<String>, key: Option<String>) -> Result<Self> {
        let (host, key) = match (host, key) {
            (None, None) => return Ok(Self { host: FREE_HOST.to_owned(), key: None }),
            (Some(host), Some(key)) => (host, key),
            _ => return Err(Error::Internal("set both the Open-Meteo host and its key, or neither")),
        };
        let plain = |text: &str, extra: &[u8]| {
            !text.is_empty() && text.bytes().all(|b| b.is_ascii_alphanumeric() || extra.contains(&b))
        };
        if !plain(&host, b"-.") || !host.ends_with(".open-meteo.com") || host == FREE_HOST {
            return Err(Error::Internal("the Open-Meteo host must be a customer host name"));
        }
        if !plain(&key, b"-_") {
            return Err(Error::Internal("the Open-Meteo key has characters it cannot have"));
        }
        Ok(Self { host, key: Some(key) })
    }

    fn url(&self, path: &str) -> String {
        format!("https://{}{path}", self.host)
    }
}

/// From `/data/<model>/static/meta.json`, the only place that names a run. Its `data_end_time` is left out because
/// for ECMWF it is days too early.
#[derive(Clone, Copy, Serialize, Deserialize)]
struct RunMeta {
    #[serde(rename = "last_run_initialisation_time")]
    run_at: UnixTime,
    #[serde(rename = "last_run_availability_time")]
    available_at: UnixTime,
    #[serde(rename = "update_interval_seconds")]
    update_every: i64,
}

impl RunMeta {
    fn read(body: &[u8], now: UnixTime) -> Result<Self, Fault> {
        let meta: Self = serde_json::from_slice(body).map_err(|_| Fault::Unreadable("not run metadata"))?;
        let in_order = 0 < meta.run_at.0 && meta.run_at <= meta.available_at && meta.run_at <= now;
        if !in_order || !(MINUTE..=DAY).contains(&meta.update_every) {
            return Err(Fault::Implausible("run times"));
        }
        Ok(meta)
    }

    /// The newest run that every server has, or the one before while it is still spreading. Only runs at multiples
    /// of `run_every` count.
    fn settled(&self, run_every: i64, now: UnixTime) -> UnixTime {
        let is_settled = now.since(self.available_at) >= SETTLE_SECS;
        let run = if is_settled { self.run_at } else { self.run_at.plus(-self.update_every) };
        UnixTime(run.0.div_euclid(run_every) * run_every)
    }
}

/// The first pause after a failure and the longest. Each failure in a row doubles it.
type Pause = (i64, i64);
/// It may be over in a minute.
const OUTAGE: Pause = (MINUTE, HOUR);
/// An answer that we cannot read or keep. That takes a person to fix, and every try costs the full price.
const BROKEN: Pause = (10 * MINUTE, 6 * HOUR);

pub(crate) struct Upstream<'a> {
    pub ports: &'a Ports,
    pub endpoint: &'a Endpoint,
    pub now: UnixTime,
}

impl Upstream<'_> {
    /// Takes `cost` from an allowance before the work.
    pub async fn spend(&self, account: &str, cost: f64, caps: Caps, what: &'static str) -> Result<()> {
        match self.ports.db.spend(account, cost, caps, self.now).await? {
            Spend::Granted => Ok(()),
            Spend::Refused { retry_at } => {
                Err(Error::OverBudget { what, retry_after_secs: self.seconds_until(retry_at) })
            }
        }
    }

    /// Fails while the provider has asked us to wait, or when `units` would not fit in the allowance. Takes nothing.
    pub async fn has_room_for(&self, units: f64) -> Result<()> {
        let left = Caps { minute: CAPS.minute - units, hour: CAPS.hour - units, day: CAPS.day - units };
        self.spend(UNITS, 0.0, left, "Open-Meteo").await
    }

    /// Fails while `what` is resting after a failure.
    async fn is_rested(&self, what: &str) -> Result<()> {
        match self.ports.db.spend(&account(what), 0.0, CAPS, self.now).await? {
            Spend::Granted => Ok(()),
            Spend::Refused { retry_at } => {
                let retry_after_secs = Some(self.seconds_until(retry_at));
                Err(Error::upstream(PROVIDER, Fault::Limited { retry_after_secs }))
            }
        }
    }

    fn seconds_until(&self, time: UnixTime) -> u32 {
        u32::try_from(time.since(self.now).clamp(1, DAY)).unwrap_or(1)
    }

    /// What can be learned about `dataset` for free: whether it may be asked for, and which runs are out.
    pub async fn look(&self, dataset: Dataset) -> Result<Vec<(Model, UnixTime)>> {
        self.is_rested(dataset.name()).await?;
        self.runs_out(dataset).await
    }

    /// The newest run of each model behind `dataset`, for those that we could find out about.
    async fn runs_out(&self, dataset: Dataset) -> Result<Vec<(Model, UnixTime)>> {
        let asked = dataset.models().iter().map(|model| self.newest_run(*model));
        let mut runs = Vec::new();
        let mut failure = None;
        for (model, outcome) in dataset.models().iter().zip(futures_util::future::join_all(asked).await) {
            match outcome {
                Ok(meta) => runs.push((*model, meta.settled(dataset.timing().run_every, self.now))),
                Err(error) => {
                    self.ports.telemetry.fault("outlook.run", &error);
                    failure = Some(error);
                }
            }
        }
        match failure {
            Some(error) if runs.is_empty() => Err(error),
            _ => Ok(runs),
        }
    }

    async fn newest_run(&self, model: Model) -> Result<RunMeta> {
        let id = model.metadata_id();
        let key = format!("outlook/v1/run/{id}");
        let stored = self.ports.cache.get(&key).await?;
        if let Some(meta) = stored.and_then(|body| RunMeta::read(&body, self.now).ok()) {
            return Ok(meta);
        }
        self.is_rested(id).await?;
        let url = self.endpoint.url(&format!("/data/{id}/static/meta.json"));
        let meta = match self.get(url).await.and_then(|body| RunMeta::read(&body, self.now)) {
            Ok(meta) => meta,
            Err(fault) => return Err(self.rest_after(id, fault).await),
        };
        self.forget_strikes(id).await;
        let body = serde_json::to_vec(&meta).map_err(|_| Error::Internal("run metadata"))?;
        self.note(self.ports.cache.put(&key, body.into(), RUN_KEEP_SECS).await);
        Ok(meta)
    }

    /// Books the price, asks, and stores the answer, except for WeatherNext 3. Its row also holds what it is blended
    /// with, so whoever has settled that stores it.
    pub async fn fetch(&self, dataset: Dataset, place: Cell, runs: &[(Model, UnixTime)]) -> Result<Table> {
        self.spend(UNITS, dataset.units(), CAPS, "Open-Meteo").await?;
        let mut url = self.endpoint.url(&dataset.query(place));
        if let Some(key) = &self.endpoint.key {
            url.push_str("&apikey=");
            url.push_str(key);
        }
        let answer = self.get(url).await;
        let table = match answer.and_then(|body| Table::read(dataset, runs, &body, self.now)) {
            Ok(table) => table,
            Err(fault) => return Err(self.rest_after(dataset.name(), fault).await),
        };
        if dataset != Dataset::WeatherNext {
            self.keep(dataset, place, &table).await;
        }
        Ok(table)
    }

    /// Stores an answer. False when that failed.
    pub async fn keep(&self, dataset: Dataset, place: Cell, table: &Table) -> bool {
        let stored = store::write(self.ports, dataset, place, table).await;
        let is_kept = stored.is_ok();
        if is_kept {
            self.forget_strikes(dataset.name()).await;
        } else {
            // This caller has the table. The next would pay for it again.
            self.note(stored);
            self.note(self.rest(dataset.name(), BROKEN).await);
        }
        is_kept
    }

    /// Reports a failure that the caller need not hear about.
    fn note<T>(&self, outcome: Result<T>) {
        if let Err(error) = outcome {
            self.ports.telemetry.fault("outlook.upkeep", &error);
        }
    }

    /// The URL can hold the key, so it goes to the HTTP client and nowhere else.
    async fn get(&self, url: String) -> Result<Bytes, Fault> {
        let request = HttpRequest::get(url).limits(TIMEOUT_MS, MAX_BYTES);
        let reply = self.ports.http.send(request).await?;
        let retry_after_secs = reply.header("retry-after").and_then(|v| v.trim().parse().ok());
        match reply.ok() {
            Err(Fault::Status(503)) if retry_after_secs.is_some() => Err(Fault::Limited { retry_after_secs }),
            outcome => outcome,
        }
    }

    /// Makes sure that nobody asks again too soon after a failure, and words it.
    async fn rest_after(&self, what: &str, fault: Fault) -> Error {
        let rested = match fault {
            Fault::Limited { retry_after_secs } => {
                // As long as they ask, for everything. A day is their longest window.
                let wait = retry_after_secs.map_or(15 * MINUTE, i64::from).clamp(MINUTE, DAY);
                self.ports.db.hold(UNITS, self.now.plus(wait)).await
            }
            Fault::Timeout | Fault::Network | Fault::Status(500..) => self.rest(what, OUTAGE).await,
            _ => self.rest(what, BROKEN).await,
        };
        self.note(rested);
        Error::upstream(PROVIDER, fault)
    }

    async fn rest(&self, what: &str, (first, longest): Pause) -> Result<()> {
        // Several requests can fail together. Only the first of them counts.
        if self.is_rested(what).await.is_err() {
            return Ok(());
        }
        let db = &self.ports.db;
        let key = strikes_key(what);
        let before = db.state(&key).await?.map_or(0, |state| strikes(&state));
        db.set_state(&key, &before.saturating_add(1).to_string(), self.now).await?;
        let wait = first.saturating_mul(1 << before.min(16)).min(longest);
        db.hold(&account(what), self.now.plus(wait)).await
    }

    /// Only failures in a row count.
    async fn forget_strikes(&self, what: &str) {
        self.note(self.ports.db.forget_states(&strikes_key(what), self.now.plus(1)).await);
    }
}

fn account(what: &str) -> String {
    format!("{UNITS}.{what}")
}

/// How many failures in a row a dataset or a model has had. There is no row when the last request worked.
const STRIKES: &str = "outlook.strikes.";

/// The full stop at the end matters: rows are cleared by prefix, and some models' ids start with another's.
fn strikes_key(what: &str) -> String {
    format!("{STRIKES}{what}.")
}

fn strikes(row: &State) -> u32 {
    row.value.parse().unwrap_or(0)
}

pub(crate) async fn most_strikes(ports: &Ports, now: UnixTime) -> Result<u32> {
    let rows = ports.db.states(STRIKES).await?;
    Ok(rows.iter().filter(|row| now.since(row.updated_at) < DAY).map(strikes).max().unwrap_or(0))
}
