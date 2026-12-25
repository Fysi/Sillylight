//! Sunrise and sunset.

use sl_core::{Between, LatLon, UnixTime, time::MINUTE};
use sl_patch::solar::sun_position;

/// Rise and set are when the top of the disc meets the horizon. The centre is then 16 arc minutes below it, as
/// seen through the air (US Naval Observatory, "Rise, Set, and Twilight Definitions").
const DISC_EDGE_DEG: f64 = -16.0 / 60.0;
/// Short enough to catch the shortest polar day worth mentioning.
const STEP: i64 = 10 * MINUTE;

/// Height of the middle of the sun above the horizon.
pub fn altitude_deg(t: UnixTime, at: LatLon) -> f64 {
    sun_position(t.0, at).altitude
}

/// The first sunrise and the last sunset of a day, to the second. `None` for one that does not happen.
pub fn rise_and_set(day: Between, at: LatLon) -> (Option<UnixTime>, Option<UnixTime>) {
    let is_up = |t: UnixTime| altitude_deg(t, at) > DISC_EDGE_DEG;
    let (mut rise, mut set) = (None, None);
    let mut before = day.from;
    let mut was_up = is_up(before);
    while before < day.to {
        let next = before.plus(STEP).min(day.to);
        let up = is_up(next);
        if up != was_up {
            let change = when_it_changes(before, next, |t| is_up(t) == up);
            if up { rise = rise.or(Some(change)) } else { set = Some(change) }
        }
        (before, was_up) = (next, up);
    }
    (rise, set)
}

/// Halves the gap until it is a second wide. `after` is false at `from` and true at `to`.
fn when_it_changes(mut from: UnixTime, mut to: UnixTime, after: impl Fn(UnixTime) -> bool) -> UnixTime {
    while to.since(from) > 1 {
        let middle = from.plus(to.since(from) / 2);
        if after(middle) { to = middle } else { from = middle }
    }
    to
}
