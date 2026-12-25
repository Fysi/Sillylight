use core::fmt::Write as _;

use crate::client::Endpoint;
use crate::error::ProviderError;
use crate::grid::GridCell;
use crate::http::HttpRequest;
use crate::model::{Column, Model, Stat};

const MAX_DAYS: u8 = 16;
const MAX_CELLS: usize = 50;
/// Days above this raise the price in proportion. Fewer days are not cheaper.
const DAYS_IN_BASE_PRICE: f64 = 14.0;
/// Columns above this raise the price in proportion.
const COLUMNS_IN_BASE_PRICE: f64 = 10.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeStep {
    Hourly,
    /// Rain is the total of the six hours ending at the timestamp. Everything else is a snapshot.
    SixHourly,
}

/// A checked request to `/v1/ensemble`. Units are fixed: Celsius, mm, m/s, unix time, GMT.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnsembleQuery {
    models: Vec<Model>,
    columns: Vec<Column>,
    cells: Vec<GridCell>,
    days: u8,
    step: TimeStep,
}

impl EnsembleQuery {
    pub fn new(
        models: Vec<Model>,
        columns: Vec<Column>,
        cells: Vec<GridCell>,
        days: u8,
        step: TimeStep,
    ) -> Result<Self, ProviderError> {
        if models.is_empty() || columns.is_empty() || cells.is_empty() {
            return Err(ProviderError::BadRequest("needs a model, a column and a cell"));
        }
        if has_duplicates(&models) || has_duplicates(&columns) {
            return Err(ProviderError::BadRequest("a model or column is listed twice"));
        }
        if cells.len() > MAX_CELLS {
            return Err(ProviderError::BadRequest("too many cells for one request"));
        }
        if !(1..=MAX_DAYS).contains(&days) {
            return Err(ProviderError::BadRequest("days must be 1 to 16"));
        }
        if columns.iter().any(|c| matches!(c.stat, Stat::Member(_))) {
            return Err(ProviderError::BadRequest("members cannot be requested one by one"));
        }
        Ok(Self { models, columns, cells, days, step })
    }

    pub fn models(&self) -> &[Model] {
        &self.models
    }

    pub fn columns(&self) -> &[Column] {
        &self.columns
    }

    pub fn cells(&self) -> &[GridCell] {
        &self.cells
    }

    pub fn step(&self) -> TimeStep {
        self.step
    }

    /// The price Open-Meteo reports in `X-RateLimit-Cost`. Matched every one of the recorded
    /// responses; see `tests/recorded.rs`.
    pub fn cost(&self) -> f64 {
        let series: u32 = self.models.iter().map(|m| m.members()).sum();
        let columns = self.columns.len() as f64 * f64::from(series) / COLUMNS_IN_BASE_PRICE;
        let days = (f64::from(self.days) / DAYS_IN_BASE_PRICE).max(1.0);
        (columns * days).max(1.0) * self.cells.len() as f64
    }

    pub fn request(&self, endpoint: &Endpoint) -> HttpRequest {
        let join = |items: Vec<String>| items.join(",");
        let mut url = format!(
            "https://{}/v1/ensemble?latitude={}&longitude={}&models={}&hourly={}&forecast_days={}",
            endpoint.host(),
            join(self.cells.iter().map(|c| format!("{:.2}", c.latitude())).collect()),
            join(self.cells.iter().map(|c| format!("{:.2}", c.longitude())).collect()),
            join(self.models.iter().map(|m| m.id().to_owned()).collect()),
            join(self.columns.iter().map(|c| c.id()).collect()),
            self.days,
        );
        url.push_str("&timeformat=unixtime&timezone=GMT&wind_speed_unit=ms");
        if self.step == TimeStep::SixHourly {
            url.push_str("&temporal_resolution=hourly_6");
        }
        if let Some(key) = endpoint.api_key() {
            // Writing to a String cannot fail.
            let _ = write!(url, "&apikey={}", key.reveal());
        }
        HttpRequest::get(url)
    }
}

fn has_duplicates<T: PartialEq>(items: &[T]) -> bool {
    items.iter().enumerate().any(|(i, a)| items.iter().skip(i + 1).any(|b| a == b))
}
