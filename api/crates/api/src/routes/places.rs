use crate::{
    App,
    client::RateLimited,
    dto::CellPoint,
    extract::Json,
    problem::{Problem, ProblemBody},
};
use axum::extract::State;
use serde::{Deserialize, Serialize};
use sl_core::{Error, region::PlaceKind};
use utoipa::ToSchema;

/// Sent in a body because it is often a home postcode.
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PlaceSearch {
    /// A postcode, part of one, or a place name.
    #[schema(min_length = 2, max_length = 60, example = "SE10 8XJ")]
    text: String,
    /// Which region to look in.
    #[schema(example = "gb")]
    region: String,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct PlacesFound {
    /// Best match first. Empty when nothing matches.
    places: Vec<PlaceDto>,
}

#[derive(Serialize, ToSchema)]
#[schema(as = Place)]
pub(crate) struct PlaceDto {
    name: String,
    kind: PlaceKind,
    /// Already rounded, ready to use in the other requests.
    cell: CellPoint,
}

/// Find a place by postcode or name.
#[utoipa::path(post, path = "/v1/places/search", tag = "places", request_body = PlaceSearch, responses(
    (status = 200, description = "Matches, possibly none", body = PlacesFound),
    (status = "4XX", description = "The request needs fixing, or is over the limit", body = ProblemBody, content_type = "application/problem+json"),
    (status = "5XX", description = "The place finder is unavailable", body = ProblemBody, content_type = "application/problem+json"),
))]
pub(crate) async fn search(
    State(app): State<App>,
    _limit: RateLimited,
    Json(asked): Json<PlaceSearch>,
) -> Result<Json<PlacesFound>, Problem> {
    let text = asked.text.trim();
    if !(2..=60).contains(&text.chars().count()) {
        return Err(Error::InvalidInput("text must be 2 to 60 characters").into());
    }
    let places = app.region(&asked.region)?.find_places(&app.ports, text).await?;
    let places = places.into_iter().map(|p| PlaceDto { name: p.name, kind: p.kind, cell: p.cell.into() });
    Ok(Json(PlacesFound { places: places.collect() }))
}
