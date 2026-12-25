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
use sl_core::Job;
use sl_testkit::{TestOutlook, Testland, TestlandWords, World};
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
        Self::with(Limits::default(), TestOutlook { down: false })
    }

    fn with(limits: Limits, outlook: TestOutlook) -> Self {
        let world = World::new();
        let app = App::new(Parts {
            ports: world.ports(),
            regions: vec![Box::new(Testland)],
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
        let request = request.header(header::CONTENT_TYPE, "application/json").body(body).unwrap();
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
}

const HERE: &str = "lat=42.5&lon=-35.5";

#[tokio::test]
async fn every_read_works_for_a_country_that_only_has_a_forecast() {
    let api = Api::new();
    for path in ["forecast", "outlook", "receipts", "answers", "sky", "moments/suggestions"] {
        let reply = api.get(&format!("/v1/{path}?{HERE}")).await;
        assert_eq!(reply.status, StatusCode::OK, "{path}: {}", reply.json);
        assert!(!reply.json.to_string().contains("gb"), "{path}");
    }
    assert_eq!(api.get("/v1/regions").await.json["regions"][0]["id"], "xx");
    assert_eq!(api.get("/healthz").await.json["status"], "ok");
    assert_eq!(api.get("/openapi.json").await.json["openapi"], "3.1.0");
    api.world.assert_no_strays();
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

#[tokio::test]
async fn the_outlook_can_fail_without_taking_the_answers_with_it() {
    let api = Api::with(Limits::default(), TestOutlook { down: true });
    assert_eq!(api.get(&format!("/v1/outlook?{HERE}")).await.status, StatusCode::BAD_GATEWAY);
    assert_eq!(api.get(&format!("/v1/answers?{HERE}")).await.status, StatusCode::OK);
    assert_eq!(api.world.state().faults[0].0, "outlook");
}

#[tokio::test]
async fn a_busy_client_is_slowed_down() {
    let api = Api::new();
    api.world.state().hits_left = Some(1);
    assert_eq!(api.get(&format!("/v1/forecast?{HERE}")).await.status, StatusCode::OK);
    let reply = api.get(&format!("/v1/forecast?{HERE}")).await;
    assert_eq!(reply.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(reply.headers[header::RETRY_AFTER], "10");
}

#[tokio::test]
async fn moments_belong_to_one_install() {
    let api = Api::with(Limits { moments_per_install: 1, ..Limits::default() }, TestOutlook { down: false });
    let (mine, theirs) = (api.install().await, api.install().await);
    let body = json!({
        "cell": {"lat": 42.5, "lon": -35.5},
        "window": {"from": "2026-12-28T12:00:00Z", "to": "2026-12-28T18:00:00Z"},
        "kind": "stays_dry",
    });
    let made = api.call("POST", "/v1/moments", Some(&mine), Some(body.clone())).await;
    assert_eq!(made.status, StatusCode::CREATED, "{}", made.json);
    let one = format!("/v1/moments/{}", made.json["id"].as_str().unwrap());
    let again = api.call("POST", "/v1/moments", Some(&mine), Some(body)).await;
    assert_eq!(again.status, StatusCode::BAD_REQUEST);

    assert_eq!(api.call("GET", &one, Some(&mine), None).await.status, StatusCode::OK);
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

/// Pins and postcodes go in, and nothing that leaves or is kept may show them.
#[tokio::test]
async fn pins_and_postcodes_leave_no_trace() {
    let api = Api::new();
    let pin = json!({"pin": {"lat": 42.512345, "lon": -35.512345}});
    let preview = api.post("/v1/patches/preview", pin.clone()).await;
    assert_eq!((preview.status, &preview.json["status"]), (StatusCode::OK, &json!("not_covered")));
    api.post("/v1/patches", pin).await;
    api.post("/v1/places/search", json!({"region": "xx", "text": "ZZ9 9ZZ"})).await;
    let said = api.world.everything_said();
    assert!(said.contains("/v1/patches/preview"), "the log is there to search");
    for secret in ["42.51", "35.51", "ZZ9"] {
        assert!(!said.contains(secret), "{secret} in {said}");
    }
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

#[test]
fn every_operation_is_described_and_every_response_too() {
    let doc: Value = serde_json::from_str(&sl_api::openapi_json()).unwrap();
    let mut seen = 0;
    for (path, item) in doc["paths"].as_object().unwrap() {
        for (method, operation) in item.as_object().unwrap() {
            seen += 1;
            assert!(operation["summary"].is_string(), "{method} {path}");
            for (status, response) in operation["responses"].as_object().unwrap() {
                let text = response["description"].as_str().unwrap_or_default();
                assert!(!text.is_empty(), "{method} {path} {status}");
            }
        }
    }
    assert_eq!(seen, 20);
}
