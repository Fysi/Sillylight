//! The receipts of one place, kept in 100 objects that each hold two weeks for about 90 forecast sites. So a request
//! reads one of them, and a day's score rewrites them all.

use super::{load, radar_source, save, score, stations_source};
use crate::{clock, spot};
use futures_util::{StreamExt, TryStreamExt, stream};
use serde::{Deserialize, Serialize};
use sl_core::{
    Between, Cell, Check, Ports, Probability, RainEvent, Receipts, Result, Truth, UnixTime, time::DAY,
};
use std::collections::BTreeMap;

const FOLDER: &str = "gb/truth/receipts/";
/// How far back the whole region's score goes.
const REGION_DAYS: i64 = 90;
const PARALLEL: usize = 6;

/// One day at many sites.
#[derive(Serialize, Deserialize)]
pub struct Day {
    pub window: Between,
    pub issued_at: UnixTime,
    pub event: RainEvent,
    pub replayed: bool,
    pub sites: BTreeMap<String, Mark>,
}

/// One day at one site.
#[derive(Clone, Serialize, Deserialize)]
pub struct Mark {
    pub said: Probability,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub happened: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub truth: Option<Truth>,
    /// There is a gauge, and some of its minutes had not come in.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub waiting: bool,
}

/// Days by local date.
type Days = BTreeMap<String, Day>;

/// Site IDs are eight digits, and the last two are spread evenly.
fn shard(site: &str) -> &str {
    site.get(6..).unwrap_or_default()
}

fn key(shard: &str) -> String {
    format!("{FOLDER}{shard}")
}

pub async fn receipts(ports: &Ports, cell: Cell, now: UnixTime) -> Result<Option<Receipts>> {
    let region = score::tallies(ports, now, REGION_DAYS).await?;
    let here = here(ports, cell, now).await?;
    if region.is_empty() && here.is_empty() {
        return Ok(None);
    }
    Ok(Some(Receipts { here, region, sources: vec![spot::source(), stations_source(), radar_source()] }))
}

/// The last two weeks at the site whose forecast this place gets, newest first.
async fn here(ports: &Ports, cell: Cell, now: UnixTime) -> Result<Vec<Check>> {
    let Some(sites) = spot::sites(ports).await? else { return Ok(Vec::new()) };
    let Some((_, site, _)) = spot::site_for(&sites, cell.centre()) else { return Ok(Vec::new()) };
    let id = site.id.to_string();
    let days: Days = load(ports, &key(shard(&id))).await?.unwrap_or_default();
    let recent = days.iter().filter(|(date, _)| **date >= oldest(now)).rev();
    Ok(recent.filter_map(|(date, day)| Some(check(date, day, day.sites.get(&id)?, now))).collect())
}

fn oldest(now: UnixTime) -> String {
    clock::local_date(now).plus(-score::DAYS * DAY).date()
}

fn check(date: &str, day: &Day, mark: &Mark, now: UnixTime) -> Check {
    Check {
        date: date.to_owned(),
        window: day.window,
        issued_at: day.issued_at,
        event: day.event,
        said: mark.said,
        happened: mark.happened,
        pending: mark.waiting && now < day.window.to.plus(score::WAIT),
        truth: mark.truth.clone(),
        replayed: day.replayed,
    }
}

/// Puts one day into every object, in place of an earlier score of the same day, and drops days that are too old.
/// Only the job that holds the lease for scoring may call this.
pub async fn add(ports: &Ports, date: String, day: Day, now: UnixTime) -> Result<()> {
    let mut shards: BTreeMap<String, Day> = BTreeMap::new();
    for (site, mark) in day.sites {
        let part = shards.entry(shard(&site).to_owned());
        part.or_insert(Day { sites: BTreeMap::new(), ..day }).sites.insert(site, mark);
    }
    let writes = shards.into_iter().map(|(name, part)| put(ports, name, date.clone(), part, now));
    stream::iter(writes).buffer_unordered(PARALLEL).try_collect().await
}

async fn put(ports: &Ports, shard: String, date: String, day: Day, now: UnixTime) -> Result<()> {
    let mut days: Days = load(ports, &key(&shard)).await?.unwrap_or_default();
    days.insert(date, day);
    days.retain(|date, _| *date >= oldest(now));
    save(ports, &key(&shard), &days).await
}

/// Scoring drops old days itself. When there has been nothing to score for two weeks, nobody else would.
pub async fn tidy(ports: &Ports, now: UnixTime) -> Result<()> {
    score::tidy(ports, now, REGION_DAYS).await?;
    if score::tallies(ports, now, score::DAYS).await?.is_empty() {
        let all = ports.blobs.list(FOLDER).await?;
        ports.blobs.delete(&all).await?;
    }
    Ok(())
}
