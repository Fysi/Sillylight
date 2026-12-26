use crate::{
    App,
    app::spend,
    client::{CostlyRateLimited, Install, RateLimited},
    dto::{Asked, CellPoint, Here, Sentence, Utc, Voice, Window, pct},
    extract::{Json, Path, Query},
    gather::mood_at,
    jobs::{look_at, read_progress},
    problem::{Problem, ProblemBody, ServiceUnavailable, TooManyRequests},
};
use axum::{extract::State, http::StatusCode};
use serde::{Deserialize, Serialize};
use sl_core::{
    Between, Cell, Error, Input, Mood, Result, Source,
    ports::{Moment, MomentKind},
    time::{DAY, HOUR},
};
use sl_engine::moments::{Look, MomentState, NoticeKind, SkyStep, describe, describe_notice};
use std::collections::HashMap;
use utoipa::{IntoParams, ToSchema};

const MAX_AHEAD: i64 = 366 * DAY;
const TOO_MANY: Error = Error::LimitReached("too many moments; delete one first");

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
    time_zone: String,
    window: Window,
    kind: MomentKind,
    mood: Mood,
    state: MomentState,
    /// Percent chance that it stays dry, 5 to 95 in steps of 5.
    #[schema(minimum = 5, maximum = 95)]
    dry_pct: Option<u8>,
    /// The day as each forecast version sees it. Null until it comes into range, and when `missing` says so.
    versions: Option<VersionsDto>,
    /// When it comes into range, if it is not there yet.
    answer_from: Option<Utc>,
    /// Null before the first look.
    looked_at: Option<Utc>,
    next_look_at: Utc,
    lines: Vec<Sentence>,
    /// At most three in a moment's life, oldest first and only ever added to. Remember how many you have shown and
    /// show the rest, each once.
    notices: Vec<NoticeDto>,
    /// What the last look should have had and did not. Say so: it is not the same as being too far ahead.
    missing: Vec<Input>,
    sources: Vec<Source>,
}

#[derive(Serialize, ToSchema)]
#[schema(as = Versions)]
pub(crate) struct VersionsDto {
    issued_at: Option<Utc>,
    /// What the steps cover. Global models have fixed six-hour steps, so it can be longer than the moment.
    covers: Window,
    /// Hours in one step, the first from `covers.from`.
    step_h: u8,
    /// How many stay dry throughout.
    dry: u32,
    /// How many versions there are.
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
    /// Language for sentences. Defaults to the region's own.
    #[param(example = "en-GB")]
    locale: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct Suggestions {
    time_zone: String,
    /// Soonest first.
    suggestions: Vec<Suggestion>,
    sources: Vec<Source>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct Suggestion {
    #[schema(example = "Easter Monday")]
    name: String,
    window: Window,
}

/// Moments in the order given. Those at the same place share one look at the mood.
async fn show_all(app: &App, moments: &[Moment], words: &Words) -> Result<Vec<MomentDto>> {
    let mut moods = HashMap::new();
    let mut shown = Vec::with_capacity(moments.len());
    for moment in moments {
        let asked = Asked::new(app, moment.cell, words.voice, words.locale.as_deref())?;
        let mood = match moods.get(&moment.cell) {
            Some(mood) => *mood,
            None => mood_at(app, &asked).await,
        };
        moods.insert(moment.cell, mood);
        shown.push(show(&asked, moment, mood)?);
    }
    Ok(shown)
}

async fn show_one(app: &App, moment: &Moment, words: &Words) -> Result<MomentDto> {
    let asked = Asked::new(app, moment.cell, words.voice, words.locale.as_deref())?;
    show(&asked, moment, mood_at(app, &asked).await)
}

fn show(asked: &Asked<'_>, moment: &Moment, mood: Mood) -> Result<MomentDto> {
    let speaker = asked.speaker(mood);
    let progress = read_progress(moment);
    let notices = progress.notices.iter().map(|n| {
        // A notice may never be left out, because clients count them.
        let line = speaker.line(&describe_notice(n)).ok_or(Error::Internal("a notice may not be said"))?;
        Ok(NoticeDto { kind: n.kind, at: Utc(n.at), line })
    });
    let look = progress.looks.last();
    Ok(MomentDto {
        id: moment.id.clone(),
        cell: moment.cell.into(),
        time_zone: asked.time_zone(),
        window: moment.window.into(),
        kind: moment.kind,
        mood,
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
        notices: notices.collect::<Result<_>>()?,
        missing: look.map(|l| l.missing.clone()).unwrap_or_default(),
        sources: look.map(|l| l.sources.clone()).unwrap_or_default(),
    })
}

fn versions(look: &Look) -> Option<VersionsDto> {
    let of = u32::try_from(look.skies.len()).ok().filter(|n| *n > 0)?;
    Some(VersionsDto {
        issued_at: look.issued_at.map(Utc),
        covers: look.covers?.into(),
        step_h: look.step_h,
        dry: look.dry_versions,
        of,
        skies: look.skies.clone(),
    })
}

/// Dates worth watching near here, such as the next bank holiday.
#[utoipa::path(get, path = "/v1/moments/suggestions", tag = "moments", params(Here), responses(
    (status = 200, description = "Suggestions, possibly none", body = Suggestions),
    (status = "4XX", description = "The request needs fixing, is over the limit, or no region covers the place", body = ProblemBody, content_type = "application/problem+json"),
    (status = 429, response = TooManyRequests),
))]
pub(crate) async fn suggestions(
    State(app): State<App>,
    _limit: RateLimited,
    Query(here): Query<Here>,
) -> Result<Json<Suggestions>, Problem> {
    let asked = here.resolve(&app)?;
    let days = asked.region.special_days(asked.cell, asked.now);
    let suggestions = days.items.into_iter().map(|d| Suggestion { name: d.name, window: d.window.into() });
    Ok(Json(Suggestions {
        time_zone: asked.time_zone(),
        suggestions: suggestions.collect(),
        sources: days.sources,
    }))
}

