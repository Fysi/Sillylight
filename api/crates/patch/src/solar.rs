//! Where the sun is. NOAA's formulas plus parallax and the refraction used by NREL's SPA.
//! Checked against NREL's own reference table to 0.01 degrees.

use sl_core::LatLon;

/// Standard air, used for refraction. Real refraction near the horizon varies with weather.
const PRESSURE_MB: f64 = 1000.0;
const TEMPERATURE_C: f64 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SunPosition {
    /// Degrees clockwise from true north.
    pub azimuth: f64,
    /// Degrees above the horizon as seen through the atmosphere, centre of the disc.
    pub altitude: f64,
}

#[must_use]
pub fn sun_position(unix_seconds: i64, at: LatLon) -> SunPosition {
    let t = (unix_seconds as f64 / 86_400.0 + 2_440_587.5 - 2_451_545.0) / 36_525.0;
    let l = (280.466_46 + t * (36_000.769_83 + t * 0.000_303_2)).rem_euclid(360.0).to_radians();
    let m = (357.529_11 + t * (35_999.050_29 - 0.000_153_7 * t)).to_radians();
    let ecc = 0.016_708_634 - t * (0.000_042_037 + 0.000_000_126_7 * t);
    let centre = m.sin() * (1.914_602 - t * (0.004_817 + 0.000_014 * t))
        + (2.0 * m).sin() * (0.019_993 - 0.000_101 * t)
        + (3.0 * m).sin() * 0.000_289;
    let omega = (125.04 - 1934.136 * t).to_radians();
    let lambda = l + (centre - 0.00569 - 0.00478 * omega.sin()).to_radians();
    let tilt = 23.0
        + (26.0 + (21.448 - t * (46.815 + t * (0.00059 - t * 0.001_813))) / 60.0) / 60.0
        + 0.00256 * omega.cos();
    let tilt = tilt.to_radians();
    let dec = (tilt.sin() * lambda.sin()).asin();
    let y = (tilt / 2.0).tan().powi(2);
    let equation_of_time = 4.0
        * (y * (2.0 * l).sin() - 2.0 * ecc * m.sin() + 4.0 * ecc * y * m.sin() * (2.0 * l).cos()
            - 0.5 * y * y * (4.0 * l).sin()
            - 1.25 * ecc * ecc * (2.0 * m).sin())
        .to_degrees();
    let minute = unix_seconds.rem_euclid(86_400) as f64 / 60.0;
    let hour_angle = ((minute + equation_of_time + 4.0 * at.lon) / 4.0 - 180.0).to_radians();
    let phi = at.lat.to_radians();
    let sin_alt = phi.sin() * dec.sin() + phi.cos() * dec.cos() * hour_angle.cos();
    let geometric = sin_alt.clamp(-1.0, 1.0).asin().to_degrees();
    let azimuth = (-hour_angle.sin() * dec.cos())
        .atan2(dec.sin() * phi.cos() - dec.cos() * phi.sin() * hour_angle.cos())
        .to_degrees()
        .rem_euclid(360.0);
    let topocentric = geometric - 8.794 / 3600.0 * geometric.to_radians().cos();
    SunPosition { azimuth, altitude: topocentric + refraction(topocentric) }
}

fn refraction(altitude: f64) -> f64 {
    if altitude < -0.8334 {
        return 0.0;
    }
    let bent = (altitude + 10.3 / (altitude + 5.11)).to_radians().tan();
    PRESSURE_MB / 1010.0 * 283.0 / (273.0 + TEMPERATURE_C) * 1.02 / (60.0 * bent)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nrel_reference_table() {
        let mut rows = 0;
        let mut worst: (f64, f64) = (0.0, 0.0);
        for line in include_str!("../tests/fixtures/nrel_spa_2000_2100.csv").lines() {
            if line.starts_with('#') {
                continue;
            }
            let v: Vec<f64> = line.split(',').map(|x| x.parse().unwrap()).collect();
            let sun = sun_position(v[0] as i64, LatLon { lat: v[1], lon: v[2] });
            let turn = (sun.azimuth - v[3] + 540.0).rem_euclid(360.0) - 180.0;
            // On the sky, so an azimuth error counts for less near the zenith.
            worst.0 = worst.0.max((turn * v[4].to_radians().sin()).abs());
            worst.1 = worst.1.max((90.0 - sun.altitude - v[4]).abs());
            rows += 1;
        }
        assert_eq!(rows, 128);
        assert!(worst.0 < 0.01 && worst.1 < 0.01, "worst azimuth, zenith {worst:?}");
    }

    #[test]
    fn midsummer_noon_over_greenwich() {
        // 21 June 2027 12:02 UTC: altitude is 90 - latitude + obliquity.
        let sun = sun_position(1_813_579_320, LatLon { lat: 51.4779, lon: -0.0015 });
        assert!((sun.altitude - 61.97).abs() < 0.05, "{sun:?}");
        assert!((sun.azimuth - 180.0).abs() < 0.6, "{sun:?}");
    }
}
