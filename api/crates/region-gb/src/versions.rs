//! The Met Office's UK ensemble (MOGREPS-UK), for the hours somebody is watching.
//!
//! A run starts every hour with three members, and twelve runs in a row have different ones, so six runs give 18
//! versions of the same hour. One object per watched hour holds the rain at every watched cell, by run. A job per hour
//! downloads the files that are missing and reads all of those cells from each.

use crate::jobs;
use futures_util::{StreamExt, TryStreamExt, future::try_join_all, stream};
use serde::{Deserialize, Serialize};
use sl_core::{
    Between, Cell, Error, Fault, LicenceClass, Ports, Result, Source, UnixTime, Versions,
    time::{DAY, HOUR},
};
use sl_metoffice::{
    ensemble::{self, LAST_LEAD_H},
    grid,
};
use std::collections::BTreeMap;

const PROVIDER: &str = "met-office-ensemble";
const WATCHED: &str = "gb.versions.watch.";
const HOURS: &str = "gb/versions/";
const RUNS: i64 = 6;
/// Member numbers come round again after this many runs.
const SPAN: i64 = 12;
/// The last file of a run has appeared 2 h 39 min after its start.
const PUBLISHED_AFTER: i64 = 3 * HOUR;
/// A watched hour can be 24 hours into its window, and the runs for it stop where the window starts.
const KEEP_RUNS: i64 = 36 * HOUR;
/// Longer than it takes: the first download that fails ends the job, and none takes more than 20 seconds.
const LEASE_SECS: u32 = 5 * 60;
/// An hour that was queued this long ago and has not begun is taken for lost. The newest run is another one by then.
const QUEUED_SECS: u32 = 60 * 60;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Job {
    /// Fetches the hour ending at `valid` from the six runs up to `newest`, for every cell that is watched then.
    Hour { valid: UnixTime, newest: UnixTime },
}

/// Somebody is waiting for these hours at this cell.
#[derive(Serialize, Deserialize)]
struct Watch {
    cell: Cell,
    window: Between,
}

/// The rain in one hour, by run and cell. Each member's amount is in the files' own steps of 2^-17 metres, which are
/// whole numbers: rounding to hundredths of a millimetre would turn 0.198 into 0.2.
#[derive(Default, Serialize, Deserialize)]
struct HourRain(BTreeMap<UnixTime, BTreeMap<Cell, Vec<Option<u16>>>>);

const STEPS_PER_METRE: f32 = 131_072.0;

/// The rain in one hour at one cell, by run.
type CellRain = BTreeMap<UnixTime, Vec<Option<u16>>>;

/// Hours read at a time. A Worker has six connections.
const AT_ONCE: usize = 6;

/// Remembers who is waiting, and queues the hours for which a wanted run is not stored yet. Each hour is in the queue
/// once: its job reads the list of places when it begins, and the forecast itself waits in the same queue.
pub async fn gather(ports: &Ports, cell: Cell, window: Between, now: UnixTime) -> Result<()> {
    let Some(newest) = newest_run(window, now) else { return Ok(()) };
    let watch = serde_json::to_string(&Watch { cell, window }).map_err(|_| Error::Internal("watch"))?;
    let row = format!("{WATCHED}{}.{}.{}", cell.key(), window.from.stamp(), window.to.stamp());
    ports.db.set_state(&row, &watch, now).await?;

    let stored = at_cell(ports, window, cell).await?;
    let lacks = |hour: &CellRain| runs(newest, RUNS).any(|run| !hour.contains_key(&run));
    let due = ends(window).zip(stored).filter(|(_, hour)| lacks(hour));
    let claims = due.map(|(valid, _)| async move {
        let claimed = ports.db.lease(&queued(valid, newest), QUEUED_SECS, now).await?;
        Ok::<_, Error>(claimed.then_some(valid))
    });
    let due: Vec<_> = try_join_all(claims).await?.into_iter().flatten().collect();
    if due.is_empty() {
        return Ok(());
    }
    let job = |valid| {
        let job = jobs::to_value(&jobs::Job::Versions(Job::Hour { valid, newest }))?;
        Ok(sl_core::Job::Region { region: "gb".to_owned(), job })
    };
    let jobs = due.iter().map(|valid| job(*valid)).collect::<Result<Vec<_>>>()?;
    let sent = ports.queue.send(&jobs).await;
    if sent.is_err() {
        // Or nobody could ask for them for an hour.
        try_join_all(due.iter().map(|valid| async { ports.db.release(&queued(*valid, newest)).await }))
            .await?;
    }
    sent
}

