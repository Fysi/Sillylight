use crate::{App, dto::Utc, extract::Json};
use axum::{extract::State, http::StatusCode};
use serde::Serialize;
use utoipa::ToSchema;

#[derive(Serialize, ToSchema)]
pub(crate) struct Health {
    status: HealthStatus,
    /// Inputs that must keep arriving, and how old each one is.
    inputs: Vec<InputAge>,
}

/// How the service is.
///
/// - `ok`: everything is arriving on time.
/// - `degraded`: something is late. The service still answers, with the age of what it has.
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

/// Whether everything that feeds the forecasts is arriving. For uptime monitors.
#[utoipa::path(get, path = "/healthz", tag = "meta", responses(
    (status = 200, description = "Everything is arriving on time", body = Health),
    (status = 503, description = "Something is late or the database is down", body = Health),
))]
pub(crate) async fn healthz(State(app): State<App>) -> (StatusCode, Json<Health>) {
    let now = app.now();
    let mut inputs = Vec::new();
    let mut down = false;
    for vital in app.regions.iter().flat_map(|r| r.vitals()) {
        let updated_at = match app.ports.db.state(vital.state_key).await {
            Ok(state) => state.map(|s| s.updated_at),
            Err(error) => {
                app.ports.telemetry.fault("healthz", &error);
                down = true;
                None
            }
        };
        inputs.push(InputAge {
            name: vital.state_key.to_owned(),
            updated_at: updated_at.map(Utc),
            max_age_secs: vital.max_age_secs,
            late: updated_at.is_none_or(|at| now.since(at) > vital.max_age_secs),
        });
    }
    let status = match (down, inputs.iter().any(|i| i.late)) {
        (true, _) => HealthStatus::Down,
        (false, true) => HealthStatus::Degraded,
        (false, false) => HealthStatus::Ok,
    };
    let code = if status == HealthStatus::Ok { StatusCode::OK } else { StatusCode::SERVICE_UNAVAILABLE };
    (code, Json(Health { status, inputs }))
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
