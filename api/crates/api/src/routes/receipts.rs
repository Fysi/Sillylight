use crate::{
    App,
    client::RateLimited,
    dto::{Here, Sentence, Utc, Window, pct, round},
    extract::{Json, Query},
    problem::{Problem, ProblemBody},
};
use axum::extract::State;
use serde::Serialize;
use sl_core::{Check, Mood, RainEvent, Receipts, Source, Truth};
use sl_engine::receipts::{Reliability, marks};
use utoipa::ToSchema;

/// What we said the evening before, against what fell.
#[derive(Serialize, ToSchema)]
pub(crate) struct ReceiptsDto {
    mood: Mood,
    /// The score, then the worst recent miss.
    lines: Vec<Sentence>,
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
    #[schema(minimum = 5, maximum = 95)]
    said_pct: u8,
    /// Null when the measurements were not good enough to tell. Never count those either way.
    happened: Option<bool>,
    measured_by: MeasuredBy,
    /// Worked out afterwards from archived forecasts. Label it.
    replayed: bool,
}

/// What counts as rain in this check.
#[derive(Serialize, ToSchema)]
#[schema(as = RainEvent)]
pub(crate) struct RainEventDto {
    min_mm: f64,
    period_h: u8,
}

impl From<RainEvent> for RainEventDto {
    fn from(e: RainEvent) -> Self {
        Self { min_mm: e.min_mm(), period_h: e.period_h }
    }
}

#[derive(Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum MeasuredBy {
    Gauge { name: String, distance_km: f64 },
    Radar,
}

#[derive(Serialize, ToSchema)]
#[schema(as = Reliability)]
pub(crate) struct ReliabilityDto {
    replayed: bool,
    /// Below 30, show counts and no percentages.
    days: u32,
    bins: Vec<BinDto>,
    /// Share of the error removed compared with always saying the average, in percent. Null below 30 days.
    skill_pct: Option<f64>,
}

#[derive(Serialize, ToSchema)]
#[schema(as = Bin)]
pub(crate) struct BinDto {
    /// The average chance we gave in this bin.
    said_pct: f64,
    happened: u32,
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
            measured_by: match c.truth {
                Truth::Gauge { name, distance_km } => {
                    MeasuredBy::Gauge { name, distance_km: round(distance_km.into(), 0.1) }
                }
                Truth::Radar => MeasuredBy::Radar,
            },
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
            days: r.days,
            bins: bins.collect(),
            skill_pct: r.skill.map(|s| round(s * 100.0, 1.0)),
        }
    }
}

/// How our forecasts turned out, here and across the region.
#[utoipa::path(get, path = "/v1/receipts", tag = "receipts", params(Here), responses(
    (status = 200, description = "The receipts. Empty lists mean nothing has been scored yet", body = ReceiptsDto),
    (status = "4XX", description = "The request needs fixing, is over the limit, or no region covers the place", body = ProblemBody, content_type = "application/problem+json"),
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
    // Nothing here is advice about the weather to come, so only the user's own setting matters.
    let speaker = asked.speaker(if asked.plain { Mood::Plain } else { Mood::Witty });
    Ok(Json(ReceiptsDto {
        mood: speaker.mood(),
        lines: speaker.lines(&marks.lines),
        here: marks.fortnight.into_iter().map(CheckDto::from).collect(),
        region: marks.region.into_iter().map(ReliabilityDto::from).collect(),
        sources: receipts.sources,
    }))
}
