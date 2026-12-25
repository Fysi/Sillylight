//! When the sun is highest, comes up and goes down.

use sl_core::{
    LatLon, UnixTime,
    time::{DAY, HOUR, MINUTE},
};
use sl_patch::solar::sun_position;

/// The sun rises when its upper edge shows, which is when its centre is this far below the horizon: 16' for half
/// the disc and 34' for the bending of light. The convention of the US Naval Observatory and HM Nautical Almanac
/// Office. `sun_position` adds no bending below this height, so comparing with its altitude is exact.
const UPPER_EDGE_DEG: f64 = -0.8333;

/// Mean solar noon nearest to `t`. The real one is at most 17 minutes away.
#[allow(clippy::cast_possible_truncation, reason = "longitudes are within 180 degrees")]
pub fn solar_noon(t: UnixTime, at: LatLon) -> UnixTime {
    // The sun crosses a degree of longitude in four minutes.
    let noon = 12 * HOUR - (at.lon * 240.0) as i64;
    let ahead = (noon - t.0.rem_euclid(DAY) + DAY / 2).rem_euclid(DAY) - DAY / 2;
    t.plus(ahead)
}

/// Sunrise and sunset on the solar day whose noon is nearest to `midday`, to the minute. `None` when the sun stays
/// up or down.
pub fn rise_and_set(midday: UnixTime, at: LatLon) -> (Option<UnixTime>, Option<UnixTime>) {
    let noon = solar_noon(midday, at);
    (crossing(noon.plus(-DAY / 2), noon, at), crossing(noon.plus(DAY / 2), noon, at))
}

/// The minute between `dark` and `light` when the sun's edge touches the horizon.
fn crossing(dark: UnixTime, light: UnixTime, at: LatLon) -> Option<UnixTime> {
    let up = |t: UnixTime| sun_position(t.0, at).altitude > UPPER_EDGE_DEG;
    if up(dark) || !up(light) {
        return None;
    }
    // Finer would be false: real air bends light more or less than the convention says.
    let nearest = first_light(dark, light, up).plus(MINUTE / 2);
    Some(UnixTime(nearest.0.div_euclid(MINUTE) * MINUTE))
}

/// Where dark turns to light between a dark moment and a light one, whichever comes first. To the second.
pub fn first_light(mut dark: UnixTime, mut light: UnixTime, is_light: impl Fn(UnixTime) -> bool) -> UnixTime {
    while dark.since(light).abs() > 1 {
        let middle = dark.plus(light.since(dark) / 2);
        if is_light(middle) { light = middle } else { dark = middle }
    }
    light
}
