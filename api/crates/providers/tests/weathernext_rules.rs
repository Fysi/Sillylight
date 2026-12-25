//! Google's terms, tested end to end: provider responses in, public JSON out.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use std::collections::BTreeMap;

use common::{Fake, NOW, PRIVATE, answer, now_or_panic, read};
use sl_providers::*;

const LEAD_48H: i64 = 48 * 3_600;

fn cell(kind: JobKind) -> GridCell {
    GridCell::containing(55.9486, -3.1999, kind.grid()).unwrap()
}

/// Serves each request from the file for its model, as the live service would.
fn serve(url: &str, wn3_file: &str) -> Result<HttpResponse, TransportError> {
    let file = if url.contains("weathernext") {
        return first_cell(200, wn3_file);
    } else if url.contains("ukmo_uk") {
        "rec_UkDetail.json"
    } else if url.contains("gefs") {
        "rec_UvAndFourthModel.json"
    } else if url.contains("hourly_6") {
        "rec_RainMembers.json"
    } else {
        "rec_OtherMeans.json"
    };
    first_cell(200, file)
}

/// The fixtures hold two cells; one cell comes back from the service as a bare object.
fn first_cell(status: u16, file: &str) -> Result<HttpResponse, TransportError> {
    let all: Vec<serde_json::Value> = serde_json::from_slice(&read(file)).unwrap();
    Ok(HttpResponse { status, headers: vec![], body: all[0].to_string().into_bytes() })
}

struct Fetched {
    others: Vec<Forecast>,
    wn3: Option<Wn3Forecast>,
    urls: Vec<String>,
}

fn fetch_all(mode: Wn3Mode, wn3_file: &str) -> Fetched {
    let fake = Fake::new(|url, _| serve(url, wn3_file));
    let client = OpenMeteoClient::new(&fake, Endpoint::free());
    let mut throttle = Throttle::new(Caps::FREE);
    let run = RunMeta { run_at: 1_798_156_800, available_at: 1_798_190_884, update_every_secs: 21_600 };
    let (mut others, mut wn3) = (Vec::new(), None);
    for kind in plan(mode) {
        if kind == JobKind::WeatherNext3 {
            let got = Wn3Forecast::fetch(mode, &client, vec![cell(kind)], &run, &mut throttle, NOW);
            wn3 = now_or_panic(got).unwrap().pop();
        } else {
            let query = kind.query(vec![cell(kind)]).unwrap();
            others.extend(now_or_panic(client.ensemble(&query, &mut throttle, NOW)).unwrap());
        }
    }
    let urls = fake.urls.borrow().clone();
    Fetched { others, wn3, urls }
}

type PublicDay = BTreeMap<(i64, Quantity), Option<PublicValue>>;

fn public_forecast(mode: Wn3Mode, data: &Fetched) -> PublicDay {
    let policy = BlendPolicy::new(mode, MAX_WN3_SHARE);
    let forecasts: Vec<&Forecast> = data.others.iter().collect();
    let mut out = PublicDay::new();
    for forecast in &data.others {
        for time in forecast.times().iter().filter(|t| **t > NOW) {
            for quantity in Quantity::ALL {
                let wn3 = data.wn3.as_ref().and_then(|w| match quantity {
                    Quantity::RainChance => w.rain_chance(*time, 6, RainAmount::HALF_MM),
                    q => w.value(q, *time),
                });
                let others = others_at(quantity, *time, &forecasts);
                let blended =
                    policy.blend(quantity, When { valid_time: *time, now: NOW }, &others, wn3.as_ref());
                out.insert((*time, quantity), blended.map(|b| b.publish()));
            }
        }
    }
    out
}

fn check_rules(wn3_file: &str) {
    let on = fetch_all(Wn3Mode::On, wn3_file);
    let day = public_forecast(Wn3Mode::On, &on);
    let forecasts: Vec<&Forecast> = on.others.iter().collect();

    let mut used = 0;
    for ((time, quantity), value) in &day {
        let Some(value) = value else { continue };
        if value.includes_weathernext3 {
            used += 1;
            assert!(time - NOW >= LEAD_48H, "{quantity:?} used too early");
            assert!(others_at(*quantity, *time, &forecasts).len() >= MIN_OTHER_SYSTEMS);
        }
    }
    assert!(used > 1_000, "the test must exercise the blend, used {used}");

    // Without any other model there is nothing to publish, at any hour.
    let alone = Fetched { others: vec![], wn3: on.wn3.clone(), urls: vec![] };
    assert!(public_forecast(Wn3Mode::On, &alone).is_empty());
    let policy = BlendPolicy::new(Wn3Mode::On, MAX_WN3_SHARE);
    let wn3 = on.wn3.as_ref().unwrap();
    for time in wn3.times() {
        let w = wn3.value(Quantity::Temperature, *time);
        let when = When { valid_time: *time, now: NOW };
        assert_eq!(policy.blend(Quantity::Temperature, when, &[], w.as_ref()), None);
        assert_eq!(w.unwrap().release(NOW).is_ok(), *time + WN3_EMBARGO_SECS <= NOW);
    }

    // Nothing in the JSON names Google, a model, a weight or a percentile.
    let json = serde_json::to_string(&day.values().collect::<Vec<_>>()).unwrap().to_ascii_lowercase();
    for word in ["google", "ecmwf", "ukmo", "share", "weight", "p10", "p90", "raw", "member"] {
        assert!(!json.contains(word), "{word}");
    }
}

