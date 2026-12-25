//! What the sky is doing and what it might be about to do.

use crate::{Label, Scene, sky_odds::chance_up_to, sky_sun::rise_and_set};
use serde::{Deserialize, Serialize};
use sl_core::{
    Between, Hour, NearForecast, NearbyRain, Probability, RadarLook, RainEvent, RainOdds, Say, Spread,
    UnixTime,
    time::{DAY, HOUR, MINUTE},
};
use sl_patch::solar::{SunPosition, sun_position};
use std::ops::RangeInclusive;

#[derive(Debug, Clone, PartialEq)]
pub struct Sky {
    pub sun: Sun,
    /// What the live sky draws. `None` for anything not known, which is then not drawn.
    pub live: Live,
    pub moments: Vec<SkyMoment>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sun {
    /// Degrees clockwise from true north.
    pub bearing_deg: f32,
    /// Degrees above the horizon, negative when it is down.
    pub altitude_deg: f32,
    pub rises: Option<UnixTime>,
    pub sets: Option<UnixTime>,
}

/// Values for this hour. All are 0 to 1 unless the name says otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Live {
    pub cloud: Option<f32>,
    pub rain_mm_h: Option<f32>,
    pub snow_chance: Option<f32>,
    pub wind_ms: Option<f32>,
    pub wind_from_deg: Option<f32>,
    pub visibility_m: Option<f32>,
}

