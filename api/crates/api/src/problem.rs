//! RFC 9457 problem details. Every error response is one of these.

use axum::{
    extract::rejection::{JsonRejection, PathRejection, QueryRejection},
    response::{IntoResponse, Response},
};
use http::{
    HeaderValue, StatusCode,
    header::{CONTENT_TYPE, RETRY_AFTER, WWW_AUTHENTICATE},
};
use serde::{Deserialize, Serialize};
use sl_core::Error;
use utoipa::{ToResponse, ToSchema};

pub const PROBLEM_JSON: &str = "application/problem+json";

/// Stable machine-readable reason, for clients to switch on.
///
/// - `invalid_request`: something in it is missing or wrong. `detail` says what, and never repeats what was sent.
/// - `unauthorized`: the install token is missing or wrong.
/// - `not_found`: there is nothing here, or it belongs to another install.
/// - `not_covered`: no region covers this place.
/// - `method_not_allowed`: the address exists, but not for this method.
/// - `rate_limited`: too many requests from this address. Wait as long as `Retry-After` says.
/// - `limit_reached`: this install has as many as it may have. `detail` says of what.
/// - `patch_outdated`: the patch was made by another version of the service, or it is damaged. Make it again.
/// - `over_budget`: the service has used up its own allowance for now. Wait as long as `Retry-After` says.
/// - `try_again`: being fetched for somebody else right now. Wait as long as `Retry-After` says.
/// - `upstream_unavailable`: a source of ours does not answer, and there is nothing older to fall back on.
/// - `internal`: something broke on our side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProblemCode {
    InvalidRequest,
    Unauthorized,
    NotFound,
    NotCovered,
    MethodNotAllowed,
    RateLimited,
    LimitReached,
    PatchOutdated,
    OverBudget,
    TryAgain,
    UpstreamUnavailable,
    Internal,
}

/// Error body, as `application/problem+json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[schema(as = Problem)]
pub struct ProblemBody {
    #[serde(rename = "type")]
    #[schema(example = "about:blank")]
    pub kind: String,
    pub title: String,
    /// The HTTP status, once more.
    pub status: u16,
    pub code: ProblemCode,
    /// What to fix, when the caller can fix it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// Too many requests. Wait as long as `Retry-After` says. Without that header `code` is `limit_reached`, and
/// waiting does not help, or not soon.
#[derive(ToResponse)]
#[response(content_type = "application/problem+json", headers(("Retry-After" = u32, description = "Seconds to wait")))]
#[expect(dead_code, reason = "only describes a response")]
pub(crate) struct TooManyRequests(ProblemBody);

/// Not now. `code` says why. Wait as long as `Retry-After` says.
#[derive(ToResponse)]
#[response(content_type = "application/problem+json", headers(("Retry-After" = u32, description = "Seconds to wait")))]
#[expect(dead_code, reason = "only describes a response")]
pub(crate) struct ServiceUnavailable(ProblemBody);

/// An error on its way out.
#[derive(Debug, Clone)]
pub struct Problem {
    status: StatusCode,
    code: ProblemCode,
    detail: Option<String>,
    retry_after_secs: Option<u32>,
    log: Option<Error>,
}

/// Why a request failed, attached to the response for the request log. Set only for faults on our side.
#[derive(Debug, Clone)]
pub(crate) struct LoggedError(pub Error);

impl Problem {
    const fn new(status: StatusCode, code: ProblemCode) -> Self {
        Self { status, code, detail: None, retry_after_secs: None, log: None }
    }

    pub const fn not_found() -> Self {
        Self::new(StatusCode::NOT_FOUND, ProblemCode::NotFound)
    }

    pub const fn method_not_allowed() -> Self {
        Self::new(StatusCode::METHOD_NOT_ALLOWED, ProblemCode::MethodNotAllowed)
    }

