use crate::{
    App,
    client::{Country, RateLimited},
    dto::{Here, Sentence, Utc, pct},
    extract::{Json, Query},
    gather::near_forecast,
    problem::{Problem, ProblemBody, ServiceUnavailable, TooManyRequests},
};
use axum::extract::State;
use serde::Serialize;
use sl_core::{Input, Mood, OutlookPart, Source, source::credit};
use sl_engine::{forecast::second_opinion, voice};
use utoipa::ToSchema;

/// Two weeks in six-hour parts, from several global models together. In the first days it is a second opinion
/// beside the forecast; after that it is the forecast.
#[derive(Serialize, ToSchema)]
pub(crate) struct OutlookDto {
    time_zone: String,
    issued_at: Utc,
    mood: Mood,
    /// Where it disagrees with the forecast for the same hours. Two numbers side by side, each with its credit.
    second_opinion: Option<Sentence>,
    parts: Vec<PartDto>,
    /// Whether any part includes Google WeatherNext 3. If so, show its credit line from `sources`.
    includes_weathernext: bool,
    missing: Vec<Input>,
    sources: Vec<Source>,
}

/// Six hours, rounded. Null means not known.
#[derive(Serialize, ToSchema)]
#[schema(as = OutlookPart)]
pub(crate) struct PartDto {
    from: Utc,
    to: Utc,
    /// °C. One time in ten the coldest hour is colder than this.
    low_c: Option<i16>,
    /// °C. One time in ten the warmest hour is warmer than this.
    high_c: Option<i16>,
    /// Percent chance of 0.5 mm or more in the six hours, 5 to 95 in steps of 5.
    #[schema(minimum = 5, maximum = 95)]
    rain_pct: Option<u8>,
    /// The average wind over the six hours, metres per second.
    wind_ms: Option<u16>,
    /// Percent of the sky that is covered, on average, in tens.
    cloud_pct: Option<u8>,
    /// How many independent forecasting systems are behind it.
    systems: u8,
}

impl From<OutlookPart> for PartDto {
    fn from(p: OutlookPart) -> Self {
        Self {
            from: p.window.from.into(),
            to: p.window.to.into(),
            low_c: p.low_c,
            high_c: p.high_c,
            rain_pct: p.rain.map(pct),
            wind_ms: p.wind_ms,
            cloud_pct: p.cloud_pct,
            systems: p.systems,
        }
    }
}

/// Two weeks ahead, in day parts.
#[utoipa::path(get, path = "/v1/outlook", tag = "forecast", params(Here), responses(
    (status = 200, description = "The outlook", body = OutlookDto),
    (status = "4XX", description = "The request needs fixing, is over the limit, or no region covers the place", body = ProblemBody, content_type = "application/problem+json"),
    (status = 429, response = TooManyRequests),
    (status = "5XX", description = "No outlook is available, today's allowance is used up, or it is being fetched", body = ProblemBody, content_type = "application/problem+json"),
    (status = 503, response = ServiceUnavailable),
))]
pub(crate) async fn outlook(
    State(app): State<App>,
    _limit: RateLimited,
    Country(country): Country,
    Query(here): Query<Here>,
) -> Result<Json<OutlookDto>, Problem> {
    let asked = here.resolve(&app)?;
    let (region, cell, now) = (asked.region, asked.cell, asked.now);
    let outlook = app.outlook.outlook(&app.ports, cell, country.as_deref(), now).await?;
    let near = near_forecast(&app, region, cell, now).await.ok();
    let warnings = region.warnings(&app.ports, cell, now).await;

    let speaker = asked.speaker(voice::mood(asked.scene(), near.as_ref(), &warnings, asked.plain));
    let differs = near.as_ref().and_then(|near| second_opinion(asked.scene(), near, &outlook));
    let differs = differs.and_then(|say| speaker.line(&say));
    let mut sources = outlook.sources;
    if differs.is_some() {
        credit(&mut sources, near.into_iter().flat_map(|n| n.sources));
    }
    Ok(Json(OutlookDto {
        time_zone: asked.time_zone(),
        issued_at: outlook.issued_at.into(),
        mood: speaker.mood(),
        second_opinion: differs,
        parts: outlook.parts.into_iter().map(PartDto::from).collect(),
        includes_weathernext: outlook.includes_weathernext,
        missing: outlook.missing,
        sources,
    }))
}
