//! The parameters worth storing: which levels to keep, how to pack them, and what no real value exceeds.

use crate::time::{HOUR, UnixTime};
use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;

/// Which of the two spot products a parameter comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Product {
    /// Values at the 5th to 95th percentile.
    Percentiles,
    /// Chances of passing thresholds.
    Probabilities,
}

impl Product {
    /// Folder name inside the bucket.
    pub fn folder(self) -> &'static str {
        match self {
            Self::Percentiles => "uk-spot-percentiles",
            Self::Probabilities => "uk-spot-probabilities",
        }
    }

    /// Bucket name.
    pub fn bucket(self) -> &'static str {
        match self {
            Self::Percentiles => "met-office-uk-spot-percentiles",
            Self::Probabilities => "met-office-uk-spot-probabilities",
        }
    }
}

/// `stored = round((value - offset) / scale)`, with `i16::MIN` meaning missing.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Packing {
    pub scale: f32,
    pub offset: f32,
}

/// The packed value that means "no data".
pub const MISSING: i16 = i16::MIN;

impl Packing {
    /// Packs a value. [`Spec::limits`] keep every accepted value inside 16 bits.
    #[allow(clippy::cast_possible_truncation, reason = "clamped first")]
    pub fn pack(self, value: Option<f32>) -> i16 {
        let steps = value.map(|v| ((v - self.offset) / self.scale).round());
        let max = f32::from(i16::MAX);
        steps.filter(|s| !s.is_nan()).map_or(MISSING, |s| s.clamp(-max, max) as i16)
    }

    /// Restores a value.
    pub fn unpack(self, stored: i16) -> Option<f32> {
        (stored != MISSING).then(|| f32::from(stored) * self.scale + self.offset)
    }
}

/// How one parameter is loaded.
#[derive(Debug, Clone, PartialEq)]
pub struct Spec {
    /// Name in the file, for example `temperature_at_screen_level`.
    pub param: &'static str,
    pub product: Product,
    /// Unit the file must declare. A change of unit stops the load instead of storing nonsense.
    pub units: &'static str,
    /// Percentiles, or thresholds in file units. Empty for parameters with a single value per site.
    pub levels: &'static [f32],
    pub packing: Packing,
    /// A file with a value outside this is refused. Wider than any British record, so only broken data trips it.
    pub limits: RangeInclusive<f32>,
    /// Hours that a value covers. They END at the file's valid time. 0 for a value at that moment.
    pub period_h: u8,
}

/// Five days. Beyond that the hourly files thin out: gusts stop at 121 hours, and rain then covers one hour in
/// three, which would understate the chance of rain.
const HORIZON_H: u8 = 120;

impl Spec {
    /// Every valid time a complete forecast from the clock hour `from` has. The last period ends 120 hours later.
    pub fn valid_times(&self, from: UnixTime) -> impl Iterator<Item = UnixTime> + use<> {
        let first = from.plus(i64::from(self.period_h) * HOUR);
        (0..self.hours()).map(move |i| first.plus(i64::from(i) * HOUR))
    }

    /// How many there are.
    pub fn hours(&self) -> u8 {
        HORIZON_H + 1 - self.period_h.max(1)
    }
}

const PERCENTILES: &[f32] = &[10.0, 25.0, 50.0, 75.0, 90.0];
const MEDIAN: &[f32] = &[50.0];
/// 0.1, 0.25, 0.5, 1, 2, 4, 8 and 12 mm, in metres. No file has 0.2 mm, one tip of a gauge. 8 and 12 answer whether
/// 10 mm could fall in an hour.
const RAIN_1H: &[f32] = &[0.0001, 0.00025, 0.0005, 0.001, 0.002, 0.004, 0.008, 0.012];
/// 0.1, 0.25, 0.5, 1, 2, 8, 16 and 30 mm, in metres.
const RAIN_LONGER: &[f32] = &[0.0001, 0.00025, 0.0005, 0.001, 0.002, 0.008, 0.016, 0.03];
/// Under 0.1 mm of melted water, observers write down a trace, not an amount (WMO-No. 8, chapter 6).
const MEASURABLE_SNOW: &[f32] = &[0.0001];

/// A percentile parameter at one moment.
const fn percentiles(
    param: &'static str,
    units: &'static str,
    scale: f32,
    limits: RangeInclusive<f32>,
) -> Spec {
    let packing = Packing { scale, offset: 0.0 };
    Spec { param, product: Product::Percentiles, units, levels: PERCENTILES, packing, limits, period_h: 0 }
}

/// Chances of more than each threshold, in the hours up to the valid time.
const fn chances(param: &'static str, units: &'static str, levels: &'static [f32], period_h: u8) -> Spec {
    let packing = Packing { scale: 1e-4, offset: 0.0 };
    Spec { param, product: Product::Probabilities, units, levels, packing, limits: 0.0..=1.0, period_h }
}

