//! Fetching for handlers and jobs, with one part failing at a time.

use crate::{App, dto::Asked};
use sl_core::{Cell, Error, Mood, NearForecast, Region, Result, UnixTime, Warnings};
use sl_engine::voice;

/// Something the response can do without. The failure is counted and the response says what is missing.
pub(crate) fn optional<T>(app: &App, what: &'static str, outcome: Result<T>) -> Option<T> {
    outcome.map_err(|error| app.ports.telemetry.fault(what, &error)).ok()
}

/// The region's own forecast, or a raw model, marked uncalibrated, when that is missing or too old.
pub(crate) async fn near_forecast(
    app: &App,
    region: &dyn Region,
    cell: Cell,
    now: UnixTime,
) -> Result<NearForecast> {
    let error = match region.forecast(&app.ports, cell, now).await {
        Ok(near) => return Ok(near),
        Err(error) => error,
    };
    app.ports.telemetry.fault("forecast", &error);
    let raw = app.outlook.near(&app.ports, cell, now).await;
    // The first error says more, because the raw model is only the stand-in. But it cannot say how soon there will be one.
    let error = match raw {
        Err(Error::Busy { retry_after_secs }) => Error::Busy { retry_after_secs },
        _ => error,
    };
    optional(app, "forecast.raw", raw).ok_or(error)
}

/// How a screen should speak when its own content has no need of the forecast or the warnings.
pub(crate) async fn mood_at(app: &App, asked: &Asked<'_>) -> Mood {
    let near = near_forecast(app, asked.region, asked.cell, asked.now).await.ok();
    let warnings: Warnings = asked.region.warnings(&app.ports, asked.cell, asked.now).await;
    voice::mood(asked.scene(), near.as_ref(), &warnings, asked.plain)
}
