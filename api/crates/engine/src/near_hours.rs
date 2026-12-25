//! The clock hours ahead, whatever is known about each, and local days.

use crate::{Scene, near_sun};
use sl_core::{Between, Hour, Input, LocalClock, NearForecast, UnixTime, time::HOUR};

/// People plan for the hours from 07:00 to 23:00. Our judgement.
const AWAKE: std::ops::Range<i64> = 7..23;
/// As far as any sentence looks: more than 18 waking hours, from any hour of the day.
const LOOK_AHEAD_H: i64 = 48;
/// Below this height the sun does little to warm the ground. Our judgement: it is about as high as the midwinter
/// sun gets in Scotland, where shaded ice lasts all day.
const WEAK_SUN_DEG: f64 = 10.0;

/// One clock hour from now on. `hour` is `None` where the forecast has a hole.
#[derive(Clone, Copy)]
pub struct Slot<'a> {
    pub at: UnixTime,
    pub hour: Option<&'a Hour>,
    pub awake: bool,
    /// The sun is down, or too low to melt anything.
    pub no_sun: bool,
}

impl Slot<'_> {
    pub fn end(&self) -> UnixTime {
        self.at.plus(HOUR)
    }

    /// One number of this hour, or the input that is missing.
    pub fn read(&self, pick: impl Fn(&Hour) -> Option<f32>, input: Input) -> Result<f64, Input> {
        self.hour.and_then(pick).map(f64::from).filter(|v| v.is_finite()).ok_or(input)
    }
}

/// The next two days, starting with the hour that `now` is in.
pub fn ahead<'a>(scene: Scene<'_>, near: &'a NearForecast) -> Vec<Slot<'a>> {
    let start = scene.now.hour_floor();
    let slot = |n| {
        let at = start.plus(n * HOUR);
        Slot {
            at,
            hour: near.hours.iter().find(|h| h.at == at),
            awake: is_awake(scene.clock, at),
            no_sun: near_sun::altitude_deg(at, scene.cell.centre()) < WEAK_SUN_DEG,
        }
    };
    (0..LOOK_AHEAD_H).map(slot).collect()
}

fn is_awake(clock: &dyn LocalClock, t: UnixTime) -> bool {
    AWAKE.contains(&clock.local(t).hour)
}

/// Whether people call `t` the afternoon: from midday to 6pm.
pub fn is_afternoon(clock: &dyn LocalClock, t: UnixTime) -> bool {
    (12..18).contains(&clock.local(t).hour)
}

/// The local day that holds `t`. It has 23 or 25 hours when the clocks change.
pub fn local_day(clock: &dyn LocalClock, t: UnixTime) -> Between {
    let from = clock.midnight(t);
    // A day and a half after midnight is always during the next day.
    Between::new(from, clock.midnight(from.plus(36 * HOUR)))
}

/// Joins neighbouring slots for which `is_in` holds, forgiving up to `gap` slots in between.
pub fn runs<T>(items: &[T], gap: usize, is_in: impl Fn(&T) -> bool) -> Vec<std::ops::Range<usize>> {
    let mut found: Vec<std::ops::Range<usize>> = Vec::new();
    for (i, _) in items.iter().enumerate().filter(|(_, item)| is_in(item)) {
        match found.last_mut() {
            Some(run) if i <= run.end + gap => run.end = i + 1,
            _ => found.push(i..i + 1),
        }
    }
    found
}
