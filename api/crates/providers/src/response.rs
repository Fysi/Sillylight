use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::ProviderError;
use crate::model::{Column, Model, Stat, Variable};
use crate::query::{EnsembleQuery, TimeStep};
use crate::wind::{average_speed, speed_is_of_mean_arrow};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SeriesKey {
    pub model: Model,
    pub column: Column,
}

/// One cell's answer. A series is present only if it holds at least one value.
#[derive(Clone, PartialEq)]
pub struct Forecast {
    times: Vec<i64>,
    step_secs: i64,
    series: BTreeMap<SeriesKey, Vec<Option<f64>>>,
}

impl core::fmt::Debug for Forecast {
    /// Shape only. The values may include WeatherNext 3's.
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "Forecast({} series x {} times)", self.series.len(), self.times.len())
    }
}

impl Forecast {
    pub fn times(&self) -> &[i64] {
        &self.times
    }

    pub fn step_secs(&self) -> i64 {
        self.step_secs
    }

    fn index_of(&self, time: i64) -> Option<usize> {
        self.times.binary_search(&time).ok()
    }

    /// WeatherNext 3 is not available here; build a [`crate::Wn3Forecast`] for it.
    pub fn value(&self, model: Model, variable: Variable, stat: Stat, time: i64) -> Option<f64> {
        if model == Model::WeatherNext3 {
            return None;
        }
        self.any_value(SeriesKey { model, column: Column::new(variable, stat) }, time)
    }

    /// Every member's value at `time`, control first. Members without a value are left out.
    pub fn members(&self, model: Model, variable: Variable, time: i64) -> Vec<f64> {
        let Some(i) = self.index_of(time) else { return Vec::new() };
        if model == Model::WeatherNext3 {
            return Vec::new();
        }
        self.series
            .iter()
            .filter(|(k, _)| {
                k.model == model
                    && k.column.variable == variable
                    && matches!(k.column.stat, Stat::Main | Stat::Member(_))
            })
            .filter_map(|(_, v)| v.get(i).copied().flatten())
            .collect()
    }

    /// Average wind speed in m/s, corrected for models that report the speed of the mean arrow.
    /// Those need the spread column; without it there is no honest value.
    pub fn mean_wind_speed(&self, model: Model, time: i64) -> Option<f64> {
        let speed = self.value(model, Variable::WindSpeed, Stat::Main, time)?;
        if speed_is_of_mean_arrow(model) {
            average_speed(speed, self.value(model, Variable::WindSpeed, Stat::Spread, time)?)
        } else {
            Some(speed)
        }
    }

    pub(crate) fn any_value(&self, key: SeriesKey, time: i64) -> Option<f64> {
        self.series.get(&key)?.get(self.index_of(time)?).copied().flatten()
    }

    pub(crate) fn into_parts(self) -> (Vec<i64>, BTreeMap<SeriesKey, Vec<Option<f64>>>) {
        (self.times, self.series)
    }
}

pub(crate) fn decode_error(e: &serde_json::Error) -> ProviderError {
    // The position only: serde's own text can quote the input.
    ProviderError::Decode(format!("invalid JSON shape at line {} column {}", e.line(), e.column()))
}

fn bad(what: &str) -> ProviderError {
    ProviderError::Decode(what.to_owned())
}

/// Decodes `/v1/ensemble`. One cell comes back as an object and several as an array.
pub fn parse_ensemble(query: &EnsembleQuery, body: &[u8]) -> Result<Vec<Forecast>, ProviderError> {
    // Not a serde untagged enum: that would hold the whole body in memory twice.
    let many = body.iter().find(|b| !b.is_ascii_whitespace()) == Some(&b'[');
    let raw: Vec<RawForecast> = if many {
        serde_json::from_slice(body).map_err(|e| decode_error(&e))?
    } else {
        vec![serde_json::from_slice(body).map_err(|e| decode_error(&e))?]
    };
    if raw.len() != query.cells().len() {
        return Err(bad("wrong number of cells"));
    }
    raw.into_iter().map(|r| build(query, r)).collect()
}

#[derive(Deserialize)]
struct RawForecast {
    // Latitude, longitude and elevation are ignored. `elevation` is absent when the request sends
    // `elevation=nan`, and no mean model we use corrects for height anyway.
    hourly_units: BTreeMap<String, String>,
    hourly: BTreeMap<String, Vec<Option<f64>>>,
}

fn build(query: &EnsembleQuery, mut raw: RawForecast) -> Result<Forecast, ProviderError> {
    if raw.hourly_units.get("time").map(String::as_str) != Some("unixtime") {
        return Err(bad("times are not unix seconds"));
    }
    let times: Vec<i64> = raw
        .hourly
        .remove("time")
        .ok_or_else(|| bad("no time column"))?
        .into_iter()
        .map(|t| t.filter(|t| t.fract() == 0.0 && t.abs() < 1e11).map(|t| t as i64))
        .collect::<Option<_>>()
        .ok_or_else(|| bad("a time is missing or not whole"))?;
    let step_secs = match query.step() {
        TimeStep::Hourly => 3_600,
        TimeStep::SixHourly => 21_600,
    };
    if times.is_empty() || !times.iter().zip(times.iter().skip(1)).all(|(a, b)| b - a == step_secs) {
        return Err(bad("time steps are not the ones requested"));
    }

    let mut series = BTreeMap::new();
    for (name, values) in raw.hourly {
        let key = series_key(query, &name).ok_or_else(|| bad("unexpected column"))?;
        if values.len() != times.len() {
            return Err(bad("a column has the wrong length"));
        }
        // An unsupported variable comes back as 200 with nulls and the unit "undefined".
        if values.iter().all(Option::is_none) {
            continue;
        }
        let unit = raw.hourly_units.get(&name).map(String::as_str);
        if unit != Some(key.column.variable.unit(key.column.stat)) {
            return Err(bad("a column has an unexpected unit"));
        }
        series.insert(key, values);
    }
    Ok(Forecast { times, step_secs, series })
}

/// With several models every column ends in `_<model id>`, after any `_member01`. With one model
/// there is no suffix.
fn series_key(query: &EnsembleQuery, name: &str) -> Option<SeriesKey> {
    let (model, column) = match query.models() {
        [only] => (*only, Column::parse(name)?),
        many => many.iter().find_map(|m| {
            let base = name.strip_suffix(m.id())?.strip_suffix('_')?;
            Some((*m, Column::parse(base)?))
        })?,
    };
    let wanted = match column.stat {
        Stat::Member(n) => u32::from(n) < model.members() && n > 0,
        _ => query.columns().contains(&column),
    };
    wanted.then_some(SeriesKey { model, column })
}