/// Held from when an hour is queued until its job begins.
fn queued(valid: UnixTime, newest: UnixTime) -> String {
    format!("gb.versions.queued.{}.{}", valid.stamp(), newest.stamp())
}

/// The newest six runs that are stored for the whole window and have different members.
pub async fn stored(ports: &Ports, cell: Cell, window: Between, _now: UnixTime) -> Result<Option<Versions>> {
    let hours = at_cell(ports, window, cell).await?;
    let Some(last) = hours.last() else { return Ok(None) };
    let is_complete = |run: &UnixTime| hours.iter().all(|hour| hour.contains_key(run));
    let complete: Vec<UnixTime> = last.keys().rev().copied().filter(is_complete).collect();
    let mut sets = complete.windows(RUNS as usize).filter_map(|set| Some((set, set.first()?, set.last()?)));
    let differ = |(_, newest, oldest): &(_, &UnixTime, &UnixTime)| newest.since(**oldest) < SPAN * HOUR;
    let Some((chosen, newest, _)) = sets.find(differ) else { return Ok(None) };
    let mm = |steps: u16| f32::from(steps) * 1000.0 / STEPS_PER_METRE;
    let member = |run: UnixTime, number: usize| -> Vec<Option<f32>> {
        let at = |hour: &CellRain| hour.get(&run)?.get(number).copied().flatten().map(mm);
        hours.iter().map(at).collect()
    };
    let width = |run: &UnixTime| last.get(run).map_or(0, Vec::len);
    let members = chosen.iter().flat_map(|run| (0..width(run)).map(|n| member(*run, n)));
    Ok(Some(Versions {
        covers: whole_hours(window),
        issued_at: *newest,
        step_h: 1,
        members: members.collect(),
        sources: vec![source()],
    }))
}

pub async fn run(ports: &Ports, job: Job, now: UnixTime) -> Result<()> {
    let Job::Hour { valid, newest } = job;
    let lease = format!("gb.versions.hour.{}", valid.stamp());
    if !ports.db.lease(&lease, LEASE_SECS, now).await? {
        return Err(Error::Busy { retry_after_secs: 60 });
    }
    let result = fetch(ports, valid, newest).await;
    ports.db.release(&lease).await?;
    result
}

/// Adds what is missing for one hour. Keeps what it got even if a file fails, and then fails so that it runs again.
async fn fetch(ports: &Ports, valid: UnixTime, newest: UnixTime) -> Result<()> {
    // Before the list is read, so that whoever is not on it can queue the hour again.
    ports.db.release(&queued(valid, newest)).await?;
    let cells = watched(ports, valid).await?;
    if cells.is_empty() {
        return Ok(());
    }
    let mut hour = read(ports, valid).await?;
    let (mut have, mut added) = (0, 0);
    let mut failure = None;
    for run in runs(newest, SPAN) {
        let lacking: Vec<_> = cells.iter().filter(|(cell, _)| hour.of(run, *cell).is_none()).collect();
        if !lacking.is_empty() {
            let places: Vec<_> = lacking.iter().map(|(_, place)| *place).collect();
            let rain = match ensemble::rain(&*ports.http, run, valid, &places).await {
                Ok(Some(rain)) => rain,
                // It was never published, so an older run takes its place.
                Ok(None) => continue,
                Err(error) => {
                    failure = Some(error.into());
                    break;
                }
            };
            let steps = rain.metres.iter().map(|members| members.iter().copied().map(to_steps).collect());
            hour.0.entry(run).or_default().extend(lacking.iter().map(|(cell, _)| *cell).zip(steps));
            added += 1;
        }
        have += 1;
        if have == RUNS {
            break;
        }
    }
    if added > 0 {
        hour.0.retain(|run, _| newest.since(*run) <= KEEP_RUNS);
        let bytes = serde_json::to_vec(&hour).map_err(|_| Error::Internal("versions"))?;
        ports.blobs.put(&key(valid), bytes.into()).await?;
    }
    ports.telemetry.event("gb.versions.hour", &[("files", added), ("runs", have)]);
    match failure {
        Some(fault) => Err(Error::upstream(PROVIDER, fault)),
        None if have < RUNS => Err(Error::upstream(PROVIDER, Fault::Incomplete("ensemble runs"))),
        None => Ok(()),
    }
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the reader refuses more than 0.3 m"
)]
fn to_steps(metres: Option<f32>) -> Option<u16> {
    metres.map(|m| (m * STEPS_PER_METRE).round() as u16)
}

