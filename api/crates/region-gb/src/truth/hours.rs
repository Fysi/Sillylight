//! What every weather station measured, one stored object for each clock hour.

use super::{Job, NOTHING_YET, Notes, count, delete_before, hours_in, is_due, load, save, score, upstream};
use futures_util::{StreamExt, stream};
use serde::{Deserialize, Serialize};
use sl_core::{
    LatLon, Ports, Result, UnixTime,
    time::{DAY, HOUR, MINUTE},
};
use sl_metoffice::{
    Error as ReadError,
    bucket::{self, Object},
    landobs::{self, BUCKET, MIN_MINUTES, StationFile},
};
use std::collections::{BTreeMap, BTreeSet};

pub const PROVIDER: &str = "met-office-stations";
const ROWS: &str = "gb.truth.hour.";
/// Stamped with the end of the newest hour that any station was read for.
pub const NEWEST_ROW: &str = "gb.truth.stations";
const FOLDER: &str = "gb/truth/hours/";
const KEEP_DAYS: i64 = 16;

/// How long after its end an hour is read. It comes out after an hour. One file in 43 is later, and some take days, but
/// waiting for them longer than a day would complete only 5 more windows in 1,660.
const LOOKS: [i64; 3] = [62 * MINUTE, 8 * HOUR, 23 * HOUR];
/// All hours of the last two days are kept for the frost records. Older ones only when a receipt needs them.
const RECENT_H: i64 = 48;
/// Every hour takes about 270 downloads, and the planner runs every five minutes.
const AT_A_TIME: usize = 12;
/// A Worker may have six connections open.
const PARALLEL: usize = 6;
/// Files are 20 to 35 KB.
const MAX_BYTES: usize = 1 << 20;

/// One station in one clock hour.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Station {
    pub name: String,
    pub place: LatLon,
    /// Rain in the minutes that were measured well.
    pub rain_mm: f64,
    rain_minutes: usize,
    /// Lowest air temperature in the minutes that were measured well.
    pub low_c: Option<f32>,
    temperature_minutes: usize,
    /// When the newest file behind this was published.
    as_of: UnixTime,
}

impl Station {
    pub fn has_gauge(&self) -> bool {
        self.rain_minutes > 0
    }

    /// Enough minutes to say that it did not rain.
    pub fn rain_is_complete(&self) -> bool {
        self.rain_minutes >= MIN_MINUTES
    }

    /// Enough minutes to say that it did not freeze.
    pub fn temperature_is_complete(&self) -> bool {
        self.temperature_minutes >= MIN_MINUTES
    }
}

/// Stations by the name they have in the bucket.
pub type Stations = BTreeMap<String, Station>;

pub fn row(start: UnixTime) -> String {
    format!("{ROWS}{}", start.stamp())
}

fn key(start: UnixTime) -> String {
    format!("{FOLDER}{}", start.stamp())
}

/// What is stored for the clock hour from `start`.
pub async fn stored(ports: &Ports, start: UnixTime) -> Result<Stations> {
    Ok(load(ports, &key(start)).await?.unwrap_or_default())
}

/// The newest hours first, so that catching up never delays them.
pub fn due(notes: &Notes, now: UnixTime) -> Vec<Job> {
    let recent = (1..=RECENT_H).map(|h| now.hour_floor().plus(-h * HOUR));
    let scored = score::days(now).flat_map(|day| hours_in(score::window(day)));
    let wanted: BTreeSet<UnixTime> = recent.chain(scored).collect();
    let is_due = |start: &UnixTime| is_due(start.plus(HOUR), &LOOKS, notes.get(&row(*start)), now);
    wanted.into_iter().rev().filter(is_due).take(AT_A_TIME).map(|start| Job::Hour { start }).collect()
}

