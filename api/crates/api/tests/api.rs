//! The router over in-memory ports and a made-up country, so nothing here can depend on Britain.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "helpers outside #[test] functions, which clippy.toml does not exempt"
)]

use axum::body::Body;
use http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use sl_api::{App, Limits, Parts, problem::PROBLEM_JSON};
use sl_core::{Job, time::DAY};
use sl_testkit::{TestOutlook, TestScan, Testland, TestlandWords, World};
use tower::ServiceExt;

struct Api {
    app: App,
    world: World,
}

struct Reply {
    status: StatusCode,
    headers: http::HeaderMap,
    json: Value,
}

impl Api {
    fn new() -> Self {
        Self::with(Testland::default())
    }

    fn with(region: Testland) -> Self {
        Self::made_of(region, TestOutlook::default(), Limits::default())
    }

    fn made_of(region: Testland, outlook: TestOutlook, limits: Limits) -> Self {
        let world = World::new();
        let app = App::new(Parts {
            ports: world.ports(),
            regions: vec![Box::new(region)],
            books: vec![Box::new(TestlandWords)],
            outlook: Box::new(outlook),
            limits,
        });
        Self { app, world }
    }

    async fn call(&self, method: &str, uri: &str, token: Option<&str>, body: Option<Value>) -> Reply {
        let mut request = Request::builder().method(method).uri(uri);
        if let Some(token) = token {
            request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
        let body = body.map_or_else(Body::empty, |b| Body::from(b.to_string()));
        self.send(request.header(header::CONTENT_TYPE, "application/json").body(body).unwrap()).await
    }

    async fn send(&self, request: Request<Body>) -> Reply {
        let response = sl_api::router(self.app.clone()).oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();
        let bytes = body.collect().await.unwrap().to_bytes();
        Reply {
            status: parts.status,
            headers: parts.headers,
            json: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        }
    }

    async fn get(&self, uri: &str) -> Reply {
        self.call("GET", uri, None, None).await
    }

    async fn post(&self, uri: &str, body: Value) -> Reply {
        self.call("POST", uri, None, Some(body)).await
    }

    async fn install(&self) -> String {
        let reply = self.call("POST", "/v1/installs", None, None).await;
        assert_eq!(reply.status, StatusCode::CREATED);
        reply.json["token"].as_str().unwrap().to_owned()
    }

    /// Watches an afternoon three days ahead.
    async fn watch(&self, token: &str) -> Reply {
        self.call("POST", "/v1/moments", Some(token), Some(afternoon())).await
    }

    fn wait(&self, secs: i64) {
        self.world.state().now_ms += secs * 1000;
    }

    async fn run_jobs(&self) {
        let jobs = std::mem::take(&mut self.world.state().jobs);
        for job in jobs {
            sl_api::jobs::run(&self.app, job).await.unwrap();
        }
    }
}

const HERE: &str = "lat=42.5&lon=-35.5";

fn afternoon() -> Value {
    json!({
        "cell": {"lat": 42.5, "lon": -35.5},
        "window": {"from": "2026-12-28T12:00:00Z", "to": "2026-12-28T18:00:00Z"},
        "kind": "stays_dry",
    })
}

#[tokio::test]
async fn every_read_works_for_a_country_that_only_has_a_forecast() {
    let api = Api::new();
    for path in ["forecast", "outlook", "receipts", "answers", "sky", "moments/suggestions"] {
        let reply = api.get(&format!("/v1/{path}?{HERE}")).await;
        assert_eq!(reply.status, StatusCode::OK, "{path}: {}", reply.json);
        assert!(!reply.json.to_string().contains("gb"), "{path}");
    }
    let region = &api.get("/v1/regions").await.json["regions"][0];
    assert_eq!(
        (&region["id"], &region["warnings_url"]),
        (&"xx".into(), &"https://example.org/warnings".into())
    );
    assert_eq!(api.get("/healthz").await.json["status"], "ok");
    assert_eq!(api.get("/openapi.json").await.json["openapi"], "3.1.0");
    api.world.assert_no_strays();
}

fn failures(name: &str, count: u32, max_count: u32, too_many: bool) -> Value {
    json!({ "name": name, "count": count, "max_count": max_count, "too_many": too_many })
}

/// An outage kills many jobs in an hour or two, and passes. A job that dies in every hour needs a person.
#[tokio::test]
async fn jobs_that_die_hour_after_hour_are_unhealthy() {
    let api = Api::new();
    for hour in 1..=7 {
        for n in 0..20 {
            sl_api::jobs::bury(&api.app, &format!("message-{hour}-{n}"), "xx.load").await.unwrap();
        }
        let health = api.get("/healthz").await;
        assert_eq!(health.json["failures"][1], failures("jobs.dead_hours", hour, 6, hour == 7));
        let expected = if hour < 7 { (200, "ok") } else { (503, "degraded") };
        assert_eq!((health.status.as_u16(), health.json["status"].as_str().unwrap()), expected);
        assert!(!health.json.to_string().contains("message-"));
        api.wait(3_600);
    }
    // The first hour is a day ago when the clock has gone 24 hours on from it.
    api.wait(17 * 3_600);
    assert_eq!(api.get("/healthz").await.json["status"], "ok");
    api.wait(DAY);
    assert_eq!(api.get("/healthz").await.json["failures"][1]["count"], 0);
}

#[tokio::test]
async fn an_outlook_that_keeps_failing_is_unhealthy() {
    let api = Api::made_of(
        Testland::default(),
        TestOutlook { down: true, ..TestOutlook::default() },
        Limits::default(),
    );
    let health = api.get("/healthz").await;
    assert_eq!(health.json["failures"][0], failures("outlook.failures_in_a_row", 6, 5, true));
    assert_eq!(
        (health.status, &health.json["status"]),
        (StatusCode::SERVICE_UNAVAILABLE, &json!("degraded"))
    );

    api.world.state().db_down = true;
    assert_eq!(api.get("/healthz").await.json["status"], "down");
}

#[tokio::test]
async fn numbers_are_shown_the_way_the_design_says() {
    let api = Api::new();
    let forecast = api.get(&format!("/v1/forecast?{HERE}")).await.json;
    let hours = forecast["hours"].as_array().unwrap();
    assert_eq!(hours.len(), 48);
    assert_eq!(hours[0]["at"], "2026-12-25T12:00:00Z");
    assert_eq!((&hours[0]["rain_pct"], &hours[6]["rain_pct"]), (&json!(5), &json!(80)));
    assert_eq!(hours[0]["temp_c"]["p50"], 10.0);
    assert_eq!(hours[0]["uv"], Value::Null, "not known is null, never zero");
    assert_eq!(forecast["days"][0]["snow_pct"], 5);
    // Wet from 18:00, and no start is given to the hour.
    let window = json!({"from": "2026-12-25T17:00:00Z", "to": "2026-12-25T21:00:00Z"});
    assert_eq!(forecast["chance"], json!({"pct": 80, "of": "rain", "window": window}));
    assert!(!forecast["sources"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn mistakes_get_a_problem_that_says_what_to_fix() {
    let api = Api::new();
    for (uri, status, code) in [
        ("/v1/forecast?lat=42.5123&lon=-35.5", 400, "invalid_request"),
        ("/v1/forecast?lat=42.5", 400, "invalid_request"),
        ("/v1/forecast?lat=42.5&lon=-35.5&locale=tlh", 400, "invalid_request"),
        ("/v1/forecast?lat=42.5&lon=-35.5&postcode=SE108XJ", 400, "invalid_request"),
        ("/v1/forecast?lat=0&lon=0", 404, "not_covered"),
        ("/v1/moments", 401, "unauthorized"),
        ("/v1/nonsense", 404, "not_found"),
        ("/v1/installs/me", 405, "method_not_allowed"),
    ] {
        let reply = api.get(uri).await;
        assert_eq!((reply.status.as_u16(), &reply.json["code"]), (status, &json!(code)), "{uri}");
        assert_eq!(reply.headers[header::CONTENT_TYPE], PROBLEM_JSON, "{uri}");
        assert_eq!(reply.headers[header::CACHE_CONTROL], "no-store", "{uri}");
    }
    assert!(api.world.state().requests.is_empty(), "nothing upstream may be asked");
}

/// A caller can fix all of these, and the document promises that `detail` then says how.
#[tokio::test]
async fn what_the_caller_can_fix_comes_with_its_fix() {
    let api = Api::new();
    let nowhere = api.post("/v1/places/search", json!({"region": "uk", "text": "Greenwich"})).await;
    let mut exact = afternoon();
    exact["cell"]["lat"] = json!(42.5123);
    let token = api.install().await;
    let exact = api.call("POST", "/v1/moments", Some(&token), Some(exact)).await;
    for (reply, fix) in [
        (api.get("/v1/forecast?lat=0&lon=0").await, "/v1/regions"),
        (nowhere, "/v1/regions"),
        (api.get("/v1/moments").await, "/v1/installs"),
        (exact, "`pin`"),
    ] {
        let detail = reply.json["detail"].as_str().unwrap_or_default();
        assert!(reply.status.is_client_error() && detail.contains(fix), "{fix}: {}", reply.json);
    }
}

#[tokio::test]
async fn a_missing_field_is_named() {
    let api = Api::new();
    let token = api.install().await;
    let mut endless = afternoon();
    endless["window"].as_object_mut().unwrap().remove("to");
    for (reply, status, name) in [
        (api.get("/v1/forecast?lat=42.5").await, 400, "lon"),
        (api.post("/v1/places/search", json!({"text": "Greenwich"})).await, 422, "region"),
        (api.post("/v1/patches/preview", json!({"pin": {"lat": 42.5}})).await, 422, "lon"),
        (api.call("POST", "/v1/moments", Some(&token), Some(endless)).await, 422, "to"),
    ] {
        let said = (reply.status.as_u16(), reply.json["detail"].as_str().unwrap());
        assert_eq!(said, (status, format!("`{name}` is missing").as_str()));
    }
}

/// It can be a pin or a postcode, and clients log problems. Some of these imitate serde's own words, so that nobody
/// takes those apart to find a name.
#[tokio::test]
async fn an_unknown_field_or_value_is_not_repeated() {
    let api = Api::new();
    for sent in ["SE108XJ", "missing field `SE108XJ`", "x: missing field `SE108XJ`", "`, expected `SE108XJ`"]
    {
        let in_url: String = sent.bytes().map(|byte| format!("%{byte:02X}")).collect();
        let forecast = async |more: &str| api.get(&format!("/v1/forecast?{HERE}&{more}")).await;
        let search = json!({"region": "xx", "text": "Greenwich", sent: 1});
        let nested = json!({"pin": {"lat": 42.5, "lon": -35.5, sent: 1}});
        let roof = json!({"pin": {"lat": 42.5, "lon": -35.5}, "standing_on": sent});
        for (reply, instead) in [
            (forecast(&format!("{in_url}=1")).await, "`lat`, `lon`, `voice`, `locale`"),
            (forecast(&format!("voice={in_url}")).await, "`witty`, `plain`"),
            (api.post("/v1/places/search", search).await, "`text`, `region`"),
            (api.post("/v1/patches/preview", nested).await, "`lat`, `lon`"),
            (api.post("/v1/patches", roof).await, "`ground`, `roof`"),
            (api.post("/v1/patches", json!({"pin": sent})).await, "documented fields"),
            (api.post("/v1/patches", json!({"pin": {"lat": sent, "lon": 0}})).await, "documented fields"),
        ] {
            let detail = reply.json["detail"].as_str().unwrap();
            assert!(reply.status.is_client_error() && detail.contains(instead), "{instead}: {detail}");
            assert!(!reply.json.to_string().contains("SE10"), "{detail}");
        }
    }
}

#[tokio::test]
async fn the_outlook_can_fail_without_taking_the_answers_with_it() {
    let api = Api::made_of(
        Testland::default(),
        TestOutlook { down: true, ..TestOutlook::default() },
        Limits::default(),
    );
    assert_eq!(api.get(&format!("/v1/outlook?{HERE}")).await.status, StatusCode::BAD_GATEWAY);
    assert_eq!(api.get(&format!("/v1/answers?{HERE}")).await.status, StatusCode::OK);
    assert_eq!(api.world.state().faults[0].0, "outlook");
}

#[tokio::test]
async fn a_raw_model_stands_in_for_the_forecast_and_says_so() {
    let api = Api::with(Testland { forecast_down: true, ..Testland::default() });
    for path in ["forecast", "answers", "sky"] {
        let reply = api.get(&format!("/v1/{path}?{HERE}")).await;
        assert_eq!((reply.status, &reply.json["calibrated"]), (StatusCode::OK, &json!(false)), "{path}");
    }
    let region = Testland { forecast_down: true, ..Testland::default() };
    let api = Api::made_of(region, TestOutlook { down: true, ..TestOutlook::default() }, Limits::default());
    let nothing = api.get(&format!("/v1/forecast?{HERE}")).await;
    assert!(nothing.status.is_server_error(), "no forecast is an error, never an empty one");
}

/// A screen asks for several things at once, and at a new place only the first of them fetches the raw model.
#[tokio::test]
async fn waiting_for_the_stand_in_says_how_long() {
    let region = Testland { forecast_down: true, ..Testland::default() };
    let outlook = TestOutlook { near_busy: true, ..TestOutlook::default() };
    let api = Api::made_of(region, outlook, Limits::default());
    for path in ["forecast", "answers"] {
        let reply = api.get(&format!("/v1/{path}?{HERE}")).await;
        assert_eq!(
            (reply.status, &reply.json["code"]),
            (StatusCode::SERVICE_UNAVAILABLE, &json!("try_again")),
            "{path}"
        );
        assert_eq!(reply.headers[header::RETRY_AFTER], "3");
    }
}

/// Testland is dry for the next six hours, so its own headline would be a comfort.
#[tokio::test]
async fn a_warning_on_a_dry_day_still_gets_a_headline() {
    let title = "Yellow warning of wind";
    let api = Api::with(Testland { warning: Some(title.into()), ..Testland::default() });
    let reply = api.get(&format!("/v1/forecast?{HERE}")).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.json);
    assert_eq!((&reply.json["mood"], &reply.json["official_first"]), (&json!("hazard"), &json!(true)));
    assert_eq!(reply.json["warnings"]["active"], json!([title]));
    assert_eq!(reply.json["warnings"]["active_until"], "2026-12-26T00:00:00Z");
    assert!(reply.json["sources"].to_string().contains("testland-warnings"));
}

#[tokio::test]
async fn weathernext_3_needs_a_country_we_know() {
    let api = Api::new();
    for (country, included) in [(Some("GB"), true), (Some("US"), false), (Some("XX"), false), (None, false)] {
        let mut request = Request::get(format!("/v1/outlook?{HERE}"));
        if let Some(country) = country {
            request = request.header("cf-ipcountry", country);
        }
        let reply = api.send(request.body(Body::empty()).unwrap()).await;
        assert_eq!(reply.json["includes_weathernext"], included, "{country:?}");
    }
}

#[tokio::test]
async fn an_old_radar_frame_is_neither_used_nor_credited() {
    let sky = async |minutes| {
        let api = Api::with(Testland { radar_minutes_ago: Some(minutes), ..Testland::default() });
        let reply = api.get(&format!("/v1/sky?{HERE}")).await;
        let credited = reply.json["sources"].as_array().unwrap().iter().any(|s| s["id"] == "testland-radar");
        let missing = reply.json["missing"].as_array().unwrap().contains(&"radar".into());
        (reply.json["live"]["rain_mm_h"] == 1.5, !reply.json["radar_at"].is_null(), credited, missing)
    };
    assert_eq!(sky(21).await, (true, true, true, false));
    assert_eq!(sky(22).await, (false, false, false, true));
}

#[tokio::test]
async fn whoever_kept_track_of_frost_is_credited_for_the_first_one() {
    for first_frost in [false, true] {
        let api = Api::with(Testland { first_frost, ..Testland::default() });
        let sky = api.get(&format!("/v1/sky?{HERE}")).await.json;
        let has = |list: &str, key: &str, value: &str| {
            sky[list].as_array().unwrap().iter().any(|item| item[key] == value)
        };
        assert_eq!(has("moments", "kind", "first_frost"), first_frost);
        assert_eq!(has("sources", "id", "testland-stations"), first_frost);
    }
}

#[tokio::test]
async fn a_busy_client_is_slowed_down() {
    let api = Api::new();
    api.world.state().hits_left = Some(1);
    assert_eq!(api.get(&format!("/v1/forecast?{HERE}")).await.status, StatusCode::OK);
    let reply = api.get(&format!("/v1/forecast?{HERE}")).await;
    assert_eq!(reply.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(reply.headers[header::RETRY_AFTER], "60");
}

#[tokio::test]
async fn moments_belong_to_one_install() {
    let limits = Limits { moments_per_install: 1, ..Limits::default() };
    let api = Api::made_of(Testland::default(), TestOutlook::default(), limits);
    let (mine, theirs) = (api.install().await, api.install().await);
    let made = api.watch(&mine).await;
    assert_eq!(made.status, StatusCode::CREATED, "{}", made.json);
    let one = format!("/v1/moments/{}", made.json["id"].as_str().unwrap());

    let repeat = api.watch(&mine).await;
    assert_eq!(
        (repeat.status, &repeat.json["id"]),
        (StatusCode::OK, &made.json["id"]),
        "a lost reply is safe"
    );
    let mut other = afternoon();
    other["window"]["to"] = json!("2026-12-28T19:00:00Z");
    let second = api.call("POST", "/v1/moments", Some(&mine), Some(other)).await;
    assert_eq!((second.status.as_u16(), &second.json["code"]), (429, &json!("limit_reached")));

    let read = api.call("GET", &one, Some(&mine), None).await;
    assert_eq!(
        (read.status, &read.headers[header::CACHE_CONTROL]),
        (StatusCode::OK, &"no-store".parse().unwrap())
    );
    for method in ["GET", "DELETE"] {
        let reply = api.call(method, &one, Some(&theirs), None).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{method}");
    }
    assert_eq!(api.call("DELETE", "/v1/installs/me", Some(&mine), None).await.status, StatusCode::NO_CONTENT);
    assert_eq!(api.call("GET", &one, Some(&mine), None).await.status, StatusCode::UNAUTHORIZED);
    assert!(api.world.state().db.moments.is_empty());
    let kept = format!("{:?}", api.world.state().db);
    assert!(!kept.contains(&theirs), "tokens are stored as hashes");
}

/// Everybody shares it, so a phone that asks again after a lost reply, or has no room left, must not use it up.
#[tokio::test]
async fn new_moments_share_a_daily_allowance() {
    let limits = Limits { moments_per_install: 1, moments_per_day: 1.0, ..Limits::default() };
    let api = Api::made_of(Testland::default(), TestOutlook::default(), limits);
    let (mine, theirs) = (api.install().await, api.install().await);
    assert_eq!(api.watch(&mine).await.status, StatusCode::CREATED);
    assert_eq!(api.watch(&mine).await.status, StatusCode::OK, "it is already watched");

    let over = api.watch(&theirs).await;
    assert_eq!((over.status.as_u16(), &over.json["code"]), (503, &json!("over_budget")));
    assert!(over.headers.contains_key(header::RETRY_AFTER));
    let looks = api.world.state().events.iter().filter(|(what, _)| *what == "testland.gather").count();
    assert_eq!(looks, 1, "refused before the work");

    api.wait(DAY);
    let mut other = afternoon();
    other["window"]["to"] = json!("2026-12-28T19:00:00Z");
    let full = api.call("POST", "/v1/moments", Some(&mine), Some(other)).await;
    assert_eq!(full.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(api.watch(&theirs).await.status, StatusCode::CREATED, "a new day");
}

/// Runs keep coming, so asking once is not enough.
#[tokio::test]
async fn every_look_asks_for_newer_runs() {
    let api = Api::new();
    let token = api.install().await;
    api.watch(&token).await;
    for _ in 0..3 {
        api.wait(DAY / 2);
        api.world.state().jobs.push(Job::CheckMoments);
        api.run_jobs().await;
    }
    let events = &api.world.state().events;
    assert_eq!(events.iter().filter(|(what, _)| *what == "testland.gather").count(), 4);
}

#[tokio::test]
async fn a_moment_that_is_over_is_left_alone() {
    let api = Api::new();
    let token = api.install().await;
    api.watch(&token).await;
    api.wait(5 * DAY);
    api.world.state().jobs.push(Job::CheckMoments);
    api.run_jobs().await;
    let state = api.world.state();
    assert!(state.jobs.is_empty(), "it queued itself again");
    assert!(state.db.moments[0].next_check_at.0 * 1000 > state.now_ms);
}

/// A phone can be off for a week. What it is told then is what was true when the notice was sent.
#[tokio::test]
async fn a_notice_keeps_its_own_facts() {
    let api = Api::new();
    let token = api.install().await;
    api.watch(&token).await;
    api.world.state().db.moments[0].progress = json!({
        "looks": [],
        "notices": [{"kind": "settled", "at": 1_798_200_000, "dry": 90, "dry_versions": 17, "of": 18}],
    })
    .to_string();
    let reply = api.call("GET", "/v1/moments", Some(&token), None).await;
    let notice = &reply.json["moments"][0]["notices"][0];
    assert_eq!(notice["kind"], "settled", "{}", reply.json);
    assert!(notice["line"]["plain"].as_str().unwrap().contains("dry_versions: 17, of: 18"));
}

#[tokio::test]
async fn reports_have_a_daily_limit_that_dies_with_the_install() {
    let limits = Limits { reports_per_install_per_day: 2, ..Limits::default() };
    let api = Api::made_of(Testland::default(), TestOutlook::default(), limits);
    let token = api.install().await;
    let body =
        json!({"cell": {"lat": 42.5, "lon": -35.5}, "kind": "washing_dried", "at": "2026-12-25T11:50:00Z"});
    let report = async || api.call("POST", "/v1/reports", Some(&token), Some(body.clone())).await;
    let mut seen = Vec::new();
    for _ in 0..3 {
        seen.push(report().await.status.as_u16());
    }
    assert_eq!(seen, [204, 204, 429]);
    api.wait(DAY);
    assert_eq!(report().await.status, StatusCode::NO_CONTENT);
    api.call("DELETE", "/v1/installs/me", Some(&token), None).await;
    let state = api.world.state();
    assert!(state.db.reports.is_empty());
    assert!(!state.db.spent.keys().any(|(account, _, _)| account.contains("report")));
}

#[tokio::test]
async fn windows_that_make_no_sense_are_refused() {
    let api = Api::new();
    let token = api.install().await;
    for (from, to) in [
        ("2026-12-28T12:30:00Z", "2026-12-28T18:00:00Z"),
        ("2026-12-28T18:00:00Z", "2026-12-28T12:00:00Z"),
        ("2026-12-24T12:00:00Z", "2026-12-24T18:00:00Z"),
        ("2026-12-28T12:00:00Z", "2026-12-30T12:00:00Z"),
        ("2029-12-28T12:00:00Z", "2029-12-28T18:00:00Z"),
    ] {
        let body = json!({"cell": {"lat": 42.5, "lon": -35.5}, "window": {"from": from, "to": to}, "kind": "stays_dry"});
        let reply = api.call("POST", "/v1/moments", Some(&token), Some(body)).await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{from} {to}");
    }
}

fn pin() -> Value {
    json!({"pin": {"lat": 42.512345, "lon": -35.512345}})
}

#[tokio::test]
async fn a_country_without_scans_says_so() {
    let api = Api::new();
    for path in ["/v1/patches/preview", "/v1/patches"] {
        let reply = api.post(path, pin()).await;
        assert_eq!((reply.status, &reply.json["status"]), (StatusCode::OK, &json!("not_covered")), "{path}");
    }
}

/// Pins and postcodes go in, and nothing that leaves or is kept may show them.
#[tokio::test]
async fn pins_and_postcodes_leave_no_trace() {
    let api = Api::with(Testland { scan: Some(TestScan::default()), ..Testland::default() });
    let preview = api.post("/v1/patches/preview", pin()).await;
    assert_eq!(preview.json["status"], "ready");
    let patch = api.post("/v1/patches", pin()).await.json["patch"].take();
    let day =
        api.post("/v1/patches/sun", json!({"cell": {"lat": 42.51, "lon": -35.51}, "patch": patch})).await;
    assert!(day.status != StatusCode::UNPROCESSABLE_ENTITY, "{}", day.json);
    let found = api.post("/v1/places/search", json!({"region": "xx", "text": "ZZ9 9ZZ"})).await;
    assert_eq!(found.json["places"][0]["centre"]["lat"], 42.5012, "so a preview opens on the right street");

    // What went wrong must not repeat what was sent, because clients log problems.
    let mangled = json!({"pin": {"lat": "42.512345", "lon": -35.512345}, "SE108XJ": 1});
    for (path, body) in
        [("patches/preview", mangled), ("places/search", json!({"text": "ZZ9 9ZZ", "ZZ9": 2}))]
    {
        let refused = api.post(&format!("/v1/{path}"), body).await;
        assert!(refused.status.is_client_error());
        let text = refused.json.to_string();
        assert!(!["42.51", "SE108XJ", "ZZ9"].iter().any(|secret| text.contains(secret)), "{text}");
    }

    let said = api.world.everything_said();
    assert!(said.contains("/v1/patches/preview"), "the log is there to search");
    for secret in ["42.51", "35.51", "42.501", "ZZ9"] {
        assert!(!said.contains(secret), "{secret} in {said}");
    }
}

/// Everybody shares the daily allowance, so waiting for a scan must not use it up.
#[tokio::test]
async fn waiting_for_a_scan_costs_nothing() {
    let scan = TestScan { not_ready_for: 5.into() };
    let limits = Limits { patches_per_day: 1.0, ..Limits::default() };
    let region = Testland { scan: Some(scan), ..Testland::default() };
    let api = Api::made_of(region, TestOutlook::default(), limits);
    for _ in 0..5 {
        let reply = api.post("/v1/patches", pin()).await;
        assert_eq!((reply.status, &reply.json["status"]), (StatusCode::ACCEPTED, &json!("preparing")));
    }
    assert_eq!(api.post("/v1/patches", pin()).await.json["status"], "ready");
    let over = api.post("/v1/patches", pin()).await;
    assert_eq!((over.status.as_u16(), &over.json["code"]), (503, &json!("over_budget")));
    assert!(over.headers.contains_key(header::RETRY_AFTER));
}

#[tokio::test]
async fn a_patch_from_another_version_asks_to_be_made_again() {
    let api = Api::with(Testland { scan: Some(TestScan::default()), ..Testland::default() });
    let mut patch = api.post("/v1/patches", pin()).await.json["patch"].take();
    patch["version"] = json!(99);
    let body = json!({"cell": {"lat": 42.51, "lon": -35.51}, "patch": patch});
    let reply = api.post("/v1/patches/sun", body).await;
    assert_eq!((reply.status.as_u16(), &reply.json["code"]), (400, &json!("patch_outdated")));
}

#[tokio::test]
async fn the_cron_plans_and_the_queue_runs() {
    let api = Api::new();
    sl_api::jobs::plan(&api.app).await.unwrap();
    sl_api::jobs::plan(&api.app).await.unwrap();
    let jobs = std::mem::take(&mut api.world.state().jobs);
    assert_eq!(jobs, [Job::Tidy], "once a day, and nothing else is due");
    for job in jobs {
        sl_api::jobs::run(&api.app, job).await.unwrap();
    }
}

#[tokio::test]
async fn a_broken_queue_does_not_cost_a_day_of_tidying() {
    let api = Api::new();
    api.world.state().queue_down = true;
    sl_api::jobs::plan(&api.app).await.unwrap_err();
    api.world.state().queue_down = false;
    sl_api::jobs::plan(&api.app).await.unwrap();
    assert_eq!(api.world.state().jobs, [Job::Tidy]);
}

#[tokio::test]
async fn tidying_keeps_installs_that_are_used() {
    let api = Api::new();
    let (used, idle) = (api.install().await, api.install().await);
    let mut far = afternoon();
    far["window"] = json!({"from": "2027-06-19T12:00:00Z", "to": "2027-06-19T18:00:00Z"});
    api.call("POST", "/v1/moments", Some(&used), Some(far)).await;
    api.wait(40 * DAY);
    api.world.state().jobs = vec![Job::Tidy];
    api.run_jobs().await;
    let status = async |token: &str| api.call("GET", "/v1/moments", Some(token), None).await.status;
    assert_eq!((status(&used).await, status(&idle).await), (StatusCode::OK, StatusCode::UNAUTHORIZED));
}

/// What a reference in the document points to, or the thing itself.
fn resolved<'a>(doc: &'a Value, item: &'a Value) -> &'a Value {
    item["$ref"].as_str().map_or(item, |target| doc.pointer(target.trim_start_matches('#')).unwrap())
}

#[test]
fn every_operation_is_described_and_every_response_too() {
    let doc: Value = serde_json::from_str(&sl_api::openapi_json()).unwrap();
    let mut seen = 0;
    for (path, item) in doc["paths"].as_object().unwrap() {
        for (method, operation) in item.as_object().unwrap() {
            seen += 1;
            assert!(operation["summary"].is_string(), "{method} {path}");
            for (status, response) in operation["responses"].as_object().unwrap() {
                let text = resolved(&doc, response)["description"].as_str().unwrap_or_default();
                assert!(!text.is_empty(), "{method} {path} {status}");
            }
        }
    }
    assert_eq!(seen, 20);
}

/// utoipa drops the comments on the values of an enum, so their meanings have to be in the comment on the enum.
#[test]
fn every_enum_value_and_every_number_has_a_meaning() {
    let doc: Value = serde_json::from_str(&sl_api::openapi_json()).unwrap();
    let has_text = |schema: &Value| schema["description"].is_string();
    for (name, schema) in doc["components"]["schemas"].as_object().unwrap() {
        let text = schema["description"].as_str().unwrap_or_default();
        for value in schema["enum"].as_array().into_iter().flatten() {
            assert!(text.contains(&format!("- `{}`: ", value.as_str().unwrap())), "{name} {value}");
        }
        let variants = || schema["oneOf"].as_array().into_iter().flatten();
        assert!(variants().all(has_text), "{name}");
        for (field, schema) in
            variants().chain([schema]).filter_map(|s| s["properties"].as_object()).flatten()
        {
            let kind = format!("{} {}", schema["type"], schema["oneOf"]);
            let is_number = ["integer", "number", "schemas/Range"].iter().any(|number| kind.contains(number));
            // On something that can be null, the comment is beside the reference.
            let mut halves = schema["oneOf"].as_array().into_iter().flatten().chain([schema]);
            assert!(!is_number || halves.any(has_text), "{name}.{field}");
        }
    }
}

/// Both ways: the document promises `Retry-After` where the service sends it, and nowhere else.
#[tokio::test]
async fn a_wait_is_documented_where_it_happens() {
    let limits = Limits { patches_per_day: 0.0, installs_per_day: 0.0, ..Limits::default() };
    let region = Testland { scan: Some(TestScan::default()), ..Testland::default() };
    let api = Api::made_of(region, TestOutlook::default(), limits);
    let doc = api.get("/openapi.json").await.json;
    let mut over_budget = Vec::new();
    for (path, item) in doc["paths"].as_object().unwrap() {
        for (method, operation) in item.as_object().unwrap() {
            let is_promised = |status: &str| {
                let response = resolved(&doc, &operation["responses"][status]);
                response["headers"]["Retry-After"]["description"].is_string()
            };
            let is_sent = async |hits_left, status| {
                api.world.state().hits_left = hits_left;
                let reply = api.call(&method.to_uppercase(), path, None, Some(pin())).await;
                reply.status == status && reply.headers.contains_key(header::RETRY_AFTER)
            };
            let slowed_down = is_sent(Some(0), StatusCode::TOO_MANY_REQUESTS).await;
            assert_eq!(is_promised("429"), slowed_down, "{method} {path}");
            if is_sent(None, StatusCode::SERVICE_UNAVAILABLE).await {
                assert!(is_promised("503"), "{method} {path}");
                over_budget.push(path.as_str());
            }
        }
    }
    assert_eq!(over_budget, ["/v1/installs", "/v1/patches", "/v1/patches/preview"]);
    // The made-up country never makes these two wait.
    for (method, path) in [("get", "/v1/outlook"), ("post", "/v1/places/search")] {
        let response = resolved(&doc, &doc["paths"][path][method]["responses"]["503"]);
        assert!(response["headers"]["Retry-After"].is_object(), "{path}");
    }
}
