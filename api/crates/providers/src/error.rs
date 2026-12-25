use crate::http::TransportError;

/// Which of Open-Meteo's three counters is meant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum LimitScope {
    Minute,
    Hour,
    Day,
}

/// Who refused: Open-Meteo, or our own ledger before the request was sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitedBy {
    Provider,
    OwnBudget,
}

/// Why Open-Meteo answered 400. The raw text is dropped because it can repeat a coordinate
/// (`Latitude must be in range of -90 to 90°. Given: 95.0.`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rejection {
    /// The variable (with its suffix) does not exist in the API.
    UnknownVariable(String),
    /// The model id does not exist in the API.
    UnknownModel(String),
    Other,
}

/// The one error type of this crate. No variant holds a URL, a key or a coordinate.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ProviderError {
    #[error("provider is switched off")]
    SwitchedOff,
    #[error("bad provider configuration: {0}")]
    Config(&'static str),
    #[error("bad request: {0}")]
    BadRequest(&'static str),
    #[error(transparent)]
    Transport(#[from] TransportError),
    #[error("rate limited ({scope:?}, by {by:?}), retry at {retry_at}")]
    RateLimited { scope: LimitScope, by: LimitedBy, retry_at: i64 },
    #[error("request costs {cost} calls, more than the {scope:?} budget of {cap}")]
    TooCostly { cost: f64, scope: LimitScope, cap: f64 },
    #[error("provider rejected the request: {0:?}")]
    Rejected(Rejection),
    #[error("provider answered HTTP {0}")]
    Status(u16),
    #[error("response of {bytes} bytes is over the limit of {limit}")]
    TooLarge { bytes: usize, limit: usize },
    #[error("could not decode the response: {0}")]
    Decode(String),
    #[error("raw WeatherNext 3 value is private until {until}")]
    Embargoed { until: i64 },
    #[error("no value for that time")]
    NoValue,
}
