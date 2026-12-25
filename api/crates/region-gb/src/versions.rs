//! The Met Office's UK ensemble, for the hours somebody is watching.

use serde::{Deserialize, Serialize};
use sl_core::{Between, Cell, Ports, Result, UnixTime, Versions};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Job {}

pub async fn gather(_ports: &Ports, _cell: Cell, _window: Between, _now: UnixTime) -> Result<()> {
    Ok(())
}

pub async fn stored(
    _ports: &Ports,
    _cell: Cell,
    _window: Between,
    _now: UnixTime,
) -> Result<Option<Versions>> {
    Ok(None)
}

pub async fn run(_ports: &Ports, job: Job, _now: UnixTime) -> Result<()> {
    match job {}
}
