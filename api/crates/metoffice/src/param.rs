//! Parameters worth storing, with the levels to keep and how to pack them into 16 bits.

use serde::{Deserialize, Serialize};

/// Which of the two spot products a parameter comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Product {
    /// `uk-spot-percentiles`.
    Percentiles,
    /// `uk-spot-probabilities`.
    Probabilities,
}

impl Product {
    /// Folder name inside the bucket. The bucket itself is `met-office-` plus this.
    pub fn folder(self) -> &'static str {
        match self {
            Self::Percentiles => "uk-spot-percentiles",
            Self::Probabilities => "uk-spot-probabilities",
        }
    }

    /// Bucket name.
    pub fn bucket(self) -> String {
        format!("met-office-{}", self.folder())
    }
}

/// `stored = round((value - offset) / scale)`, with `i16::MIN` meaning missing.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[allow(missing_docs)]
pub struct Packing {
    pub scale: f32,
    pub offset: f32,
}

/// The packed value that means "no data".
pub const MISSING: i16 = i16::MIN;

impl Packing {
    /// Packs a value. The flag is true when it had to be clamped to fit.
    pub fn pack(self, value: Option<f32>) -> (i16, bool) {
        let Some(v) = value else { return (MISSING, false) };
        let steps = ((v - self.offset) / self.scale).round();
        if steps.is_nan() {
            return (MISSING, false);
        }
        let max = f32::from(i16::MAX);
        (steps.clamp(-max, max) as i16, steps.abs() > max)
    }

    /// Restores a value.
    pub fn unpack(self, stored: i16) -> Option<f32> {
        (stored != MISSING).then(|| f32::from(stored) * self.scale + self.offset)
    }
}

/// How one parameter is ingested.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spec {
    /// Name in the file, for example `temperature_at_screen_level`.
    pub param: String,
    /// Source product.
    pub product: Product,
    /// Unit the file must declare. A change of unit stops the ingest instead of storing nonsense.
    pub units: String,
    /// Percentiles, or thresholds in file units. Empty for parameters with a single value per site.
    pub levels: Vec<f32>,
    /// Packing into 16 bits.
    pub packing: Packing,
}

/// Percentiles kept for every "honest range" parameter.
pub const PERCENTILES: [f32; 5] = [10.0, 25.0, 50.0, 75.0, 90.0];
/// Thresholds kept for hourly rain, in metres: 0.1, 0.25, 0.5, 1, 2, 4 and 8 mm.
///
/// The files have no 0.2 mm threshold, although rain gauges tip at 0.2 mm.
pub const RAIN_THRESHOLDS: [f32; 7] = [0.0001, 0.00025, 0.0005, 0.001, 0.002, 0.004, 0.008];

const PROBABILITY: Packing = Packing { scale: 1e-4, offset: 0.0 };

/// Settings for the parameters this project uses. `None` for anything else.
pub fn spec(product: Product, param: &str) -> Option<Spec> {
    let build = |units: &str, levels: &[f32], scale: f32, offset: f32| {
        Some(Spec {
            param: param.to_owned(),
            product,
            units: units.to_owned(),
            levels: levels.to_vec(),
            packing: Packing { scale, offset },
        })
    };
    match (product, param) {
        (Product::Percentiles, "temperature_at_screen_level" | "feels_like_temperature") => {
            build("K", &PERCENTILES, 0.01, 273.15)
        }
        (Product::Percentiles, "wind_speed_at_10m" | "wind_gust_at_10m_max-PT01H") => {
            build("m s-1", &PERCENTILES, 0.01, 0.0)
        }
        (
            Product::Percentiles,
            "relative_humidity_at_screen_level" | "cloud_amount_of_total_cloud" | "cloud_amount_of_low_cloud",
        ) => build("1", &PERCENTILES, 1e-4, 0.0),
        (Product::Percentiles, "pressure_at_mean_sea_level") => build("Pa", &PERCENTILES, 1.0, 100_000.0),
        (Product::Percentiles, "vera_visibility_at_screen_level") => build("m", &PERCENTILES, 10.0, 0.0),
        (Product::Percentiles, "uv_index") => build("1", &PERCENTILES, 0.001, 0.0),
        (Product::Percentiles, "wind_direction_at_10m") => build("degrees", &[], 0.1, 0.0),
        (Product::Percentiles, "weather_symbols-PT01H") => build("1", &[], 1.0, 0.0),
        (Product::Probabilities, "precipitation_accumulation-PT01H") => {
            build("m", &RAIN_THRESHOLDS, PROBABILITY.scale, PROBABILITY.offset)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn missing_and_clamped_values() {
        let p = Packing { scale: 0.01, offset: 273.15 };
        assert_eq!(p.pack(None), (MISSING, false));
        assert_eq!(p.pack(Some(f32::NAN)), (MISSING, false));
        assert_eq!(p.pack(Some(1e9)), (i16::MAX, true));
        assert_eq!(p.pack(Some(-1e9)), (-i16::MAX, true));
        assert_eq!(p.unpack(MISSING), None);
    }

    proptest! {
        #[test]
        fn packing_loses_at_most_half_a_step(kelvin in 200f32..330.0) {
            let p = Packing { scale: 0.01, offset: 273.15 };
            let back = p.unpack(p.pack(Some(kelvin)).0).unwrap();
            prop_assert!((back - kelvin).abs() <= 0.0051);
        }
    }
}
