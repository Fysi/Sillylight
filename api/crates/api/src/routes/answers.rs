use crate::{
    App,
    client::{Country, RateLimited},
    dto::{Asked, CellPoint, Here, Sentence, Voice, Window},
    extract::{Json, Query},
    problem::{Problem, ProblemBody},
    routes::{forecast::optional, patches::PatchDto},
};
use axum::extract::State;
use serde::{Deserialize, Serialize};
use sl_core::{Cell, Input, Mood, Patch, Source, source::credit};
use sl_engine::{
    Label,
    answers::{AnswerKind, Inputs},
    voice,
};
use utoipa::ToSchema;

#[derive(Serialize, ToSchema)]
pub(crate) struct Answers {
    mood: Mood,
    /// One of each kind, in the order to show them.
    answers: Vec<AnswerDto>,
    sources: Vec<Source>,
}

#[derive(Serialize, ToSchema)]
#[schema(as = Answer)]
pub(crate) struct AnswerDto {
    kind: AnswerKind,
    label: Label,
    /// Null when an input it needs is missing, or when saying it would reassure someone during a hazard.
    line: Option<Sentence>,
    /// The time it is about.
    window: Option<Window>,
    missing: Vec<Input>,
    /// Whether the patch you sent changed it.
    used_patch: bool,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct AnswersRequest {
    /// The rounded place, never the pin.
    cell: CellPoint,
    patch: PatchDto,
    #[serde(default)]
    voice: Voice,
    #[schema(example = "en-GB")]
    locale: Option<String>,
}

/// Washing, windscreen and the driest hour.
#[utoipa::path(get, path = "/v1/answers", tag = "answers", params(Here), responses(
    (status = 200, description = "The answers", body = Answers),
    (status = "4XX", description = "The request needs fixing, is over the limit, or no region covers the place", body = ProblemBody, content_type = "application/problem+json"),
    (status = "5XX", description = "No forecast is available", body = ProblemBody, content_type = "application/problem+json"),
))]
pub(crate) async fn answers(
    State(app): State<App>,
    _limit: RateLimited,
    country: Country,
    Query(here): Query<Here>,
) -> Result<Json<Answers>, Problem> {
    answer(&app, &here.resolve(&app)?, country, None).await
}

/// The same answers for your own patch.
#[utoipa::path(post, path = "/v1/answers", tag = "answers", request_body = AnswersRequest, responses(
    (status = 200, description = "The answers", body = Answers),
    (status = "4XX", description = "The request needs fixing, is over the limit, or no region covers the place", body = ProblemBody, content_type = "application/problem+json"),
    (status = "5XX", description = "No forecast is available", body = ProblemBody, content_type = "application/problem+json"),
))]
pub(crate) async fn answers_with_patch(
    State(app): State<App>,
    _limit: RateLimited,
    country: Country,
    Json(body): Json<AnswersRequest>,
) -> Result<Json<Answers>, Problem> {
    let asked = Asked::new(&app, Cell::try_from(body.cell)?, body.voice, body.locale.as_deref())?;
    answer(&app, &asked, country, Some(body.patch.try_into()?)).await
}

async fn answer(
    app: &App,
    asked: &Asked<'_>,
    Country(country): Country,
    patch: Option<Patch>,
) -> Result<Json<Answers>, Problem> {
    let (region, cell, now) = (asked.region, asked.cell, asked.now);
    let near = region.forecast(&app.ports, cell, now).await?;
    let outlook =
        optional(app, "outlook", app.outlook.outlook(&app.ports, cell, country.as_deref(), now).await);
    let warnings = region.warnings(&app.ports, cell, now).await?;

    let speaker = asked.speaker(voice::mood(asked.scene(), Some(&near), &warnings, asked.plain));
    let inputs = Inputs { near: &near, outlook: outlook.as_ref(), patch: patch.as_ref() };
    let answers = sl_engine::answers::answers(asked.scene(), inputs).into_iter().map(|a| AnswerDto {
        kind: a.kind,
        label: a.label,
        line: a.say.and_then(|say| speaker.line(&say)),
        window: a.window.map(Window::from),
        missing: a.missing,
        used_patch: a.used_patch,
    });
    let answers = answers.collect();
    let mut sources = near.sources;
    credit(&mut sources, outlook.into_iter().flat_map(|o| o.sources));
    credit(&mut sources, patch.map(|p| p.survey.source));
    Ok(Json(Answers { mood: speaker.mood(), answers, sources }))
}
