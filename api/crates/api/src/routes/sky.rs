use crate::{
    App,
    client::RateLimited,
    dto::{Here, Sentence, Utc, Window, pct, round},
    extract::{Json, Query},
    gather::{near_forecast, optional},
    problem::{Problem, ProblemBody, TooManyRequests},
};
use axum::extract::State;
use serde::Serialize;
use sl_core::{Input, Mood, Probability, Source, source::credit};
use sl_engine::{
    Label,
    sky::{Live, SkyMomentKind, Sun, is_fresh},
    voice,
};
use utoipa::ToSchema;

/// The sky now, and anything worth looking up for.
#[derive(Serialize, ToSchema)]
pub(crate) struct SkyDto {
    time_zone: String,
    mood: Mood,
    /// When the oldest forecast input behind it was made. Null without a forecast.
    oldest_at: Option<Utc>,
    /// False when a raw model stands in for the usual forecast.
    calibrated: Option<bool>,
    sun: SunDto,
    live: LiveDto,
    moments: Vec<SkyMomentDto>,
    /// When the radar frame used here was measured. Null when there was none.
    radar_at: Option<Utc>,
    missing: Vec<Input>,
    sources: Vec<Source>,
}

#[derive(Serialize, ToSchema)]
#[schema(as = Sun)]
pub(crate) struct SunDto {
    /// Degrees clockwise from true north.
    bearing_deg: f64,
    /// Degrees above the horizon. Negative when it is down.
    altitude_deg: f64,
    /// Today's sunrise. Null when the sun stays up or down all day.
    rises: Option<Utc>,
    /// Today's sunset. Null when the sun stays up or down all day.
    sets: Option<Utc>,
}

/// What to draw this hour. Null means not known, so do not draw it.
#[derive(Serialize, ToSchema)]
#[schema(as = LiveSky)]
pub(crate) struct LiveDto {
    /// Percent of the sky that is covered.
    cloud_pct: Option<f64>,
    /// Millimetres an hour, from the radar when there is a fresh frame, or else from the forecast.
    rain_mm_h: Option<f64>,
    /// Percent chance of any snow that can be measured.
    snow_pct: Option<u8>,
    /// Metres per second, 10 m above the ground.
    wind_ms: Option<f64>,
    /// Where the wind comes from, degrees clockwise from north.
    wind_from_deg: Option<f64>,
    /// How far one can see, metres.
    visibility_m: Option<f64>,
}

#[derive(Serialize, ToSchema)]
#[schema(as = SkyMoment)]
pub(crate) struct SkyMomentDto {
    kind: SkyMomentKind,
    label: Label,
    line: Sentence,
    window: Option<Window>,
}

impl From<Sun> for SunDto {
    fn from(s: Sun) -> Self {
        Self {
            bearing_deg: round(s.bearing_deg.into(), 0.1),
            altitude_deg: round(s.altitude_deg.into(), 0.1),
            rises: s.rises.map(Utc),
            sets: s.sets.map(Utc),
        }
    }
}

impl From<Live> for LiveDto {
    fn from(l: Live) -> Self {
        let number = |v: Option<f32>, scale: f64, step| v.map(|v| round(f64::from(v) * scale, step));
        Self {
            cloud_pct: number(l.cloud, 100.0, 1.0),
            rain_mm_h: number(l.rain_mm_h, 1.0, 0.1),
            snow_pct: l.snow_chance.and_then(|p| Probability::clamped(p.into())).map(pct),
            wind_ms: number(l.wind_ms, 1.0, 0.1),
            wind_from_deg: number(l.wind_from_deg, 1.0, 1.0),
            visibility_m: number(l.visibility_m, 1.0, 100.0),
        }
    }
}

/// Live sky, rainbow, sunset and first frost.
#[utoipa::path(get, path = "/v1/sky", tag = "sky", params(Here), responses(
    (status = 200, description = "The sky", body = SkyDto),
    (status = "4XX", description = "The request needs fixing, is over the limit, or no region covers the place", body = ProblemBody, content_type = "application/problem+json"),
    (status = 429, response = TooManyRequests),
    (status = "5XX", description = "Nothing is known about the sky", body = ProblemBody, content_type = "application/problem+json"),
))]
pub(crate) async fn sky(
    State(app): State<App>,
    _limit: RateLimited,
    Query(here): Query<Here>,
) -> Result<Json<SkyDto>, Problem> {
    let asked = here.resolve(&app)?;
    let (region, cell, now) = (asked.region, asked.cell, asked.now);
    let near = near_forecast(&app, region, cell, now).await.ok();
    let radar = optional(&app, "radar", region.radar(&app.ports, cell, now).await).flatten();
    // An older frame says nothing about now, so it is neither used nor credited.
    let radar = radar.filter(|frame| is_fresh(frame, now));
    let frost = optional(&app, "frost", region.frost(&app.ports, cell, now).await).flatten();
    let warnings = region.warnings(&app.ports, cell, now).await;

    let sky =
        sl_engine::sky::sky(asked.scene(), near.as_ref(), radar.as_ref(), frost.as_ref().map(|f| f.seen));
    let speaker = asked.speaker(voice::mood(asked.scene(), near.as_ref(), &warnings, asked.plain));
    let frost = frost.filter(|_| sky.moments.iter().any(|m| m.kind == SkyMomentKind::FirstFrost));
    let moments = sky.moments.into_iter().filter_map(|m| {
        Some(SkyMomentDto {
            kind: m.kind,
            label: m.label,
            line: speaker.line(&m.say)?,
            window: m.window.map(Window::from),
        })
    });
    let moments = moments.collect();
    let mut missing = near.as_ref().map_or_else(|| vec![Input::Cloud, Input::Rain], |n| n.missing.clone());
    if radar.is_none() {
        missing.push(Input::Radar);
    }
    let radar_at = radar.as_ref().map(|r| Utc(r.at));
    let (oldest_at, calibrated) = near.as_ref().map(|n| (Utc(n.oldest_at), n.calibrated)).unzip();
    let mut sources = Vec::new();
    credit(&mut sources, near.into_iter().flat_map(|n| n.sources));
    credit(&mut sources, radar.into_iter().flat_map(|r| r.sources));
    credit(&mut sources, frost.into_iter().flat_map(|f| f.sources));
    Ok(Json(SkyDto {
        time_zone: asked.time_zone(),
        mood: speaker.mood(),
        oldest_at,
        calibrated,
        sun: sky.sun.into(),
        live: sky.live.into(),
        moments,
        radar_at,
        missing,
        sources,
    }))
}
