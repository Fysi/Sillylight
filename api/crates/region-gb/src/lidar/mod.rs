//! Britain's public laser scans: which exist, how to reach them, and how to place a pin on them.

pub mod coords;
pub mod osgrid;
pub mod pipeline;
pub mod survey;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use sl_core::{ExactPin, Patch, PatchMaker, Ports, Preview, Result, Scan, UnixTime, scan::StandingOn};

#[derive(Debug, Default)]
pub struct Lidar;

#[async_trait]
impl PatchMaker for Lidar {
    async fn check(&self, _ports: &Ports, _pin: &ExactPin) -> Result<Scan<()>> {
        Ok(Scan::NotCovered)
    }

    async fn preview(&self, _ports: &Ports, _pin: &ExactPin) -> Result<Scan<Preview>> {
        Ok(Scan::NotCovered)
    }

    async fn build(&self, _ports: &Ports, _pin: &ExactPin, _on: StandingOn) -> Result<Scan<Patch>> {
        Ok(Scan::NotCovered)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Job {}

pub async fn plan(_ports: &Ports, _now: UnixTime) -> Result<Vec<Job>> {
    Ok(Vec::new())
}

pub async fn run(_ports: &Ports, job: Job, _now: UnixTime) -> Result<()> {
    match job {}
}
