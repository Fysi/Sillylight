//! A calm day at the Royal Observatory, for tests to spoil. All numbers here are made up.
#![allow(dead_code, reason = "each test file uses a part of this")]
#![allow(clippy::unwrap_used, reason = "these are test helpers")]

use sl_core::{
    Between, Cell, Hour, LocalClock, NearForecast, Probability, RainOdds, Site, Spread, UnixTime,
    WarningStatus, Warnings, WindowOdds, time::HOUR,
};
use sl_engine::Scene;

/// London time for 2026 and 2027.
pub struct London;

impl LocalClock for London {
    fn offset_secs(&self, t: UnixTime) -> i64 {
        // Summer time starts and ends at 01:00 UTC on the last Sundays of March and October.
        let summers = [
            ("2026-03-29T01:00:00Z", "2026-10-25T01:00:00Z"),
            ("2027-03-28T01:00:00Z", "2027-10-31T01:00:00Z"),
        ];
        if summers.iter().any(|(from, to)| at(from) <= t && t < at(to)) { HOUR } else { 0 }
    }
}

pub fn at(text: &str) -> UnixTime {
    UnixTime::parse(text).unwrap()
}

/// The Royal Observatory at a time.
pub fn scene(now: &str) -> Scene<'static> {
    Scene { cell: Cell::parse("51.48", "0.00").unwrap(), now: at(now), clock: &London }
}

/// Five equal percentiles.
pub fn exactly(value: f32) -> Option<Spread> {
    Some(Spread { p10: value, p25: value, p50: value, p75: value, p90: value })
}

pub fn chance(p: f64) -> Option<Probability> {
    Some(Probability::new(p).unwrap())
}

/// Hourly odds of 0.2 mm, with next to no chance of 2 mm.
pub fn hourly(p: f32) -> Option<RainOdds> {
    RainOdds::new(1, vec![(0.1, p), (0.25, p), (2.0, p / 100.0), (12.0, 0.0)])
}

/// The odds of 0.2 mm in total over some hours, made when they start.
pub fn window(from: UnixTime, period_h: u8, p: f32) -> WindowOdds {
    let window = Between::new(from, from.plus(i64::from(period_h) * HOUR));
    let odds = RainOdds::new(period_h, vec![(0.1, p), (0.25, p), (10.0, p / 100.0), (40.0, 0.0)]).unwrap();
    WindowOdds { window, odds, issued_at: from }
}

/// 72 hours, with everything known and nothing going on.
pub fn calm(now: UnixTime) -> NearForecast {
    let hour = |n| Hour {
        temp_c: exactly(12.0),
        feels_c: exactly(11.0),
        rain: hourly(0.0),
        snow: chance(0.0),
        lightning: chance(0.0),
        wind_ms: exactly(3.0),
        gust_ms: exactly(6.0),
        wind_from_deg: Some(240.0),
        humidity: exactly(0.7),
        cloud: exactly(0.5),
        low_cloud: exactly(0.3),
        visibility_m: exactly(20_000.0),
        pressure_hpa: Some(1015.0),
        uv: Some(1.0),
        ..Hour::empty(now.hour_floor().plus(n * HOUR))
    };
    NearForecast {
        site: Site { id: "test".into(), name: None, distance_km: 1.0, altitude_m: 40.0 },
        issued_at: now.plus(-HOUR),
        oldest_at: now.plus(-2 * HOUR),
        calibrated: true,
        hours: (0..72).map(hour).collect(),
        windows: Vec::new(),
        missing: Vec::new(),
        sources: Vec::new(),
    }
}

/// Spoils one hour.
pub type Edit = fn(&mut Hour);

/// Changes the hours that start `from` to `to` hours after the first one.
pub fn change(near: &mut NearForecast, hours: std::ops::Range<usize>, edit: impl Fn(&mut Hour)) {
    near.hours.iter_mut().take(hours.end).skip(hours.start).for_each(edit);
}

pub fn warnings(status: WarningStatus, checked_at: Option<UnixTime>) -> Warnings {
    Warnings {
        status,
        checked_at,
        url: "https://example.org/warnings".into(),
        issuer: "Testland Weather".into(),
        active: Vec::new(),
        active_until: None,
        sources: Vec::new(),
    }
}

/// Checked just now, and there are none.
pub fn no_warnings(now: UnixTime) -> Warnings {
    warnings(WarningStatus::Clear, Some(now))
}
