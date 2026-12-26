//! What actually happened: radar, weather stations, and how our forecasts did against them.
//!
//! `Frame` keeps the newest radar picture. `Hour` keeps what every station measured in one clock hour, and comes back
//! for late minutes. When a day's window is over, `Score` compares the forecast of the evening before with both and
//! writes the receipts. `Frost` adds one night to the season's records. A request reads what these left behind.
//!
//! A new installation goes through the same jobs for the 14 days before it. The open archives hold forecasts and
//! radar for all of them, and stations for about the last seven.

mod frost;
mod hours;
mod radar;
mod receipts;
mod score;

pub use frost::record as frost;
pub use hours::NEWEST_ROW as STATIONS_ROW;
pub use radar::{ROW as RADAR_ROW, look as radar};
pub use receipts::receipts;

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sl_core::{
    Between, Error, Fault, LicenceClass, Ports, Result, Source, UnixTime,
    ports::State,
    time::{DAY, HOUR},
};
use std::collections::BTreeMap;

const ROWS: &str = "gb.truth.";
const TIDY_ROW: &str = "gb.truth.tidy";
/// Longer than a queue lets a job run, so a lease ends early only when its job is dead.
const LEASE_SECS: u32 = 16 * 60;
/// What a row says when something a job needs was not there. It does not count as done, and is tried again in an hour, so
/// that a source that stopped does not crowd out the rest.
const NOTHING_YET: &str = "nothing yet";
/// How near a station must be to speak for a place. On 18 to 24 December 2026, two gauges less than 10 km apart agreed
/// on whether it had rained in 12 hours 86 times in 100 (of 70), and two that were 10 to 15 km apart 77 times (of 145).
const NEAR_KM: f64 = 5.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Job {
    /// Keeps the newest radar frame.
    Frame,
    /// Keeps what every station measured in the clock hour from `start`.
    Hour { start: UnixTime },
    /// Compares what was forecast for a local day, such as `2026-12-24`, with what happened.
    Score { date: String },
    /// Adds the 24 hours up to `end` to the season's frost records.
    Frost { end: UnixTime },
    /// Deletes what is past its date.
    Tidy,
}

pub async fn plan(ports: &Ports, now: UnixTime) -> Result<Vec<Job>> {
    let notes = Notes::read(ports).await?;
    let mut jobs = Vec::new();
    jobs.extend(radar::due(&notes, now));
    jobs.extend(hours::due(&notes, now));
    jobs.extend(score::due(&notes, now));
    jobs.extend(frost::due(&notes, now));
    if notes.get(TIDY_ROW).is_none_or(|last| now.since(last.updated_at) >= DAY) {
        jobs.push(Job::Tidy);
    }
    Ok(jobs)
}

pub async fn run(ports: &Ports, job: Job, now: UnixTime) -> Result<()> {
    match job {
        Job::Frame => radar::fetch(ports, now).await,
        Job::Hour { start } => alone(ports, &hours::row(start), now, hours::gather(ports, start, now)).await,
        Job::Score { date } => {
            let day = UnixTime::parse_date(&date)?;
            alone(ports, "gb.truth.score", now, score::score(ports, day, now)).await
        }
        Job::Frost { end } => alone(ports, frost::ROW, now, frost::add_night(ports, end, now)).await,
        Job::Tidy => alone(ports, TIDY_ROW, now, tidy(ports, now)).await,
    }
}

/// Runs `work` unless somebody else is at it. The planner asks again for whatever is not done.
async fn alone(
    ports: &Ports,
    lease: &str,
    now: UnixTime,
    work: impl Future<Output = Result<()>>,
) -> Result<()> {
    if !ports.db.lease(lease, LEASE_SECS, now).await? {
        return Ok(());
    }
    let result = work.await;
    ports.db.release(lease).await?;
    result
}

async fn tidy(ports: &Ports, now: UnixTime) -> Result<()> {
    radar::tidy(ports, now).await?;
    hours::tidy(ports, now).await?;
    receipts::tidy(ports, now).await?;
    frost::tidy(ports, now).await?;
    ports.db.set_state(TIDY_ROW, "", now).await
}

/// What the jobs wrote down about themselves: a row for each thing done, stamped with when.
struct Notes(BTreeMap<String, State>);

impl Notes {
    async fn read(ports: &Ports) -> Result<Self> {
        let rows = ports.db.states(ROWS).await?;
        Ok(Self(rows.into_iter().map(|state| (state.key.clone(), state)).collect()))
    }

    fn get(&self, row: &str) -> Option<&State> {
        self.0.get(row)
    }

    /// Whether the stations have been read at least once for every one of these hours.
    fn have_hours(&self, mut hours: impl Iterator<Item = UnixTime>) -> bool {
        hours.all(|start| self.get(&hours::row(start)).is_some_and(|state| state.value != NOTHING_YET))
    }
}

/// Things measured late are looked at several times: once at each of the `ages`, counted from `from`.
fn is_due(from: UnixTime, ages: &[i64], last: Option<&State>, now: UnixTime) -> bool {
    if let Some(state) = last.filter(|state| state.value == NOTHING_YET) {
        return now.since(state.updated_at) >= HOUR;
    }
    let mut looks = ages.iter().map(|age| from.plus(*age)).filter(|look| *look <= now);
    looks.any(|look| last.is_none_or(|last| last.updated_at < look))
}

/// The clock hours that make up a window which starts on the hour.
fn hours_in(window: Between) -> impl DoubleEndedIterator<Item = UnixTime> {
    (0..window.seconds() / HOUR).map(move |h| window.from.plus(h * HOUR))
}

/// Deletes objects whose names start with `folder` and sort before `oldest`.
async fn delete_before(ports: &Ports, folder: &str, oldest: &str) -> Result<()> {
    let first = format!("{folder}{oldest}");
    let mut old = ports.blobs.list(folder).await?;
    old.retain(|key| *key < first);
    ports.blobs.delete(&old).await
}

/// A stored object. One that this version cannot read counts as absent, and the next job writes it again.
async fn load<T: DeserializeOwned>(ports: &Ports, key: &str) -> Result<Option<T>> {
    let bytes = ports.blobs.get(key).await?;
    Ok(bytes.and_then(|bytes| serde_json::from_slice(&bytes).ok()))
}

async fn save<T: Serialize>(ports: &Ports, key: &str, value: &T) -> Result<()> {
    let bytes = serde_json::to_vec(value).map_err(|_| Error::Internal("truth object"))?;
    ports.blobs.put(key, bytes.into()).await
}

/// For telemetry.
fn count(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

fn upstream(provider: &'static str, fault: impl Into<Fault>) -> Error {
    Error::upstream(provider, fault.into())
}

fn radar_source() -> Source {
    met_office(radar::PROVIDER, "Met Office UK rain radar", "met-office-uk-radar-observations")
}

fn stations_source() -> Source {
    met_office(hours::PROVIDER, "Met Office weather stations", "met-office-uk-land-observations")
}

fn met_office(id: &'static str, name: &'static str, page: &str) -> Source {
    Source {
        id: id.into(),
        name: name.into(),
        credit: "British Crown copyright 2024-2025, the Met Office, is licensed under CC BY-SA 4.0".into(),
        licence: "CC BY-SA 4.0".into(),
        licence_url: "https://creativecommons.org/licenses/by-sa/4.0/".into(),
        url: format!("https://registry.opendata.aws/{page}/").into(),
        class: LicenceClass::ShareAlike,
        modified: true,
    }
}
