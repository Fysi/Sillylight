use crate::{
    App,
    client::RateLimited,
    dto::{Here, Sentence, Utc, Window, pct, round},
    extract::{Json, Query},
    gather::mood_at,
    problem::{Problem, ProblemBody, TooManyRequests},
};
use axum::extract::State;
use serde::Serialize;
use sl_core::{Check, Mood, RainEvent, Receipts, Source, Truth};
use sl_engine::receipts::{Reliability, marks};
use utoipa::ToSchema;

/// What we said the evening before, against what fell.
#[derive(Serialize, ToSchema)]
pub(crate) struct ReceiptsDto {
    time_zone: String,
    mood: Mood,
    /// Show this first. Null until something has been scored. It names the amount of rain when the chance was not of
    /// 0.2 mm, as every `rain_pct` in the forecast is.
    worst_miss: Option<Sentence>,
    /// How many of our own firm calls came good, on the days in `here`. A call is firm at 80% or more and at 20% or
    /// less. Null until one has been judged.
    score: Option<Sentence>,
    /// Firm calls on the same days that nobody could judge, so that `score` had to leave them out.
    undecided_calls: u32,
    /// The last fortnight here, newest first.
    here: Vec<CheckDto>,
    /// The whole region, which has enough days to mean something. Live and replayed are kept apart.
    region: Vec<ReliabilityDto>,
    sources: Vec<Source>,
}

#[derive(Serialize, ToSchema)]
#[schema(as = Check)]
pub(crate) struct CheckDto {
    #[schema(format = Date, example = "2026-12-24")]
    date: String,
    window: Window,
    issued_at: Utc,
    event: RainEventDto,
    /// The chance of `event` that we gave, in percent. Every `rain_pct` in the forecast is of 0.2 mm, so do not compare
    /// them with this one when `event.min_mm` is something else.
    #[schema(minimum = 5, maximum = 95)]
    said_pct: u8,
    /// Null while `pending`, and when the measurements were not good enough to tell. Never count those either way.
    happened: Option<bool>,
    /// Still waiting for the measurements.
    pending: bool,
    /// Null when nothing measured it.
    measured_by: Option<MeasuredBy>,
    /// Worked out afterwards from archived forecasts. Label it.
    replayed: bool,
}

/// What counts as rain, and so what the chance beside it is of: at least `min_mm` within `period_h` hours. It depends on
/// who measured: a gauge notices smaller amounts than the radar does.
#[derive(Serialize, ToSchema)]
#[schema(as = RainEvent)]
pub(crate) struct RainEventDto {
    /// At least this much, in millimetres.
    min_mm: f64,
    /// In this many hours.
    period_h: u8,
}

impl From<RainEvent> for RainEventDto {
    fn from(e: RainEvent) -> Self {
        Self { min_mm: e.min_mm(), period_h: e.period_h }
    }
}

/// Switch on `kind`.
#[derive(Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum MeasuredBy {
    /// A rain gauge nearby.
    Gauge {
        name: String,
        /// Kilometres from the place asked about.
        distance_km: f64,
    },
    /// The rain radar, over the place itself.
    Radar,
}

#[derive(Serialize, ToSchema)]
#[schema(as = Reliability)]
pub(crate) struct ReliabilityDto {
    replayed: bool,
    event: RainEventDto,
    /// How many days it covers. Below 30, show counts and no percentages.
    days: u32,
    bins: Vec<BinDto>,
    /// Share of the error removed compared with always saying the average, in percent. Null below 30 days.
    skill_pct: Option<f64>,
    /// Gauge readings left out because the gauge missed too many minutes.
    undecided: u32,
}

#[derive(Serialize, ToSchema)]
#[schema(as = Bin)]
pub(crate) struct BinDto {
    /// The average of the chances we gave in this bin, in percent. They were of `event`.
    said_pct: f64,
    /// How often it happened.
    happened: u32,
    /// Out of how many times we said so.
    of: u32,
}

impl From<Check> for CheckDto {
    fn from(c: Check) -> Self {
        Self {
            date: c.date,
            window: c.window.into(),
            issued_at: c.issued_at.into(),
            event: c.event.into(),
            said_pct: pct(c.said),
            happened: c.happened,
            pending: c.pending,
            measured_by: c.truth.map(|truth| match truth {
                Truth::Gauge { name, distance_km } => {
                    MeasuredBy::Gauge { name, distance_km: round(distance_km.into(), 0.1) }
                }
                Truth::Radar => MeasuredBy::Radar,
            }),
            replayed: c.replayed,
        }
    }
}

impl From<Reliability> for ReliabilityDto {
    fn from(r: Reliability) -> Self {
        let bins = r.bins.iter().map(|b| BinDto {
            said_pct: round(b.said * 100.0, 1.0),
            happened: b.happened,
            of: b.of,
        });
        Self {
            replayed: r.replayed,
            event: r.event.into(),
            days: r.days,
            bins: bins.collect(),
            skill_pct: r.skill.map(|s| round(s * 100.0, 1.0)),
            undecided: r.undecided,
        }
    }
}

/// How our forecasts turned out, here and across the region.
#[utoipa::path(get, path = "/v1/receipts", tag = "receipts", params(Here), responses(
    (status = 200, description = "The receipts. Empty lists mean nothing has been scored yet", body = ReceiptsDto),
    (status = "4XX", description = "The request needs fixing, is over the limit, or no region covers the place", body = ProblemBody, content_type = "application/problem+json"),
    (status = 429, response = TooManyRequests),
    (status = "5XX", description = "The scores are unavailable", body = ProblemBody, content_type = "application/problem+json"),
))]
pub(crate) async fn receipts(
    State(app): State<App>,
    _limit: RateLimited,
    Query(here): Query<Here>,
) -> Result<Json<ReceiptsDto>, Problem> {
    let asked = here.resolve(&app)?;
    let receipts = asked.region.receipts(&app.ports, asked.cell, asked.now).await?;
    let receipts = receipts.unwrap_or(Receipts { here: Vec::new(), region: Vec::new(), sources: Vec::new() });
    let marks = marks(asked.scene(), &receipts);
    let speaker = asked.speaker(mood_at(&app, &asked).await);
    Ok(Json(ReceiptsDto {
        time_zone: asked.time_zone(),
        mood: speaker.mood(),
        worst_miss: marks.worst_miss.and_then(|say| speaker.line(&say)),
        score: marks.score.and_then(|say| speaker.line(&say)),
        undecided_calls: marks.undecided_calls,
        here: marks.fortnight.into_iter().map(CheckDto::from).collect(),
        region: marks.region.into_iter().map(ReliabilityDto::from).collect(),
        sources: receipts.sources,
    }))
}
