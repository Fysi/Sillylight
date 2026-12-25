//! axum's extractors, with problem+json rejections instead of plain text.

use crate::{mistake::explain, problem::Problem};
use axum::{
    extract::{FromRequest, FromRequestParts, Request},
    response::{IntoResponse, Response},
};
use http::request::Parts;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, value::RawValue};

pub struct Json<T>(pub T);

impl<T: DeserializeOwned, S: Send + Sync> FromRequest<S> for Json<T> {
    type Rejection = Problem;

    async fn from_request(request: Request, state: &S) -> Result<Self, Problem> {
        let axum::Json(sent) = axum::Json::<Box<RawValue>>::from_request(request, state).await?;
        match axum::Json::from_bytes(sent.get().as_bytes()) {
            Ok(axum::Json(read)) => Ok(Self(read)),
            Err(refused) => {
                Err(explain::<T>(refused.into(), serde_json::from_str(sent.get()).unwrap_or_default()))
            }
        }
    }
}

impl<T: Serialize> IntoResponse for Json<T> {
    fn into_response(self) -> Response {
        axum::Json(self.0).into_response()
    }
}

pub struct Query<T>(pub T);

impl<T: DeserializeOwned, S: Send + Sync> FromRequestParts<S> for Query<T> {
    type Rejection = Problem;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Problem> {
        type Pairs = axum::extract::Query<Vec<(String, String)>>;
        match axum::extract::Query::try_from_uri(&parts.uri) {
            Ok(axum::extract::Query(read)) => Ok(Self(read)),
            Err(refused) => {
                let axum::extract::Query(sent) = Pairs::try_from_uri(&parts.uri)?;
                Err(explain::<T>(refused.into(), sent.into_iter().collect::<Value>()))
            }
        }
    }
}

#[derive(FromRequestParts)]
#[from_request(via(axum::extract::Path), rejection(Problem))]
pub struct Path<T>(pub T);
