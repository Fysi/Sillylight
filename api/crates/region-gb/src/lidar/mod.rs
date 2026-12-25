//! Your Patch in Britain: the public laser scans, and what they say about one spot.
//!
//! Scotland's scans are read straight from a public bucket. England's are copied into ours first, one 5 km square at
//! a time, when somebody asks. A pin is used in memory only: requests give away the 500 m square it is in, and keys
//! and rows the 5 km square.

mod coords;
mod england;
mod files;
mod osgrid;
mod patch;
mod preview;
mod site;
mod slots;
mod stop;
mod survey;

use async_trait::async_trait;
use england::EnglishFile;
use files::Files;
use serde::{Deserialize, Serialize};
use site::Site;
use sl_core::{
    Error, ExactPin, Fault, Patch, PatchMaker, Ports, Preview, Result, Scan, UnixTime, scan::StandingOn,
};
use stop::Stop;

/// About as long as one patch takes.
const NO_SLOT: Error = Error::Busy { retry_after_secs: 3 };
/// The row that says when we last tidied.
const TIDIED: &str = "gb/lidar/tidy";
const TIDY_EVERY_SECS: i64 = 86_400;

#[derive(Debug, Default)]
pub struct Lidar;

#[async_trait]
impl PatchMaker for Lidar {
    async fn check(&self, ports: &Ports, pin: &ExactPin) -> Result<Scan<()>> {
        if let Err(stop) = Site::find(ports, pin).await {
            return stop.into_scan();
        }
        // Said here, before the day's allowance is spent on a request that would be turned away.
        if slots::is_full(ports.clock.millis()) { Err(NO_SLOT) } else { Ok(Scan::Ready(())) }
    }

    async fn preview(&self, ports: &Ports, pin: &ExactPin) -> Result<Scan<Preview>> {
        let _slot = slots::take(ports.clock.millis()).ok_or(NO_SLOT)?;
        let made = match Site::find(ports, pin).await {
            Ok(site) => preview::preview(&Files::new(ports), &site).await,
            Err(stop) => return stop.into_scan(),
        };
        settle(ports, pin, made).await
    }

    async fn build(&self, ports: &Ports, pin: &ExactPin, standing_on: StandingOn) -> Result<Scan<Patch>> {
        let _slot = slots::take(ports.clock.millis()).ok_or(NO_SLOT)?;
        let made = match Site::find(ports, pin).await {
            Ok(site) => patch::build(&Files::new(ports), &site, standing_on, ports.clock.now()).await,
            Err(stop) => return stop.into_scan(),
        };
        settle(ports, pin, made).await
    }
}

/// Turns the outcome of reading scans into an answer, and mends our own records when they were wrong.
async fn settle<T>(ports: &Ports, pin: &ExactPin, made: Result<T, Stop>) -> Result<Scan<T>> {
    let stop = match made {
        Ok(made) => return Ok(Scan::Ready(made)),
        Err(stop) => stop,
    };
    if let Stop::Failed(error) = &stop {
        ports.telemetry.fault("gb.lidar.read", error);
    }
    if stop != Stop::Failed(Error::NotFound) {
        return stop.into_scan();
    }
    // Either our copy of a square is gone, and has to be fetched again, or a publisher took a file away.
    england::forget_lost(ports, &Site::on_the_grid(pin)?.english_files()).await?;
    match Site::find(ports, pin).await {
        Err(stop) => stop.into_scan(),
        Ok(_) => Err(Error::upstream("laser scans", Fault::Incomplete("a listed file"))),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Job {
    /// Copies one file of England's scan into our bucket.
    Copy(EnglishFile),
    /// Keeps that bucket under its size.
    Tidy,
}

pub async fn plan(ports: &Ports, now: UnixTime) -> Result<Vec<Job>> {
    let tidied = ports.db.state(TIDIED).await?;
    let due = tidied.is_none_or(|row| now.since(row.updated_at) >= TIDY_EVERY_SECS);
    Ok(if due { vec![Job::Tidy] } else { Vec::new() })
}

pub async fn run(ports: &Ports, job: Job, now: UnixTime) -> Result<()> {
    match job {
        Job::Copy(file) => england::copy(ports, file, now).await,
        Job::Tidy => {
            england::tidy(ports, now).await?;
            ports.db.set_state(TIDIED, "", now).await
        }
    }
}
