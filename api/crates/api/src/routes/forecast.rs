use crate::{
    App,
    client::RateLimited,
    dto::{CellPoint, Here, Range, Sentence, Utc, Window, pct, round},
    extract::{Json, Query},
    gather::{near_forecast, optional},
    problem::{Problem, ProblemBody, TooManyRequests},
};
use axum::extract::State;
use serde::Serialize;
use sl_core::{
    ChanceOf, Error, Hour, Input, Mood, NearForecast, Source, WarningStatus, Warnings, source::credit,
};
use sl_engine::{forecast::Day, voice};
use utoipa::ToSchema;

/// The first days at one place.
#[derive(Serialize, ToSchema)]
pub(crate) struct Forecast {
    region: String,
    /// For showing local times.
    time_zone: String,
    cell: CellPoint,
    /// The place the numbers are really for.
    site: SiteDto,
    /// When the newest input was made.
    issued_at: Utc,
    /// When the oldest input still in use was made. Show this one's age.
    oldest_at: Utc,
    /// False when the usual source is late and a raw model stands in.
    calibrated: bool,
    /// How the whole screen should speak.
    mood: Mood,
    /// Show the way to the official warnings above everything else, the headline included. True when an official
    /// warning is in force, when the forecast itself has something severe in the next 24 hours, and when too much is
    /// missing to rule that out. On any other `hazard`, show it right under the headline.
    official_first: bool,
    headline: Sentence,
    /// The chance behind the headline. Null when it has none, or none worth showing.
    chance: Option<ChanceDto>,
    /// How calls like this one turned out. Link it to the receipts. Null until there are enough days.
    track_record: Option<Sentence>,
    /// After this the sentences may be wrong. Show the hours and their age instead.
    valid_until: Utc,
    /// Shown under the headline, most useful first.
    beside: Vec<Sentence>,
    warnings: WarningsDto,
    days: Vec<DayDto>,
    /// Clock hours in order.
    hours: Vec<HourDto>,
    /// Inputs we should have and do not. Say so rather than showing a gap or a zero.
    missing: Vec<Input>,
    sources: Vec<Source>,
}

/// A dry headline comes with the chance of rain in the hours it calls dry, so say which hours.
#[derive(Serialize, ToSchema)]
#[schema(as = HeadlineChance)]
pub(crate) struct ChanceDto {
    /// Percent, 5 to 95 in steps of 5.
    #[schema(minimum = 5, maximum = 95, example = 70)]
    pct: u8,
    of: ChanceOf,
    window: Window,
}

#[derive(Serialize, ToSchema)]
#[schema(as = Site)]
pub(crate) struct SiteDto {
    name: Option<String>,
    /// Kilometres from the middle of `cell`.
    distance_km: f64,
    /// Metres above sea level.
    altitude_m: f64,
}

/// Official warnings are linked to, never graded or reworded.
#[derive(Serialize, ToSchema)]
#[schema(as = Warnings)]
pub(crate) struct WarningsDto {
    status: WarningStatus,
    checked_at: Option<Utc>,
    /// The official page.
    url: String,
    /// Official titles, word for word. With status `stale` they are from the last check that worked.
    active: Vec<String>,
    /// When the last of them ends. From then on an old copy must not show them.
    active_until: Option<Utc>,
}

/// One local calendar day. The numbers for today are for what is left of it.
#[derive(Serialize, ToSchema)]
#[schema(as = Day)]
pub(crate) struct DayDto {
    /// Local date.
    #[schema(format = Date, example = "2026-12-25")]
    date: String,
    from: Utc,
    to: Utc,
    /// The coldest hour in whole °C, by the middle of its range.
    low_c: Option<i16>,
    /// The warmest hour in whole °C, by the middle of its range.
    high_c: Option<i16>,
    /// Percent chance of 0.2 mm or more that day, when the source publishes one. Snow counts, as the water in it.
    rain_pct: Option<u8>,
    /// The highest percent chance of snow in any one hour, so the chance for the day is at least this. Any snow
    /// counts, also when none of it settles.
    snow_pct: Option<u8>,
    /// Absent when the sun does not rise that day.
    sunrise: Option<Utc>,
    sunset: Option<Utc>,
}

/// Amounts, chances and gusts cover the hour from `at`. The rest is for `at` itself. Null means not known. Chances
/// stop at 5 and 95, so a 5 can mean next to nothing.
#[derive(Serialize, ToSchema)]
#[schema(as = Hour)]
pub(crate) struct HourDto {
    at: Utc,
    /// °C.
    temp_c: Option<Range>,
    /// How warm it feels, °C.
    feels_c: Option<Range>,
    /// Percent chance of 0.2 mm or more, 5 to 95 in steps of 5. Snow counts, as the water in it.
    #[schema(minimum = 5, maximum = 95)]
    rain_pct: Option<u8>,
    /// Percent chance of any snow that can be measured, also when none of it settles.
    snow_pct: Option<u8>,
    /// Percent chance of lightning nearby.
    lightning_pct: Option<u8>,
    /// Metres per second, 10 m above the ground.
    wind_ms: Option<Range>,
    /// The strongest gust in the hour, metres per second.
    gust_ms: Option<Range>,
    /// Where the wind comes from, degrees clockwise from north.
    wind_from_deg: Option<f64>,
    /// Relative humidity, percent.
    humidity_pct: Option<Range>,
    /// Percent of the sky that is covered.
    cloud_pct: Option<Range>,
    /// How far one can see, metres.
    visibility_m: Option<Range>,
    /// Hectopascals at sea level.
    pressure_hpa: Option<f64>,
    /// UV index.
    uv: Option<f64>,
}

