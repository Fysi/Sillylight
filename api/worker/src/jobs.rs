//! What the jobs Worker does with a queue message.

use crate::{
    parts,
    platform::{Jobs, Logs},
};
use sl_api::App;
use sl_core::{
    Error, Job, Result,
    jobs::{Disposition, disposition},
    time::DAY,
};
use worker::{Env, MessageBatch, MessageExt, QueueRetryOptionsBuilder, RawMessage};

/// Messages that failed for good arrive on the queue that starts with this.
const DEAD_QUEUE: &str = "sillylight-weather-dead";
/// One row per dead job, for as long as it may take somebody to look.
const DEAD_ROWS: &str = "jobs.dead.";
const KEEP_DEAD_SECS: i64 = 30 * DAY;

/// Settles each message on its own, so that a bad one never repeats the good ones.
pub async fn consume(batch: &MessageBatch<()>, env: &Env) {
    let app = parts::app(env);
    let dead = batch.queue().starts_with(DEAD_QUEUE);
    for message in batch.raw_iter() {
        let job = read(&message);
        let label = job.as_ref().map_or_else(|_| "unreadable".to_owned(), label);
        let started = app.ports.clock.millis();
        let outcome = match job {
            _ if dead => bury(&app, &message.id(), &label).await,
            Ok(job) => sl_api::jobs::run(&app, job).await,
            Err(error) => Err(error),
        };
        let took_ms = app.ports.clock.millis().saturating_sub(started);
        let name = if dead { "dead" } else { "job" };
        Logs::new(env).job(name, &label, message.attempts(), took_ms, &outcome);
        match disposition(&outcome, message.attempts()) {
            Disposition::Ack => message.ack(),
            Disposition::Retry { delay_secs }
                if !dead && waits(&outcome, message.attempts()) && again(env, &message, delay_secs).await =>
            {
                message.ack();
            }
            Disposition::Retry { delay_secs } => message
                .retry_with_options(&QueueRetryOptionsBuilder::new().with_delay_seconds(delay_secs).build()),
        }
    }
}

/// Whether the job only waits for its turn, which is no failed try. Twelve files of the laser scan wait for each other
/// longer than five retries last, and after 60 in an hour the rest wait for the next hour. A message that failed before
/// still counts its tries: after a crash it waits for its own lease, and would otherwise crash for ever.
fn waits(outcome: &Result<()>, attempts: u32) -> bool {
    attempts == 1 && matches!(outcome, Err(Error::Busy { .. } | Error::RateLimited { .. }))
}

/// Sends a new message with the same job, which has all its tries left.
async fn again(env: &Env, message: &RawMessage, delay_secs: u32) -> bool {
    Jobs(env.clone()).send_later(message.body(), delay_secs).await.is_ok()
}

/// The parser's own error is dropped, because it quotes the message.
fn read(message: &RawMessage) -> Result<Job> {
    let text = message.body().as_string();
    text.and_then(|text| serde_json::from_str(&text).ok()).ok_or(Error::InvalidInput("unreadable job"))
}

/// Leaves a row for a person and a number for an alert.
async fn bury(app: &App, message_id: &str, label: &str) -> Result<()> {
    let (db, now) = (&app.ports.db, app.now());
    db.set_state(&format!("{DEAD_ROWS}{message_id}"), label, now).await?;
    app.ports.telemetry.event("jobs.dead", &[("jobs", 1)]);
    db.forget_states(DEAD_ROWS, now.plus(-KEEP_DEAD_SECS)).await?;
    Ok(())
}

/// Says what kind of job it was and nothing about its place.
fn label(job: &Job) -> String {
    match job {
        Job::Region { region, job } => {
            // `"tidy"` or `{"spot": …}`: how serde writes a unit variant and one with fields.
            let kind = job.as_str().or_else(|| job.as_object()?.keys().next().map(String::as_str));
            format!("{}.{}", word(region), word(kind.unwrap_or_default()))
        }
        Job::RefreshOutlook { .. } => "refresh_outlook".to_owned(),
        Job::CheckMoments => "check_moments".to_owned(),
        Job::Tidy => "tidy".to_owned(),
        Job::PurgeWeatherNext => "purge_weathernext".to_owned(),
    }
}

/// Anything but a plain word could be a place, and labels are stored and logged.
fn word(text: &str) -> &str {
    let plain = !text.is_empty() && text.bytes().all(|b| b.is_ascii_lowercase() || b == b'_');
    if plain { text } else { "?" }
}