/// What to look up for.
///
/// - `rainbow`: whether there could be one now. Gone in minutes, so only for a client that is open.
/// - `sunset`: how colourful the next one could be, judged from the cloud overhead only.
/// - `first_frost`: the first night of the season with a fair chance of an air frost.
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkyMomentKind {
    Rainbow,
    Sunset,
    FirstFrost,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SkyMoment {
    pub kind: SkyMomentKind,
    pub label: Label,
    pub say: Say,
    pub window: Option<Between>,
}

/// Showers move about 10 km in this time, and with them the rainbow. Our judgement. A new frame every quarter of an hour
/// that is out 6 minutes later keeps us inside it.
const RADAR_FRESH_SECS: i64 = 22 * MINUTE;

/// Whether a radar frame still says something about now.
pub fn is_fresh(radar: &RadarLook, now: UnixTime) -> bool {
    (0..RADAR_FRESH_SECS).contains(&now.since(radar.at))
}
/// Angle between the shadow of your head and the red of the bow, so a higher sun puts it below the horizon.
/// US National Weather Service, weather.gov/fgz/Rainbow.
const RAINBOW_DEG: f64 = 42.0;
/// Rain further off makes a bow too faint to notice. Our judgement.
const RAINBOW_REACH_KM: f32 = 10.0;
/// Drizzle drops are too small for bright colours. Our judgement.
const RAINBOW_RAIN_MM_H: f32 = 0.2;
/// How far to the side rain still counts as opposite the sun, or as in front of it. Our judgement.
const IN_LINE_DEG: f64 = 20.0;
/// Six eighths. With more cloud than this, assume that the sun is behind it. Our judgement.
const SUN_HIDDEN_CLOUD: f32 = 0.75;

/// When the colours are at their best, around the moment the sun goes down. Our judgement.
const SUNSET_BEFORE_SECS: i64 = 15 * MINUTE;
const SUNSET_AFTER_SECS: i64 = 25 * MINUTE;
/// Scores from [`sunset_score`]. Our judgement.
const GOOD_SUNSET: f32 = 0.5;
const POOR_SUNSET: f32 = 0.2;
/// The Met Office calls it fog below 1,000 m.
const FOG_M: f32 = 1_000.0;

/// An air frost, as the Met Office defines it, is below 0 °C at the height of a weather station's thermometer.
const FROST_C: f32 = 0.0;
/// Colder and warmer than anywhere on earth has measured, so such a value is a mistake.
const POSSIBLE_C: RangeInclusive<f32> = -90.0..=60.0;
/// Lower than a coin toss, because losing the tomatoes costs more than a false alarm. Our judgement.
const FROST_WORTH_SAYING: f64 = 0.3;

/// The live sky and anything worth looking up for. A first frost can only be promised when `frost_seen` is known
/// to be false.
#[allow(clippy::cast_possible_truncation, reason = "angles")]
pub fn sky(
    scene: Scene<'_>,
    near: Option<&NearForecast>,
    radar: Option<&RadarLook>,
    frost_seen: Option<bool>,
) -> Sky {
    let (now, at) = (scene.now, scene.cell.centre());
    let sun = sun_position(now.0, at);
    let midday = scene.clock.midnight(now).plus(DAY / 2);
    let (rises, sets) = rise_and_set(midday, at);
    let hour = near.and_then(|near| near.hour_at(now));
    let radar = radar.filter(|r| is_fresh(r, now));
    let moments = [
        radar.and_then(|radar| rainbow(now, sun, hour, radar)),
        near.zip(sets).and_then(|(near, sets)| sunset(now, sets, near)),
        near.filter(|_| frost_seen == Some(false)).and_then(|near| first_frost(scene, near)),
    ];
    Sky {
        sun: Sun { bearing_deg: sun.azimuth as f32, altitude_deg: sun.altitude as f32, rises, sets },
        live: live(hour, radar),
        moments: moments.into_iter().flatten().collect(),
    }
}

fn live(hour: Option<&Hour>, radar: Option<&RadarLook>) -> Live {
    let median = |pick: fn(&Hour) -> Option<Spread>| hour.and_then(pick).map(|spread| spread.p50);
    let share = |v: &f32| (0.0..=1.0).contains(v);
    let measured = radar.and_then(|r| r.here_mm_h);
    let forecast = || hour.and_then(|h| h.rain.as_ref()).and_then(median_rain);
    let amount = |v: &f32| v.is_finite() && *v >= 0.0;
    Live {
        cloud: median(|h| h.cloud).filter(share),
        rain_mm_h: measured.filter(amount).or_else(forecast),
        snow_chance: hour.and_then(|h| h.snow).map(|p| p.get() as f32),
        wind_ms: median(|h| h.wind_ms).filter(amount),
        wind_from_deg: hour.and_then(|h| h.wind_from_deg).filter(|v| v.is_finite()),
        visibility_m: median(|h| h.visibility_m).filter(amount),
    }
}

/// The amount that the hour is as likely to pass as not. `None` when the published amounts start too high to tell
/// a dry hour from a wet one.
fn median_rain(odds: &RainOdds) -> Option<f32> {
    if odds.period_h != 1 {
        return None;
    }
    let curve = odds.curve();
    let likely = curve.iter().take_while(|(_, chance)| *chance >= 0.5).last();
    let unlikely = curve.iter().find(|(_, chance)| *chance < 0.5);
    match (likely, unlikely) {
        (None, Some((least, _))) => (f64::from(*least) <= RainEvent::HOURLY.min_mm()).then_some(0.0),
        (Some((mm, p)), Some((more_mm, less_p))) => Some(mm + (more_mm - mm) * (p - 0.5) / (p - less_p)),
        (likely, None) => likely.map(|(mm, _)| *mm),
    }
}

/// Needs the sun out and low, and rain on the radar on the other side of the sky. Says nothing when there is no
/// rain about, or when nobody knows whether the sun is out.
fn rainbow(now: UnixTime, sun: SunPosition, hour: Option<&Hour>, radar: &RadarLook) -> Option<SkyMoment> {
    let showers: Vec<&NearbyRain> = radar
        .nearby
        .iter()
        .filter(|r| r.distance_km <= RAINBOW_REACH_KM && r.mm_h >= RAINBOW_RAIN_MM_H)
        .collect();
    if showers.is_empty() || sun.altitude <= 0.0 || sun.altitude >= RAINBOW_DEG {
        return None;
    }
    let opposite = (sun.azimuth + 180.0).rem_euclid(360.0);
    let raining_towards =
        |bearing| showers.iter().any(|r| angle_between(r.bearing_deg.into(), bearing) <= IN_LINE_DEG);
    let cloud = hour.and_then(|h| h.cloud).map(|cloud| cloud.p50);
    let hidden = raining_towards(sun.azimuth) || cloud.is_some_and(|cloud| cloud > SUN_HIDDEN_CLOUD);
    let (say, window) = if hidden || !raining_towards(opposite) {
        (Say::RainbowUnlikely, None)
    } else {
        cloud?;
        let bow = Say::RainbowNow {
            bearing_deg: opposite as f32,
            top_deg: (RAINBOW_DEG - sun.altitude) as f32,
            radar_at: radar.at,
        };
        (bow, Some(Between::new(now, radar.at.plus(RADAR_FRESH_SECS))))
    };
    Some(SkyMoment { kind: SkyMomentKind::Rainbow, label: Label::Experimental, say, window })
}

fn angle_between(a: f64, b: f64) -> f64 {
    ((a - b + 180.0).rem_euclid(360.0) - 180.0).abs()
}

/// Judged from the cloud overhead only. The cloud far to the west that can block the light is not looked at, which
/// is one reason for the label.
fn sunset(now: UnixTime, sets: UnixTime, near: &NearForecast) -> Option<SkyMoment> {
    let window = Between::new(sets.plus(-SUNSET_BEFORE_SECS), sets.plus(SUNSET_AFTER_SECS));
    if now >= window.to {
        return None;
    }
    // Values are for the start of the hour, so take the nearest one.
    let hour = near.hour_at(sets.plus(HOUR / 2))?;
    let share = |spread: Option<Spread>| spread.map(|s| s.p50).filter(|v| (0.0..=1.0).contains(v));
    let (cloud, low) = (share(hour.cloud)?, share(hour.low_cloud)?);
    let visibility_m = hour.visibility_m?.p50;
    let score = sunset_score(cloud, low, visibility_m);
    let say = if score >= GOOD_SUNSET {
        Say::SunsetGood { at: sets }
    } else if visibility_m < FOG_M || (score < POOR_SUNSET && cloud > SUN_HIDDEN_CLOUD) {
        Say::SunsetGrey { at: sets }
    } else {
        Say::SunsetFair { at: sets }
    };
    Some(SkyMoment { kind: SkyMomentKind::Sunset, label: Label::Experimental, say, window: Some(window) })
}

/// 0 to 1. Colour needs something high up to land on, nothing low in the way, and clean air: Corfidi, "The colors
/// of sunset and twilight", NOAA Storm Prediction Center. The numbers are our judgement.
fn sunset_score(cloud: f32, low: f32, visibility_m: f32) -> f32 {
    // What is left of the total when layers overlap by chance. Under solid low cloud nobody can tell.
    let higher = if low < 1.0 { (1.0 - (1.0 - cloud) / (1.0 - low)).clamp(0.0, 1.0) } else { 0.0 };
    // Best at three to seven tenths.
    let canvas = (higher / 0.3).min((1.0 - higher) / 0.3).min(1.0);
    let clarity = ((visibility_m / 1_000.0 - 5.0) / 20.0).clamp(0.3, 1.0);
    canvas * (1.0 - low) * clarity
}

/// The first night with a fair chance of an air frost. The chance is that of its coldest hour: the night's is at
/// least that, and hours are not multiplied because they rise and fall together.
fn first_frost(scene: Scene<'_>, near: &NearForecast) -> Option<SkyMoment> {
    // Midday to midday, so that an evening and the morning after it are one night.
    let night = |t: UnixTime| scene.clock.local_day(t.plus(-DAY / 2));
    let ahead = near.hours.iter().filter(|h| h.at >= scene.now.hour_floor());
    let frosty: Vec<(UnixTime, Probability)> = ahead
        .filter_map(|h| Some((h.at, chance_up_to(near, &h.temp_c?, FROST_C, POSSIBLE_C)?)))
        .filter(|(_, chance)| chance.get() >= FROST_WORTH_SAYING)
        .collect();
    let first = frosty.iter().map(|(at, _)| *at).min()?;
    let that_night = frosty.iter().filter(|(at, _)| night(*at) == night(first));
    let last = that_night.clone().map(|(at, _)| *at).max()?;
    let chance = that_night.map(|(_, chance)| *chance).max_by(|a, b| a.get().total_cmp(&b.get()))?;
    Some(SkyMoment {
        kind: SkyMomentKind::FirstFrost,
        label: Label::GoodEstimate,
        say: Say::FirstFrost { night: first, chance: chance.into() },
        window: Some(Between::new(first, last.plus(HOUR))),
    })
}
