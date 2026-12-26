//! Forecasts, observations and ensemble members, whoever they came from.
//!
//! Every value that can be missing is an `Option`. `None` means nobody told us, never zero.

use crate::{Chance, Probability, RainEvent, RainOdds, Source, UnixTime};
use serde::{Deserialize, Serialize};

/// A stretch of time, end not included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Between {
    pub from: UnixTime,
    pub to: UnixTime,
}

impl Between {
    pub const fn new(from: UnixTime, to: UnixTime) -> Self {
        Self { from, to }
    }

    pub const fn contains(&self, t: UnixTime) -> bool {
        self.from.0 <= t.0 && t.0 < self.to.0
    }

    pub const fn seconds(&self) -> i64 {
        self.to.since(self.from)
    }
}

/// Five percentiles of what might happen.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Spread {
    pub p10: f32,
    pub p25: f32,
    pub p50: f32,
    pub p75: f32,
    pub p90: f32,
}

/// What a chance is a chance of.
///
/// - `rain`: 0.2 mm or more in the window. Snow counts, as the water in it.
/// - `heavy_rain`: 10 mm or more in an hour, or 30 mm in a day.
/// - `snow`: any that can be measured, also when none of it settles.
/// - `thunder`: lightning nearby.
/// - `ice`: the ground freezes. Whether it is wet there is not known, so it counts as wet.
/// - `fog`: visibility under 200 m.
///
/// The chance of `rain` is for the whole window. The others are for the worst hour in it, or for the day when it is a
/// day's rain, so the chance for the whole window is at least that.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChanceOf {
    Rain,
    HeavyRain,
    Snow,
    Thunder,
    Ice,
    Fog,
}

/// Something a feature may need. Responses list the ones that are missing.
///
/// - `temperature`: the temperature of the air.
/// - `feels_like`: how warm it feels.
/// - `rain`: the chance of rain.
/// - `snow`: the chance of snow.
/// - `lightning`: the chance of lightning nearby.
/// - `wind`: the wind speed.
/// - `gusts`: the strongest gusts.
/// - `wind_direction`: where the wind comes from.
/// - `humidity`: the humidity of the air.
/// - `cloud`: how much of the sky is covered, or how much of it by low cloud.
/// - `visibility`: how far one can see.
/// - `pressure`: the air pressure.
/// - `uv`: the UV index.
/// - `radiation`: how strong the sunshine is.
/// - `radar`: a fresh frame of the rain radar.
/// - `warnings`: the official warnings. Not listed yet: `warnings.status` in the forecast says it.
/// - `outlook`: the forecast for two weeks. Not listed yet.
/// - `versions`: the different ways an ensemble says it could go.
/// - `patch`: the scan of your own spot. Not listed yet.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Input {
    Temperature,
    FeelsLike,
    Rain,
    Snow,
    Lightning,
    Wind,
    Gusts,
    WindDirection,
    Humidity,
    Cloud,
    Visibility,
    Pressure,
    Uv,
    Radiation,
    Radar,
    Warnings,
    Outlook,
    Versions,
    Patch,
}

/// One forecast hour. Amounts, chances and gusts cover `at` to an hour later; the rest is for `at` itself.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hour {
    pub at: UnixTime,
    pub temp_c: Option<Spread>,
    pub feels_c: Option<Spread>,
    /// Hourly amounts.
    pub rain: Option<RainOdds>,
    /// Chance of any measurable snow.
    pub snow: Option<Probability>,
    /// Chance of lightning nearby.
    pub lightning: Option<Probability>,
    pub wind_ms: Option<Spread>,
    pub gust_ms: Option<Spread>,
    /// Direction the wind comes from, degrees clockwise from north.
    pub wind_from_deg: Option<f32>,
    /// 0 to 1.
    pub humidity: Option<Spread>,
    /// 0 to 1.
    pub cloud: Option<Spread>,
    /// 0 to 1.
    pub low_cloud: Option<Spread>,
    pub visibility_m: Option<Spread>,
    pub pressure_hpa: Option<f32>,
    pub uv: Option<f32>,
}

impl Hour {
    /// An hour about which nothing is known yet.
    pub const fn empty(at: UnixTime) -> Self {
        Self {
            at,
            temp_c: None,
            feels_c: None,
            rain: None,
            snow: None,
            lightning: None,
            wind_ms: None,
            gust_ms: None,
            wind_from_deg: None,
            humidity: None,
            cloud: None,
            low_cloud: None,
            visibility_m: None,
            pressure_hpa: None,
            uv: None,
        }
    }

    /// The headline rain chance: 0.2 mm or more in this hour.
    pub fn rain_chance(&self) -> Option<Probability> {
        self.rain.as_ref()?.chance_of(RainEvent::HOURLY)
    }
}

/// Rain odds for a whole window, published as such. Never build one by multiplying hourly chances.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindowOdds {
    pub window: Between,
    pub odds: RainOdds,
    /// When these odds were made. The long windows come out less often than the hours, so this can be well before
    /// [`NearForecast::issued_at`].
    pub issued_at: UnixTime,
}

/// The place a forecast is really for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Site {
    pub id: String,
    pub name: Option<String>,
    pub distance_km: f32,
    pub altitude_m: f32,
}

/// The region's own calibrated forecast for the first days.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NearForecast {
    pub site: Site,
    /// When the newest input was made.
    pub issued_at: UnixTime,
    /// When the oldest input still in use was made. Show this age.
    pub oldest_at: UnixTime,
    /// False when it fell back to a model that nobody has corrected.
    pub calibrated: bool,
    /// Consecutive clock hours in time order, none repeated.
    pub hours: Vec<Hour>,
    /// Longer rain windows, as many as the source publishes.
    pub windows: Vec<WindowOdds>,
    pub missing: Vec<Input>,
    pub sources: Vec<Source>,
}

