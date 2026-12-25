//! Turns the stored tables into the outlook. Done for each request, because not every caller may have
//! WeatherNext 3 in it, so that no blend is ever stored.

use crate::{
    blend::{Blended, Quantity, Voice, blend},
    credits::credits,
    dataset::{Dataset, SIX_HOURS},
    model::{Column, Model},
    odds::{RainPercentiles, share_of_members},
    store::Held,
    table::{LATE_SECS, Table, six_floor},
    wind::average_speed,
};
use sl_core::{
    Between, Input, LicenceClass, Outlook, OutlookPart, RainEvent, Sunshine, SunshineHour, UnixTime,
    time::{DAY, HOUR},
};
use std::collections::BTreeSet;

/// Today and the 13 days after it, in UTC.
const REACH_SECS: i64 = 14 * DAY;

/// Distance from the mean to the 10th or 90th percentile of a bell curve, in standard deviations.
const P90_SIGMAS: f64 = 1.281_552;

const PUBLISHED: [Quantity; 5] =
    [Quantity::Low, Quantity::High, Quantity::Wind, Quantity::Cloud, Quantity::Rain(RainEvent::SIX_HOURS)];

/// What WeatherNext 3 may be blended with.
const OPEN: [Dataset; 2] = [Dataset::Means, Dataset::Rain];

/// Settles which open tables a run of WeatherNext 3 is blended with: the first that are there beside it, until its
/// next run. Anybody can get the open runs, so each average of the same run with other ones would narrow down what it
/// says. True when there is something new to store.
pub(crate) fn pair(held: &mut Held) -> bool {
    let Some(mut weathernext) = held.remove(&Dataset::WeatherNext) else { return false };
    let settled = weathernext.beside.len();
    for dataset in OPEN {
        if let Some(open) = held.get(&dataset) {
            weathernext.beside.entry(dataset).or_insert_with(|| open.clone());
        }
    }
    let is_new = weathernext.beside.len() > settled;
    held.insert(Dataset::WeatherNext, weathernext);
    is_new
}

/// `None` when the tables say nothing about today or later.
pub(crate) fn compose(held: &Held, may_use_weathernext: bool, now: UnixTime) -> Option<Outlook> {
    let tables = tables_in_time(held, may_use_weathernext);
    let mut used = BTreeSet::new();
    let mut parts = Vec::new();
    let mut from = six_floor(now);
    while from < now.day_floor().plus(REACH_SECS) {
        parts.push(part(&tables, from, &mut used));
        from = from.plus(SIX_HOURS);
    }
    // An old run stops short of the last days.
    while parts.last().is_some_and(|p| p.systems == 0) {
        parts.pop();
    }
    let runs = tables.iter().flat_map(|t| used.iter().filter_map(|model| t.run_of(*model)));
    let issued_at = runs.min()?;
    let sunshine = sunshine(held.get(&Dataset::Means), now);
    Some(Outlook {
        issued_at,
        includes_weathernext: used.contains(&Model::WeatherNext),
        missing: missing(&parts, &sunshine),
        parts,
        sunshine,
        sources: credits(used),
    })
}

/// WeatherNext 3 with the open tables that go with it, see [`pair`]. The newest open ones alone when it may not be
/// used, when one of its own is not there yet, and when its run or theirs is late beside the newest.
fn tables_in_time(held: &Held, may_use_weathernext: bool) -> Vec<&Table> {
    let ours = || OPEN.iter().filter_map(|dataset| Some((dataset, held.get(dataset)?)));
    let newest = ours().filter_map(|(_, table)| table.newest_run()).max();
    let in_time = |table: &Table, newest: Option<UnixTime>| {
        newest.zip(table.newest_run()).is_some_and(|(newest, run)| newest.since(run) <= LATE_SECS)
    };
    let is_usable = |weathernext: &&Table| {
        let has_its_own = |(dataset, ours): (&Dataset, &Table)| {
            weathernext.beside.get(dataset).is_some_and(|theirs| in_time(theirs, ours.newest_run()))
        };
        may_use_weathernext && in_time(weathernext, newest) && ours().all(has_its_own)
    };
    match held.get(&Dataset::WeatherNext).filter(is_usable) {
        Some(weathernext) => weathernext.beside.values().chain([weathernext]).collect(),
        None => ours().map(|(_, table)| table).collect(),
    }
}