/// Everything this install is watching.
#[utoipa::path(get, path = "/v1/moments", tag = "moments", params(Words), security(("install" = [])), responses(
    (status = 200, description = "The moments", body = Moments),
    (status = "4XX", description = "Over the limit, or the token is wrong", body = ProblemBody, content_type = "application/problem+json"),
    (status = 429, response = TooManyRequests),
    (status = "5XX", description = "Something broke", body = ProblemBody, content_type = "application/problem+json"),
))]
pub(crate) async fn list(
    State(app): State<App>,
    _limit: RateLimited,
    Install(install): Install,
    Query(words): Query<Words>,
) -> Result<Json<Moments>, Problem> {
    let moments = app.ports.db.moments_of(&install).await?;
    Ok(Json(Moments { moments: show_all(&app, &moments, &words).await? }))
}

/// Watch a time and place. Safe to repeat: the same request gets the same moment.
#[utoipa::path(post, path = "/v1/moments", tag = "moments", params(Words), request_body = NewMoment, security(("install" = [])), responses(
    (status = 200, description = "Already watching", body = MomentDto),
    (status = 201, description = "Watching", body = MomentDto),
    (status = "4XX", description = "The request needs fixing, is over the limit, or the token is wrong", body = ProblemBody, content_type = "application/problem+json"),
    (status = 429, response = TooManyRequests),
    (status = 503, response = ServiceUnavailable),
    (status = "5XX", description = "Something broke, or today's allowance is used up", body = ProblemBody, content_type = "application/problem+json"),
))]
pub(crate) async fn create(
    State(app): State<App>,
    _limit: CostlyRateLimited,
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
    let watching = app.ports.db.moments_of(&install_id).await?;
    // The first reply may have been lost on a train. Two of the same would mean every notice twice.
    let same = |m: &&Moment| m.cell == cell && m.window == window && m.kind == new.kind;
    if let Some(moment) = watching.iter().find(same) {
        return Ok((StatusCode::OK, Json(show_one(&app, moment, &words).await?)));
    }
    if watching.len() >= app.limits.moments_per_install as usize {
        return Err(TOO_MANY.into());
    }
    spend(&app, "moments", app.limits.moments_per_day).await?;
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
    if app.ports.db.add_moment(&moment, app.limits.moments_per_install).await? {
        return Ok((StatusCode::CREATED, Json(show_one(&app, &moment, &words).await?)));
    }
    // Another request got in while this one was looking.
    let watching = app.ports.db.moments_of(&moment.install_id).await?;
    let moment = watching.iter().find(same).ok_or(TOO_MANY)?;
    Ok((StatusCode::OK, Json(show_one(&app, moment, &words).await?)))
}

/// One moment.
#[utoipa::path(get, path = "/v1/moments/{id}", tag = "moments", params(("id" = String, Path, description = "The moment's id"), Words), security(("install" = [])), responses(
    (status = 200, description = "The moment", body = MomentDto),
    (status = "4XX", description = "No such moment, or the token is wrong", body = ProblemBody, content_type = "application/problem+json"),
    (status = 429, response = TooManyRequests),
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
    Ok(Json(show_one(&app, &moment, &words).await?))
}

/// Stop watching.
#[utoipa::path(delete, path = "/v1/moments/{id}", tag = "moments", params(("id" = String, Path, description = "The moment's id")), security(("install" = [])), responses(
    (status = 204, description = "Gone"),
    (status = "4XX", description = "No such moment, or the token is wrong", body = ProblemBody, content_type = "application/problem+json"),
    (status = 429, response = TooManyRequests),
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
