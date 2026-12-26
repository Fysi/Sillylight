use crate::{App, dto::Utc, extract::Json, gather::optional, jobs};
use axum::{extract::State, http::StatusCode};
use futures_util::future::{try_join_all, try_join3};
use serde::Serialize;
use sl_core::{Result, region::Vital};
use utoipa::ToSchema;

#[derive(Serialize, ToSchema)]
pub(crate) struct Health {
    status: HealthStatus,
    /// Inputs that must keep arriving, and how old each one is.
    inputs: Vec<InputAge>,
    /// What must not go wrong again and again, and how often it did in the last day.
    failures: Vec<FailureCount>,
}

/// How the service is.
///
/// - `ok`: everything is arriving on time.
/// - `degraded`: something is late or keeps failing. The service still answers, with the age of what it has.
/// - `down`: the database does not answer.
#[derive(Clone, Copy, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum HealthStatus {
    Ok,
    Degraded,
    Down,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct InputAge {
    #[schema(example = "gb.spot")]
    name: String,
    /// Absent if it has never arrived.
    updated_at: Option<Utc>,
    /// It is late when it is older than this many seconds.
    max_age_secs: i64,
    late: bool,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct FailureCount {
    /// `outlook.failures_in_a_row`, or `jobs.dead_hours`: the hours of the last day in which a job was given up.
    #[schema(example = "jobs.dead_hours")]
    name: &'static str,
    /// How often it happened, or in how many hours.
    count: u32,
    /// More than this is too many.
    max_count: u32,
    too_many: bool,
}

/// The pauses between them double from a minute, so a sixth failure in a row comes after half an hour at the earliest.
const MAX_OUTLOOK_FAILURES: u32 = 5;
/// What is not done is planned again, at the latest three hours later, so a job that can never work dies in at least 8
/// hours of a day. Only the daily tidying does not. An outage of the Met Office kills jobs too, and shows in the inputs
/// once it has lasted this long.
const MAX_DEAD_HOURS: u32 = 6;

/// Whether everything that feeds the forecasts is arriving. For uptime monitors.
#[utoipa::path(get, path = "/healthz", tag = "meta", responses(
    (status = 200, description = "Everything is arriving on time", body = Health),
    (status = 503, description = "Something is late or keeps failing, or the database is down", body = Health),
))]
pub(crate) async fn healthz(State(app): State<App>) -> (StatusCode, Json<Health>) {
    let read = optional(&app, "healthz", look(&app).await);
    let down = read.is_none();
    let (inputs, failures) = read.unwrap_or_default();
    let ill = inputs.iter().any(|input| input.late) || failures.iter().any(|failure| failure.too_many);
    let status = match (down, ill) {
        (true, _) => HealthStatus::Down,
        (false, true) => HealthStatus::Degraded,
        (false, false) => HealthStatus::Ok,
    };
    let code = if status == HealthStatus::Ok { StatusCode::OK } else { StatusCode::SERVICE_UNAVAILABLE };
    (code, Json(Health { status, inputs, failures }))
}

/// Everything at once, so that it takes about as long as one row does.
async fn look(app: &App) -> Result<(Vec<InputAge>, Vec<FailureCount>)> {
    let now = app.now();
    let age = async |vital: &Vital| {
        let updated_at = app.ports.db.state(vital.state_key).await?.map(|row| row.updated_at);
        Ok(InputAge {
            name: vital.state_key.to_owned(),
            updated_at: updated_at.map(Utc),
            max_age_secs: vital.max_age_secs,
            late: updated_at.is_none_or(|at| now.since(at) > vital.max_age_secs),
        })
    };
    let (inputs, outlook, jobs) = try_join3(
        try_join_all(app.regions.iter().flat_map(|region| region.vitals()).map(age)),
        app.outlook.failures_in_a_row(&app.ports, now),
        jobs::dead_hours(app),
    )
    .await?;
    let limited =
        |name, count, max_count| FailureCount { name, count, max_count, too_many: count > max_count };
    let failures = vec![
        limited("outlook.failures_in_a_row", outlook, MAX_OUTLOOK_FAILURES),
        limited("jobs.dead_hours", jobs, MAX_DEAD_HOURS),
    ];
    Ok((inputs, failures))
}

#[derive(Serialize, ToSchema)]
pub(crate) struct Regions {
    regions: Vec<RegionDto>,
}

#[derive(Serialize, ToSchema)]
#[schema(as = Region)]
pub(crate) struct RegionDto {
    #[schema(example = "gb")]
    id: String,
    name: String,
    bounds: BoundsDto,
    /// IANA time zone, for showing local times.
    #[schema(example = "Europe/London")]
    time_zone: String,
    #[schema(example = "en-GB")]
    default_locale: String,
    /// The official warnings page, for when a forecast that would link to it cannot be had.
    warnings_url: String,
    /// Whether patches can be made anywhere in this region.
    patches: bool,
}

#[derive(Serialize, ToSchema)]
#[schema(as = Bounds)]
pub(crate) struct BoundsDto {
    /// Degrees north.
    south: f64,
    /// Degrees east. Negative is west.
    west: f64,
    /// Degrees north.
    north: f64,
    /// Degrees east. Negative is west.
    east: f64,
}

/// The regions this service covers.
#[utoipa::path(get, path = "/v1/regions", tag = "meta", responses(
    (status = 200, description = "Every region", body = Regions),
))]
pub(crate) async fn regions(State(app): State<App>) -> Json<Regions> {
    let regions = app.regions.iter().map(|region| {
        let info = region.info();
        let b = info.bounds;
        RegionDto {
            id: info.id.to_owned(),
            name: info.name.to_owned(),
            bounds: BoundsDto { south: b.south, west: b.west, north: b.north, east: b.east },
            time_zone: info.time_zone.to_owned(),
            default_locale: info.default_locale.to_owned(),
            warnings_url: info.warnings_url.to_owned(),
            patches: region.patch_maker().is_some(),
        }
    });
    Json(Regions { regions: regions.collect() })
}
