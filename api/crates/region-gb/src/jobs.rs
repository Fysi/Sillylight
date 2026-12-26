//! What the UK does in the background. Each part plans and runs its own jobs.

use crate::{lidar, spot, truth, versions};
use serde::{Deserialize, Serialize};
use sl_core::{Error, Ports, Result, UnixTime, region::Vital, time::HOUR};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Job {
    Spot(spot::Job),
    Versions(versions::Job),
    Truth(truth::Job),
    Lidar(lidar::Job),
}

/// Rows that `/healthz` watches. The part that writes a row names it here.
pub const VITALS: &[Vital] = &[
    // Written whenever newer files arrive, normally every hour. Requests stop using values after 12 hours. Every
    // parameter is loaded on its own, and without gusts nobody can rule out a storm.
    Vital { state_key: spot::TEMPERATURE_ROW, max_age_secs: 6 * HOUR },
    Vital { state_key: spot::RAIN_ROW, max_age_secs: 6 * HOUR },
    Vital { state_key: spot::GUST_ROW, max_age_secs: 6 * HOUR },
    // A new frame comes every quarter of an hour.
    Vital { state_key: truth::RADAR_ROW, max_age_secs: HOUR },
    // An hour comes out about an hour after its end, so just before the next one it is a little over two hours old.
    Vital { state_key: truth::STATIONS_ROW, max_age_secs: 6 * HOUR },
];

/// One part failing to plan does not stop the others.
pub async fn plan(ports: &Ports, now: UnixTime) -> Result<Vec<serde_json::Value>> {
    let mut jobs = Vec::new();
    match spot::plan(ports, now).await {
        Ok(planned) => jobs.extend(planned.into_iter().map(Job::Spot)),
        Err(error) => ports.telemetry.fault("gb.spot.plan", &error),
    }
    match truth::plan(ports, now).await {
        Ok(planned) => jobs.extend(planned.into_iter().map(Job::Truth)),
        Err(error) => ports.telemetry.fault("gb.truth.plan", &error),
    }
    match lidar::plan(ports, now).await {
        Ok(planned) => jobs.extend(planned.into_iter().map(Job::Lidar)),
        Err(error) => ports.telemetry.fault("gb.lidar.plan", &error),
    }
    jobs.iter().map(to_value).collect()
}

/// The form a job has on the queue. Parts that queue their own follow-ups use this too.
pub fn to_value(job: &Job) -> Result<serde_json::Value> {
    serde_json::to_value(job).map_err(|_| Error::Internal("job"))
}

pub async fn run(ports: &Ports, job: Job, now: UnixTime) -> Result<()> {
    match job {
        Job::Spot(job) => spot::run(ports, job, now).await,
        Job::Versions(job) => versions::run(ports, job, now).await,
        Job::Truth(job) => truth::run(ports, job, now).await,
        Job::Lidar(job) => lidar::run(ports, job, now).await,
    }
}
