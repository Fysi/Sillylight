//! Met Office one-minute station readings, and clock-hour summaries with completeness.
//!
//! Traps handled here:
//! * File names end in a random UUID, so files must be listed, never guessed.
//! * One hour can be spread over several drops: late minutes arrive in their own.
//! * Wind speed is in knots although nothing says so.
//! * A "good" quality flag appears on empty values. Only a value counts as a reading.
//! * Overseas stations share the bucket.

use crate::bucket::{self, Object, Query};
use crate::grid::LatLon;
use crate::time::{HOUR, UnixTime};
use crate::{Error, Result};
use sl_core::ports::HttpClient;
use std::collections::BTreeMap;

/// Bucket name.
pub const BUCKET: &str = "met-office-land-observations-data";
/// Readings needed before an hour may be called dry.
pub const MIN_MINUTES: usize = 55;
const KNOT: f32 = 0.514_444;
const INFIX: &str = "_automatic_weather_station_";

/// A folder of files published together: `<published>_<first minute>_<last minute>/`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Drop {
    /// Publication label. Later drops correct earlier ones.
    pub published: UnixTime,
    /// First minute covered.
    pub first: UnixTime,
    /// Last minute covered.
    pub last: UnixTime,
}

impl Drop {
    /// Reads a folder name.
    pub fn parse(prefix: &str) -> Result<Self> {
        const BAD: Error = Error::Corrupt { what: "observation folder" };
        let mut parts = prefix.trim_end_matches('/').split('_');
        let mut next = || -> Result<UnixTime> { Ok(UnixTime::parse(parts.next().ok_or(BAD)?)?) };
        let drop = Self { published: next()?, first: next()?, last: next()? };
        if parts.next().is_some() { Err(BAD) } else { Ok(drop) }
    }

    /// The folder name, with its slash.
    pub fn prefix(&self) -> String {
        format!("{}_{}_{}/", self.published.compact(), self.first.compact(), self.last.compact())
    }

    /// True if any minute falls in the clock hour starting at `hour`.
    pub fn touches(&self, hour: UnixTime) -> bool {
        self.first.0 < hour.0 + HOUR && self.last.0 >= hour.0
    }
}

/// Lists the drops that hold minutes of a clock hour, oldest first. One request.
///
/// An hour appears 59 to 60 minutes after it ends. One file in 43 is late: half of those come within 2 hours, a fifth
/// after 20 hours, and the last seen after four days. They come in folders of their own and also inside the first
/// one, whose label does not change, so only [`Object::published`] says whether something is new. Measured on the
/// 22,305 files for 08:00 to 20:00 on 18 to 24 December 2026.
pub async fn drops_for_hour(http: &dyn HttpClient, hour: UnixTime) -> Result<Vec<Drop>> {
    let after = hour.compact();
    let query = Query { folders: true, start_after: Some(&after), ..Query::default() };
    let page = bucket::list(http, BUCKET, &query, 3).await?;
    let mut drops: Vec<_> =
        page.prefixes.iter().filter_map(|p| Drop::parse(p).ok()).filter(|d| d.touches(hour)).collect();
    drops.sort_unstable();
    Ok(drops)
}

/// Station name in a key: `.../heathrow_automatic_weather_station_<uuid>.csv` gives `heathrow`.
pub fn station(key: &str) -> Option<&str> {
    key.rsplit('/').next()?.split_once(INFIX).map(|(name, _)| name)
}

/// Lists a drop's files, for one station or for all. One request.
pub async fn files(http: &dyn HttpClient, drop: &Drop, only: Option<&str>) -> Result<Vec<Object>> {
    let mut prefix = drop.prefix();
    if let Some(name) = only {
        prefix.push_str(name);
        prefix.push_str(INFIX);
    }
    let page = bucket::list(http, BUCKET, &Query { prefix: &prefix, ..Query::default() }, 2).await?;
    Ok(page.objects)
}

/// One value from the file.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reading {
    /// Value in the unit given on [`Minute`].
    pub value: f32,
    /// The Met Office's own checks questioned it. Humidity over 100% in fog is a common, harmless case.
    pub suspect: bool,
}

/// One station minute, in SI-style units.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[allow(missing_docs)]
pub struct Minute {
    /// Millimetres in this minute. Gauges tip in steps of 0.2.
    pub rain: Option<Reading>,
    /// Degrees Celsius.
    pub temperature: Option<Reading>,
    /// Percent.
    pub humidity: Option<Reading>,
    /// Metres per second, converted from knots.
    pub wind_speed: Option<Reading>,
    /// Degrees the wind blows from.
    pub wind_direction: Option<Reading>,
    /// Hectopascals at station height, not at sea level.
    pub pressure: Option<Reading>,
    /// Degrees Celsius at grass height.
    pub grass: Option<Reading>,
}

/// Station readings by minute.
#[derive(Debug, Clone, PartialEq)]
pub struct StationFile {
    /// Full station name.
    pub name: String,
    /// Position, rounded to 0.01 degrees (about 1 km) by the Met Office.
    pub place: LatLon,
    /// Readings by minute.
    pub minutes: BTreeMap<UnixTime, Minute>,
}

