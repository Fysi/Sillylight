//! Routes, request and response types and the OpenAPI document.
//!
//! Nothing here knows about Cloudflare. [`router`] takes an [`App`], so tests and the Worker run the same code.
//! Handlers fetch, the engine decides, a locale finds the words, and the types here say what goes out.

mod access_log;
mod app;
mod client;
mod dto;
mod extract;
mod gather;
pub mod jobs;
mod mistake;
pub mod problem;
mod routes;

pub use access_log::REQUEST_ID_HEADER;
pub use app::{App, Limits, Parts};
pub use client::COUNTRY_HEADER;

use crate::problem::{Problem, ServiceUnavailable, TooManyRequests};
use axum::{Router, extract::DefaultBodyLimit, middleware, response::IntoResponse, routing::get};
use http::header::CONTENT_TYPE;
use std::sync::LazyLock;
use utoipa::{
    Modify, OpenApi,
    openapi::security::{HttpAuthScheme, HttpBuilder, SecurityScheme},
};
use utoipa_axum::{router::OpenApiRouter, routes};

/// A patch with the most points we make is about 65 KB, and the client sends it back.
const MAX_BODY_BYTES: usize = 128 * 1024;

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Sillylight API",
        version = "1.0.0",
        description = "Weather that says how sure it is. Times are UTC. Places are rounded to 0.01 degrees; \
                       an exact position goes only in the body of a patch request, is used once and is not \
                       kept. Every data response credits its sources, and clients must show those credits; \
                       the licence of the data is there too, reply by reply. The address of the service \
                       comes with the first deploy. Sentences hold until the next local midnight unless \
                       `valid_until` says otherwise; after that, show the numbers and their age. Within v1, \
                       responses may gain fields, enum values and union tags. Clients must ignore the ones \
                       they do not know, including inside lists."
    ),
    components(responses(TooManyRequests, ServiceUnavailable)),
    modifiers(&InstallToken)
)]
struct ApiDoc;

struct InstallToken;

impl Modify for InstallToken {
    fn modify(&self, doc: &mut utoipa::openapi::OpenApi) {
        let token = HttpBuilder::new()
            .scheme(HttpAuthScheme::Bearer)
            .description(Some("The token from `POST /v1/installs`. There are no accounts."))
            .build();
        let parts = doc.components.get_or_insert_default();
        parts.add_security_scheme("install", SecurityScheme::Http(token));
    }
}

/// Every documented route.
fn documented() -> OpenApiRouter<App> {
    OpenApiRouter::with_openapi(ApiDoc::openapi())
        .routes(routes!(routes::meta::healthz))
        .routes(routes!(routes::meta::regions))
        .routes(routes!(routes::places::search))
        .routes(routes!(routes::forecast::forecast))
        .routes(routes!(routes::outlook::outlook))
        .routes(routes!(routes::receipts::receipts))
        .routes(routes!(routes::answers::answers, routes::answers::answers_with_patch))
        .routes(routes!(routes::sky::sky))
        .routes(routes!(routes::patches::preview))
        .routes(routes!(routes::patches::build))
        .routes(routes!(routes::patches::sun))
        .routes(routes!(routes::installs::create))
        .routes(routes!(routes::installs::forget_me))
        .routes(routes!(routes::moments::suggestions))
        .routes(routes!(routes::moments::list, routes::moments::create))
        .routes(routes!(routes::moments::read, routes::moments::delete))
        .routes(routes!(routes::reports::create))
}

/// The OpenAPI document as the code describes it.
pub fn openapi_json() -> String {
    documented().into_openapi().to_pretty_json().unwrap_or_default()
}

/// Built once. The Worker makes a router per request, and writing the document each time doubled the cost.
static ROUTES: LazyLock<Router<App>> = LazyLock::new(|| documented().split_for_parts().0);
static OPENAPI: LazyLock<String> = LazyLock::new(openapi_json);

/// The whole application.
pub fn router(app: App) -> Router {
    ROUTES
        .clone()
        .route(
            "/openapi.json",
            get(async || ([(CONTENT_TYPE, "application/json")], OPENAPI.as_str()).into_response()),
        )
        .fallback(async || Problem::not_found())
        .method_not_allowed_fallback(async || Problem::method_not_allowed())
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(middleware::from_fn_with_state(app.clone(), access_log::observe))
        .with_state(app)
}
