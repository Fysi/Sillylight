//! Skyline height for every half degree of the compass.

use crate::PatchError;

/// One reading every half degree.
pub const AZIMUTHS: usize = 720;
const STEP: f64 = 360.0 / AZIMUTHS as f64;
const FORMAT: u8 = 1;

/// Angle of the skyline above level, in degrees, by true bearing. Never negative.
///
/// A skyline can be matched against the public scan to find where it was taken, so treat
/// it as personal data: it has no `Debug` and must stay deletable.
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

    /// Mean height across `width` degrees centred on a bearing.
    #[must_use]
    pub fn sector_mean(&self, bearing: f64, width: f64) -> f64 {
        let half = (width / 2.0 / STEP).round().max(0.0) as i32;
        let total: f64 = (-half..=half).map(|k| self.at(bearing + f64::from(k) * STEP)).sum();
        total / f64::from(2 * half + 1)
    }
}

/// Packs skylines for storage: a version byte, a count, then hundredths of a degree.
/// Nine skylines take 12,962 bytes.
#[must_use]
pub fn to_bytes(skylines: &[Skyline]) -> Vec<u8> {
    let kept = skylines.iter().take(usize::from(u8::MAX));
    let mut out = vec![FORMAT, kept.len() as u8];
    for s in kept {
        out.extend(s.degrees.iter().flat_map(|d| ((d * 100.0).round() as u16).to_le_bytes()));
    }
    out
}

pub fn from_bytes(bytes: &[u8]) -> Result<Vec<Skyline>, PatchError> {
    let [FORMAT, count, rest @ ..] = bytes else {
        return Err(PatchError::BadSkyline("unknown version"));
    };
    if rest.len() != usize::from(*count) * AZIMUTHS * 2 {
        return Err(PatchError::BadSkyline("wrong length"));
    }
    let read = |b: &[u8; 2]| f32::from(u16::from_le_bytes(*b)) / 100.0;
    let skylines: Vec<Skyline> = rest
        .chunks_exact(AZIMUTHS * 2)
        .map(|c| Skyline { degrees: c.as_chunks::<2>().0.iter().map(read).collect() })
        .collect();
    if skylines.iter().flat_map(|s| &s.degrees).any(|d| *d > 90.0) {
        return Err(PatchError::BadSkyline("angle over 90 degrees"));
    }
    Ok(skylines)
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

    #[test]
    fn storage_round_trip_and_rejection() {
        let s = Skyline::from_slopes(|az| az / 90.0);
        let bytes = to_bytes(&vec![s.clone(); 9]);
        assert_eq!(bytes.len(), 12_962);
        let back = from_bytes(&bytes).unwrap();
        assert_eq!(back.len(), 9);
        for (a, b) in back[8].readings().iter().zip(s.readings()) {
            assert!((a - b).abs() <= 0.005_01);
        }
        assert!(from_bytes(&bytes[..100]).is_err());
        assert!(from_bytes(&[]).is_err());
        assert!(from_bytes(&[9, 0]).is_err());
        let mut bad = bytes;
        bad[2] = 0xff;
        bad[3] = 0xff;
        assert!(from_bytes(&bad).is_err());
    }
}
