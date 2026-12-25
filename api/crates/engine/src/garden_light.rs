//! Which points of a patch are in sun, minute by minute and day by day through a year.

use crate::{garden::Season, sky_sun::solar_noon};
use sl_core::{
    LatLon, LocalClock, Patch, UnixTime,
    time::{DAY, HOUR, MINUTE},
};
use sl_patch::{
    skyline::Skyline,
    solar::{SunPosition, sun_position},
    sunlight::{BLOCK_MINUTES, in_sun},
};

/// Every answer comes in steps of five minutes, because finer would be false.
pub const STEP_SECS: i64 = BLOCK_MINUTES as i64 * MINUTE;
/// A spot counts as sunny from three steps, 15 minutes in the day. Less is a gleam between two chimneys. Our
/// judgement.
pub const SUNNY_STEPS: usize = 3;
/// The sun is back on a patch when this share of its points is sunny again. The same share as below which
/// `sl_patch::sunlight` calls it shade. Our judgement.
const SUNNY_SHARE: u32 = 4;
/// Leap day included.
const YEAR_DAYS: i64 = 366;

/// The points in sun at one moment, one bit for each. [`Patch::MAX_POINTS`] of them fit.
pub type Lit = u32;
const _: () = assert!(Patch::MAX_POINTS <= Lit::BITS as usize);

pub fn is_lit(lit: Lit, point: usize) -> bool {
    (lit >> point) & 1 == 1
}

/// The skylines of a patch, or `None` if it is not one we can read.
pub fn skylines(patch: &Patch) -> Option<Vec<Skyline>> {
    let straight_up = 9_000;
    let whole = |s: &Vec<u16>| s.len() == Patch::BEARINGS && s.iter().all(|a| *a <= straight_up);
    let sound = patch.version == Patch::VERSION
        && (1..=Patch::MAX_POINTS).contains(&patch.points.len())
        && (0.0..=1.0).contains(&patch.coverage)
        && patch
            .points
            .iter()
            .all(|p| p.east_m.is_finite() && p.north_m.is_finite() && whole(&p.skyline_cdeg));
    sound.then(|| patch.points.iter().map(|p| skyline(&p.skyline_cdeg)).collect())
}

fn skyline(hundredths: &[u16]) -> Skyline {
    let per_degree = Patch::BEARINGS as f64 / 360.0;
    Skyline::from_slopes(|bearing| {
        let height = hundredths.get((bearing * per_degree).round() as usize).copied().unwrap_or(0);
        (f64::from(height) / 100.0).to_radians().tan()
    })
}

/// The local day that starts at `from`, in steps. The clocks can make it 23 or 25 hours long.
pub fn day(clock: &dyn LocalClock, from: UnixTime, at: LatLon, skylines: &[Skyline]) -> Vec<Lit> {
    // 26 hours after midnight is the next day, whatever the clocks do.
    let to = clock.midnight(from.plus(26 * HOUR));
    let steps = to.since(from).clamp(0, 26 * HOUR) / STEP_SECS;
    (0..steps).map(|step| lit(skylines, &sun_position(middle(from, step).0, at))).collect()
}

fn middle(from: UnixTime, step: i64) -> UnixTime {
    from.plus(step * STEP_SECS + STEP_SECS / 2)
}

fn lit(skylines: &[Skyline], sun: &SunPosition) -> Lit {
    let bit = |(point, skyline)| Lit::from(in_sun(skyline, sun)) << point;
    if sun.altitude <= 0.0 { 0 } else { skylines.iter().enumerate().map(bit).sum() }
}

/// The points that get at least [`SUNNY_STEPS`] on the local day that starts at `from`.
///
/// Works outwards from midday and stops at the first dark step or once every point has had enough, which makes a
/// year cheap.
fn sunny_points(from: UnixTime, at: LatLon, skylines: &[Skyline]) -> Lit {
    let everything = (0..skylines.len()).fold(0, |all, point| all | (1 << point));
    let noon = solar_noon(from.plus(DAY / 2), at).since(from) / STEP_SECS;
    let half_a_day = DAY / 2 / STEP_SECS;
    let mut sunny = 0;
    let mut had = vec![0; skylines.len()];
    let mut look = |step: i64| {
        let sun = sun_position(middle(from, step).0, at);
        for (point, (skyline, had)) in skylines.iter().zip(&mut had).enumerate() {
            if !is_lit(sunny, point) && in_sun(skyline, &sun) {
                *had += 1;
                if *had >= SUNNY_STEPS {
                    sunny |= 1 << point;
                }
            }
        }
        sun.altitude > 0.0 && sunny != everything
    };
    let _ = (noon..noon + half_a_day).all(&mut look);
    let _ = (noon - half_a_day..noon).rev().all(&mut look);
    sunny
}

/// When the sun leaves the patch or comes back, looking a year ahead from the local day that starts at `from`.
pub fn season(clock: &dyn LocalClock, from: UnixTime, at: LatLon, skylines: &[Skyline]) -> Season {
    let midnights = (0..YEAR_DAYS).map(|n| clock.midnight(from.plus(n * DAY + DAY / 2)));
    let days: Vec<(UnixTime, Lit)> = midnights.map(|m| (m, sunny_points(m, at, skylines))).collect();
    season_of(&days, skylines.len())
}

fn season_of(days: &[(UnixTime, Lit)], points: usize) -> Season {
    let best = days.iter().map(|(_, lit)| lit.count_ones()).max().unwrap_or(0);
    if best == 0 {
        return Season::Never;
    }
    // A patch where only a corner ever gets sun has a season too.
    let enough = (points as u32).div_ceil(SUNNY_SHARE).min(best);
    let has_sun = |lit: Lit| lit.count_ones() >= enough;
    let sun_now = days.first().is_some_and(|(_, lit)| has_sun(*lit));
    let Some(turn) = days.iter().position(|(_, lit)| has_sun(*lit) != sun_now) else {
        return Season::AllYear;
    };
    let back = days.iter().skip(turn).position(|(_, lit)| has_sun(*lit) == sun_now);
    let until = back.map_or(days.len(), |n| turn + n);
    let mut dates: Vec<UnixTime> =
        (0..points).filter_map(|point| change_of(days, point, sun_now, turn, until)).collect();
    dates.sort_unstable();
    match (dates.first().copied(), dates.last().copied()) {
        (Some(earliest), Some(latest)) if sun_now => Season::Leaves { earliest, latest },
        (Some(earliest), Some(latest)) => Season::Returns { earliest, latest },
        _ => Season::Unknown,
    }
}

/// The day one point changed from what the patch is now to what it is after `turn`. `None` for a point that has
/// already changed, or that never does.
fn change_of(
    days: &[(UnixTime, Lit)],
    point: usize,
    sun_now: bool,
    turn: usize,
    until: usize,
) -> Option<UnixTime> {
    let changed = |day: &usize| days.get(*day).is_some_and(|(_, lit)| is_lit(*lit, point) != sun_now);
    let first = if changed(&turn) {
        (0..turn).rev().take_while(changed).last().unwrap_or(turn)
    } else {
        (turn..until).find(changed)?
    };
    days.get(first).filter(|_| first > 0).map(|(midnight, _)| *midnight)
}
