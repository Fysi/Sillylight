//! Cloudflare behind the ports.
//!
//! One wasm runs as two scripts: the API Worker gets `fetch`, the jobs Worker gets `queue` and `scheduled`. They
//! are apart because wasm memory never shrinks, so ingest must not share an isolate with requests. Handlers live
//! in `sl-api`; this crate only connects them.
#![cfg(target_arch = "wasm32")]

mod jobs;
#[cfg(feature = "made-up")]
mod made_up;
mod panics;
mod parts;
mod platform;

use axum::{body::Body, response::IntoResponse};
use http::{HeaderMap, HeaderValue, Response, StatusCode};
use sl_api::problem::Problem;
use sl_core::Error;
use tower_service::Service;
use worker::{
    Cf, Context, Env, MessageBatch, ScheduleContext, ScheduledEvent, event, request_from_wasm, web_sys,
};

/// The header that `sl_api` reads the caller's country from.
const COUNTRY_HEADER: &str = "cf-ipcountry";

/// Takes the raw request, because the macro answers one that `http` cannot hold with a plain-text 500.
#[event(fetch)]
async fn fetch(request: web_sys::Request, env: Env, _: Context) -> worker::Result<Response<Body>> {
    panics::watch();
    let app = parts::app(&env);
    // The error is dropped, because it quotes the URL.
    let Ok(mut request) = request_from_wasm(request) else {
        app.ports.telemetry.fault("request", &Error::InvalidInput("unreadable URL or headers"));
        let problem = Problem::invalid(StatusCode::BAD_REQUEST, "unreadable URL or headers");
        return Ok(problem.into_response());
    };
    let country = request.extensions().get::<Cf>().and_then(Cf::country);
    set_country(request.headers_mut(), country);
    #[cfg(feature = "made-up")]
    if request.uri().path() == made_up::PROBE_PATH {
        return Ok(made_up::probe(&app, request).await);
    }
    match sl_api::router(app).call(request).await {
        Ok(response) => Ok(response),
        Err(never) => match never {},
    }
}

/// The country decides licence terms, so only Cloudflare's word counts. The address behind the rate limits needs
/// no such care: Cloudflare replaces `cf-connecting-ip` on every request itself.
fn set_country(headers: &mut HeaderMap, country: Option<String>) {
    headers.remove(COUNTRY_HEADER);
    if let Some(country) = country.and_then(|code| HeaderValue::from_str(&code).ok()) {
        headers.insert(COUNTRY_HEADER, country);
    }
}

#[event(queue)]
async fn queue(batch: MessageBatch<()>, env: Env, _: Context) -> worker::Result<()> {
    panics::watch();
    jobs::consume(&batch, &env).await;
    Ok(())
}

/// Cloudflare never learns that a cron failed, so the fault in the log is all there is. When planning stops
/// altogether, `/healthz` notices that inputs are late.
#[event(scheduled)]
async fn scheduled(_: ScheduledEvent, env: Env, _: ScheduleContext) {
    panics::watch();
    let app = parts::app(&env);
    if let Err(error) = sl_api::jobs::plan(&app).await {
        app.ports.telemetry.fault("cron", &error);
    }
}
