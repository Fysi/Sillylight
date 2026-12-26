use crate::{
    App,
    client::{Install, RateLimited},
    dto::{CellPoint, Utc},
    extract::Json,
    problem::{Problem, ProblemBody, TooManyRequests},
};
use axum::{extract::State, http::StatusCode};
use serde::Deserialize;
use sl_core::{
    Cell, Error,
    ports::{Report, ReportKind},
    time::DAY,
};
use utoipa::ToSchema;

/// One tap: what really happened.
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct NewReport {
    cell: CellPoint,
    kind: ReportKind,
    /// When it happened. Within the last week.
    at: Utc,
}

/// Tell us what happened. Used to tune things in private, never for public scores.
#[utoipa::path(post, path = "/v1/reports", tag = "reports", request_body = NewReport, security(("install" = [])), responses(
    (status = 204, description = "Thank you"),
    (status = "4XX", description = "The request needs fixing, is over the limit, or the token is wrong", body = ProblemBody, content_type = "application/problem+json"),
    (status = 429, response = TooManyRequests),
    (status = "5XX", description = "Something broke", body = ProblemBody, content_type = "application/problem+json"),
))]
pub(crate) async fn create(
    State(app): State<App>,
    _limit: RateLimited,
    Install(install_id): Install,
    Json(new): Json<NewReport>,
) -> Result<StatusCode, Problem> {
    let cell = Cell::try_from(new.cell)?;
    app.region_at(cell)?;
    let (now, at) = (app.now(), new.at.0);
    if at > now || now.since(at) > 7 * DAY {
        return Err(Error::InvalidInput("at must be within the last week").into());
    }
    let report = Report { id: app.ports.ids.new_id(), install_id, cell, kind: new.kind, at, made_at: now };
    if app.ports.db.add_report(&report, app.limits.reports_per_install_per_day, now.plus(-DAY)).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(Error::LimitReached("that is enough reports for one day, thank you").into())
    }
}
