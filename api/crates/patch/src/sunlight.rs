//! When direct sun reaches a spot, on a clear day.

use crate::skyline::Skyline;
use crate::solar::SunPosition;

/// The finest step that a scan can honestly answer in: a tree has grown since, and the sun is half a degree wide.
pub const BLOCK_MINUTES: u32 = 5;

/// Whether the centre of the sun clears this skyline.
#[must_use]
pub fn in_sun(skyline: &Skyline, sun: &SunPosition) -> bool {
    sun.altitude > 0.0 && sun.altitude > skyline.at(sun.azimuth)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solar::sun_position;
    use sl_core::LatLon;

    /// Minutes after midnight UTC on 21 March 2027 when Greenwich is in sun.
    fn sunny_minutes(skyline: &Skyline) -> Vec<i64> {
        let greenwich = LatLon { lat: 51.4779, lon: -0.0015 };
        let sun = |minute: &i64| sun_position(1_805_587_200 + minute * 60, greenwich);
        (0..1440).filter(|minute| in_sun(skyline, &sun(minute))).collect()
    }

    #[test]
    fn an_open_field_has_sun_from_sunrise_to_sunset() {
        let sunny = sunny_minutes(&Skyline::from_slopes(|_| 0.0));
        // Published sunrise 06:02 and sunset 18:14, for the upper edge of the disc. The centre is 2 minutes inside.
        assert!((362..=366).contains(&sunny[0]), "{}", sunny[0]);
        assert!((1090..=1094).contains(sunny.last().unwrap()), "{:?}", sunny.last());
    }

    #[test]
    fn a_wall_to_the_east_leaves_the_afternoon() {
        let sunny = sunny_minutes(&Skyline::from_slopes(|bearing| if bearing < 180.0 { 50.0 } else { 0.0 }));
        // The sun crosses due south a little after 12:07 on this date.
        assert!((727..=729).contains(&sunny[0]), "{}", sunny[0]);
    }
}
