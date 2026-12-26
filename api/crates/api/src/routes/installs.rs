use crate::{
    App,
    app::spend,
    client::{CostlyRateLimited, Install, RateLimited, token_hash},
    extract::Json,
    problem::{Problem, ProblemBody, ServiceUnavailable, TooManyRequests},
};
use axum::{extract::State, http::StatusCode};
use serde::Serialize;
use utoipa::ToSchema;

#[derive(Serialize, ToSchema)]
pub(crate) struct NewInstall {
    /// Shown once. Keep it on the phone and send it as `Authorization: Bearer`. Ask for a new one if it is ever
    /// refused with 401: tokens that never watched or reported anything are deleted after 30 days.
    token: String,
}

/// Get a token for moments and reports. No name, email or device details.
#[utoipa::path(post, path = "/v1/installs", tag = "installs", responses(
    (status = 201, description = "A new token", body = NewInstall),
    (status = "4XX", description = "Over the limit", body = ProblemBody, content_type = "application/problem+json"),
    (status = 429, response = TooManyRequests),
    (status = "5XX", description = "Something broke, or today's allowance is used up", body = ProblemBody, content_type = "application/problem+json"),
    (status = 503, response = ServiceUnavailable),
))]
pub(crate) async fn create(
    State(app): State<App>,
    _limit: CostlyRateLimited,
) -> Result<(StatusCode, Json<NewInstall>), Problem> {
    spend(&app, "installs", app.limits.installs_per_day).await?;
    let token = app.ports.ids.new_secret();
    app.ports.db.add_install(&app.ports.ids.new_id(), &token_hash(&token), app.now()).await?;
    Ok((StatusCode::CREATED, Json(NewInstall { token })))
}

/// Delete the install and everything that belongs to it. Backups keep it for up to 30 days.
#[utoipa::path(delete, path = "/v1/installs/me", tag = "installs", security(("install" = [])), responses(
    (status = 204, description = "Gone"),
    (status = "4XX", description = "The token is missing or wrong", body = ProblemBody, content_type = "application/problem+json"),
    (status = 429, response = TooManyRequests),
    (status = "5XX", description = "Something broke. Try again", body = ProblemBody, content_type = "application/problem+json"),
))]
pub(crate) async fn forget_me(
    State(app): State<App>,
    _limit: RateLimited,
    Install(install): Install,
) -> Result<StatusCode, Problem> {
    app.ports.db.delete_install(&install).await?;
    Ok(StatusCode::NO_CONTENT)
}
