use serde::{Deserialize, Serialize};

/// A forecasting system. Two outputs of one system (its mean and its members) count once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum System {
    UkmoUk,
    UkmoGlobal,
    EcmwfIfs,
    EcmwfAifs,
    NcepGefs,
    CmcGeps,
    WeatherNext3,
}

/// Model ids accepted by the ensemble host, checked live on 2026-12-25.
///
/// Hourly rain is only truly hourly for `UkmoUkMean`, `WeatherNext3` and the first six days of
/// `UkmoGlobal*`. The others report 3 or 6 hour totals split into equal hours, so take their rain
/// in 6 hour steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Model {
    UkmoUkMean,
    UkmoGlobalMean,
    UkmoGlobalMembers,
    EcmwfIfsMean,
    EcmwfIfsMembers,
    EcmwfAifsMean,
    NcepGefsMean,
    CmcGepsMembers,
    WeatherNext3,
}

impl Model {
    pub const ALL: [Self; 9] = [
        Self::UkmoUkMean,
        Self::UkmoGlobalMean,
        Self::UkmoGlobalMembers,
        Self::EcmwfIfsMean,
        Self::EcmwfIfsMembers,
        Self::EcmwfAifsMean,
        Self::NcepGefsMean,
        Self::CmcGepsMembers,
        Self::WeatherNext3,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::UkmoUkMean => "ukmo_uk_ensemble_mean_2km",
            Self::UkmoGlobalMean => "ukmo_global_ensemble_mean_20km",
            Self::UkmoGlobalMembers => "ukmo_global_ensemble_20km",
            Self::EcmwfIfsMean => "ecmwf_ifs025_ensemble_mean",
            Self::EcmwfIfsMembers => "ecmwf_ifs025_ensemble",
            Self::EcmwfAifsMean => "ecmwf_aifs025_ensemble_mean",
            Self::NcepGefsMean => "ncep_gefs_ensemble_mean_seamless",
            Self::CmcGepsMembers => "gem_global_ensemble",
            Self::WeatherNext3 => "google_weathernext3_ensemble_mean",
        }
    }

    /// The id its run metadata is filed under. "Seamless" ids join two datasets and have no
    /// metadata of their own (404), so GEFS uses its 0.5 degree half, which finishes last.
    pub fn metadata_id(self) -> &'static str {
        match self {
            Self::NcepGefsMean => "ncep_gefs05_ensemble_mean",
            other => other.id(),
        }
    }

    pub fn system(self) -> System {
        match self {
            Self::UkmoUkMean => System::UkmoUk,
            Self::UkmoGlobalMean | Self::UkmoGlobalMembers => System::UkmoGlobal,
            Self::EcmwfIfsMean | Self::EcmwfIfsMembers => System::EcmwfIfs,
            Self::EcmwfAifsMean => System::EcmwfAifs,
            Self::NcepGefsMean => System::NcepGefs,
            Self::CmcGepsMembers => System::CmcGeps,
            Self::WeatherNext3 => System::WeatherNext3,
        }
    }

    /// Columns returned per variable, control run included. Each one is billed.
    pub fn members(self) -> u32 {
        match self {
            Self::EcmwfIfsMembers => 51,
            Self::CmcGepsMembers => 21,
            Self::UkmoGlobalMembers => 18,
            _ => 1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Variable {
    Temperature,
    DewPoint,
    RelativeHumidity,
    Precipitation,
    Snowfall,
    CloudCover,
    CloudCoverLow,
    CloudCoverMid,
    CloudCoverHigh,
    WindSpeed,
    WindDirection,
    WindGust,
    PressureMsl,
    ShortwaveRadiation,
    Visibility,
    UvIndex,
    UvIndexClearSky,
}

impl Variable {
    pub const ALL: [Self; 17] = [
        Self::Temperature,
        Self::DewPoint,
        Self::RelativeHumidity,
        Self::Precipitation,
        Self::Snowfall,
        Self::CloudCover,
        Self::CloudCoverLow,
        Self::CloudCoverMid,
        Self::CloudCoverHigh,
        Self::WindSpeed,
        Self::WindDirection,
        Self::WindGust,
        Self::PressureMsl,
        Self::ShortwaveRadiation,
        Self::Visibility,
        Self::UvIndex,
        Self::UvIndexClearSky,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Temperature => "temperature_2m",
            Self::DewPoint => "dew_point_2m",
            Self::RelativeHumidity => "relative_humidity_2m",
            Self::Precipitation => "precipitation",
            Self::Snowfall => "snowfall",
            Self::CloudCover => "cloud_cover",
            Self::CloudCoverLow => "cloud_cover_low",
            Self::CloudCoverMid => "cloud_cover_mid",
            Self::CloudCoverHigh => "cloud_cover_high",
            Self::WindSpeed => "wind_speed_10m",
            Self::WindDirection => "wind_direction_10m",
            Self::WindGust => "wind_gusts_10m",
            Self::PressureMsl => "pressure_msl",
            Self::ShortwaveRadiation => "shortwave_radiation",
            Self::Visibility => "visibility",
            Self::UvIndex => "uv_index",
            Self::UvIndexClearSky => "uv_index_clear_sky",
        }
    }

    /// The unit the API reports for this variable under our fixed request options.
    pub fn unit(self, stat: Stat) -> &'static str {
        match self {
            Self::Temperature | Self::DewPoint if stat == Stat::Spread => "K",
            Self::Temperature | Self::DewPoint => "°C",
            Self::RelativeHumidity
            | Self::CloudCover
            | Self::CloudCoverLow
            | Self::CloudCoverMid
            | Self::CloudCoverHigh => "%",
            Self::Precipitation => "mm",
            Self::Snowfall => "cm",
            Self::WindSpeed | Self::WindGust => "m/s",
            Self::WindDirection => "°",
            Self::PressureMsl => "hPa",
            Self::ShortwaveRadiation => "W/m²",
            Self::Visibility => "m",
            Self::UvIndex | Self::UvIndexClearSky => "",
        }
    }
}

