//! Skyline height for every half degree of the compass.

/// One reading every half degree.
pub const AZIMUTHS: usize = 720;
const STEP: f64 = 360.0 / AZIMUTHS as f64;

/// Angle of the skyline above level, in degrees, by true bearing. Never negative.
///
/// A skyline can be matched against the public scan to find where it was taken, so treat
/// it as personal data: it has no `Debug`.
#[derive(Clone, PartialEq)]
pub struct Skyline {
    degrees: Vec<f32>,
}

impl Skyline {
    /// Builds a skyline from the steepest slope (tangent) in each direction.
    #[must_use]
    pub fn from_slopes(slope_at: impl Fn(f64) -> f64) -> Self {
        let degrees =
            (0..AZIMUTHS).map(|i| slope_at(i as f64 * STEP).max(0.0).atan().to_degrees() as f32).collect();
        Self { degrees }
    }

    /// The higher of two skylines in every direction.
    #[must_use]
    pub fn highest(&self, other: &Self) -> Self {
        let degrees = self.degrees.iter().zip(&other.degrees).map(|(a, b)| a.max(*b)).collect();
        Self { degrees }
    }

    /// Height in degrees at a true bearing, interpolated between readings.
    #[must_use]
    pub fn at(&self, bearing: f64) -> f64 {
        let x = bearing.rem_euclid(360.0) / STEP;
        let i = x as usize % AZIMUTHS;
        let read = |i: usize| self.degrees.get(i % AZIMUTHS).copied().map_or(0.0, f64::from);
        let t = x.fract();
        read(i) * (1.0 - t) + read(i + 1) * t
    }

    #[must_use]
    pub fn readings(&self) -> &[f32] {
        &self.degrees
    }

    /// Share of the sky dome this spot can see, weighted towards overhead. 1 is an open
    /// field. Drives frost, dew and windscreen answers.
    #[must_use]
    pub fn sky_view_factor(&self) -> f64 {
        let open = |d: &f32| f64::from(*d).to_radians().cos().powi(2);
        self.degrees.iter().map(open).sum::<f64>() / AZIMUTHS as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_field_sees_everything_and_a_pit_sees_nothing() {
        assert_eq!(Skyline::from_slopes(|_| 0.0).sky_view_factor(), 1.0);
        assert_eq!(Skyline::from_slopes(|_| -3.0).sky_view_factor(), 1.0);
        assert!(Skyline::from_slopes(|_| 1e9).sky_view_factor() < 1e-9);
        // Everything below 45 degrees blocked leaves half the weighted dome.
        assert!((Skyline::from_slopes(|_| 1.0).sky_view_factor() - 0.5).abs() < 1e-6);
    }

    #[test]
    fn bearings_wrap_and_interpolate() {
        let s = Skyline::from_slopes(|az| if az == 0.0 { 1.0 } else { 0.0 });
        assert!((s.at(0.0) - 45.0).abs() < 1e-5);
        assert!((s.at(359.75) - 22.5).abs() < 1e-5);
        assert!((s.at(-0.25) - 22.5).abs() < 1e-5);
        assert_eq!(s.at(180.0), 0.0);
    }
}
