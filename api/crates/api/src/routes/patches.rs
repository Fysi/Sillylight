//! Your Patch. A pin arrives in a body, is used once and is forgotten. No install token is asked for, so nothing
//! links a patch to a phone.

use crate::{
    App,
    client::RateLimited,
    dto::{CellPoint, Sentence, Utc, Voice, Window, pct, round},
    extract::Json,
    problem::{Problem, ProblemBody},
    routes::forecast::optional,
};
use axum::{extract::State, http::StatusCode};
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use serde::{Deserialize, Serialize};
use sl_core::{
    Cell, Error, ExactPin, Input, Mood, Patch, Preview, Result, Scan, Source, UnixTime,
    ports::{Caps, Spend},
    scan::{PatchPoint, StandingOn, Survey},
    source::credit,
    time::HOUR,
};
use sl_engine::{
    garden::{GardenHour, Season, Seat, garden},
    voice,
};
use utoipa::ToSchema;

/// Sending this is the only time an exact position leaves the phone.
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PreviewRequest {
    #[schema(value_type = Pin)]
    pin: ExactPin,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PatchRequest {
    #[schema(value_type = Pin)]
    pin: ExactPin,
    #[serde(default = "ground")]
    standing_on: StandingOn,
}

fn ground() -> StandingOn {
    StandingOn::Ground
}

/// An exact position in degrees, as many decimals as you have.
#[derive(ToSchema)]
#[allow(dead_code, reason = "only describes ExactPin")]
pub(crate) struct Pin {
    #[schema(minimum = -90, maximum = 90, example = 51.4779)]
    lat: f64,
    #[schema(minimum = -180, maximum = 180, example = -0.0015)]
    lon: f64,
}

/// Switch on `status`.
#[derive(Serialize, ToSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
pub(crate) enum PreviewReply {
    Ready {
        preview: Box<PreviewDto>,
    },
    /// This area's scan is being fetched. Send the same request again after the wait; nothing was kept.
    Preparing {
        retry_after_secs: u32,
    },
    /// Nobody has flown a scan here, or we may not use it.
    NotCovered,
    SourceBusy {
        retry_after_secs: u32,
    },
}

/// Switch on `status`. The meanings are the same as for a preview.
#[derive(Serialize, ToSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
pub(crate) enum PatchReply {
    Ready { patch: Box<PatchDto> },
    Preparing { retry_after_secs: u32 },
    NotCovered,
    SourceBusy { retry_after_secs: u32 },
}

/// Heights around the pin, for drawing the relief and its moving shade.
#[derive(Serialize, ToSchema)]
#[schema(as = Preview)]
pub(crate) struct PreviewDto {
    survey: SurveyDto,
    width: u16,
    height: u16,
    cell_m: f64,
    /// Base64 of little-endian 16-bit numbers, row by row from the north-west corner: centimetres above
    /// `base_m`, buildings and trees included. 65535 is a gap.
    heights_cm: String,
    /// The same grid without buildings and trees.
    ground_cm: String,
    base_m: f64,
    /// Where the pin landed, in cells from the north-west corner.
    pin_col: f64,
    pin_row: f64,
    /// `lat = a + b*col + c*row`, then the same three for `lon`.
    to_lat_lon: Vec<f64>,
    /// Degrees clockwise from true north to the top of the grid.
    grid_north_deg: f64,
    /// Base64 PNG of the same view, shaded, for clients that do not draw their own.
    relief_png: String,
}

#[derive(Serialize, Deserialize, ToSchema)]
#[schema(as = Survey)]
pub(crate) struct SurveyDto {
    id: String,
    name: String,
    /// As its publisher puts it. Show it: a new extension will not be in an old scan.
    #[schema(example = "2016 to 2022")]
    flown: String,
    cell_m: f64,
    source: Source,
}

/// The sky from an area about 5 m across. Keep it on the phone and send it back with questions about it. It can
/// reveal where it was made, so treat it like an address.
#[derive(Serialize, Deserialize, ToSchema)]
#[schema(as = Patch)]
pub(crate) struct PatchDto {
    version: u16,
    made_at: Utc,
    survey: SurveyDto,
    standing_on: StandingOn,
    /// Height of what is overhead at ground level: a roof, a tree or a parked van.
    covered_by_m: Option<f64>,
    /// Share of the surroundings that the scan covers. Gaps count as open sky, so say so when it is low.
    coverage_pct: f64,
    /// The middle first.
    points: Vec<PointDto>,
}

#[derive(Serialize, Deserialize, ToSchema)]
#[schema(as = PatchPoint)]
pub(crate) struct PointDto {
    east_m: f64,
    north_m: f64,
    /// Share of the sky that is open.
    sky_pct: f64,
    /// Base64 of 720 little-endian 16-bit numbers: skyline height in hundredths of a degree, every half degree
    /// clockwise from true north.
    skyline: String,
}

fn pack(numbers: &[u16]) -> String {
    BASE64.encode(numbers.iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<u8>>())
}

impl From<Survey> for SurveyDto {
    fn from(s: Survey) -> Self {
        Self {
            id: s.id,
            name: s.name,
            flown: s.flown,
            cell_m: round(s.cell_m.into(), 0.01),
            source: s.source,
        }
    }
}

impl From<Preview> for PreviewDto {
    fn from(p: Preview) -> Self {
        Self {
            survey: p.survey.into(),
            width: p.width,
            height: p.height,
            cell_m: round(p.cell_m.into(), 0.01),
            heights_cm: pack(&p.heights_cm),
            ground_cm: pack(&p.ground_cm),
            base_m: round(p.base_m.into(), 0.01),
            pin_col: round(p.pin_col.into(), 0.01),
            pin_row: round(p.pin_row.into(), 0.01),
            to_lat_lon: p.to_lat_lon.to_vec(),
            grid_north_deg: round(p.grid_north_deg.into(), 0.001),
            relief_png: BASE64.encode(&p.relief_png),
        }
    }
}

impl From<Patch> for PatchDto {
    fn from(p: Patch) -> Self {
        let points = p.points.iter().map(|point| PointDto {
            east_m: round(point.east_m.into(), 0.01),
            north_m: round(point.north_m.into(), 0.01),
            sky_pct: round(f64::from(point.sky_view) * 100.0, 0.1),
            skyline: pack(&point.skyline_cdeg),
        });
        Self {
            version: p.version,
            made_at: p.made_at.into(),
            standing_on: p.standing_on,
            covered_by_m: p.covered_by_m.map(|m| round(m.into(), 0.1)),
            coverage_pct: round(f64::from(p.coverage) * 100.0, 1.0),
            points: points.collect(),
            survey: p.survey.into(),
        }
    }
}

impl TryFrom<PatchDto> for Patch {
    type Error = Error;

    #[allow(clippy::cast_possible_truncation, reason = "f32 is plenty for metres")]
    fn try_from(p: PatchDto) -> Result<Self> {
        if p.version != Self::VERSION {
            return Err(Error::InvalidInput("this patch was made by another version; make it again"));
        }
        if p.points.is_empty() || p.points.len() > Self::MAX_POINTS {
            return Err(Error::InvalidInput("a patch has 1 to 32 points"));
        }
        let share = |v: f64| (0.0..=100.0).contains(&v).then_some((v / 100.0) as f32);
        let metres = |v: f64| (-50.0..=50.0).contains(&v).then_some(v as f32);
        let point = |d: PointDto| {
            let bytes = BASE64.decode(&d.skyline).ok()?;
            let skyline_cdeg: Vec<u16> =
                bytes.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect();
            let whole = bytes.len() == Self::BEARINGS * 2 && skyline_cdeg.iter().all(|a| *a <= 9_000);
            Some(PatchPoint {
                east_m: metres(d.east_m)?,
                north_m: metres(d.north_m)?,
                sky_view: share(d.sky_pct)?,
                skyline_cdeg: whole.then_some(skyline_cdeg)?,
            })
        };
        let damaged = Error::InvalidInput("this patch is damaged; make it again");
        Ok(Self {
            version: p.version,
            made_at: p.made_at.0,
            survey: Survey {
                id: p.survey.id,
                name: p.survey.name,
                flown: p.survey.flown,
                cell_m: p.survey.cell_m as f32,
                source: p.survey.source,
            },
            standing_on: p.standing_on,
            covered_by_m: p.covered_by_m.map(|m| m as f32),
            coverage: share(p.coverage_pct).ok_or(damaged.clone())?,
            points: p.points.into_iter().map(point).collect::<Option<_>>().ok_or(damaged)?,
        })
    }
}

/// The region's patch maker, once today's allowance has been checked.
async fn admit(app: &App, pin: &ExactPin) -> Result<Option<Cell>> {
    let cell = pin.cell();
    if app.region_at(cell)?.patch_maker().is_none() {
        return Ok(None);
    }
    spend(app, "patches", "patches", app.limits.patches_per_day).await?;
    Ok(Some(cell))
}

/// Takes one from a daily allowance, or says when to come back.
pub(crate) async fn spend(app: &App, account: &str, what: &'static str, per_day: f64) -> Result<()> {
    let now = app.now();
    match app.ports.db.spend(account, 1.0, Caps::daily(per_day), now).await? {
        Spend::Granted => Ok(()),
        Spend::Refused { retry_at } => {
            let retry_after_secs = u32::try_from(retry_at.since(now)).unwrap_or(1).max(1);
            Err(Error::OverBudget { what, retry_after_secs })
        }
    }
}

/// The relief around a pin, for placing it exactly.
#[utoipa::path(post, path = "/v1/patches/preview", tag = "patches", request_body = PreviewRequest, responses(
    (status = 200, description = "The relief, or why there is none", body = PreviewReply),
    (status = 202, description = "Being fetched; ask again", body = PreviewReply),
    (status = "4XX", description = "The request needs fixing, is over the limit, or no region covers the place", body = ProblemBody, content_type = "application/problem+json"),
    (status = "5XX", description = "Today's allowance is used up, or something broke", body = ProblemBody, content_type = "application/problem+json"),
))]
pub(crate) async fn preview(
    State(app): State<App>,
    _limit: RateLimited,
    Json(asked): Json<PreviewRequest>,
) -> Result<(StatusCode, Json<PreviewReply>), Problem> {
    let Some(cell) = admit(&app, &asked.pin).await? else {
        return Ok((StatusCode::OK, Json(PreviewReply::NotCovered)));
    };
    let maker = app.region_at(cell)?.patch_maker().ok_or(Error::NotCovered)?;
    Ok(match maker.preview(&app.ports, &asked.pin).await? {
        Scan::Ready(p) => (StatusCode::OK, Json(PreviewReply::Ready { preview: Box::new(p.into()) })),
        Scan::Preparing { retry_after_secs } => {
            (StatusCode::ACCEPTED, Json(PreviewReply::Preparing { retry_after_secs }))
        }
        Scan::NotCovered => (StatusCode::OK, Json(PreviewReply::NotCovered)),
        Scan::Busy { retry_after_secs } => {
            (StatusCode::OK, Json(PreviewReply::SourceBusy { retry_after_secs }))
        }
    })
}

