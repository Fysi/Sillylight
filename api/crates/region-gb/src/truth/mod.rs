//! What actually happened: radar, weather stations, and how our forecasts did against them.

use serde::{Deserialize, Serialize};
use sl_core::{Cell, Ports, RadarLook, Receipts, Result, UnixTime};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Job {}

pub async fn radar(_ports: &Ports, _cell: Cell, _now: UnixTime) -> Result<Option<RadarLook>> {
    Ok(None)
}

/// Whether any station near here has seen an air frost since the summer.
pub async fn frost_seen(_ports: &Ports, _cell: Cell, _now: UnixTime) -> Result<Option<bool>> {
    Ok(None)
}

pub async fn receipts(_ports: &Ports, _cell: Cell, _now: UnixTime) -> Result<Option<Receipts>> {
    Ok(None)
}

pub async fn plan(_ports: &Ports, _now: UnixTime) -> Result<Vec<Job>> {
    Ok(Vec::new())
}

pub async fn run(_ports: &Ports, job: Job, _now: UnixTime) -> Result<()> {
    match job {}
}
