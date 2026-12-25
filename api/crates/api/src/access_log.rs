//! One log record and one request id per request.

use crate::{App, problem::LoggedError};
use axum::{
    extract::{MatchedPath, Request, State},
    middleware::Next,
    response::Response,
};
use http::{
    HeaderName, HeaderValue, Method,
    header::{AUTHORIZATION, CACHE_CONTROL, VARY},
};
use sl_core::ports::RequestRecord;

pub const REQUEST_ID_HEADER: &str = "x-request-id";

pub(crate) async fn observe(State(app): State<App>, req: Request, next: Next) -> Response {
    let ports = &app.ports;
    let started = ports.clock.millis();
    let request_id = ports.ids.new_id();
    // An answer that depends on a token goes stale the moment its owner changes something.
    let cacheable = req.method() == Method::GET && !req.headers().contains_key(AUTHORIZATION);
    let method = req.method().to_string();
    // The template, never the path: ids and queries stay out of the logs.
    let route = req.extensions().get::<MatchedPath>().map_or("unmatched", MatchedPath::as_str).to_owned();

    let mut response = next.run(req).await;

    let error = response.extensions_mut().remove::<LoggedError>().map(|LoggedError(error)| error);
    let cacheable = cacheable && response.status().is_success();
    let headers = response.headers_mut();
    if let Ok(value) = HeaderValue::from_str(&request_id) {
        headers.insert(HeaderName::from_static(REQUEST_ID_HEADER), value);
    }
    // `private`, because the outlook depends on the caller's country.
    let cache = if cacheable { "private, max-age=60" } else { "no-store" };
    headers.entry(CACHE_CONTROL).or_insert(HeaderValue::from_static(cache));
    headers.insert(VARY, HeaderValue::from_static("authorization"));
    ports.telemetry.request(&RequestRecord {
        request_id,
        method,
        route,
        status: response.status().as_u16(),
        duration_ms: ports.clock.millis().saturating_sub(started),
        error,
    });
    response
}
