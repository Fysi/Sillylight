use crate::{
    App,
    client::{Install, RateLimited},
    dto::{Asked, CellPoint, Here, Sentence, Speaker, Utc, Voice, Window, pct},
    extract::{Json, Path, Query},
    jobs::{look_at, read_progress},
    problem::{Problem, ProblemBody},
};
use axum::{extract::State, http::StatusCode};
use serde::{Deserialize, Serialize};
use sl_core::{
    Between, Cell, Error, Mood, Result, Source,
    ports::{Moment, MomentKind},
    time::{DAY, HOUR},
};
use sl_engine::moments::{
    Look, MomentState, Notice, NoticeKind, Progress, SkyStep, describe, describe_notice,
};
use utoipa::{IntoParams, ToSchema};

const MAX_AHEAD: i64 = 366 * DAY;

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct NewMoment {
    cell: CellPoint,
    /// Whole clock hours, 1 to 24 of them, starting within a year.
    window: Window,
    kind: MomentKind,
}

/// Something being watched. What the user calls it stays on their phone.
#[derive(Serialize, ToSchema)]
#[schema(as = Moment)]
pub(crate) struct MomentDto {
    id: String,
    cell: CellPoint,
    window: Window,
    kind: MomentKind,
    state: MomentState,
    /// Chance that it stays dry.
    #[schema(minimum = 5, maximum = 95)]
    dry_pct: Option<u8>,
    /// The day as each forecast version sees it. Null until it comes into range.
    versions: Option<VersionsDto>,
    /// When it comes into range, if it is not there yet.
    answer_from: Option<Utc>,
    /// Null before the first look.
    looked_at: Option<Utc>,
    next_look_at: Utc,
    lines: Vec<Sentence>,
    /// At most three in a moment's life. Show each once; `kind` and `at` together identify it.
    notices: Vec<NoticeDto>,
    sources: Vec<Source>,
}

#[derive(Serialize, ToSchema)]
#[schema(as = Versions)]
pub(crate) struct VersionsDto {
    /// Hours in one step.
    step_h: u8,
    /// How many stay dry throughout.
    dry: u32,
    of: u32,
    /// One row for each version, grim to glorious.
    skies: Vec<Vec<SkyStep>>,
}

#[derive(Serialize, ToSchema)]
#[schema(as = Notice)]
pub(crate) struct NoticeDto {
    kind: NoticeKind,
    at: Utc,
    line: Sentence,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct Moments {
    /// Newest first.
    moments: Vec<MomentDto>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(deny_unknown_fields)]
pub(crate) struct Words {
    /// `plain` turns the jokes off.
    #[serde(default)]
    #[param(inline)]
    voice: Voice,
    #[param(example = "en-GB")]
    locale: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct Suggestions {
    /// Soonest first.
    suggestions: Vec<Suggestion>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct Suggestion {
    #[schema(example = "Easter Monday")]
    name: String,
    window: Window,
}

fn show(app: &App, moment: &Moment, words: &Words) -> Result<MomentDto> {
    let asked = Asked::new(app, moment.cell, words.voice, words.locale.as_deref())?;
    // A count of versions is neither a warning nor a comfort, so only the user's own setting matters.
    let speaker = asked.speaker(if asked.plain { Mood::Plain } else { Mood::Witty });
    let progress = read_progress(moment);
    let notice = |n: Notice| {
        Some(NoticeDto { kind: n.kind, at: Utc(n.at), line: say_notice(&speaker, &progress, &n)? })
    };
    let look = progress.looks.last();
    Ok(MomentDto {
        id: moment.id.clone(),
        cell: moment.cell.into(),
        window: moment.window.into(),
        kind: moment.kind,
        state: match look {
            _ if asked.now >= moment.window.to => MomentState::Over,
            Some(look) => look.state,
            None => MomentState::Watching,
        },
        dry_pct: look.and_then(|l| l.dry).map(pct),
        versions: look.and_then(versions),
        answer_from: look.and_then(|l| l.answer_from).map(Utc),
        looked_at: look.map(|l| Utc(l.at)),
        next_look_at: moment.next_check_at.into(),
        lines: speaker.lines(&describe(asked.scene(), moment.window, &progress)),
        notices: progress.notices.iter().copied().filter_map(notice).collect(),
        sources: look.map(|l| l.sources.clone()).unwrap_or_default(),
    })
}

fn say_notice(speaker: &Speaker<'_>, progress: &Progress, notice: &Notice) -> Option<Sentence> {
    speaker.line(&describe_notice(progress, notice)?)
}

fn versions(look: &Look) -> Option<VersionsDto> {
    let of = u32::try_from(look.skies.len()).ok().filter(|n| *n > 0)?;
    Some(VersionsDto { step_h: look.step_h, dry: look.dry_versions, of, skies: look.skies.clone() })
}

/// Dates worth watching near here, such as the next bank holiday.
#[utoipa::path(get, path = "/v1/moments/suggestions", tag = "moments", params(Here), responses(
    (status = 200, description = "Suggestions, possibly none", body = Suggestions),
    (status = "4XX", description = "The request needs fixing, is over the limit, or no region covers the place", body = ProblemBody, content_type = "application/problem+json"),
))]
pub(crate) async fn suggestions(
    State(app): State<App>,
    _limit: RateLimited,
    Query(here): Query<Here>,
) -> Result<Json<Suggestions>, Problem> {
    let asked = here.resolve(&app)?;
    let days = asked.region.special_days(asked.now);
    let suggestions = days.into_iter().map(|d| Suggestion { name: d.name, window: d.window.into() });
    Ok(Json(Suggestions { suggestions: suggestions.collect() }))
}