/// Work out the sky from a pin. The server keeps neither the pin nor the answer.
#[utoipa::path(post, path = "/v1/patches", tag = "patches", request_body = PatchRequest, responses(
    (status = 200, description = "The patch, or why there is none", body = PatchReply),
    (status = 202, description = "Being fetched; ask again", body = PatchReply),
    (status = "4XX", description = "The request needs fixing, is over the limit, or no region covers the place", body = ProblemBody, content_type = "application/problem+json"),
    (status = "5XX", description = "Today's allowance is used up, or something broke", body = ProblemBody, content_type = "application/problem+json"),
))]
pub(crate) async fn build(
    State(app): State<App>,
    _limit: RateLimited,
    Json(asked): Json<PatchRequest>,
) -> Result<(StatusCode, Json<PatchReply>), Problem> {
    let Some(cell) = admit(&app, &asked.pin).await? else {
        return Ok((StatusCode::OK, Json(PatchReply::NotCovered)));
    };
    let maker = app.region_at(cell)?.patch_maker().ok_or(Error::NotCovered)?;
    Ok(match maker.build(&app.ports, &asked.pin, asked.standing_on).await? {
        Scan::Ready(p) => (StatusCode::OK, Json(PatchReply::Ready { patch: Box::new(p.into()) })),
        Scan::Preparing { retry_after_secs } => {
            (StatusCode::ACCEPTED, Json(PatchReply::Preparing { retry_after_secs }))
        }
        Scan::NotCovered => (StatusCode::OK, Json(PatchReply::NotCovered)),
        Scan::Busy { retry_after_secs } => {
            (StatusCode::OK, Json(PatchReply::SourceBusy { retry_after_secs }))
        }
    })
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SunRequest {
    /// The rounded place, never the pin. Close enough for the sun's position and the cloud forecast.
    cell: CellPoint,
    patch: PatchDto,
    /// Local date. Defaults to today.
    #[schema(format = Date, example = "2027-06-21")]
    date: Option<String>,
    #[serde(default)]
    voice: Voice,
    #[schema(example = "en-GB")]
    locale: Option<String>,
}

/// One day in one patch.
#[derive(Serialize, ToSchema)]
pub(crate) struct GardenDayDto {
    mood: Mood,
    /// Local midnight.
    from: Utc,
    /// Share of the patch in sun under a clear sky, 0 to 100, one for each `step_min` minutes from `from`.
    #[schema(value_type = Vec<u32>)]
    lit_pct: Vec<u16>,
    step_min: u8,
    /// Stretches when most of the patch is lit.
    windows: Vec<Window>,
    hours: Vec<GardenHourDto>,
    /// Where to put the chair.
    best_seat: Option<SeatDto>,
    season: SeasonDto,
    lines: Vec<Sentence>,
    missing: Vec<Input>,
    sources: Vec<Source>,
}

#[derive(Serialize, ToSchema)]
#[schema(as = GardenHour)]
pub(crate) struct GardenHourDto {
    at: Utc,
    /// Minutes lit under a clear sky.
    lit_min: u8,
    /// Chance that the sky is clear enough to notice. Null when there is no cloud forecast that far ahead.
    clear_pct: Option<u8>,
}

#[derive(Serialize, ToSchema)]
#[schema(as = Seat)]
pub(crate) struct SeatDto {
    /// Metres from the middle of the patch.
    east_m: f64,
    north_m: f64,
    lit_min: u16,
    window: Window,
}

/// When the sun leaves the patch and comes back. Dates are a range when nearby points disagree.
#[derive(Serialize, ToSchema)]
#[schema(as = Season)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum SeasonDto {
    /// Some sun every day of the year.
    AllYear,
    Returns {
        earliest: Utc,
        latest: Utc,
    },
    Leaves {
        earliest: Utc,
        latest: Utc,
    },
    /// No direct sun all year.
    Never,
    /// The scan has too many gaps to say.
    Unknown,
}