#[test]
fn rules_hold_with_invented_values() {
    check_rules("synthetic_wn3.json");
}

#[test]
#[ignore = "raw WeatherNext 3 fixtures are private until 2027-01-08"]
fn rules_hold_with_real_values() {
    check_rules(&format!("{PRIVATE}rec_WeatherNext3.json"));
}

#[test]
fn the_kill_switch_stops_the_request_and_the_blend() {
    let off = fetch_all(Wn3Mode::Off, "synthetic_wn3.json");
    assert!(off.wn3.is_none());
    assert_eq!(off.urls.len(), 4);
    assert!(off.urls.iter().all(|u| !u.contains("weathernext")));
    let without = public_forecast(Wn3Mode::Off, &off);
    assert!(without.values().flatten().all(|v| !v.includes_weathernext3));

    // Switched off while an old run is still in storage: same public forecast, no error, no label.
    let leftover = fetch_all(Wn3Mode::On, "synthetic_wn3.json");
    assert!(leftover.wn3.is_some());
    assert_eq!(public_forecast(Wn3Mode::Off, &leftover), without);
    assert_eq!(public_forecast(Wn3Mode::ScoreOnly, &leftover), without);
    assert_ne!(public_forecast(Wn3Mode::On, &leftover), without);

    let fake = Fake::new(|_, _| panic!("no request may be sent"));
    let client = OpenMeteoClient::new(&fake, Endpoint::free());
    let run = RunMeta { run_at: 1, available_at: 2, update_every_secs: 3 };
    let kind = JobKind::WeatherNext3;
    let mut throttle = Throttle::new(Caps::FREE);
    let got = Wn3Forecast::fetch(Wn3Mode::Off, &client, vec![cell(kind)], &run, &mut throttle, NOW);
    assert_eq!(now_or_panic(got).unwrap_err(), ProviderError::SwitchedOff);
}

#[test]
fn losing_the_percentiles_costs_the_rain_chance_only() {
    let body = {
        let mut all: Vec<serde_json::Value> = serde_json::from_slice(&read("synthetic_wn3.json")).unwrap();
        for part in ["hourly", "hourly_units"] {
            all[0][part].as_object_mut().unwrap().retain(|k, _| {
                !k.contains("_p1")
                    && !k.contains("_p2")
                    && !k.contains("_p5")
                    && !k.contains("_p7")
                    && !k.contains("_p9")
            });
        }
        all[0].to_string().into_bytes()
    };
    let refusal = br#"{"error":true,"reason":"Invalid value: Cannot initialize X from invalid String value precipitation_p10"}"#;
    let fake = Fake::new(|_, n| {
        let (status, body) = if n == 1 { (400, refusal.to_vec()) } else { (200, body.clone()) };
        Ok(HttpResponse { status, headers: vec![], body })
    });
    let client = OpenMeteoClient::new(&fake, Endpoint::free());
    let run = RunMeta { run_at: 1_798_156_800, available_at: 1_798_190_884, update_every_secs: 21_600 };
    let kind = JobKind::WeatherNext3;
    let got = now_or_panic(Wn3Forecast::fetch(
        Wn3Mode::On,
        &client,
        vec![cell(kind)],
        &run,
        &mut Throttle::new(Caps::FREE),
        NOW,
    ))
    .unwrap();
    let time = got[0].times()[100];
    assert_eq!(fake.urls.borrow().len(), 2);
    assert!(got[0].value(Quantity::Temperature, time).is_some());
    assert!(got[0].value(Quantity::TemperatureLow, time).is_none());
    assert!(got[0].rain_chance(time, 6, RainAmount::HALF_MM).is_none());
}

#[test]
fn other_rejections_are_not_retried() {
    let fake = Fake::new(|_, _| answer(400, "err_unknown_model.json"));
    let client = OpenMeteoClient::new(&fake, Endpoint::free());
    let run = RunMeta { run_at: 1, available_at: 2, update_every_secs: 3 };
    let kind = JobKind::WeatherNext3;
    let got = now_or_panic(Wn3Forecast::fetch(
        Wn3Mode::On,
        &client,
        vec![cell(kind)],
        &run,
        &mut Throttle::new(Caps::FREE),
        NOW,
    ));
    assert!(matches!(got, Err(ProviderError::Rejected(Rejection::UnknownModel(_)))));
    assert_eq!(fake.urls.borrow().len(), 1);
}

#[test]
fn private_storage_round_trips_and_refuses_other_rows() {
    let wn3 = fetch_all(Wn3Mode::On, "synthetic_wn3.json").wn3.unwrap();
    let bytes = wn3.to_private_bytes().unwrap();
    assert!(Wn3Forecast::from_private_bytes(&bytes).unwrap() == wn3);
    assert!(
        bytes.windows(WN3_PROVIDER_TAG.len()).any(|w| w == WN3_PROVIDER_TAG.as_bytes()),
        "a purge finds rows by tag"
    );
    let other = String::from_utf8(bytes).unwrap().replace(WN3_PROVIDER_TAG, "someone-else");
    assert!(Wn3Forecast::from_private_bytes(other.as_bytes()).is_err());
    assert_eq!(format!("{wn3:?}"), "Wn3Forecast(run 1798156800, 336 hours, <private>)");
}