/// Everything this install is watching.
#[utoipa::path(get, path = "/v1/moments", tag = "moments", params(Words), security(("install" = [])), responses(
    (status = 200, description = "The moments", body = Moments),
    (status = "4XX", description = "Over the limit, or the token is wrong", body = ProblemBody, content_type = "application/problem+json"),
    (status = "5XX", description = "Something broke", body = ProblemBody, content_type = "application/problem+json"),
))]
pub(crate) async fn list(
    State(app): State<App>,
    _limit: RateLimited,
    Install(install): Install,
    Query(words): Query<Words>,
) -> Result<Json<Moments>, Problem> {
    let moments = app.ports.db.moments_of(&install).await?;
    let moments = moments.iter().map(|m| show(&app, m, &words)).collect::<Result<_>>()?;
    Ok(Json(Moments { moments }))
}

/// Watch a time and place.
#[utoipa::path(post, path = "/v1/moments", tag = "moments", params(Words), request_body = NewMoment, security(("install" = [])), responses(
    (status = 201, description = "Watching", body = MomentDto),
    (status = "4XX", description = "The request needs fixing, is over the limit, or the token is wrong", body = ProblemBody, content_type = "application/problem+json"),
    (status = "5XX", description = "Something broke", body = ProblemBody, content_type = "application/problem+json"),
))]
pub(crate) async fn create(
    State(app): State<App>,
    _limit: RateLimited,
    Install(install_id): Install,
    Query(words): Query<Words>,
    Json(new): Json<NewMoment>,
) -> Result<(StatusCode, Json<MomentDto>), Problem> {
    let (cell, window, now) = (Cell::try_from(new.cell)?, Between::from(new.window), app.now());
    let region = app.region_at(cell)?;
    let whole_hours = window.from.0 % HOUR == 0 && window.to.0 % HOUR == 0;
    if !whole_hours || !(HOUR..=DAY).contains(&window.seconds()) {
        return Err(Error::InvalidInput("window must be 1 to 24 whole clock hours").into());
    }
    if window.from <= now || window.from.since(now) > MAX_AHEAD {
        return Err(Error::InvalidInput("window must start in the future and within a year").into());
    }
    if app.ports.db.moments_of(&install_id).await?.len() >= app.limits.moments_per_install {
        return Err(Error::InvalidInput("too many moments; delete one first").into());
    }
    let mut moment = Moment {
        id: app.ports.ids.new_id(),
        install_id,
        region: region.info().id.to_owned(),
        cell,
        window,
        kind: new.kind,
        created_at: now,
        progress: "{}".to_owned(),
        next_check_at: now,
    };
    // Shown at once if anything is known. The jobs worker takes it from there.
    look_at(&app, &mut moment).await?;
    app.ports.db.add_moment(&moment).await?;
    Ok((StatusCode::CREATED, Json(show(&app, &moment, &words)?)))
}

/// One moment.
#[utoipa::path(get, path = "/v1/moments/{id}", tag = "moments", params(("id" = String, Path, description = "The moment's id"), Words), security(("install" = [])), responses(
    (status = 200, description = "The moment", body = MomentDto),
    (status = "4XX", description = "No such moment, or the token is wrong", body = ProblemBody, content_type = "application/problem+json"),
    (status = "5XX", description = "Something broke", body = ProblemBody, content_type = "application/problem+json"),
))]
pub(crate) async fn read(
    State(app): State<App>,
    _limit: RateLimited,
    Install(install): Install,
    Path(id): Path<String>,
    Query(words): Query<Words>,
) -> Result<Json<MomentDto>, Problem> {
    let moment = app.ports.db.moment(&install, &id).await?.ok_or(Error::NotFound)?;
    Ok(Json(show(&app, &moment, &words)?))
}

/// Stop watching.
#[utoipa::path(delete, path = "/v1/moments/{id}", tag = "moments", params(("id" = String, Path, description = "The moment's id")), security(("install" = [])), responses(
    (status = 204, description = "Gone"),
    (status = "4XX", description = "No such moment, or the token is wrong", body = ProblemBody, content_type = "application/problem+json"),
    (status = "5XX", description = "Something broke", body = ProblemBody, content_type = "application/problem+json"),
))]
pub(crate) async fn delete(
    State(app): State<App>,
    _limit: RateLimited,
    Install(install): Install,
    Path(id): Path<String>,
) -> Result<StatusCode, Problem> {
    if app.ports.db.delete_moment(&install, &id).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(Error::NotFound.into())
    }
}