fn part(tables: &[&Table], from: UnixTime, used: &mut BTreeSet<Model>) -> OutlookPart {
    let voices: Vec<Voice> =
        tables.iter().flat_map(|t| t.models().flat_map(|model| voices_of(t, model, from))).collect();
    let [low, high, wind, cloud, rain] = PUBLISHED.map(|quantity| blend(quantity, &voices));
    let all = [&low, &high, &wind, &cloud, &rain];
    let present = || all.iter().filter_map(|blended| blended.as_ref());
    let models: BTreeSet<Model> = present().flat_map(Blended::models).copied().collect();
    let part = OutlookPart {
        window: Between::new(from, from.plus(SIX_HOURS)),
        low_c: low.as_ref().map(Blended::whole),
        high_c: high.as_ref().map(Blended::whole),
        rain: rain.as_ref().and_then(Blended::chance),
        wind_ms: wind.as_ref().map(Blended::whole_up_from_zero),
        cloud_pct: cloud.as_ref().map(Blended::tens),
        // The fewest behind any of the numbers, so that it holds for each of them.
        systems: present().map(Blended::systems).min().unwrap_or(0),
        includes_weathernext: models.contains(&Model::WeatherNext),
    };
    used.extend(models);
    part
}

/// Everything one model says about the six hours from `from`. It says nothing about a quantity unless it covers
/// all six.
fn voices_of(table: &Table, model: Model, from: UnixTime) -> Vec<Voice> {
    let (range, wind, rain) = if model.licence() == LicenceClass::WeatherNext {
        (
            published_range(table, model, from),
            mean_of(table, model, Column::Wind, from),
            hourly_rain(table, model, from),
        )
    } else {
        (
            range_from_spread(table, model, from),
            wind_from_spread(table, model, from),
            member_rain(table, model, from),
        )
    };
    let cloud = mean_of(table, model, Column::Cloud, from);
    // Both ends or neither, so that both are averages over the same systems and stay in order.
    let (low, high) = range.filter(|(low, high)| low <= high).unzip();
    let said =
        [(Quantity::Low, low), (Quantity::High, high), (Quantity::Wind, wind), (Quantity::Cloud, cloud)];
    let said = said.into_iter().filter_map(|(quantity, value)| Some((quantity, value?)));
    let rain = rain.map(|(event, chance)| (Quantity::Rain(event), chance));
    said.chain(rain).map(|(quantity, value)| Voice { model, quantity, value }).collect()
}

fn six_hours(table: &Table, model: Model, column: Column, from: UnixTime) -> Option<[f64; 6]> {
    // Six steps are only six hours in an hourly table.
    (table.step_secs() == HOUR).then(|| table.values(model, column, from))?
}

fn mean_of(table: &Table, model: Model, column: Column, from: UnixTime) -> Option<f64> {
    Some(six_hours(table, model, column, from)?.iter().sum::<f64>() / 6.0)
}

fn lowest_and_highest(low: impl Iterator<Item = f64>, high: impl Iterator<Item = f64>) -> Option<(f64, f64)> {
    Some((low.reduce(f64::min)?, high.reduce(f64::max)?))
}

fn published_range(table: &Table, model: Model, from: UnixTime) -> Option<(f64, f64)> {
    let low = six_hours(table, model, Column::TemperatureP10, from)?;
    let high = six_hours(table, model, Column::TemperatureP90, from)?;
    lowest_and_highest(low.into_iter(), high.into_iter())
}

