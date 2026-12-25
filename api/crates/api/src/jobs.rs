//! Background work: what the cron plans and what the queue runs.

use crate::{App, app::scene, routes::forecast::optional};
use sl_core::{
    Error, Job, Result, UnixTime,
    ports::Moment,
    time::{DAY, HOUR, MINUTE},
};
use sl_engine::moments::{Evidence, Progress, look};

/// Moments looked at in one job, so that one message stays short.
const MOMENTS_PER_JOB: u32 = 25;
/// How long a moment is kept after it ends.
const KEEP_MOMENTS_SECS: i64 = 7 * DAY;

/// Called by the cron every few minutes. A region that cannot plan does not stop the others.
pub async fn plan(app: &App) -> Result<()> {
    let (ports, now) = (&app.ports, app.now());
    let mut jobs = Vec::new();
    for region in &app.regions {
        let planned = optional(app, "plan", region.plan_jobs(ports, now).await).unwrap_or_default();
        let id = region.info().id;
        jobs.extend(planned.into_iter().map(|job| Job::Region { region: id.to_owned(), job }));
    }
    if !ports.db.due_moments(now, 1).await?.is_empty() {
        jobs.push(Job::CheckMoments);
    }
    if ports.db.lease("jobs.tidy", u32::try_from(DAY).unwrap_or(u32::MAX), now).await? {
        jobs.push(Job::Tidy);
    }
    if jobs.is_empty() { Ok(()) } else { ports.queue.send(&jobs).await }
}

/// Runs one job. Safe to run twice.
pub async fn run(app: &App, job: Job) -> Result<()> {
    let (ports, now) = (&app.ports, app.now());
    match job {
        Job::Region { region, job } => app.region(&region)?.run_job(ports, job, now).await,
        Job::RefreshOutlook { cell } => app.outlook.refresh(ports, cell, now).await,
        Job::PurgeWeatherNext => app.outlook.purge_weathernext(ports).await,
        Job::CheckMoments => check_moments(app, now).await,
        Job::Tidy => {
            let gone = ports.db.forget_moments(now.plus(-KEEP_MOMENTS_SECS)).await?;
            ports.telemetry.event("tidy", &[("moments", gone.into())]);
            Ok(())
        }
    }
}

async fn check_moments(app: &App, now: UnixTime) -> Result<()> {
    let due = app.ports.db.due_moments(now, MOMENTS_PER_JOB).await?;
    let full = due.len() >= MOMENTS_PER_JOB as usize;
    for mut moment in due {
        if let Err(error) = look_at(app, &mut moment).await {
            app.ports.telemetry.fault("moment", &error);
            moment.next_check_at = now.plus(30 * MINUTE);
        }
        app.ports.db.save_progress(&moment.id, &moment.progress, moment.next_check_at).await?;
    }
    if full { app.ports.queue.send(&[Job::CheckMoments]).await } else { Ok(()) }
}

/// One look at the evidence, written back into `moment`. Asks for versions that are not there yet.
pub(crate) async fn look_at(app: &App, moment: &mut Moment) -> Result<()> {
    let (ports, now) = (&app.ports, app.now());
    let (cell, window) = (moment.cell, moment.window);
    if now >= window.to {
        // Over. Nothing more to look at before it is tidied away.
        moment.next_check_at = window.to.plus(KEEP_MOMENTS_SECS);
        return Ok(());
    }
    let region = app.region(&moment.region)?;
    let near = optional(app, "forecast", region.forecast(ports, cell, now).await);
    let mut versions = optional(app, "versions", region.versions(ports, cell, window, now).await).flatten();
    if versions.is_none() {
        optional(app, "versions", region.gather_versions(ports, cell, window, now).await);
        versions = optional(app, "versions", app.outlook.versions(ports, cell, window, now).await).flatten();
    }
    let evidence = Evidence { near: near.as_ref(), versions: versions.as_ref() };
    let (progress, next) = look(scene(region, cell, now), window, read_progress(moment), evidence);
    moment.progress = serde_json::to_string(&progress).map_err(|_| Error::Internal("moment progress"))?;
    // Never a hot loop, whatever the engine says.
    moment.next_check_at = next.max(now.plus(10 * MINUTE)).min(now.plus(24 * HOUR));
    Ok(())
}

/// Progress that cannot be read is started again: losing a look is better than losing the moment.
pub(crate) fn read_progress(moment: &Moment) -> Progress {
    serde_json::from_str(&moment.progress).unwrap_or_default()
}
