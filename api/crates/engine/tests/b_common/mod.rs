//! What the tests of the garden, the sky and moments share.
#![allow(
    dead_code,
    clippy::unwrap_used,
    reason = "each test file uses some of these, and clippy.toml exempts only #[test] functions"
)]

use sl_core::{
    Between, Cell, Hour, LocalClock, NearForecast, Patch, Site, Spread, UnixTime, Versions,
    scan::{PatchPoint, StandingOn, Survey},
    time::HOUR,
};
use sl_engine::Scene;
use sl_testkit::testland_source;

/// Clocks as in the UK from 2026 to 2028, from gov.uk/when-do-the-clocks-change.
pub struct Uk;

impl LocalClock for Uk {
    fn offset_secs(&self, at: UnixTime) -> i64 {
        let summers = [
            ("2026-03-29T01:00:00Z", "2026-10-25T01:00:00Z"),
            ("2027-03-28T01:00:00Z", "2027-10-31T01:00:00Z"),
            ("2028-03-26T01:00:00Z", "2028-10-29T01:00:00Z"),
        ];
        if summers.iter().any(|(from, to)| t(from) <= at && at < t(to)) { HOUR } else { 0 }
    }
}

/// A country whose clocks never change.
pub struct Hours(pub i64);

impl LocalClock for Hours {
    fn offset_secs(&self, _: UnixTime) -> i64 {
        self.0 * HOUR
    }
}

pub fn t(text: &str) -> UnixTime {
    UnixTime::parse(text).unwrap()
}

/// The Royal Observatory, as the cell that holds it.
pub fn greenwich() -> Cell {
    Cell::parse("51.48", "0").unwrap()
}

pub fn at_greenwich(now: &str) -> Scene<'static> {
    Scene { cell: greenwich(), now: t(now), clock: &Uk }
}

/// From one time to another, `08:07` and `15:53`, on one UTC day.
pub fn between(date: &str, from: &str, to: &str) -> Between {
    Between::new(t(&format!("{date}T{from}:00Z")), t(&format!("{date}T{to}:00Z")))
}

pub fn spread(p10: f32, p25: f32, p50: f32, p75: f32, p90: f32) -> Option<Spread> {
    Some(Spread { p10, p25, p50, p75, p90 })
}

pub fn near(hours: Vec<Hour>) -> NearForecast {
    let issued_at = hours.first().map_or(UnixTime(0), |h| h.at);
    NearForecast {
        site: Site { id: "x1".into(), name: None, distance_km: 1.0, altitude_m: 5.0 },
        issued_at,
        oldest_at: issued_at,
        calibrated: true,
        hours,
        windows: Vec::new(),
        missing: Vec::new(),
        sources: vec![testland_source()],
    }
}

/// `count` hours from `from`, each finished off by `fill`.
pub fn hours_from(from: &str, count: i64, fill: impl Fn(Hour) -> Hour) -> Vec<Hour> {
    (0..count).map(|n| fill(Hour::empty(t(from).plus(n * HOUR)))).collect()
}

/// A point of a patch: metres east and north, and how many degrees high the skyline is at a bearing.
pub type Point<'a> = ((f32, f32), &'a dyn Fn(f64) -> f64);

pub fn patch(points: &[Point<'_>]) -> Patch {
    Patch {
        version: Patch::VERSION,
        made_at: t("2026-12-25T12:00:00Z"),
        survey: Survey { id: "s".into(), name: "Survey".into(), flown: "2020".into(), cell_m: 0.5 },
        sources: vec![testland_source()],
        standing_on: StandingOn::Ground,
        covered_by_m: None,
        coverage: 1.0,
        points: points
            .iter()
            .map(|((east_m, north_m), skyline)| PatchPoint {
                east_m: *east_m,
                north_m: *north_m,
                sky_view: 1.0,
                skyline_cdeg: (0..Patch::BEARINGS)
                    .map(|i| (skyline(i as f64 / 2.0) * 100.0).round() as u16)
                    .collect(),
            })
            .collect(),
    }
}

/// One version for each row, in steps of `step_h` hours from `from`.
pub fn versions(from: &str, step_h: u8, members: Vec<Vec<Option<f32>>>) -> Versions {
    let steps = members.iter().map(Vec::len).max().unwrap_or(0) as i64;
    let from = t(from);
    Versions {
        covers: Between::new(from, from.plus(steps * i64::from(step_h) * HOUR)),
        issued_at: from,
        step_h,
        members,
        sources: vec![testland_source()],
    }
}
