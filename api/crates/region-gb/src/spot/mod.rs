//! The Met Office's blended forecast for about 8,700 UK places: loaded in the background, read per request.

use serde::{Deserialize, Serialize};
use sl_core::{Cell, Error, Fault, NearForecast, Ports, Result, UnixTime};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Job {}

pub async fn forecast(_ports: &Ports, _cell: Cell, _now: UnixTime) -> Result<NearForecast> {
    Err(Error::upstream("met-office-spot", Fault::Incomplete("nothing loaded yet")))
}

pub async fn plan(_ports: &Ports, _now: UnixTime) -> Result<Vec<Job>> {
    Ok(Vec::new())
}

pub async fn run(_ports: &Ports, job: Job, _now: UnixTime) -> Result<()> {
    match job {}
}
