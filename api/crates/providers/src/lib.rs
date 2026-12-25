//! Global weather sources: Open-Meteo's ensemble host and Google WeatherNext 3 through it.
//!
//! Rules this crate enforces in types, not only in comments:
//! * No clock. Every function that needs the time takes `now` as unix seconds.
//! * WeatherNext 3 numbers live in [`Wn3Value`], which cannot be printed, serialised or read
//!   outside this crate. They leave through [`BlendPolicy::blend`] (rounded, mixed with at least
//!   two other models) or [`Wn3Forecast::receipt_value`] (an hour after the time they describe).
//! * The API key and the coordinates never reach an error message or a `Debug` string.

mod blend;
mod chance;
mod client;
mod error;
mod grid;
mod http;
mod limits;
mod meta;
mod model;
mod others;
mod query;
mod requests;
mod response;
mod switch;
mod wind;
mod wn3;

pub use blend::{
    BlendPolicy, Blended, MAX_WN3_SHARE, MIN_OTHER_SYSTEMS, OtherValue, PublicValue, Quantity, When,
};
pub use chance::{Quantiles, RainAmount, TAIL_CHANCE, members_chance};
pub use client::{ApiKey, Endpoint, FREE_ENSEMBLE_HOST, MAX_BODY_BYTES, OpenMeteoClient};
pub use error::{LimitScope, LimitedBy, ProviderError, Rejection};
pub use grid::{GridCell, GridSize};
pub use http::{HttpClient, HttpRequest, HttpResponse, TransportError};
pub use limits::{Caps, RateHeaders, Throttle};
pub use meta::{RunMeta, SETTLE_SECS};
pub use model::{Column, Model, Stat, System, Variable};
pub use others::others_at;
pub use query::{EnsembleQuery, TimeStep};
pub use requests::{JobKind, Wn3Detail, cells_supported, daily_cost_per_cell, plan};
pub use response::{Forecast, SeriesKey, parse_ensemble};
pub use switch::Wn3Mode;
pub use wn3::{ReceiptValue, WN3_EMBARGO_SECS, WN3_PROVIDER_TAG, Wn3Forecast, Wn3Value, wn3_raw_publishable};
