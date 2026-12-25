use serde_json::{Map, Value, json};
use sl_core::{
    Error, Result,
    ports::{RequestRecord, Telemetry},
};
use worker::{AnalyticsEngineDataPointBuilder, Env, console_error, console_log};

/// One line of JSON in the log, and one point in Analytics Engine with
///
/// - `index1`: the route, the name of the event, or what failed
/// - `blob1`: `request`, `event`, `fault`, `job` or `dead`
/// - `blob2`: the error, in the fixed text of [`Error`], or empty
/// - `blob3`, `blob4`: method and status of a request, or a job's kind
/// - `double1` onwards: milliseconds, or an event's numbers in the order its code lists them
pub struct Logs(Env);

struct Point<'a> {
    index: &'a str,
    blobs: &'a [&'a str],
    numbers: Vec<f64>,
}

fn text(error: Option<&Error>) -> String {
    error.map(ToString::to_string).unwrap_or_default()
}

impl Logs {
    pub fn new(env: &Env) -> Self {
        Self(env.clone())
    }

    /// `name` is `job`, or `dead` for one that was given up.
    pub fn job(&self, name: &str, kind: &str, attempt: u32, took_ms: i64, outcome: &Result<()>) {
        let error = text(outcome.as_ref().err());
        let line =
            json!({ "event": name, "job": kind, "attempt": attempt, "duration_ms": took_ms, "error": error });
        if name == "job" && error.is_empty() {
            console_log!("{line}");
        } else {
            console_error!("{line}");
        }
        let numbers = vec![took_ms as f64, f64::from(attempt)];
        self.count(Point { index: kind, blobs: &[name, &error, kind], numbers });
    }

    /// Analytics Engine drops a point that does not have exactly one index, without an error.
    fn count(&self, point: Point<'_>) {
        let written = self.0.analytics_engine("METRICS").and_then(|dataset| {
            AnalyticsEngineDataPointBuilder::new()
                .indexes([point.index])
                .blobs(point.blobs.iter().copied())
                .doubles(point.numbers)
                .write_to(&dataset)
        });
        if written.is_err() {
            console_error!("{}", json!({ "event": "fault", "what": "metrics" }));
        }
    }
}

impl Telemetry for Logs {
    fn request(&self, record: &RequestRecord) {
        let error = text(record.error.as_ref());
        console_log!(
            "{}",
            json!({
                "event": "request",
                "request_id": record.request_id,
                "method": record.method,
                "route": record.route,
                "status": record.status,
                "duration_ms": record.duration_ms,
                "error": error,
            })
        );
        self.count(Point {
            index: &record.route,
            blobs: &["request", &error, &record.method, &record.status.to_string()],
            numbers: vec![record.duration_ms as f64],
        });
    }

    fn event(&self, name: &'static str, numbers: &[(&'static str, i64)]) {
        let mut line = Map::from_iter(numbers.iter().map(|(what, n)| ((*what).to_owned(), Value::from(*n))));
        line.insert("event".to_owned(), name.into());
        console_log!("{}", Value::Object(line));
        let numbers = numbers.iter().map(|(_, n)| *n as f64).collect();
        self.count(Point { index: name, blobs: &["event"], numbers });
    }

    fn fault(&self, what: &'static str, error: &Error) {
        let error = error.to_string();
        console_error!("{}", json!({ "event": "fault", "what": what, "error": error }));
        self.count(Point { index: what, blobs: &["fault", &error], numbers: vec![1.0] });
    }
}
