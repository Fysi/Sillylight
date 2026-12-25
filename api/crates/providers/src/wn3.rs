use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::blend::Quantity;
use crate::chance::{Quantiles, RainAmount};
use crate::client::OpenMeteoClient;
use crate::error::{ProviderError, Rejection};
use crate::grid::GridCell;
use crate::http::HttpClient;
use crate::limits::Throttle;
use crate::meta::RunMeta;
use crate::model::{Column, Model, Stat, Variable};
use crate::query::EnsembleQuery;
use crate::requests::{Wn3Detail, wn3_query};
use crate::response::Forecast;
use crate::switch::Wn3Mode;

/// Google's data becomes CC BY 4.0 one hour after the time it relates to.
pub const WN3_EMBARGO_SECS: i64 = 3_600;

/// Stored beside every private row, so that a purge can find them all.
pub const WN3_PROVIDER_TAG: &str = "google-weathernext3";

const HOUR: i64 = 3_600;

/// True when a raw WeatherNext 3 value for `valid_time` may be shown publicly.
pub fn wn3_raw_publishable(valid_time: i64, now: i64) -> bool {
    valid_time.checked_add(WN3_EMBARGO_SECS).is_some_and(|until| until <= now)
}

/// One WeatherNext 3 number. The number itself is out of reach: it is not serialisable, `Debug`
/// hides it, and the field is private.
///
/// ```compile_fail
/// fn leak(v: &sl_providers::Wn3Value) -> String { serde_json::to_string(v).unwrap() }
/// ```
/// ```compile_fail
/// fn leak(v: &sl_providers::Wn3Value) -> f64 { v.value }
/// ```
/// ```compile_fail
/// fn leak(v: &sl_providers::Wn3Value) -> f64 { v.raw() }
/// ```
/// ```compile_fail
/// fn leak(v: &sl_providers::Wn3Forecast) -> String { serde_json::to_string(v).unwrap() }
/// ```
#[derive(Clone, PartialEq)]
pub struct Wn3Value {
    quantity: Quantity,
    valid_time: i64,
    value: f64,
}

impl core::fmt::Debug for Wn3Value {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "Wn3Value({:?} at {}, <private>)", self.quantity, self.valid_time)
    }
}

/// A raw WeatherNext 3 value that is old enough to show.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReceiptValue {
    pub quantity: Quantity,
    pub valid_time: i64,
    pub value: f64,
    pub credit: &'static str,
}

impl Wn3Value {
    pub(crate) fn raw(&self) -> f64 {
        self.value
    }

    pub(crate) fn is_for(&self, quantity: Quantity, valid_time: i64) -> bool {
        self.quantity == quantity && self.valid_time == valid_time
    }

    /// The raw value, once its hour is over by [`WN3_EMBARGO_SECS`]. For receipts and scoring.
    pub fn release(&self, now: i64) -> Result<ReceiptValue, ProviderError> {
        if !wn3_raw_publishable(self.valid_time, now) {
            return Err(ProviderError::Embargoed { until: self.valid_time.saturating_add(WN3_EMBARGO_SECS) });
        }
        Ok(ReceiptValue {
            quantity: self.quantity,
            valid_time: self.valid_time,
            value: self.value,
            credit: "WeatherNext 3, Google, CC BY 4.0",
        })
    }

    #[cfg(test)]
    pub(crate) fn for_test(quantity: Quantity, valid_time: i64, value: f64) -> Self {
        Self { quantity, valid_time, value }
    }
}

/// One cell of one WeatherNext 3 run. Hourly, up to 15 days.
#[derive(Clone, PartialEq)]
pub struct Wn3Forecast {
    cell: GridCell,
    run_at: i64,
    times: Vec<i64>,
    columns: BTreeMap<Column, Vec<Option<f64>>>,
}

impl core::fmt::Debug for Wn3Forecast {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "Wn3Forecast(run {}, {} hours, <private>)", self.run_at, self.times.len())
    }
}

/// The shape kept in private storage.
#[derive(Serialize, Deserialize)]
struct Stored {
    provider: String,
    cell: GridCell,
    run_at: i64,
    first_time: i64,
    columns: Vec<(Column, Vec<Option<f64>>)>,
}

impl Wn3Forecast {
    /// Fetches the run described by `run`, one result per cell. If Open-Meteo stops knowing a
    /// percentile column, asks once more for the plain columns only.
    pub async fn fetch<H: HttpClient>(
        mode: Wn3Mode,
        client: &OpenMeteoClient<H>,
        cells: Vec<GridCell>,
        run: &RunMeta,
        throttle: &mut Throttle,
        now: i64,
    ) -> Result<Vec<Self>, ProviderError> {
        if !mode.may_fetch() {
            return Err(ProviderError::SwitchedOff);
        }
        let mut query = wn3_query(cells.clone(), Wn3Detail::Full)?;
        let mut answer = client.ensemble(&query, throttle, now).await;
        if let Err(ProviderError::Rejected(Rejection::UnknownVariable(name))) = &answer
            && name.rsplit_once("_p").is_some_and(|(_, level)| level.parse::<u8>().is_ok())
        {
            query = wn3_query(cells, Wn3Detail::PlainOnly)?;
            answer = client.ensemble(&query, throttle, now).await;
        }
        let forecasts = answer?;
        Ok(Self::from_forecasts(&query, forecasts, run.run_at))
    }