/// Every cell somebody watches in the hour ending at `valid`, with its place on the model's grid.
async fn watched(ports: &Ports, valid: UnixTime) -> Result<Vec<(Cell, grid::Cell)>> {
    let rows = ports.db.states(WATCHED).await?;
    let watches = rows.iter().filter_map(|s| serde_json::from_str::<Watch>(&s.value).ok());
    let waiting = watches.filter(|w| ends(w.window).any(|end| end == valid)).map(|w| w.cell);
    let mut cells: Vec<_> = waiting.filter_map(|c| Some((c, grid::model_cell(c.centre())?))).collect();
    cells.sort_unstable_by_key(|(cell, _)| *cell);
    cells.dedup_by_key(|(cell, _)| *cell);
    Ok(cells)
}

/// The newest run to use for a window. None that starts after the window does, so that nothing changes once it is under
/// way. `None` when the oldest of the six does not reach the end of the window: that is a bit over five days.
fn newest_run(window: Between, now: UnixTime) -> Option<UnixTime> {
    let covers = whole_hours(window);
    let newest = now.plus(-PUBLISHED_AFTER).hour_floor().min(covers.from);
    let oldest = newest.plus(-(RUNS - 1) * HOUR);
    (covers.to.since(oldest) <= LAST_LEAD_H * HOUR).then_some(newest)
}

fn runs(newest: UnixTime, count: i64) -> impl Iterator<Item = UnixTime> {
    (0..count).map(move |back| newest.plus(-back * HOUR))
}

fn whole_hours(window: Between) -> Between {
    Between::new(window.from.hour_floor(), window.to.plus(HOUR - 1).hour_floor())
}

/// The files are named after the end of their hour.
fn ends(window: Between) -> impl Iterator<Item = UnixTime> {
    let covers = whole_hours(window);
    (1..=covers.seconds() / HOUR).map(move |h| covers.from.plus(h * HOUR))
}

impl HourRain {
    /// Each member's rain, if this run was read at this cell.
    fn of(&self, run: UnixTime, cell: Cell) -> Option<&Vec<Option<u16>>> {
        self.0.get(&run)?.get(&cell)
    }
}

fn key(valid: UnixTime) -> String {
    format!("{HOURS}{}", valid.stamp())
}

/// What is stored for an hour. An object that this version cannot read counts as empty and is replaced.
async fn read(ports: &Ports, valid: UnixTime) -> Result<HourRain> {
    let bytes = ports.blobs.get(&key(valid)).await?;
    Ok(bytes.and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default())
}

/// What is stored for one cell, hour by hour. The rest of each file is dropped before the next ones are read: it has
/// every watched cell, which is megabytes on a bank holiday, and all requests in an isolate share 128 MB.
async fn at_cell(ports: &Ports, window: Between, cell: Cell) -> Result<Vec<CellRain>> {
    let hour = |valid| async move {
        let HourRain(runs) = read(ports, valid).await?;
        let mine = |(run, mut cells): (_, BTreeMap<_, _>)| Some((run, cells.remove(&cell)?));
        Ok(runs.into_iter().filter_map(mine).collect())
    };
    stream::iter(ends(window).map(hour)).buffered(AT_ONCE).try_collect().await
}

/// Deletes hours that are over, and watches that nobody renewed: every look renews its own, at least once a day.
pub async fn tidy(ports: &Ports, now: UnixTime) -> Result<()> {
    ports.db.forget_states(WATCHED, now.plus(-2 * DAY)).await?;
    let oldest = key(now.plus(-DAY));
    let mut old = ports.blobs.list(HOURS).await?;
    old.retain(|key| *key < oldest);
    ports.blobs.delete(&old).await
}

/// The licence line in the Registry of Open Data on AWS, read in December 2026: "British Crown copyright 2025, the Met
/// Office, is licensed under CC BY-SA", which links to version 4.0.
fn source() -> Source {
    Source {
        id: PROVIDER.into(),
        name: "Met Office UK ensemble (MOGREPS-UK)".into(),
        credit: "British Crown copyright 2025, the Met Office, is licensed under CC BY-SA 4.0".into(),
        licence: "CC BY-SA 4.0".into(),
        licence_url: "https://creativecommons.org/licenses/by-sa/4.0/".into(),
        url: "https://registry.opendata.aws/met-office-uk-ensemble/".into(),
        class: LicenceClass::ShareAlike,
        modified: true,
    }
}