impl NearForecast {
    pub fn hour_at(&self, t: UnixTime) -> Option<&Hour> {
        self.hours.iter().find(|h| h.at == t.hour_floor())
    }

    pub fn within(&self, window: Between) -> impl Iterator<Item = &Hour> {
        self.hours.iter().filter(move |h| window.contains(h.at))
    }
}

/// Rain on the radar near a place.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RadarLook {
    /// When the frame was measured. Always show it.
    pub at: UnixTime,
    /// Rain rate at the place, mm/h. `None` where the radar does not reach, which is not the same as dry.
    pub here_mm_h: Option<f32>,
    /// Wet pixels nearby, nearest first.
    pub nearby: Vec<NearbyRain>,
    pub sources: Vec<Source>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NearbyRain {
    pub distance_km: f32,
    /// Degrees clockwise from north.
    pub bearing_deg: f32,
    pub mm_h: f32,
}

/// What we know about official warnings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Warnings {
    pub status: WarningStatus,
    pub checked_at: Option<UnixTime>,
    /// The official page. Always shown.
    pub url: String,
    /// The name of whoever issues them, without an article, such as "Met Office".
    pub issuer: String,
    /// Official titles, word for word. When the check goes stale, those from the last good one stay until
    /// `active_until`: silence is not an all-clear.
    pub active: Vec<String>,
    pub active_until: Option<UnixTime>,
    pub sources: Vec<Source>,
}

/// What the last look at the official warnings found.
///
/// - `not_configured`: nobody looks, because this server has no key for them yet. It does not mean that there are none.
/// - `clear`: none for this place.
/// - `active`: at least one for this place.
/// - `stale`: the last check failed or is too old to rely on.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WarningStatus {
    NotConfigured,
    Clear,
    Active,
    Stale,
}

/// The same stretch of time as each ensemble member sees it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Versions {
    /// What the steps cover, from the start of the first. Global models have fixed six-hour steps, so this can
    /// be longer than the window asked for.
    pub covers: Between,
    pub issued_at: UnixTime,
    /// Length of one step.
    pub step_h: u8,
    /// One row per member: millimetres in each step. `None` where a file was missing.
    pub members: Vec<Vec<Option<f32>>>,
    pub sources: Vec<Source>,
}

/// One forecast we made and what then happened.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Check {
    /// Local calendar day, `2026-12-24`.
    pub date: String,
    pub window: Between,
    pub issued_at: UnixTime,
    pub event: RainEvent,
    pub said: Probability,
    /// `None` when the measurements were not good enough to tell. Such days are never scored.
    pub happened: Option<bool>,
    /// Still waiting for measurements. `happened` is `None` until they are in.
    pub pending: bool,
    /// `None` when nothing measured it.
    pub truth: Option<Truth>,
    /// Worked out afterwards from archived forecasts, before this service was running.
    pub replayed: bool,
}

/// Who says what happened.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Truth {
    Gauge {
        name: String,
        /// From the place asked about.
        distance_km: f32,
    },
    Radar,
}

/// Whether there has been an air frost at a place this season.
#[derive(Debug, Clone, PartialEq)]
pub struct FrostRecord {
    pub seen: bool,
    pub sources: Vec<Source>,
}

/// Forecast checks for a place, plus the whole region's tally, which is the one with enough days in it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Receipts {
    /// Newest first.
    pub here: Vec<Check>,
    pub region: Vec<DayTally>,
    pub sources: Vec<Source>,
}

/// One day over every scored station, bucketed by what we said.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DayTally {
    pub date: String,
    pub replayed: bool,
    pub event: RainEvent,
    /// Buckets of 10%: 0 to 10, 10 to 20 and so on, with 100% in the last.
    pub buckets: [Bucket; 10],
    /// Sum over all pairs of (said - happened) squared.
    pub squared_error: f64,
    /// Gauges that are in no bucket, because they missed too many minutes.
    pub undecided: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Bucket {
    pub said: u32,
    pub happened: u32,
    /// Sum of the probabilities, for the bucket's true average.
    pub sum: f64,
}

/// Day parts to 14 days ahead, already blended and rounded for publishing.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Outlook {
    pub issued_at: UnixTime,
    /// Six-hour parts in time order.
    pub parts: Vec<OutlookPart>,
    pub sunshine: Sunshine,
    /// Whether any part includes WeatherNext 3.
    pub includes_weathernext: bool,
    pub missing: Vec<Input>,
    pub sources: Vec<Source>,
}

/// Six hours. Numbers are rounded because the terms and honesty both ask for it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OutlookPart {
    pub window: Between,
    pub low_c: Option<i16>,
    pub high_c: Option<i16>,
    /// Chance of [`RainEvent::SIX_HOURS`].
    pub rain: Option<Chance>,
    pub wind_ms: Option<u16>,
    /// 0 to 100, in tens.
    pub cloud_pct: Option<u8>,
    /// Independent forecasting systems behind it.
    pub systems: u8,
    pub includes_weathernext: bool,
}

/// Hourly sunshine energy from open models only, so it may be joined to anyone's forecast. Has its own credits,
/// because the outlook's include sources that may not be.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Sunshine {
    pub hours: Vec<SunshineHour>,
    pub sources: Vec<Source>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SunshineHour {
    pub at: UnixTime,
    /// Average over the hour from `at`, W/m².
    pub shortwave_wm2: f32,
}