/// What a column holds for one variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Stat {
    /// The unsuffixed column: the mean of a mean model, or member 0 (control) of a member model.
    Main,
    Spread,
    P10,
    P25,
    P50,
    P75,
    P90,
    /// `_member01` and up. Never requested, only returned.
    Member(u8),
}

impl Stat {
    pub const PERCENTILES: [Self; 5] = [Self::P10, Self::P25, Self::P50, Self::P75, Self::P90];

    fn suffix(self) -> Option<&'static str> {
        match self {
            Self::Spread => Some("_spread"),
            Self::P10 => Some("_p10"),
            Self::P25 => Some("_p25"),
            Self::P50 => Some("_p50"),
            Self::P75 => Some("_p75"),
            Self::P90 => Some("_p90"),
            Self::Main | Self::Member(_) => None,
        }
    }
}

/// One requested column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Column {
    pub variable: Variable,
    pub stat: Stat,
}

impl Column {
    pub const fn new(variable: Variable, stat: Stat) -> Self {
        Self { variable, stat }
    }

    pub const fn main(variable: Variable) -> Self {
        Self::new(variable, Stat::Main)
    }

    pub fn id(self) -> String {
        format!("{}{}", self.variable.id(), self.stat.suffix().unwrap_or_default())
    }

    /// Reads a response column name without its model suffix, such as `precipitation_member07`.
    pub(crate) fn parse(name: &str) -> Option<Self> {
        if let Some((variable, number)) = name.rsplit_once("_member") {
            let variable = Variable::ALL.into_iter().find(|v| v.id() == variable)?;
            return Some(Self::new(variable, Stat::Member(number.parse().ok()?)));
        }
        let stats = [Stat::Spread, Stat::P10, Stat::P25, Stat::P50, Stat::P75, Stat::P90];
        let (base, stat) = stats
            .into_iter()
            .find_map(|s| Some((name.strip_suffix(s.suffix()?)?, s)))
            .unwrap_or((name, Stat::Main));
        let variable = Variable::ALL.into_iter().find(|v| v.id() == base)?;
        Some(Self::new(variable, stat))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_column_name_round_trips() {
        for variable in Variable::ALL {
            for stat in [Stat::Main, Stat::Spread, Stat::P10, Stat::P25, Stat::P50, Stat::P75, Stat::P90] {
                let c = Column::new(variable, stat);
                assert_eq!(Column::parse(&c.id()), Some(c));
            }
        }
        assert_eq!(
            Column::parse("precipitation_member07"),
            Some(Column::new(Variable::Precipitation, Stat::Member(7)))
        );
        assert_eq!(Column::parse("temperature_2m_p05"), None);
        assert_eq!(Column::parse("precipitation_member"), None);
        assert_eq!(Column::parse("precipitation_member999"), None);
    }

    #[test]
    fn no_model_id_is_the_tail_of_another() {
        for a in Model::ALL {
            for b in Model::ALL {
                assert!(a == b || !a.id().ends_with(b.id()), "{} / {}", a.id(), b.id());
            }
        }
    }
}