    /// A request the server could not read. `status` is a 4xx.
    pub fn invalid(status: StatusCode, detail: impl Into<String>) -> Self {
        Self { detail: Some(detail.into()), ..Self::new(status, ProblemCode::InvalidRequest) }
    }

    /// Adds what the caller can do about it.
    pub fn fix(self, detail: &str) -> Self {
        Self { detail: Some(detail.to_owned()), ..self }
    }

    fn body(&self) -> ProblemBody {
        ProblemBody {
            kind: "about:blank".to_owned(),
            title: self.status.canonical_reason().unwrap_or("Error").to_owned(),
            status: self.status.as_u16(),
            code: self.code,
            detail: self.detail.clone(),
        }
    }
}

impl From<Error> for Problem {
    fn from(error: Error) -> Self {
        let log = Some(error.clone());
        match error {
            Error::InvalidInput(detail) => Self::invalid(StatusCode::BAD_REQUEST, detail),
            Error::NotFound => Self::not_found(),
            Error::NotCovered => Self::new(StatusCode::NOT_FOUND, ProblemCode::NotCovered)
                .fix("no region covers this place; /v1/regions has the ones there are"),
            Error::Unauthorized => Self::new(StatusCode::UNAUTHORIZED, ProblemCode::Unauthorized)
                .fix("get a token with POST /v1/installs and send it as Authorization: Bearer"),
            Error::RateLimited { retry_after_secs } => Self {
                retry_after_secs: Some(retry_after_secs),
                ..Self::new(StatusCode::TOO_MANY_REQUESTS, ProblemCode::RateLimited)
            },
            Error::LimitReached(detail) => Self {
                detail: Some(detail.to_owned()),
                ..Self::new(StatusCode::TOO_MANY_REQUESTS, ProblemCode::LimitReached)
            },
            Error::PatchOutdated => Self {
                detail: Some("make this patch again".to_owned()),
                ..Self::new(StatusCode::BAD_REQUEST, ProblemCode::PatchOutdated)
            },
            Error::Busy { retry_after_secs } => Self {
                retry_after_secs: Some(retry_after_secs),
                ..Self::new(StatusCode::SERVICE_UNAVAILABLE, ProblemCode::TryAgain)
            },
            Error::OverBudget { retry_after_secs, .. } => Self {
                retry_after_secs: Some(retry_after_secs),
                log,
                ..Self::new(StatusCode::SERVICE_UNAVAILABLE, ProblemCode::OverBudget)
            },
            Error::Upstream { .. } => {
                Self { log, ..Self::new(StatusCode::BAD_GATEWAY, ProblemCode::UpstreamUnavailable) }
            }
            Error::Storage(_) | Error::Internal(_) => {
                Self { log, ..Self::new(StatusCode::INTERNAL_SERVER_ERROR, ProblemCode::Internal) }
            }
        }
    }
}

/// axum's own texts quote what was sent, and that can be a pin or a postcode.
macro_rules! from_rejection {
    ($($rejection:ty => $detail:literal),+ $(,)?) => {$(
        impl From<$rejection> for Problem {
            fn from(rejection: $rejection) -> Self {
                Self::invalid(rejection.status(), $detail)
            }
        }
    )+};
}

from_rejection!(
    JsonRejection => "the body must be JSON with exactly the documented fields, sent as application/json",
    PathRejection => "the path does not match the documentation",
    QueryRejection => "the query must have exactly the documented parameters",
);

impl IntoResponse for Problem {
    fn into_response(self) -> Response {
        let mut response = (self.status, axum::Json(self.body())).into_response();
        let headers = response.headers_mut();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static(PROBLEM_JSON));
        if self.status == StatusCode::UNAUTHORIZED {
            headers.insert(WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
        }
        if let Some(secs) = self.retry_after_secs {
            headers.insert(RETRY_AFTER, HeaderValue::from(secs));
        }
        if let Some(error) = self.log {
            response.extensions_mut().insert(LoggedError(error));
        }
        response
    }
}
