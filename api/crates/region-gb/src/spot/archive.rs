//! What was forecast on the evening before each day, kept so that the receipts can compare it with what fell.
//!
//! The rule is the newest file that had been published by 18:00 local time the evening before. It gives the same
//! object whether it is applied that evening or two weeks later, so days from before this service ran can be replayed.

use super::{forecast, upstream};
use crate::clock;
use futures_util::{StreamExt, stream};
use sl_core::{
    Fault, Ports, Result, UnixTime, WindowOdds,
    time::{DAY, HOUR},
};
use sl_metoffice::{
    catalog::{Newest, base_times, list_base},
    ingest,
    param::{Product, RAIN_12H},
    series::Series,
    site::SiteId,
};

const FOLDER: &str = "gb/spot-archive/";
const KEEP_DAYS: i64 = 30;
/// How far back the receipts look.
const REPLAY_DAYS: i64 = 14;
/// Each evening takes about 80 requests, and a job may not make too many.
const AT_A_TIME: usize = 5;
/// Local hour at which the evening's forecast is taken.
const EVENING: i64 = 18;
/// The first of the 12-hour windows starts at 06:00 local time, the last at 10:00.
const FIRST_START: i64 = 6;
const WINDOWS: u8 = 5;
/// The longest gap seen between two blends of the 12-hour files is 8.2 hours.
const LOOK_BACK_H: i64 = 9;

/// One evening's forecast for the next day, for every site.
pub struct Archived {
    series: Series,
}

impl Archived {
    /// When this object was made. After its windows began, it is a replay.
    pub fn made_at(&self) -> UnixTime {
        self.series.header().made_at
    }

    /// The chance of rain at a site in each daytime window of 12 hours, earliest first, with when it was issued.
    /// The windows start at 06:00, 07:00 and so on to 10:00 local time. One that was not published is left out.
    pub fn windows(&self, site: SiteId) -> Vec<(UnixTime, WindowOdds)> {
        let steps = self.series.site(site).unwrap_or_default();
        steps.iter().filter_map(|step| Some((step.blend, forecast::window(&RAIN_12H, step)?))).collect()
    }
}

fn key(date: &str) -> String {
    format!("{FOLDER}{date}")
}

/// What was forecast on the evening before `date` (local, `2026-12-26`). `None` when it was not kept.
pub async fn archived(ports: &Ports, date: &str) -> Result<Option<Archived>> {
    let Some(bytes) = ports.blobs.get(&key(date)).await? else { return Ok(None) };
    if let Ok(series) = Series::open(bytes.into()) {
        return Ok(Some(Archived { series }));
    }
    // Written by another version of this program. The next job stores the same forecast again.
    ports.blobs.delete(&[key(date)]).await?;
    Ok(None)
}

/// Stores the evenings that are over and not stored yet, the latest first. One that fails is reported and tried again
/// in an hour: a later attempt stores the same forecast.
pub async fn keep(ports: &Ports, now: UnixTime) -> Result<()> {
    let stored = ports.blobs.list(FOLDER).await?;
    let tomorrow = clock::local_date(now).plus(DAY);
    let days = (0..=REPLAY_DAYS).map(|back| tomorrow.plus(-back * DAY));
    let over = days.filter(|day| clock::at(day.plus(-DAY), EVENING) <= now);
    for day in over.filter(|day| !stored.contains(&key(&day.date()))).take(AT_A_TIME) {
        if let Err(error) = keep_one(ports, day, now).await {
            ports.telemetry.fault("gb.spot.archive", &error);
        }
    }
    Ok(())
}

async fn keep_one(ports: &Ports, day: UnixTime, now: UnixTime) -> Result<()> {
    let evening = clock::at(day.plus(-DAY), EVENING);
    let first = clock::at(day, FIRST_START).plus(i64::from(RAIN_12H.period_h) * HOUR);
    let files = published_by(ports, evening, first).await?;
    let any = *files.first().ok_or(upstream(Fault::Incomplete("no archived files")))?;
    let sites = ingest::sites(&*ports.http, &RAIN_12H, any).await.map_err(upstream)?;
    let mut series = Series::empty(&RAIN_12H, &sites, first, WINDOWS, now);
    let outcome = ingest::fill(&*ports.http, &RAIN_12H, &mut series, files).await;
    if let Some(error) = outcome.first_error {
        return Err(upstream(error));
    }
    let bytes = series.into_bytes().map_err(upstream)?;
    ports.blobs.put(&key(&day.date()), bytes.into()).await
}

/// The newest files for the windows ending at `first` and in the hours after it, of those published by `evening`.
/// Fails if any list cannot be read, because the newest file could be on it.
async fn published_by(
    ports: &Ports,
    evening: UnixTime,
    first: UnixTime,
) -> Result<Vec<(UnixTime, UnixTime)>> {
    let mut lists = stream::iter(base_times(evening, LOOK_BACK_H))
        .map(|base| async move { list_base(&*ports.http, Product::Probabilities, base).await })
        .buffer_unordered(6);
    let mut newest = Newest::default();
    while let Some(list) = lists.next().await {
        for (file, published) in list.map_err(upstream)? {
            if published <= evening {
                newest.offer(file);
            }
        }
    }
    let ends = (0..i64::from(WINDOWS)).map(|h| first.plus(h * HOUR));
    Ok(newest.files(RAIN_12H.product, RAIN_12H.param, ends))
}

/// Deletes evenings that the receipts no longer show.
pub async fn tidy(ports: &Ports, now: UnixTime) -> Result<()> {
    let oldest = key(&now.plus(-KEEP_DAYS * DAY).date());
    let mut old = ports.blobs.list(FOLDER).await?;
    old.retain(|key| *key < oldest);
    ports.blobs.delete(&old).await
}

#[cfg(test)]
mod tests;
