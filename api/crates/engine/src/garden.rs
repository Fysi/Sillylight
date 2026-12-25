//! A patch through a day: where the sun falls, joined to the chance of cloud.

use crate::{
    Scene,
    garden_light::{self, Lit, STEP_SECS, SUNNY_STEPS, is_lit},
    sky_odds::chance_up_to,
};
use sl_core::{Between, Chance, NearForecast, Patch, Say, UnixTime, scan::PatchPoint, time::MINUTE};

const STEP_MIN: u8 = (STEP_SECS / MINUTE) as u8;

/// One local day in one patch.
#[derive(Debug, Clone, PartialEq)]
pub struct GardenDay {
    /// Local midnight.
    pub from: UnixTime,
    /// Share of the patch in sun if the sky is clear, 0 to 100, one for every five minutes from `from`.
    pub lit_pct: Vec<u8>,
    /// Stretches when most of the patch is lit.
    pub windows: Vec<Between>,
    /// Hours with any sun on the patch, and the chance of the sky being clear enough to notice.
    pub hours: Vec<GardenHour>,
    pub best_seat: Option<Seat>,
    pub season: Season,
    pub lines: Vec<Say>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GardenHour {
    pub at: UnixTime,
    /// Minutes of this hour with most of the patch lit under a clear sky.
    pub lit_min: u8,
    /// `None` when there is no cloud forecast for the hour.
    pub clear: Option<Chance>,
}

/// The point that gets the most sun that day. Offsets are from the middle of the patch.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seat {
    pub east_m: f32,
    pub north_m: f32,
    pub lit_min: u16,
    pub window: Between,
}

/// When direct sun leaves the patch for the winter and when it comes back.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Season {
    /// Some sun every day of the year.
    AllYear,
    /// Dates are a range when nearby points disagree.
    Returns {
        earliest: UnixTime,
        latest: UnixTime,
    },
    Leaves {
        earliest: UnixTime,
        latest: UnixTime,
    },
    /// No direct sun all year.
    Never,
    /// The scan has too many gaps to say.
    Unknown,
}

/// Below this share of scanned surroundings, a missing house could be what decides about the sun. Our judgement.
const ENOUGH_COVERAGE: f32 = 0.9;
/// With up to this much cloud, forecasters still speak of sunny spells. Our judgement.
const SUN_GETS_THROUGH: f32 = 0.5;

/// `None` when the patch is not one we can read. `day` is any time on the local day asked about.
pub fn garden(
    scene: Scene<'_>,
    patch: &Patch,
    day: UnixTime,
    near: Option<&NearForecast>,
) -> Option<GardenDay> {
    let skylines = garden_light::skylines(patch)?;
    let (clock, at) = (scene.clock, scene.cell.centre());
    let from = clock.midnight(day);
    let light = garden_light::day(clock, from, at, &skylines);
    let points = patch.points.len();
    let mostly_lit = |lit: Lit| lit.count_ones() as usize * 2 > points;
    let trusted = patch.coverage >= ENOUGH_COVERAGE;
    let mut day = GardenDay {
        from,
        lit_pct: light.iter().map(|lit| share_pct(lit.count_ones(), points)).collect(),
        windows: stretches(from, &light, mostly_lit),
        hours: hours(from, &light, mostly_lit, near),
        best_seat: if trusted { best_seat(from, &light, patch) } else { None },
        season: if trusted { garden_light::season(clock, from, at, &skylines) } else { Season::Unknown },
        lines: Vec::new(),
    };
    let is_today = clock.local_day(from) == clock.local_day(scene.now);
    day.lines = caveats(patch, trusted);
    if trusted {
        day.lines.extend(sun_lines(&day, is_today));
    }
    Some(day)
}

fn share_pct(lit: u32, points: usize) -> u8 {
    (100.0 * f64::from(lit) / points as f64).round() as u8
}

/// The stretches of steps that `wanted` accepts.
fn stretches(from: UnixTime, light: &[Lit], wanted: impl Fn(Lit) -> bool) -> Vec<Between> {
    let mut found: Vec<Between> = Vec::new();
    for (start, lit) in steps(from, light) {
        if !wanted(lit) {
            continue;
        }
        let end = start.plus(STEP_SECS);
        match found.last_mut() {
            Some(last) if last.to == start => last.to = end,
            _ => found.push(Between::new(start, end)),
        }
    }
    found
}

