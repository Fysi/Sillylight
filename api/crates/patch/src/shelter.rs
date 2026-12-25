//! Wind shelter by direction. EXPERIMENTAL: say "tucked in", never a reduced wind speed.
//!
//! The measure is the mean height of whatever stands within 100 m upwind, over a 30 degree
//! sector (after Winstral's "Sx"). The thresholds come from the rule that shelter reaches
//! five to ten times an obstacle's height downwind; nobody has checked them against
//! anemometers in gardens.

use crate::skyline::Skyline;

/// Obstacles further away than this are ignored.
pub const REACH_M: f64 = 100.0;
const SECTOR_DEGREES: f64 = 30.0;
/// About ten obstacle heights away.
const SOME_DEGREES: f64 = 6.0;
/// About five obstacle heights away.
const GOOD_DEGREES: f64 = 11.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Shelter {
    Exposed,
    Some,
    Good,
}

/// Upwind obstacle angle in degrees for wind blowing FROM `bearing` (degrees true).
/// `nearby` must be a skyline built only from things within [`REACH_M`].
#[must_use]
pub fn upwind_angle(nearby: &Skyline, bearing: f64) -> f64 {
    nearby.sector_mean(bearing, SECTOR_DEGREES)
}

#[must_use]
pub fn shelter(nearby: &Skyline, bearing: f64) -> Shelter {
    match upwind_angle(nearby, bearing) {
        a if a >= GOOD_DEGREES => Shelter::Good,
        a if a >= SOME_DEGREES => Shelter::Some,
        _ => Shelter::Exposed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wall_to_the_west_shelters_from_a_westerly_only() {
        let wall = |az: f64| if (250.0..=290.0).contains(&az) { 1.0 } else { 0.0 };
        let s = Skyline::from_slopes(wall);
        assert_eq!(shelter(&s, 270.0), Shelter::Good);
        assert_eq!(shelter(&s, 90.0), Shelter::Exposed);
        assert_eq!(shelter(&s, 0.0), Shelter::Exposed);
        assert!((upwind_angle(&s, 270.0) - 45.0).abs() < 1e-3);
    }

    #[test]
    fn a_chimney_is_not_shelter() {
        let s = Skyline::from_slopes(|az| if (89.0..91.0).contains(&az) { 1.0 } else { 0.0 });
        assert_eq!(shelter(&s, 90.0), Shelter::Exposed);
    }
}