impl StationFile {
    /// True for stations in or near the UK, by the box the registry gives for the network.
    pub fn in_uk_box(&self) -> bool {
        (48.0..=62.0).contains(&self.place.lat) && (-15.0..=5.0).contains(&self.place.lon)
    }

    /// Parses the pipe-separated file. Columns are found by name.
    pub fn parse(text: &str) -> Result<Self> {
        let mut lines = text.lines().filter(|l| !l.is_empty());
        let names: Vec<&str> =
            lines.next().ok_or(Error::Truncated { what: "observation file" })?.split('|').collect();
        let column = |name: &'static str| names.iter().position(|n| *n == name).ok_or(Error::Missing(name));
        let (time, name, lat, lon) =
            (column("timestep")?, column("name")?, column("latitude")?, column("longitude")?);
        // Each value column is followed by its quality column.
        let rain = column("accumulated_precipitation_1_minute_total")?;
        let temperature = column("air_temperature_near_surface_1_minute_mean")?;
        let humidity = column("relative_humidity_near_surface_1_minute_mean")?;
        let speed = column("wind_speed_near_surface_1_minute_mean")?;
        let direction = column("wind_direction_near_surface_1_minute_mean")?;
        let pressure = column("air_pressure_near_surface_1_minute_mean")?;
        let grass = column("land_surface_temperature_grass_1_minute_mean")?;

        let mut out: Option<Self> = None;
        for line in lines {
            let cells: Vec<&str> = line.split('|').collect();
            if cells.len() != names.len() {
                return Err(Error::Corrupt { what: "observation row" });
            }
            let cell = |i: usize| cells.get(i).copied().unwrap_or_default();
            let number =
                |i: usize| cell(i).parse::<f64>().map_err(|_| Error::Corrupt { what: "observed number" });
            let reading = |i: usize| -> Result<Option<Reading>> {
                if cell(i).is_empty() {
                    return Ok(None);
                }
                let value = number(i)? as f32;
                Ok(value
                    .is_finite()
                    .then_some(Reading { value, suspect: !cell(i + 1).starts_with("{\"good\"") }))
            };
            let minute = Minute {
                rain: reading(rain)?,
                temperature: reading(temperature)?,
                humidity: reading(humidity)?,
                wind_speed: reading(speed)?.map(|r| Reading { value: r.value * KNOT, ..r }),
                wind_direction: reading(direction)?,
                pressure: reading(pressure)?,
                grass: reading(grass)?,
            };
            let place = LatLon { lat: number(lat)?, lon: number(lon)? };
            let file = out.get_or_insert_with(|| Self {
                name: cell(name).to_owned(),
                place,
                minutes: BTreeMap::new(),
            });
            if file.name != cell(name) {
                return Err(Error::Corrupt { what: "observation file (two stations)" });
            }
            file.minutes.insert(UnixTime::parse(cell(time))?, minute);
        }
        out.ok_or(Error::Truncated { what: "observation file" })
    }

    /// Adds a later drop. New values replace old ones; blanks never erase a value.
    pub fn merge(&mut self, later: Self) -> Result<()> {
        if later.name != self.name {
            return Err(Error::Corrupt { what: "merge of two stations" });
        }
        for (time, new) in later.minutes {
            let old = self.minutes.entry(time).or_default();
            *old = Minute {
                rain: new.rain.or(old.rain),
                temperature: new.temperature.or(old.temperature),
                humidity: new.humidity.or(old.humidity),
                wind_speed: new.wind_speed.or(old.wind_speed),
                wind_direction: new.wind_direction.or(old.wind_direction),
                pressure: new.pressure.or(old.pressure),
                grass: new.grass.or(old.grass),
            };
        }
        Ok(())
    }

    /// Summarises the clock hour that starts at `hour`.
    pub fn hour(&self, hour: UnixTime) -> Hour {
        let minutes: Vec<&Minute> = self.minutes.range(hour..hour.plus(HOUR)).map(|(_, m)| m).collect();
        let stats = |get: fn(&Minute) -> Option<Reading>| Stats::of(minutes.iter().filter_map(|m| get(m)));
        Hour {
            start: hour,
            rain: stats(|m| m.rain),
            temperature: stats(|m| m.temperature),
            humidity: stats(|m| m.humidity),
            wind_speed: stats(|m| m.wind_speed),
            wind_direction: mean_direction(&minutes),
            pressure: stats(|m| m.pressure),
            grass: stats(|m| m.grass),
        }
    }
}

/// Speed-weighted mean direction, so that 350 and 10 average to 0 and calm minutes do not count.
fn mean_direction(minutes: &[&Minute]) -> Option<f32> {
    let parts =
        minutes.iter().filter_map(|m| Some((m.wind_direction?.value.to_radians(), m.wind_speed?.value)));
    let (x, y) = parts.fold((0.0, 0.0), |(x, y), (d, s)| (x + s * d.sin(), y + s * d.cos()));
    (x.hypot(y) > 1e-3).then(|| x.atan2(y).to_degrees().rem_euclid(360.0))
}