pub static TEMPERATURE: Spec = Spec {
    packing: Packing { scale: 0.01, offset: 273.15 },
    // -50 to 50 °C. UK records: -27.2 and 40.3.
    ..percentiles("temperature_at_screen_level", "K", 0.01, 223.15..=323.15)
};
pub static FEELS_LIKE: Spec = Spec {
    packing: Packing { scale: 0.01, offset: 273.15 },
    // -80 to 60 °C.
    ..percentiles("feels_like_temperature", "K", 0.01, 193.15..=333.15)
};
pub static WIND: Spec = percentiles("wind_speed_at_10m", "m s-1", 0.01, 0.0..=80.0);
/// The strongest gust measured in the UK is 77 m/s, on Cairn Gorm.
pub static GUST: Spec =
    Spec { period_h: 1, ..percentiles("wind_gust_at_10m_max-PT01H", "m s-1", 0.01, 0.0..=110.0) };
/// One value per site.
pub static WIND_DIRECTION: Spec =
    Spec { levels: &[], ..percentiles("wind_direction_at_10m", "degrees", 0.1, 0.0..=360.0) };
/// Real files reach 1.01 in fog.
pub static HUMIDITY: Spec = percentiles("relative_humidity_at_screen_level", "1", 1e-4, 0.0..=1.1);
pub static CLOUD: Spec = percentiles("cloud_amount_of_total_cloud", "1", 1e-4, 0.0..=1.01);
pub static LOW_CLOUD: Spec = percentiles("cloud_amount_of_low_cloud", "1", 1e-4, 0.0..=1.01);
pub static VISIBILITY: Spec = percentiles("vera_visibility_at_screen_level", "m", 10.0, 0.0..=200_000.0);
/// UK records: 925.6 and 1053.6 hPa.
pub static PRESSURE: Spec = Spec {
    levels: MEDIAN,
    packing: Packing { scale: 1.0, offset: 100_000.0 },
    ..percentiles("pressure_at_mean_sea_level", "Pa", 1.0, 88_000.0..=110_000.0)
};
pub static UV: Spec = Spec { levels: MEDIAN, ..percentiles("uv_index", "1", 0.001, 0.0..=20.0) };
pub static RAIN: Spec = chances("precipitation_accumulation-PT01H", "m", RAIN_1H, 1);
pub static RAIN_3H: Spec = chances("precipitation_accumulation-PT03H", "m", RAIN_LONGER, 3);
pub static RAIN_6H: Spec = chances("precipitation_accumulation-PT06H", "m", RAIN_LONGER, 6);
pub static RAIN_12H: Spec = chances("precipitation_accumulation-PT12H", "m", RAIN_LONGER, 12);
pub static RAIN_24H: Spec = chances("precipitation_accumulation-PT24H", "m", RAIN_LONGER, 24);
pub static SNOW: Spec = chances("snowfall_accumulation-PT01H", "m", MEASURABLE_SNOW, 1);
/// Any flash nearby.
pub static LIGHTNING: Spec = chances("lightning_flash_accumulation_in_vicinity-PT01H", "m-2", &[0.0], 1);

/// Everything that is loaded.
pub static SPECS: [&Spec; 18] = [
    &TEMPERATURE,
    &FEELS_LIKE,
    &WIND,
    &GUST,
    &WIND_DIRECTION,
    &HUMIDITY,
    &CLOUD,
    &LOW_CLOUD,
    &VISIBILITY,
    &PRESSURE,
    &UV,
    &RAIN,
    &RAIN_3H,
    &RAIN_6H,
    &RAIN_12H,
    &RAIN_24H,
    &SNOW,
    &LIGHTNING,
];

/// The settings for a parameter by name. `None` for anything we do not load.
pub fn spec(param: &str) -> Option<&'static Spec> {
    SPECS.into_iter().find(|s| s.param == param)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn missing_values_stay_missing() {
        let p = TEMPERATURE.packing;
        assert_eq!(p.pack(None), MISSING);
        assert_eq!(p.pack(Some(f32::NAN)), MISSING);
        assert_eq!(p.unpack(MISSING), None);
    }

    #[test]
    fn every_accepted_value_fits_in_16_bits() {
        for s in SPECS {
            for v in [*s.limits.start(), *s.limits.end()] {
                let back = s.packing.unpack(s.packing.pack(Some(v))).unwrap();
                assert!((back - v).abs() <= s.packing.scale * 0.51, "{}: {v} came back as {back}", s.param);
            }
        }
    }

    #[test]
    fn nothing_reaches_past_five_days() {
        let from = UnixTime::parse("20261225T1200Z").unwrap();
        for s in SPECS {
            let times: Vec<_> = s.valid_times(from).collect();
            assert_eq!(times.len(), usize::from(s.hours()), "{}", s.param);
            assert_eq!(times[0], from.plus(i64::from(s.period_h) * HOUR), "{}", s.param);
            let last = if s.period_h == 0 { 119 } else { 120 };
            assert_eq!(times.last(), Some(&from.plus(last * HOUR)), "{}", s.param);
        }
    }

    proptest! {
        #[test]
        fn packing_loses_at_most_half_a_step(kelvin in 200f32..330.0) {
            let p = TEMPERATURE.packing;
            let back = p.unpack(p.pack(Some(kelvin))).unwrap();
            prop_assert!((back - kelvin).abs() <= 0.0051);
        }
    }
}