    fn from_forecasts(query: &EnsembleQuery, forecasts: Vec<Forecast>, run_at: i64) -> Vec<Self> {
        query
            .cells()
            .iter()
            .zip(forecasts)
            .map(|(cell, forecast)| {
                let (times, series) = forecast.into_parts();
                let columns = series
                    .into_iter()
                    .filter(|(key, _)| key.model == Model::WeatherNext3)
                    .map(|(key, values)| (key.column, values))
                    .collect();
                Self { cell: *cell, run_at, times, columns }
            })
            .collect()
    }

    pub fn cell(&self) -> GridCell {
        self.cell
    }

    pub fn run_at(&self) -> i64 {
        self.run_at
    }

    pub fn times(&self) -> &[i64] {
        &self.times
    }

    /// A value for one hour. For rain use [`Self::rain_chance`].
    pub fn value(&self, quantity: Quantity, valid_time: i64) -> Option<Wn3Value> {
        let column = match quantity {
            Quantity::Temperature => Column::main(Variable::Temperature),
            Quantity::TemperatureLow => Column::new(Variable::Temperature, Stat::P10),
            Quantity::TemperatureHigh => Column::new(Variable::Temperature, Stat::P90),
            Quantity::DewPoint => Column::main(Variable::DewPoint),
            Quantity::WindSpeed => Column::main(Variable::WindSpeed),
            Quantity::WindDirection => Column::main(Variable::WindDirection),
            Quantity::CloudCover => Column::main(Variable::CloudCover),
            Quantity::PressureMsl => Column::main(Variable::PressureMsl),
            Quantity::ShortwaveRadiation => Column::main(Variable::ShortwaveRadiation),
            Quantity::RainChance => return None,
        };
        let value = self.number(column, valid_time)?;
        Some(Wn3Value { quantity, valid_time, value })
    }

    /// Chance of at least `amount` in the `hours` ending at `window_end`. Rain at an hour is the
    /// total of the hour before it.
    pub fn rain_chance(&self, window_end: i64, hours: u8, amount: RainAmount) -> Option<Wn3Value> {
        let levels: Vec<Quantiles> = (0..i64::from(hours))
            .map(|back| self.rain_quantiles(window_end.checked_sub(back.checked_mul(HOUR)?)?))
            .collect::<Option<_>>()?;
        let value = Quantiles::total(&levels)?.chance_at_least(amount);
        Some(Wn3Value { quantity: Quantity::RainChance, valid_time: window_end, value })
    }

    fn rain_quantiles(&self, time: i64) -> Option<Quantiles> {
        Quantiles::new(Stat::PERCENTILES.map(|p| self.number(Column::new(Variable::Precipitation, p), time)))
    }

    fn number(&self, column: Column, time: i64) -> Option<f64> {
        let i = self.times.binary_search(&time).ok()?;
        self.columns.get(&column)?.get(i).copied().flatten()
    }

    /// For our own private storage only. Never put these bytes in a response.
    pub fn to_private_bytes(&self) -> Result<Vec<u8>, ProviderError> {
        let stored = Stored {
            provider: WN3_PROVIDER_TAG.to_owned(),
            cell: self.cell,
            run_at: self.run_at,
            first_time: self.times.first().copied().ok_or(ProviderError::NoValue)?,
            columns: self.columns.iter().map(|(c, v)| (*c, v.clone())).collect(),
        };
        serde_json::to_vec(&stored).map_err(|e| crate::response::decode_error(&e))
    }

    pub fn from_private_bytes(bytes: &[u8]) -> Result<Self, ProviderError> {
        let stored: Stored = serde_json::from_slice(bytes).map_err(|e| crate::response::decode_error(&e))?;
        if stored.provider != WN3_PROVIDER_TAG {
            return Err(ProviderError::Decode("row belongs to another provider".to_owned()));
        }
        let length = stored.columns.first().map_or(0, |(_, v)| v.len());
        if stored.columns.iter().any(|(_, v)| v.len() != length) {
            return Err(ProviderError::Decode("stored columns differ in length".to_owned()));
        }
        let times = (0..length as i64)
            .map(|i| stored.first_time.checked_add(i.checked_mul(HOUR)?))
            .collect::<Option<_>>()
            .ok_or_else(|| ProviderError::Decode("stored time out of range".to_owned()))?;
        Ok(Self {
            cell: stored.cell,
            run_at: stored.run_at,
            times,
            columns: stored.columns.into_iter().collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn embargo_lifts_at_exactly_one_hour() {
        let t = 1_798_192_800;
        assert!(!wn3_raw_publishable(t, t + 3_599));
        assert!(wn3_raw_publishable(t, t + 3_600));
        assert!(!wn3_raw_publishable(i64::MAX, i64::MAX));
    }

    proptest! {
        #[test]
        fn nothing_leaves_before_its_hour_is_over(valid in 0i64..4_000_000_000, wait in -1_000_000i64..1_000_000, v in -50.0f64..50.0) {
            let value = Wn3Value::for_test(Quantity::Temperature, valid, v);
            match value.release(valid + wait) {
                Ok(r) => { prop_assert!(wait >= 3_600); prop_assert_eq!(r.value, v); }
                Err(e) => { prop_assert!(wait < 3_600); prop_assert_eq!(e, ProviderError::Embargoed { until: valid + 3_600 }); }
            }
        }

        #[test]
        fn logs_never_hold_the_number(v in 1000.0f64..9999.0) {
            let shown = format!("{:?}", Wn3Value::for_test(Quantity::PressureMsl, 0, v));
            prop_assert_eq!(shown, "Wn3Value(PressureMsl at 0, <private>)");
        }
    }
}