impl From<&Hour> for HourDto {
    fn from(h: &Hour) -> Self {
        let range = |s: &Option<sl_core::Spread>, scale, step| s.as_ref().map(|s| Range::of(s, scale, step));
        let number = |v: Option<f32>, step| v.map(|v| round(v.into(), step));
        Self {
            at: h.at.into(),
            temp_c: range(&h.temp_c, 1.0, 0.1),
            feels_c: range(&h.feels_c, 1.0, 0.1),
            rain_pct: h.rain_chance().map(pct),
            snow_pct: h.snow.map(pct),
            lightning_pct: h.lightning.map(pct),
            wind_ms: range(&h.wind_ms, 1.0, 0.1),
            gust_ms: range(&h.gust_ms, 1.0, 0.1),
            wind_from_deg: number(h.wind_from_deg, 1.0),
            humidity_pct: range(&h.humidity, 100.0, 1.0),
            cloud_pct: range(&h.cloud, 100.0, 1.0),
            visibility_m: range(&h.visibility_m, 1.0, 100.0),
            pressure_hpa: number(h.pressure_hpa, 1.0),
            uv: number(h.uv, 0.1),
        }
    }
}

impl From<Day> for DayDto {
    fn from(d: Day) -> Self {
        Self {
            date: d.date,
            from: d.from.into(),
            to: d.to.into(),
            low_c: d.low_c,
            high_c: d.high_c,
            rain_pct: d.rain.map(pct),
            snow_pct: d.snow.map(pct),
            sunrise: d.sunrise.map(Utc),
            sunset: d.sunset.map(Utc),
        }
    }
}

impl From<Warnings> for WarningsDto {
    fn from(w: Warnings) -> Self {
        Self {
            status: w.status,
            checked_at: w.checked_at.map(Utc),
            url: w.url,
            active: w.active,
            active_until: w.active_until.map(Utc),
        }
    }
}

/// The forecast for the first days, one sentence first.
#[utoipa::path(get, path = "/v1/forecast", tag = "forecast", params(Here), responses(
    (status = 200, description = "The forecast", body = Forecast),
    (status = "4XX", description = "The request needs fixing, is over the limit, or no region covers the place", body = ProblemBody, content_type = "application/problem+json"),
    (status = 429, response = TooManyRequests),
    (status = "5XX", description = "No forecast is available", body = ProblemBody, content_type = "application/problem+json"),
))]
pub(crate) async fn forecast(
    State(app): State<App>,
    _limit: RateLimited,
    Query(here): Query<Here>,
) -> Result<Json<Forecast>, Problem> {
    let asked = here.resolve(&app)?;
    let (region, cell, now) = (asked.region, asked.cell, asked.now);
    let near = near_forecast(&app, region, cell, now).await?;
    let warnings = region.warnings(&app.ports, cell, now).await;
    let receipts = optional(&app, "receipts", region.receipts(&app.ports, cell, now).await).flatten();

    let mood = voice::mood(asked.scene(), Some(&near), &warnings, asked.plain);
    let official_first = voice::official_first(asked.scene(), Some(&near), &warnings);
    let speaker = asked.speaker(mood);
    let brief = sl_engine::forecast::brief(asked.scene(), &near, &warnings, mood, receipts.as_ref());
    let headline = speaker.line(&brief.headline).ok_or(Error::Internal("the headline may not be said"))?;

    let NearForecast { site, issued_at, oldest_at, calibrated, hours, missing, mut sources, .. } = near;
    credit(&mut sources, warnings.sources.iter().cloned());
    credit(&mut sources, receipts.into_iter().flat_map(|r| r.sources));
    Ok(Json(Forecast {
        region: region.info().id.to_owned(),
        time_zone: asked.time_zone(),
        cell: cell.into(),
        site: SiteDto {
            name: site.name,
            distance_km: round(site.distance_km.into(), 0.1),
            altitude_m: round(site.altitude_m.into(), 1.0),
        },
        issued_at: issued_at.into(),
        oldest_at: oldest_at.into(),
        calibrated,
        mood: speaker.mood(),
        official_first,
        headline,
        chance: brief.chance.map(|c| ChanceDto { pct: pct(c.chance), of: c.of, window: c.window.into() }),
        track_record: brief.track_record.and_then(|say| speaker.line(&say)),
        valid_until: brief.valid_until.into(),
        beside: speaker.lines(&brief.beside),
        warnings: warnings.into(),
        days: brief.days.into_iter().map(DayDto::from).collect(),
        hours: hours.iter().map(HourDto::from).collect(),
        missing,
        sources,
    }))
}
