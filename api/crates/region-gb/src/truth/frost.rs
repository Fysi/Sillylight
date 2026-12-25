//! Whether a place has had an air frost since the summer, which is below 0 °C at the height of a station's thermometer.
//!
//! One object per season holds one fact for every station: whether it froze, and how many nights it was watched. "Not
//! yet" is only true when nearly all nights since 1 July were watched, so a service that starts in winter cannot say
//! it until the next autumn. The open archive holds about a week of stations, too little to fill the gap.

use super::{Job, NEAR_KM, Notes, delete_before, hours, hours_in, load, save, stations_source};
use crate::spot;
use serde::{Deserialize, Serialize};
use sl_core::{
    Between, Cell, FrostRecord, LatLon, Ports, Result, UnixTime, distance_km,
    time::{Civil, DAY, HOUR},
};
use sl_metoffice::site::SiteTable;
use std::collections::BTreeMap;

/// Says up to when the nights were added.
pub const ROW: &str = "gb.truth.frost";
const FOLDER: &str = "gb/truth/frost/";
/// 12:00 UTC, so that a night is never cut in two.
const NOON: i64 = 12 * HOUR;
const FROST_C: f32 = 0.0;
/// Of 24. Late minutes leave one station hour in a hundred short. Our judgement.
const ENOUGH_HOURS: usize = 22;
/// A first frost could hide in a night that nobody watched. Our judgement.
const MAX_MISSED_NIGHTS: i64 = 3;
/// 0.65 °C at the usual 6.5 °C per kilometre. Our judgement.
const SAME_HEIGHT_M: f32 = 100.0;
/// Station files do not say how high the station is, but nearly all stations have a forecast site of their own. The
/// files round positions to about a kilometre.
const SAME_PLACE_KM: f64 = 1.0;

#[derive(Serialize, Deserialize)]
struct Season {
    /// The end of the last night that was added.
    until: UnixTime,
    stations: BTreeMap<String, Record>,
}

/// What one station has seen this season.
#[derive(Serialize, Deserialize)]
struct Record {
    place: LatLon,
    height_m: f32,
    froze: bool,
    nights: i64,
}

/// One station's 24 hours.
struct Night {
    place: LatLon,
    froze: bool,
    complete_hours: usize,
}

/// Noon on the last 1 July.
fn season(t: UnixTime) -> UnixTime {
    let start = |year| UnixTime::from_civil(Civil { year, month: 7, day: 1, hour: 12, minute: 0, second: 0 });
    let year = t.civil().year;
    start(year).filter(|start| *start <= t).or_else(|| start(year - 1)).unwrap_or(t)
}

fn key(season: UnixTime) -> String {
    format!("{FOLDER}{}", season.date())
}

fn night_hours(end: UnixTime) -> impl Iterator<Item = UnixTime> {
    hours_in(Between::new(end.plus(-DAY), end))
}

/// The older of the last two nights that is not added yet, once the stations were read for all of its hours.
pub fn due(notes: &Notes, now: UnixTime) -> Option<Job> {
    let noon = now.plus(-NOON).day_floor().plus(NOON);
    let done = notes.get(ROW).and_then(|state| UnixTime::parse(&state.value).ok());
    let is_new = |end: &UnixTime| done.is_none_or(|done| done < *end);
    let mut nights = [noon.plus(-DAY), noon].into_iter().filter(is_new);
    nights.find(|end| notes.have_hours(night_hours(*end))).map(|end| Job::Frost { end })
}

pub async fn add_night(ports: &Ports, end: UnixTime, now: UnixTime) -> Result<()> {
    let start = season(end.plus(-DAY));
    let stored = load(ports, &key(start)).await?;
    let mut season = stored.unwrap_or(Season { until: start, stations: BTreeMap::new() });
    if season.until < end {
        let Some(sites) = spot::sites(ports).await? else { return Ok(()) };
        for (id, night) in nights(ports, end).await? {
            let Some(height_m) = height(&sites, night.place) else { continue };
            let new = Record { place: night.place, height_m, froze: false, nights: 0 };
            let record = season.stations.entry(id).or_insert(new);
            record.froze |= night.froze;
            record.nights += i64::from(night.complete_hours >= ENOUGH_HOURS);
        }
        season.until = end;
        save(ports, &key(start), &season).await?;
    }
    ports.db.set_state(ROW, &end.stamp(), now).await
}

async fn nights(ports: &Ports, end: UnixTime) -> Result<BTreeMap<String, Night>> {
    let mut nights = BTreeMap::new();
    for start in night_hours(end) {
        for (id, station) in hours::stored(ports, start).await? {
            let new = Night { place: station.place, froze: false, complete_hours: 0 };
            let night = nights.entry(id).or_insert(new);
            night.froze |= station.low_c.is_some_and(|low| low < FROST_C);
            night.complete_hours += usize::from(station.temperature_is_complete());
        }
    }
    Ok(nights)
}

/// How high a station is, from the forecast site that stands for it.
fn height(sites: &SiteTable, station: LatLon) -> Option<f32> {
    let (_, site, km) = sites.nearest(station, 1).first().copied()?;
    (km <= SAME_PLACE_KM).then_some(site.altitude)
}

/// Whether a station within 5 km and at about the same height has measured an air frost since 1 July. `None` when none
/// has and none was watched closely enough to say so.
pub async fn record(ports: &Ports, cell: Cell, now: UnixTime) -> Result<Option<FrostRecord>> {
    let seen = seen(ports, cell, now).await?;
    Ok(seen.map(|seen| FrostRecord { seen, sources: vec![stations_source()] }))
}

async fn seen(ports: &Ports, cell: Cell, now: UnixTime) -> Result<Option<bool>> {
    let start = season(now);
    let Some(season) = load::<Season>(ports, &key(start)).await? else { return Ok(None) };
    let Some(sites) = spot::sites(ports).await? else { return Ok(None) };
    let Some((_, site, _)) = spot::site_for(&sites, cell.centre()) else { return Ok(None) };
    let speaks_for_it = |record: &&Record| {
        distance_km(record.place, site.place) <= NEAR_KM
            && (record.height_m - site.altitude).abs() <= SAME_HEIGHT_M
    };
    let near: Vec<&Record> = season.stations.values().filter(speaks_for_it).collect();
    if near.iter().any(|record| record.froze) {
        return Ok(Some(true));
    }
    let nights = now.since(start) / DAY;
    let watched = near.iter().any(|record| nights - record.nights <= MAX_MISSED_NIGHTS);
    Ok(watched.then_some(false))
}

/// Only the season under way is of any use.
pub async fn tidy(ports: &Ports, now: UnixTime) -> Result<()> {
    delete_before(ports, FOLDER, &season(now).date()).await
}
