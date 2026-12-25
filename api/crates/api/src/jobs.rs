//! Background work: what the cron plans and what the queue runs.

use crate::{App, app::scene, gather::optional};
use sl_core::{
    Error, Input, Job, Result, UnixTime,
    ports::Moment,
    time::{DAY, HOUR, MINUTE},
};
use sl_engine::moments::{Evidence, Progress, look};

/// Moments looked at in one job, so that one message stays short.
const MOMENTS_PER_JOB: u32 = 25;
/// When to try again after a look that failed or never finished.
const LOOK_AGAIN_SECS: i64 = 30 * MINUTE;
/// How long a moment is kept after it ends.
const KEEP_MOMENTS_SECS: i64 = 7 * DAY;
/// Long enough to see whether a tweak to a rule of thumb helped over a whole season.
const KEEP_REPORTS_SECS: i64 = 180 * DAY;
/// An install that never watched or reported anything, such as one whose reply got lost.
const KEEP_IDLE_INSTALLS_SECS: i64 = 30 * DAY;

/// Called by the cron every few minutes. A region that cannot plan does not stop the others.
pub async fn plan(app: &App) -> Result<()> {
    let (ports, now) = (&app.ports, app.now());
    let mut jobs = Vec::new();
    for region in &app.regions {
        let planned = optional(app, "plan.region", region.plan_jobs(ports, now).await).unwrap_or_default();
        let id = region.info().id;
        jobs.extend(planned.into_iter().map(|job| Job::Region { region: id.to_owned(), job }));
    }
    jobs.extend(optional(app, "plan.outlook", app.outlook.plan_jobs(ports, now).await).unwrap_or_default());
    if optional(app, "plan.moments", ports.db.any_moment_due(now).await).unwrap_or(false) {
        jobs.push(Job::CheckMoments);
    }
    let tidy = ports.db.lease(TIDY_LEASE, u32::try_from(DAY).unwrap_or(u32::MAX), now).await;
    if optional(app, "plan.tidy", tidy).unwrap_or(false) {
        jobs.push(Job::Tidy);
    }
    if jobs.is_empty() {
        return Ok(());
    }
    let sent = ports.queue.send(&jobs).await;
    if sent.is_err() && jobs.contains(&Job::Tidy) {
        // Or nobody would tidy until tomorrow.
        optional(app, "plan.tidy", ports.db.release(TIDY_LEASE).await);
    }
    sent
}

/// Held for a day by whoever queued the tidying.
const TIDY_LEASE: &str = "jobs.tidy";

/// Runs one job. Safe to run twice.
pub async fn run(app: &App, job: Job) -> Result<()> {
    let (ports, now) = (&app.ports, app.now());
    match job {
        Job::Region { region, job } => app.region(&region)?.run_job(ports, job, now).await,
        Job::RefreshOutlook { cell } => app.outlook.refresh(ports, cell, now).await,
        Job::PurgeWeatherNext => app.outlook.purge_weathernext(ports).await,
        Job::CheckMoments => check_moments(app, now).await,
        Job::Tidy => tidy(app, now).await,
    }
}

/// One row per dead job, for as long as it may take somebody to look.
const DEAD_ROWS: &str = "jobs.dead.";
const KEEP_DEAD_SECS: i64 = 30 * DAY;
/// One row per hour in which a job died, so that `/healthz` has a few rows to read however many died.
const DEAD_HOUR_ROWS: &str = "jobs.dead_hour.";

/// Leaves a row for a person and a number for an alert about a job that failed for good. `label` says what kind of job
/// it was and nothing about its place.
pub async fn bury(app: &App, message_id: &str, label: &str) -> Result<()> {
    let (db, now) = (&app.ports.db, app.now());
    db.set_state(&format!("{DEAD_ROWS}{message_id}"), label, now).await?;
    db.set_state(&format!("{DEAD_HOUR_ROWS}{}", now.hour_floor().stamp()), "", now).await?;
    app.ports.telemetry.event("jobs.dead", &[("jobs", 1)]);
    db.forget_states(DEAD_ROWS, now.plus(-KEEP_DEAD_SECS)).await?;
    db.forget_states(DEAD_HOUR_ROWS, now.plus(-DAY)).await?;
    Ok(())
}

/// In how many hours of the last day a job died.
pub(crate) async fn dead_hours(app: &App) -> Result<u32> {
    let rows = app.ports.db.states(DEAD_HOUR_ROWS).await?;
    let recent = rows.iter().filter(|row| app.now().since(row.updated_at) < DAY).count();
    Ok(u32::try_from(recent).unwrap_or(u32::MAX))
}

/// Deletes what is past its date. Regions and the outlook look after their own rows.
async fn tidy(app: &App, now: UnixTime) -> Result<()> {
    let db = &app.ports.db;
    // Moments and reports first: an install that loses its last one is idle from now on.
    let counts = [
        ("moments", db.forget_moments(now.plus(-KEEP_MOMENTS_SECS)).await?),
        ("reports", db.forget_reports(now.plus(-KEEP_REPORTS_SECS)).await?),
        ("installs", db.forget_idle_installs(now.plus(-KEEP_IDLE_INSTALLS_SECS)).await?),
        ("spent", db.forget_spent(now.plus(-DAY)).await?),
        ("leases", db.forget_leases(now.plus(-DAY)).await?),
    ];
    app.ports.telemetry.event("tidy", &counts.map(|(what, gone)| (what, i64::from(gone))));
    Ok(())
}

async fn check_moments(app: &App, now: UnixTime) -> Result<()> {
    let db = &app.ports.db;
    for _ in 0..MOMENTS_PER_JOB {
        // One at a time, so that a moment that brings the job down only takes itself with it.
        let Some(mut moment) = db.claim_moment(now, now.plus(LOOK_AGAIN_SECS)).await? else { return Ok(()) };
        match look_at(app, &mut moment).await {
            Ok(()) => db.save_progress(&moment.id, &moment.progress, moment.next_check_at).await?,
            Err(error) => app.ports.telemetry.fault("moment", &error),
        }
    }
    app.ports.queue.send(&[Job::CheckMoments]).await
}

/// One look at the evidence, written back into `moment`. Asks for runs that are not there yet.
pub(crate) async fn look_at(app: &App, moment: &mut Moment) -> Result<()> {
    let (ports, now) = (&app.ports, app.now());
    let (cell, window) = (moment.cell, moment.window);
    if now >= window.to {
        // Over. Always ahead of now, or a moment that waits to be tidied away would keep coming back.
        moment.next_check_at = now.plus(KEEP_MOMENTS_SECS);
        return Ok(());
    }
    let region = app.region(&moment.region)?;
    // No raw model here: only calibrated windows say anything about a whole afternoon.
    let near = optional(app, "forecast", region.forecast(ports, cell, now).await);
    optional(app, "versions.gather", region.gather_versions(ports, cell, window, now).await);
    let own = optional(app, "versions", region.versions(ports, cell, window, now).await);
    let global = match own {
        Some(Some(_)) => None,
        _ => Some(optional(app, "versions.global", app.outlook.versions(ports, cell, window, now).await)),
    };
    let mut missing = Vec::new();
    if near.is_none() {
        missing.push(Input::Rain);
    }
    if own.is_none() || global == Some(None) {
        missing.push(Input::Versions);
    }
    let versions = own.flatten().or(global.flatten().flatten());
    let evidence = Evidence { near: near.as_ref(), versions: versions.as_ref(), missing: &missing };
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