fn steps(from: UnixTime, light: &[Lit]) -> impl Iterator<Item = (UnixTime, Lit)> {
    let starts = (0..).map(move |n| from.plus(n * STEP_SECS));
    starts.zip(light.iter().copied())
}

/// The first of the longest.
fn longest(stretches: &[Between]) -> Option<Between> {
    stretches.iter().rev().max_by_key(|s| s.seconds()).copied()
}

fn hours(
    from: UnixTime,
    light: &[Lit],
    mostly_lit: impl Fn(Lit) -> bool,
    near: Option<&NearForecast>,
) -> Vec<GardenHour> {
    let mut hours: Vec<GardenHour> = Vec::new();
    for (start, lit) in steps(from, light).filter(|(_, lit)| *lit != 0) {
        let at = start.hour_floor();
        if hours.last().is_none_or(|h| h.at != at) {
            hours.push(GardenHour { at, lit_min: 0, clear: near.and_then(|near| clear_chance(near, at)) });
        }
        if let Some(hour) = hours.last_mut().filter(|_| mostly_lit(lit)) {
            hour.lit_min += STEP_MIN;
        }
    }
    hours
}

fn clear_chance(near: &NearForecast, at: UnixTime) -> Option<Chance> {
    let cloud = near.hour_at(at)?.cloud?;
    chance_up_to(near, &cloud, SUN_GETS_THROUGH, 0.0..=1.0).map(Chance::from)
}

/// On equal sun, the point nearest the middle.
fn best_seat(from: UnixTime, light: &[Lit], patch: &Patch) -> Option<Seat> {
    let lit_steps = |point| light.iter().filter(|lit| is_lit(**lit, point)).count();
    let far = |p: &PatchPoint| p.east_m.hypot(p.north_m);
    let ranked = patch.points.iter().enumerate().map(|(n, p)| (n, p, lit_steps(n)));
    let (point, spot, steps) = ranked
        .filter(|(.., steps)| *steps >= SUNNY_STEPS)
        .min_by(|(_, p, a), (_, q, b)| b.cmp(a).then(far(p).total_cmp(&far(q))))?;
    Some(Seat {
        east_m: spot.east_m,
        north_m: spot.north_m,
        lit_min: u16::try_from(steps).ok()?.checked_mul(STEP_MIN.into())?,
        window: longest(&stretches(from, light, |lit| is_lit(lit, point)))?,
    })
}

/// What to know before believing the rest.
fn caveats(patch: &Patch, trusted: bool) -> Vec<Say> {
    let coverage_pct = (patch.coverage * 100.0).round() as u8;
    let gaps = (!trusted).then_some(Say::ScanHasGaps { coverage_pct });
    let above = patch.covered_by_m.filter(|m| m.is_finite() && *m > 0.0);
    gaps.into_iter().chain(above.map(|height_m| Say::Overhead { height_m })).collect()
}

fn sun_lines(day: &GardenDay, is_today: bool) -> Vec<Say> {
    let worth_saying = |window: &Between| window.seconds() >= SUNNY_STEPS as i64 * STEP_SECS;
    let no_sun = day.lit_pct.iter().all(|pct| *pct == 0);
    let sun = match longest(&day.windows).filter(worth_saying) {
        Some(window) => Some(Say::SunToday { window }),
        // It names no date, so it is only true today. A day without sun needs no line if every day is like that.
        None if no_sun && is_today && day.season != Season::Never => Some(Say::NoSunToday),
        None => None,
    };
    let seat = day.best_seat.map(|seat| Say::BestSeat { window: seat.window });
    let season = match day.season {
        Season::AllYear => Some(Say::SunNeverLeaves),
        Season::Returns { earliest, latest } => Some(Say::SunReturns { earliest, latest }),
        Season::Leaves { earliest, latest } => Some(Say::SunLeaves { earliest, latest }),
        Season::Never => no_sun.then_some(Say::NoDirectSun),
        Season::Unknown => None,
    };
    [sun, seat, season].into_iter().flatten().collect()
}
