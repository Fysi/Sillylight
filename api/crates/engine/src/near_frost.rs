//! How cold a surface gets under a clear sky, and the chance that it freezes.
//!
//! A surface at night radiates to the sky and the air warms it back up. The balance, for air at T (K):
//! `Ts = T - view * sigma * T^4 * (1 - e_sky) / (4 * sigma * T^3 + a + b * wind)`.

use crate::near_hours::Slot;
use sl_core::Input;

/// Stefan-Boltzmann constant, W/m²/K⁴ (CODATA 2018).
const SIGMA: f64 = 5.670_374e-8;
const ZERO_C_IN_K: f64 = 273.15;
/// Spread between this estimate and what happens, forecast error included. A guess until reports come in. The
/// formula alone, fed with measurements, is out by 0.8 °C on concrete.
const ERROR_C: f64 = 1.4;

/// How strongly the air and what is underneath hold a surface up: W/m²/K, still and per m/s of wind at 10 m.
#[derive(Clone, Copy)]
pub struct Surface {
    still: f64,
    per_ms: f64,
}

/// Fitted to grass at Met Office stations on 6,215 night station-hours, December 2026, with an error of 0.62 °C.
/// It holds for concrete too: checked on 1,372 night station-hours at 77 stations, 17 to 25 December 2026, it was
/// 0.16 °C too warm on average with an error of 0.77 °C, and 0.4 °C too cold when the air was below 5 °C.
pub const GROUND: Surface = Surface { still: 24.0, per_ms: 2.0 };
/// A guess: glass has less heat behind it than soil. To be tuned with "frost here" reports.
pub const GLASS: Surface = Surface { still: 10.0, per_ms: 3.0 };

/// The air around a surface. Everything the balance needs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Air {
    pub temp_c: f64,
    /// 0 to 1.
    pub humidity: f64,
    pub wind_ms: f64,
    /// 0 to 1.
    pub cloud: f64,
    /// 0 to 1.
    pub low_cloud: f64,
}

impl Air {
    /// The median forecast for an hour, or the first input it lacks. Without a figure for low cloud, all of it
    /// counts as high, which lets out the most heat.
    pub fn of(slot: &Slot<'_>) -> Result<Self, Input> {
        Ok(Self {
            temp_c: slot.read(|h| h.temp_c.map(|s| s.p50), Input::Temperature)?,
            humidity: slot.read(|h| h.humidity.map(|s| s.p50), Input::Humidity)?,
            wind_ms: slot.read(|h| h.wind_ms.map(|s| s.p50), Input::Wind)?,
            cloud: slot.read(|h| h.cloud.map(|s| s.p50), Input::Cloud)?,
            low_cloud: slot.read(|h| h.low_cloud.map(|s| s.p50), Input::Cloud).unwrap_or(0.0),
        })
    }

    /// The night on which things get coldest at this temperature: clear, still and dry.
    pub const fn coldest(temp_c: f64) -> Self {
        Self { temp_c, humidity: 0.05, wind_ms: 0.0, cloud: 0.0, low_cloud: 0.0 }
    }

    /// Temperature of a surface that sees `sky_view` of the sky, 0 to 1, with no sun on it.
    pub fn surface_c(&self, surface: Surface, sky_view: f64) -> f64 {
        let kelvin = self.temp_c + ZERO_C_IN_K;
        let lost = sky_view.clamp(0.0, 1.0) * SIGMA * kelvin.powi(4) * (1.0 - self.sky_emissivity());
        let held = 4.0 * SIGMA * kelvin.powi(3) + surface.still + surface.per_ms * self.wind_ms.max(0.0);
        self.temp_c - lost / held
    }

    /// Clear sky after Berdahl and Martin (1984). How far cloud lifts it towards 1 is our own estimate, and so is
    /// treating everything above the low cloud as high cloud: that errs towards frost.
    fn sky_emissivity(&self) -> f64 {
        let dew = dew_point_c(self.temp_c, self.humidity) / 100.0;
        let clear = 0.711 + 0.56 * dew + 0.73 * dew * dew;
        let low = self.low_cloud.clamp(0.0, 1.0);
        let total = self.cloud.clamp(low, 1.0);
        let above = if low < 1.0 { 1.0 - (1.0 - total) / (1.0 - low) } else { 0.0 };
        let cover = 1.0 - (1.0 - 0.9 * low) * (1.0 - 0.3 * above);
        clear + (1.0 - clear) * cover
    }

    /// Chance that frost forms from the air alone on a surface estimated at `surface_c`: it has to be below freezing
    /// and below the frost point too.
    pub fn chance_of_frost(&self, surface_c: f64) -> f64 {
        chance_below(frost_point_c(self.temp_c, self.humidity).min(0.0), surface_c)
    }
}