/// The open models publish a mean and a standard deviation. Their percentiles assume a bell curve.
fn range_from_spread(table: &Table, model: Model, from: UnixTime) -> Option<(f64, f64)> {
    let mean = six_hours(table, model, Column::Temperature, from)?;
    let spread = six_hours(table, model, Column::TemperatureSpread, from)?;
    let off_by = |sigmas: f64| mean.into_iter().zip(spread).map(move |(mean, sd)| mean + sigmas * sd);
    lowest_and_highest(off_by(-P90_SIGMAS), off_by(P90_SIGMAS))
}

fn wind_from_spread(table: &Table, model: Model, from: UnixTime) -> Option<f64> {
    let arrow = six_hours(table, model, Column::Wind, from)?;
    let spread = six_hours(table, model, Column::WindSpread, from)?;
    let speeds: Option<Vec<f64>> =
        arrow.iter().zip(spread).map(|(arrow, sd)| average_speed(*arrow, sd)).collect();
    Some(speeds?.iter().sum::<f64>() / 6.0)
}

/// Share of the members with rain, and the event they were asked about. Rain at a time fell in the step before it.
fn member_rain(table: &Table, model: Model, from: UnixTime) -> Option<(RainEvent, f64)> {
    let step = table.step_secs();
    let event = RainEvent { period_h: u8::try_from(step / HOUR).ok()?, ..RainEvent::SIX_HOURS };
    Some((event, share_of_members(&table.member_rain(model, from.plus(step)), event)?))
}

fn hourly_rain(table: &Table, model: Model, from: UnixTime) -> Option<(RainEvent, f64)> {
    let columns = Column::RAIN_PERCENTILES.map(|column| six_hours(table, model, column, from.plus(HOUR)));
    let mut hours = [[0.0; 5]; 6];
    for (level, column) in columns.into_iter().enumerate() {
        for (hour, mm) in hours.iter_mut().zip(column?) {
            *hour.get_mut(level)? = mm;
        }
    }
    let event = RainEvent::SIX_HOURS;
    Some((event, RainPercentiles::total(&hours)?.chance_of(event)?))
}

/// The average over the open systems, so never WeatherNext 3 or the Met Office. It has its own credits.
fn sunshine(means: Option<&Table>, now: UnixTime) -> Sunshine {
    let Some(means) = means else { return Sunshine::default() };
    let mut used = BTreeSet::new();
    let mut hours = Vec::new();
    let mut at = now.hour_floor();
    while at < now.day_floor().plus(REACH_SECS) {
        // The API gives the average over the hour that ends at each time.
        let said = |model: Model| Some((model, means.value(model, Column::Sunshine, at.plus(HOUR))?));
        let said: Vec<(Model, f64)> = means.models().filter_map(said).collect();
        if !said.is_empty() {
            let shortwave_wm2 = (said.iter().map(|(_, wm2)| wm2).sum::<f64>() / said.len() as f64) as f32;
            hours.push(SunshineHour { at, shortwave_wm2 });
            used.extend(said.iter().map(|(model, _)| *model));
        }
        at = at.plus(HOUR);
    }
    Sunshine { hours, sources: credits(used) }
}

/// What no part has at all. A gap in some of them shows as an empty value there.
fn missing(parts: &[OutlookPart], sunshine: &Sunshine) -> Vec<Input> {
    let absent = [
        (Input::Temperature, parts.iter().all(|p| p.low_c.is_none())),
        (Input::Rain, parts.iter().all(|p| p.rain.is_none())),
        (Input::Wind, parts.iter().all(|p| p.wind_ms.is_none())),
        (Input::Cloud, parts.iter().all(|p| p.cloud_pct.is_none())),
        (Input::Radiation, sunshine.hours.is_empty()),
    ];
    absent.into_iter().filter(|(_, absent)| *absent).map(|(input, _)| input).collect()
}
