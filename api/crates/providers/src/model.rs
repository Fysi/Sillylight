//! The forecasting models we ask Open-Meteo for, and the columns they come in.

use crate::credits;
use serde::{Deserialize, Serialize};
use sl_core::LicenceClass;

/// Ids checked against the live service on 25 December 2026.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) enum Model {
    IfsMean,
    IfsMembers,
    AifsMean,
    AifsMembers,
    GefsMean,
    GefsMembers,
    WeatherNext,
    /// The Met Office's 2 km ensemble. Only for the stand-in forecast, as is [`Model::UkGlobalMembers`].
    UkMean,
    UkGlobalMembers,
}

impl Model {
    pub const fn id(self) -> &'static str {
        match self {
            Self::IfsMean => "ecmwf_ifs025_ensemble_mean",
            Self::IfsMembers => "ecmwf_ifs025_ensemble",
            Self::AifsMean => "ecmwf_aifs025_ensemble_mean",
            Self::AifsMembers => "ecmwf_aifs025_ensemble",
            Self::GefsMean => "ncep_gefs_ensemble_mean_seamless",
            Self::GefsMembers => "ncep_gefs_seamless",
            Self::WeatherNext => "google_weathernext3_ensemble_mean",
            Self::UkMean => "ukmo_uk_ensemble_mean_2km",
            Self::UkGlobalMembers => "ukmo_global_ensemble_20km",
        }
    }

    /// The id its run metadata is filed under. The "seamless" ids join two datasets and have none of their own
    /// (404), so GEFS uses its 0.5 degree half, which finishes last.
    pub const fn metadata_id(self) -> &'static str {
        match self {
            Self::GefsMean => "ncep_gefs05_ensemble_mean",
            Self::GefsMembers => "ncep_gefs05",
            other => other.id(),
        }
    }

    /// Columns that come back for each one we ask for, the control run included. Each is charged for.
    pub const fn members(self) -> u8 {
        match self {
            Self::IfsMembers | Self::AifsMembers => 51,
            Self::GefsMembers => 31,
            Self::UkGlobalMembers => 18,
            _ => 1,
        }
    }

    pub fn licence(self) -> LicenceClass {
        credits::source_of(self).class
    }
}

/// One quantity as the API names it. Without a suffix it is the mean, or a member's own value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Column {
    Temperature,
    TemperatureSpread,
    TemperatureP10,
    TemperatureP90,
    Rain,
    RainP10,
    RainP25,
    RainP50,
    RainP75,
    RainP90,
    Wind,
    WindSpread,
    Gust,
    GustSpread,
    WindFrom,
    Humidity,
    HumiditySpread,
    Cloud,
    CloudSpread,
    LowCloud,
    LowCloudSpread,
    Visibility,
    VisibilitySpread,
    Pressure,
    Sunshine,
}

/// How a column must arrive.
pub(crate) struct Shape {
    pub name: &'static str,
    /// The unit under the options we send.
    pub unit: &'static str,
    /// Wider than any real weather. A value outside means that something is broken.
    pub range: (f64, f64),
}

impl Column {
    pub const RAIN_PERCENTILES: [Self; 5] =
        [Self::RainP10, Self::RainP25, Self::RainP50, Self::RainP75, Self::RainP90];

    #[rustfmt::skip]
    pub const fn shape(self) -> Shape {
        const DEGREES: (f64, f64) = (-90.0, 60.0);
        const PERCENT: (f64, f64) = (0.0, 100.0);
        const METRES: (f64, f64) = (0.0, 1e6);
        // The ECMWF members hold a few values just below zero, a side effect of how they are packed. The lowest seen
        // is -0.6. The limit only has to keep out numbers that stand for "missing", such as -999.
        const MILLIMETRES: (f64, f64) = (-20.0, 1000.0);
        const SPEED: (f64, f64) = (0.0, 150.0);
        let (name, unit, range) = match self {
            Self::Temperature => ("temperature_2m", "°C", DEGREES),
            Self::TemperatureSpread => ("temperature_2m_spread", "K", (0.0, 50.0)),
            Self::TemperatureP10 => ("temperature_2m_p10", "°C", DEGREES),
            Self::TemperatureP90 => ("temperature_2m_p90", "°C", DEGREES),
            Self::Rain => ("precipitation", "mm", MILLIMETRES),
            Self::RainP10 => ("precipitation_p10", "mm", MILLIMETRES),
            Self::RainP25 => ("precipitation_p25", "mm", MILLIMETRES),
            Self::RainP50 => ("precipitation_p50", "mm", MILLIMETRES),
            Self::RainP75 => ("precipitation_p75", "mm", MILLIMETRES),
            Self::RainP90 => ("precipitation_p90", "mm", MILLIMETRES),
            Self::Wind => ("wind_speed_10m", "m/s", SPEED),
            Self::WindSpread => ("wind_speed_10m_spread", "m/s", SPEED),
            Self::Gust => ("wind_gusts_10m", "m/s", SPEED),
            Self::GustSpread => ("wind_gusts_10m_spread", "m/s", SPEED),
            Self::WindFrom => ("wind_direction_10m", "°", (0.0, 360.0)),
            Self::Humidity => ("relative_humidity_2m", "%", PERCENT),
            Self::HumiditySpread => ("relative_humidity_2m_spread", "%", PERCENT),
            Self::Cloud => ("cloud_cover", "%", PERCENT),
            Self::CloudSpread => ("cloud_cover_spread", "%", PERCENT),
            Self::LowCloud => ("cloud_cover_low", "%", PERCENT),
            Self::LowCloudSpread => ("cloud_cover_low_spread", "%", PERCENT),
            Self::Visibility => ("visibility", "m", METRES),
            Self::VisibilitySpread => ("visibility_spread", "m", METRES),
            Self::Pressure => ("pressure_msl", "hPa", (850.0, 1100.0)),
            Self::Sunshine => ("shortwave_radiation", "W/m²", (0.0, 1500.0)),
        };
        Shape { name, unit, range }
    }
}