/// Chance that a surface estimated at `surface_c` is really at or below freezing.
pub fn chance_below_zero(surface_c: f64) -> f64 {
    chance_below(0.0, surface_c)
}

fn chance_below(limit_c: f64, surface_c: f64) -> f64 {
    normal_cdf((limit_c - surface_c) / ERROR_C)
}

/// Pressure of saturated vapour over water, hPa. Magnus form with the constants of the WMO Guide to Instruments
/// and Methods of Observation (WMO-No. 8), annex 4.B.
pub fn saturation_hpa(temp_c: f64) -> f64 {
    6.112 * (17.62 * temp_c / (243.12 + temp_c)).exp()
}

fn dew_point_c(temp_c: f64, humidity: f64) -> f64 {
    let x = humidity.clamp(0.01, 1.0).ln() + 17.62 * temp_c / (243.12 + temp_c);
    243.12 * x / (17.62 - x)
}

/// The same over ice, with the constants for ice from the same annex.
fn frost_point_c(temp_c: f64, humidity: f64) -> f64 {
    let x = (humidity.clamp(0.01, 1.0) * saturation_hpa(temp_c) / 6.112).ln();
    272.62 * x / (22.46 - x)
}

/// Standard normal distribution, Abramowitz and Stegun 26.2.17, error below 1e-7.
fn normal_cdf(z: f64) -> f64 {
    let k = 1.0 / (1.0 + 0.231_641_9 * z.abs());
    let poly = k
        * (0.319_381_530
            + k * (-0.356_563_782 + k * (1.781_477_937 + k * (-1.821_255_978 + k * 1.330_274_429))));
    let tail = (-0.5 * z * z).exp() / (2.0 * std::f64::consts::PI).sqrt() * poly;
    if z >= 0.0 { 1.0 - tail } else { tail }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLEAR: Air = Air { temp_c: 2.0, humidity: 0.9, wind_ms: 1.0, cloud: 0.0, low_cloud: 0.0 };

    fn near(a: f64, b: f64, tolerance: f64) {
        assert!((a - b).abs() < tolerance, "{a} is not {b}");
    }

    /// Expected values from a separate Python version of the same published formulas.
    #[test]
    fn humidity_formulas() {
        near(saturation_hpa(20.0), 23.326, 0.01);
        near(dew_point_c(20.0, 0.5), 9.255, 0.01);
        near(dew_point_c(2.0, 0.9), 0.531, 0.01);
        near(frost_point_c(-2.0, 0.8), -4.410, 0.01);
    }

    #[test]
    fn normal_distribution_matches_the_tables() {
        near(normal_cdf(0.0), 0.5, 1e-6);
        near(normal_cdf(1.96), 0.975, 1e-4);
        near(normal_cdf(-1.0), 0.158_655, 1e-5);
    }

    /// Expected values from the same Python version.
    #[test]
    fn open_glass_freezes_before_glass_under_a_tree() {
        let glass = |air: Air, view| air.surface_c(GLASS, view);
        near(glass(CLEAR, 0.8), -2.195, 0.01);
        near(glass(CLEAR, 0.3), 0.427, 0.01);
        near(glass(Air { cloud: 1.0, low_cloud: 1.0, ..CLEAR }, 0.8), 1.580, 0.01);
        near(glass(Air { wind_ms: 8.0, ..CLEAR }, 0.8), 0.080, 0.01);
        near(CLEAR.surface_c(GROUND, 1.0), -1.025, 0.01);
        near(chance_below_zero(-2.195), 0.942, 0.002);
    }

    #[test]
    fn dry_air_leaves_no_frost() {
        // The glass is at -1.78 °C and the frost point at -5.7 °C.
        let dry = Air { temp_c: 3.0, humidity: 0.5, ..CLEAR };
        let glass = dry.surface_c(GLASS, 0.8);
        assert!(chance_below_zero(glass) > 0.85);
        assert!(dry.chance_of_frost(glass) < 0.01);
        near(CLEAR.chance_of_frost(-2.195), 0.942, 0.002);
    }

    #[test]
    fn nothing_gets_colder_than_the_coldest_night() {
        for temp in [-10.0, 0.0, 5.0, 15.0] {
            let floor = Air::coldest(temp).surface_c(GROUND, 1.0);
            for humidity in [0.05, 0.2, 0.5, 0.8, 1.0] {
                for (wind_ms, cloud) in [(0.0, 0.0), (3.0, 0.5), (12.0, 1.0)] {
                    let air = Air { temp_c: temp, humidity, wind_ms, cloud, low_cloud: 0.0 };
                    assert!(air.surface_c(GROUND, 1.0) >= floor - 0.05, "{air:?}");
                }
            }
        }
    }
}