impl From<Season> for SeasonDto {
    fn from(s: Season) -> Self {
        match s {
            Season::AllYear => Self::AllYear,
            Season::Returns { earliest, latest } => {
                Self::Returns { earliest: earliest.into(), latest: latest.into() }
            }
            Season::Leaves { earliest, latest } => {
                Self::Leaves { earliest: earliest.into(), latest: latest.into() }
            }
            Season::Never => Self::Never,
            Season::Unknown => Self::Unknown,
        }
    }
}

impl From<GardenHour> for GardenHourDto {
    fn from(h: GardenHour) -> Self {
        Self { at: h.at.into(), lit_min: h.lit_min, clear_pct: h.clear.map(pct) }
    }
}

impl From<Seat> for SeatDto {
    fn from(s: Seat) -> Self {
        Self {
            east_m: round(s.east_m.into(), 0.1),
            north_m: round(s.north_m.into(), 0.1),
            lit_min: s.lit_min,
            window: s.window.into(),
        }
    }
}

/// Where the sun falls in a patch on one day, joined to the chance of cloud.
#[utoipa::path(post, path = "/v1/patches/sun", tag = "patches", request_body = SunRequest, responses(
    (status = 200, description = "One day of sun and shade", body = GardenDayDto),
    (status = "4XX", description = "The request needs fixing, is over the limit, or no region covers the place", body = ProblemBody, content_type = "application/problem+json"),
    (status = "5XX", description = "Something broke", body = ProblemBody, content_type = "application/problem+json"),
))]
pub(crate) async fn sun(
    State(app): State<App>,
    _limit: RateLimited,
    Json(body): Json<SunRequest>,
) -> Result<Json<GardenDayDto>, Problem> {
    let cell = Cell::try_from(body.cell)?;
    let asked = crate::dto::Asked::new(&app, cell, body.voice, body.locale.as_deref())?;
    let patch = Patch::try_from(body.patch)?;
    let day = match &body.date {
        // Noon UTC falls on the same date everywhere within 12 hours of Greenwich.
        Some(date) => UnixTime::parse_date(date)?.plus(12 * HOUR),
        None => asked.now,
    };
    let near = optional(&app, "forecast", asked.region.forecast(&app.ports, cell, asked.now).await);
    let warnings = asked.region.warnings(&app.ports, cell, asked.now).await?;
    let day = garden(asked.scene(), &patch, day, near.as_ref());
    let day = day.ok_or(Error::InvalidInput("this patch cannot be read; make it again"))?;

    let speaker = asked.speaker(voice::mood(asked.scene(), near.as_ref(), &warnings, asked.plain));
    let mut sources = vec![patch.survey.source];
    let missing = if near.is_none() { vec![Input::Cloud] } else { Vec::new() };
    credit(&mut sources, near.into_iter().flat_map(|n| n.sources));
    Ok(Json(GardenDayDto {
        mood: speaker.mood(),
        from: day.from.into(),
        lit_pct: day.lit_pct.into_iter().map(u16::from).collect(),
        step_min: 5,
        windows: day.windows.into_iter().map(Window::from).collect(),
        hours: day.hours.into_iter().map(GardenHourDto::from).collect(),
        best_seat: day.best_seat.map(SeatDto::from),
        season: day.season.into(),
        lines: speaker.lines(&day.lines),
        missing,
        sources,
    }))
}