/// Summary of one quantity over an hour. Suspect readings are counted but not used.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Stats {
    /// Minutes with a good reading, at most 60.
    pub good: usize,
    /// Minutes with a reading that failed a check.
    pub suspect: usize,
    /// Sum of good readings.
    pub sum: f64,
    /// Smallest good reading.
    pub min: Option<f32>,
    /// Largest good reading.
    pub max: Option<f32>,
}

impl Stats {
    fn of(readings: impl Iterator<Item = Reading>) -> Self {
        readings.fold(Self::default(), |mut s, r| {
            if r.suspect {
                s.suspect += 1;
                return s;
            }
            s.good += 1;
            s.sum += f64::from(r.value);
            s.min = Some(s.min.map_or(r.value, |m| m.min(r.value)));
            s.max = Some(s.max.map_or(r.value, |m| m.max(r.value)));
            s
        })
    }

    /// Mean of the good readings.
    pub fn mean(&self) -> Option<f64> {
        (self.good > 0).then(|| self.sum / self.good as f64)
    }

    /// Enough minutes to speak for the hour.
    pub fn complete(&self) -> bool {
        self.good >= MIN_MINUTES
    }
}

/// One station hour.
#[derive(Debug, Clone, Copy, PartialEq)]
#[allow(missing_docs)]
pub struct Hour {
    /// Start of the clock hour. A forecast for the hour *ending* at T matches `start == T - 1 h`.
    pub start: UnixTime,
    pub rain: Stats,
    pub temperature: Stats,
    pub humidity: Stats,
    pub wind_speed: Stats,
    pub wind_direction: Option<f32>,
    pub pressure: Stats,
    pub grass: Stats,
}

impl Hour {
    /// Did at least this much rain fall? `None` if too many minutes are missing to say no.
    ///
    /// Rain already caught settles the question even in an incomplete hour; dryness needs a full one.
    pub fn rained(&self, millimetres: f64) -> Option<bool> {
        let wet = self.rain.sum >= millimetres - 1e-3;
        (wet || self.rain.complete()).then_some(wet)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> UnixTime {
        UnixTime::parse(s).unwrap()
    }

    fn station_with(minutes: impl IntoIterator<Item = (i64, Minute)>) -> StationFile {
        let hour = t("202612250700");
        StationFile {
            name: "Test".into(),
            place: LatLon { lat: 51.48, lon: -0.45 },
            minutes: minutes.into_iter().map(|(m, v)| (hour.plus(m * 60), v)).collect(),
        }
    }

    fn rain(value: f32) -> Minute {
        Minute { rain: Some(Reading { value, suspect: false }), ..Minute::default() }
    }

    #[test]
    fn drops_parse_and_overlap() {
        let d = Drop::parse("202612250659_202612250558_202612250559/").unwrap();
        assert_eq!(d.prefix(), "202612250659_202612250558_202612250559/");
        assert!(d.touches(t("202612250500")));
        assert!(!d.touches(t("202612250600")));
        assert!(Drop::parse("index.html").is_err());
    }

    #[test]
    fn dry_needs_a_full_hour_but_wet_does_not() {
        let hour = t("202612250700");
        assert_eq!(station_with((0..55).map(|m| (m, rain(0.0)))).hour(hour).rained(0.2), Some(false));
        assert_eq!(station_with((0..54).map(|m| (m, rain(0.0)))).hour(hour).rained(0.2), None);
        assert_eq!(station_with([(3, rain(0.2))]).hour(hour).rained(0.2), Some(true));
        assert_eq!(station_with((0..60).map(|m| (m, rain(0.2)))).hour(hour).rained(12.0), Some(true));
    }

    #[test]
    fn suspect_readings_do_not_count() {
        let bad = Minute { rain: Some(Reading { value: 9.0, suspect: true }), ..Minute::default() };
        let h = station_with((0..60).map(|m| (m, bad))).hour(t("202612250700"));
        assert_eq!((h.rain.good, h.rain.suspect, h.rained(0.2)), (0, 60, None));
    }

    #[test]
    fn late_minutes_fill_gaps_and_blanks_never_erase() {
        let mut a = station_with((0..58).map(|m| (m, rain(0.0))));
        a.merge(station_with([(58, rain(0.2)), (0, Minute::default())])).unwrap();
        let h = a.hour(t("202612250700"));
        assert_eq!((h.rain.good, h.rained(0.2)), (59, Some(true)));
    }

    #[test]
    fn wind_direction_wraps_through_north() {
        let w = |d: f32| Minute {
            wind_speed: Some(Reading { value: 3.0, suspect: false }),
            wind_direction: Some(Reading { value: d, suspect: false }),
            ..Minute::default()
        };
        let d = station_with([(0, w(350.0)), (1, w(10.0))]).hour(t("202612250700")).wind_direction.unwrap();
        assert!(!(0.1..=359.9).contains(&d), "{d}");
    }
}