/// Reads the stations that are new or have something new. What could be read is kept even when the rest fails, so the
/// next attempt has less to do.
pub async fn gather(ports: &Ports, start: UnixTime, now: UnixTime) -> Result<()> {
    let end = start.plus(HOUR);
    if !is_due(end, &LOOKS, ports.db.state(&row(start)).await?.as_ref(), now) {
        return Ok(());
    }
    let listed = list(ports, start).await?;
    if listed.is_empty() && now.since(end) < DAY {
        return ports.db.set_state(&row(start), NOTHING_YET, now).await;
    }
    let mut stations = stored(ports, start).await?;
    let is_new = |name: &str, files: &[Object]| {
        stations.get(name).is_none_or(|known| files.iter().any(|file| file.published > known.as_of))
    };
    let new: Vec<_> = listed.into_iter().filter(|(name, files)| is_new(name, files)).collect();
    let mut reads = stream::iter(new)
        .map(|(name, files)| async move { (name, read(ports, start, files).await) })
        .buffer_unordered(PARALLEL);
    let (mut read, mut failed) = (0, None);
    while let Some((name, result)) = reads.next().await {
        match result {
            Ok(Some(station)) => {
                stations.insert(name, station);
                read += 1;
            }
            Ok(None) => {}
            Err(error) => failed = Some(error),
        }
    }
    if read > 0 {
        save(ports, &key(start), &stations).await?;
        let newest = ports.db.state(NEWEST_ROW).await?;
        if newest.is_none_or(|newest| newest.updated_at < end) {
            ports.db.set_state(NEWEST_ROW, "", end).await?;
        }
    }
    ports.telemetry.event("gb.truth.hour", &[("stations", count(stations.len())), ("read", read)]);
    match failed {
        Some(error) => Err(error),
        None => ports.db.set_state(&row(start), "", now).await,
    }
}

/// Every file with minutes of this hour, by station.
async fn list(ports: &Ports, start: UnixTime) -> Result<BTreeMap<String, Vec<Object>>> {
    let failed = |error: ReadError| upstream(PROVIDER, error);
    let mut stations: BTreeMap<String, Vec<Object>> = BTreeMap::new();
    for drop in landobs::drops_for_hour(&*ports.http, start).await.map_err(failed)? {
        for file in landobs::files(&*ports.http, &drop, None).await.map_err(failed)? {
            if let Some(name) = landobs::station(&file.key) {
                stations.entry(name.to_owned()).or_default().push(file);
            }
        }
    }
    Ok(stations)
}

/// One station's hour from all of its files, the oldest first because later ones correct it. An error means that a
/// download failed. A file that makes no sense is reported and gives `None`: asking again would not help.
async fn read(ports: &Ports, start: UnixTime, mut files: Vec<Object>) -> Result<Option<Station>> {
    files.sort_by(|a, b| (a.published, &a.key).cmp(&(b.published, &b.key)));
    let Some(as_of) = files.last().map(|file| file.published) else { return Ok(None) };
    match merged(ports, &files).await {
        Ok(station) => Ok(station.map(|station| summary(&station, start, as_of))),
        Err(ReadError::Download(fault)) => Err(upstream(PROVIDER, fault)),
        Err(error) => {
            ports.telemetry.fault("gb.truth.station", &upstream(PROVIDER, error));
            Ok(None)
        }
    }
}

async fn merged(ports: &Ports, files: &[Object]) -> Result<Option<StationFile>, ReadError> {
    let mut station: Option<StationFile> = None;
    for file in files {
        let Some(bytes) = bucket::get(&*ports.http, BUCKET, &file.key, MAX_BYTES).await? else { continue };
        let text =
            std::str::from_utf8(&bytes).map_err(|_| ReadError::Corrupt { what: "observation file" })?;
        let part = StationFile::parse(text)?;
        match &mut station {
            Some(station) => station.merge(part)?,
            None => station = Some(part),
        }
    }
    Ok(station)
}

fn summary(station: &StationFile, start: UnixTime, as_of: UnixTime) -> Station {
    let hour = station.hour(start);
    let name = station.name.trim_end_matches(" Automatic Weather Station");
    Station {
        name: name.to_owned(),
        place: station.place,
        // Gauges count in steps of 0.2 mm.
        rain_mm: (hour.rain.sum * 100.0).round() / 100.0,
        rain_minutes: hour.rain.good,
        low_c: hour.temperature.min,
        temperature_minutes: hour.temperature.good,
        as_of,
    }
}

pub async fn tidy(ports: &Ports, now: UnixTime) -> Result<()> {
    let oldest = now.plus(-KEEP_DAYS * DAY);
    delete_before(ports, FOLDER, &oldest.stamp()).await?;
    // A row says when its hour was last read, which can be two weeks after the hour itself.
    ports.db.forget_states(ROWS, oldest).await.map(|_| ())
}
