//! Decoding and client behaviour against responses recorded from the live service.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use common::{Fake, NOW, PRIVATE, answer, headers, now_or_panic, read};
use sl_providers::*;

fn cells(kind: JobKind) -> Vec<GridCell> {
    // Edinburgh Castle and Lerwick Town Hall.
    [(55.9486, -3.1999), (60.1546, -1.1443)]
        .iter()
        .map(|(lat, lon)| GridCell::containing(*lat, *lon, kind.grid()).unwrap())
        .collect()
}

fn fixture(kind: JobKind) -> String {
    match kind {
        JobKind::WeatherNext3 => "synthetic_wn3.json".to_owned(),
        _ => format!("rec_{kind:?}.json"),
    }
}

fn fetch(kind: JobKind) -> Vec<Forecast> {
    let fake = Fake::new(|_, _| answer(200, &fixture(kind)));
    let client = OpenMeteoClient::new(&fake, Endpoint::free());
    let query = kind.query(cells(kind)).unwrap();
    now_or_panic(client.ensemble(&query, &mut Throttle::new(Caps::FREE), NOW)).unwrap()
}

fn run() -> RunMeta {
    let fake = Fake::new(|_, _| answer(200, "meta_wn3.json"));
    now_or_panic(OpenMeteoClient::new(&fake, Endpoint::free()).latest_run(Model::WeatherNext3)).unwrap()
}

#[test]
fn every_recommended_response_decodes() {
    for kind in JobKind::ALL {
        let forecasts = fetch(kind);
        assert_eq!(forecasts.len(), 2, "{kind:?}");
        let (steps, length) = match kind {
            JobKind::UkDetail => (6 * 24, 3_600),
            JobKind::RainMembers => (56, 21_600),
            _ => (336, 3_600),
        };
        for f in forecasts {
            assert_eq!((f.times().len(), f.step_secs()), (steps, length), "{kind:?}");
        }
    }
}

/// The price the server charged for these exact requests equals our estimate.
#[test]
fn estimated_price_is_the_price_charged() {
    for kind in JobKind::ALL {
        let response =
            HttpResponse { status: 200, headers: headers(&format!("rec_{kind:?}.headers")), body: vec![] };
        let charged = RateHeaders::read(&response).cost.unwrap();
        let estimate = kind.query(cells(kind)).unwrap().cost();
        assert!((charged - estimate).abs() < 1e-3, "{kind:?}: {charged} vs {estimate}");
    }
}

/// Price rules seen on 47 recorded responses, at the edges the recommended set does not touch.
#[test]
fn price_rules() {
    let price = |model, columns: usize, days, cells: i32| {
        let columns = Variable::ALL.into_iter().take(columns).map(Column::main).collect();
        let cells = (0..cells)
            .map(|i| GridCell::containing(50.0 + f64::from(i), 0.0, GridSize::Tenth).unwrap())
            .collect();
        EnsembleQuery::new(vec![model], columns, cells, days, TimeStep::Hourly).unwrap().cost()
    };
    // Fewer days or fewer than ten columns are not cheaper, and every cell pays the minimum.
    for (got, want) in [
        (price(Model::WeatherNext3, 1, 1, 1), 1.0),
        (price(Model::WeatherNext3, 2, 2, 3), 3.0),
        (price(Model::WeatherNext3, 15, 1, 1), 1.5),
        (price(Model::EcmwfIfsMembers, 1, 1, 1), 5.1),
        (price(Model::WeatherNext3, 11, 16, 1), 1.257_142_9),
    ] {
        assert!((got - want).abs() < 1e-6, "{got} {want}");
    }
}

/// A plain forecast that happens to hold WeatherNext 3 does not hand it out.
#[test]
fn a_plain_forecast_hides_weathernext3() {
    let f = &fetch(JobKind::WeatherNext3)[0];
    for time in f.times() {
        for variable in Variable::ALL {
            assert_eq!(f.value(Model::WeatherNext3, variable, Stat::Main, *time), None);
            assert_eq!(f.value(Model::WeatherNext3, variable, Stat::P90, *time), None);
            assert!(f.members(Model::WeatherNext3, variable, *time).is_empty());
        }
        assert_eq!(f.mean_wind_speed(Model::WeatherNext3, *time), None);
        assert!(Quantity::ALL.iter().all(|q| others_at(*q, *time, &[f]).is_empty()));
    }
    assert_eq!(format!("{f:?}"), "Forecast(18 series x 336 times)");
}

#[test]
fn values_match_the_raw_files() {
    // First cell of rec_OtherMeans.json at 2026-12-28T00:00Z, read straight from the JSON.
    let raw: serde_json::Value = serde_json::from_slice(&read("rec_OtherMeans.json")).unwrap();
    let i = 72;
    let time = raw[0]["hourly"]["time"][i].as_i64().unwrap();
    let f = &fetch(JobKind::OtherMeans)[0];
    for (model, variable, stat, name) in [
        (Model::EcmwfIfsMean, Variable::Temperature, Stat::Main, "temperature_2m_ecmwf_ifs025_ensemble_mean"),
        (Model::EcmwfAifsMean, Variable::PressureMsl, Stat::Main, "pressure_msl_ecmwf_aifs025_ensemble_mean"),
        (
            Model::UkmoGlobalMean,
            Variable::Temperature,
            Stat::Spread,
            "temperature_2m_spread_ukmo_global_ensemble_mean_20km",
        ),
    ] {
        assert_eq!(f.value(model, variable, stat, time), raw[0]["hourly"][name][i].as_f64(), "{name}");
        assert!(f.value(model, variable, stat, time).is_some());
    }
    // The AI model has no gusts: 200, nulls, unit "undefined". That must read as missing, not zero.
    assert_eq!(f.value(Model::EcmwfAifsMean, Variable::WindGust, Stat::Main, time), None);
}

#[test]
fn members_are_all_there() {
    let f = &fetch(JobKind::RainMembers)[0];
    let time = f.times()[20];
    let count = |m| f.members(m, Variable::Precipitation, time).len();
    assert_eq!(
        (count(Model::EcmwfIfsMembers), count(Model::CmcGepsMembers), count(Model::UkmoGlobalMembers)),
        (51, 21, 18)
    );
    // The Met Office global ensemble stops after ten days. The other two carry on.
    let last = *f.times().last().unwrap();
    assert_eq!(f.members(Model::UkmoGlobalMembers, Variable::Precipitation, last).len(), 0);
    assert_eq!(f.members(Model::EcmwfIfsMembers, Variable::Precipitation, last).len(), 51);
}

/// WeatherNext 3's rule needs two other systems. The request set provides them to day 14.
#[test]
fn two_other_systems_exist_at_every_hour() {
    let (means, uv, rain) =
        (fetch(JobKind::OtherMeans), fetch(JobKind::UvAndFourthModel), fetch(JobKind::RainMembers));
    for cell in 0..2 {
        for quantity in Quantity::ALL {
            let times =
                if quantity == Quantity::RainChance { rain[cell].times() } else { means[cell].times() };
            for time in times {
                let n = others_at(quantity, *time, &[&means[cell], &uv[cell], &rain[cell]]).len();
                assert!(n >= 2, "{quantity:?} at {time}: {n}");
            }
        }
    }
}

/// Real 51-member six-hour rain, turned into percentiles, rounded as the API rounds, and back.
#[test]
fn percentile_chance_agrees_with_real_ensembles() {
    let mut errors = Vec::new();
    for f in fetch(JobKind::RainMembers) {
        for time in f.times() {
            let mut v = f.members(Model::EcmwfIfsMembers, Variable::Precipitation, *time);
            let truth = members_chance(&v, RainAmount::HALF_MM).unwrap();
            v.sort_by(f64::total_cmp);
            let level = |p: f64| {
                let h = p * (v.len() - 1) as f64;
                let i = h as usize;
                let x = v[i] + (v[(i + 1).min(v.len() - 1)] - v[i]) * (h - i as f64);
                Some((x * 10.0).round() / 10.0)
            };
            let q = Quantiles::new([level(0.1), level(0.25), level(0.5), level(0.75), level(0.9)]).unwrap();
            errors.push((q.chance_at_least(RainAmount::HALF_MM) - truth).abs());
        }
    }
    let mean = errors.iter().sum::<f64>() / errors.len() as f64;
    let worst = errors.iter().copied().fold(0.0, f64::max);
    println!("{} windows, mean error {:.1} points, worst {:.1}", errors.len(), mean * 100.0, worst * 100.0);
    assert_eq!(errors.len(), 112);
    assert!(mean < 0.05 && worst < 0.20);
}

/// The published "mean wind" of the ECMWF AI ensemble is well below the average of its members.
#[test]
fn mean_wind_is_corrected() {
    // Rebuild a response around the recorded numbers, so the public method is what is tested.
    let raw: serde_json::Value = serde_json::from_slice(&read("aifs_wind.json")).unwrap();
    let hours = raw["hours"].as_array().unwrap();
    let column = |name: &str| -> Vec<serde_json::Value> { hours.iter().map(|h| h[name].clone()).collect() };
    let times: Vec<i64> = (0..hours.len() as i64).map(|i| 1_798_156_800 + i * 3_600).collect();
    let body = serde_json::json!({
        "hourly_units": {"time": "unixtime", "wind_speed_10m": "m/s", "wind_speed_10m_spread": "m/s"},
        "hourly": {"time": times, "wind_speed_10m": column("arrow"), "wind_speed_10m_spread": column("spread")},
    });
    let query = EnsembleQuery::new(
        vec![Model::EcmwfAifsMean],
        vec![Column::main(Variable::WindSpeed), Column::new(Variable::WindSpeed, Stat::Spread)],
        vec![GridCell::containing(51.4779, -0.0015, GridSize::Quarter).unwrap()],
        2,
        TimeStep::Hourly,
    )
    .unwrap();
    let f = &parse_ensemble(&query, body.to_string().as_bytes()).unwrap()[0];
    let (mut before, mut after) = (0.0, 0.0);
    for (time, hour) in f.times().iter().zip(hours) {
        let members: Vec<f64> =
            hour["members"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        let truth = members.iter().sum::<f64>() / members.len() as f64;
        before +=
            (f.value(Model::EcmwfAifsMean, Variable::WindSpeed, Stat::Main, *time).unwrap() - truth).abs();
        after += (f.mean_wind_speed(Model::EcmwfAifsMean, *time).unwrap() - truth).abs();
    }
    let n = hours.len() as f64;
    println!("mean error {:.2} m/s before, {:.2} after", before / n, after / n);
    assert!(before / n > 1.0 && after / n < 0.25);
}

#[test]
fn run_metadata() {
    let meta = run();
    assert_eq!(
        (meta.run_at, meta.available_at, meta.update_every_secs),
        (1_798_156_800, 1_798_190_884, 21_600)
    );
    assert!(!meta.should_fetch(None, meta.available_at + 599));
    assert!(meta.should_fetch(None, meta.available_at + 600));
    assert!(!meta.should_fetch(Some(meta.run_at), NOW));
}

/// The metadata ids that answered 200 live. The joined GEFS id answers 404.
#[test]
fn every_watched_model_has_metadata() {
    let seen_live = [
        "ukmo_uk_ensemble_mean_2km",
        "google_weathernext3_ensemble_mean",
        "ecmwf_ifs025_ensemble_mean",
        "ncep_gefs05_ensemble_mean",
        "ecmwf_ifs025_ensemble",
    ];
    for (kind, id) in JobKind::ALL.into_iter().zip(seen_live) {
        let fake = Fake::new(|_, _| answer(200, "meta_ifs.json"));
        now_or_panic(OpenMeteoClient::new(&fake, Endpoint::free()).latest_run(kind.watch())).unwrap();
        let expected = format!("https://ensemble-api.open-meteo.com/data/{id}/static/meta.json");
        assert_eq!(*fake.urls.borrow(), [expected], "{kind:?}");
    }
}

#[test]
fn a_429_stops_everything_until_the_time_given() {
    let fake = Fake::new(|_, _| {
        Ok(HttpResponse {
            status: 429,
            headers: headers("err_429_daily.headers"),
            body: read("err_429_daily.json"),
        })
    });
    let client = OpenMeteoClient::new(&fake, Endpoint::free());
    let mut throttle = Throttle::new(Caps::FREE);
    let query = JobKind::UkDetail.query(cells(JobKind::UkDetail)).unwrap();
    let first = now_or_panic(client.ensemble(&query, &mut throttle, NOW)).unwrap_err();
    let ProviderError::RateLimited { scope: LimitScope::Day, by: LimitedBy::Provider, retry_at } = first
    else {
        panic!("{first:?}")
    };
    assert_eq!(retry_at, NOW + 1_800);
    assert!(now_or_panic(client.ensemble(&query, &mut throttle, retry_at - 1)).is_err());
    assert_eq!(fake.urls.borrow().len(), 1, "nothing may be sent while blocked");
    let _ = now_or_panic(client.ensemble(&query, &mut throttle, retry_at));
    assert_eq!(fake.urls.borrow().len(), 2);
}

#[test]
fn rejections_are_named_and_hold_no_coordinates() {
    let ask = |body: &'static str| {
        let fake = Fake::new(move |_, _| answer(400, body));
        let client = OpenMeteoClient::new(&fake, Endpoint::free());
        let query = JobKind::UkDetail.query(cells(JobKind::UkDetail)).unwrap();
        now_or_panic(client.ensemble(&query, &mut Throttle::new(Caps::FREE), NOW)).unwrap_err()
    };
    let rejected = ProviderError::Rejected;
    assert_eq!(
        ask("err_unknown_variable.json"),
        rejected(Rejection::UnknownVariable("not_a_variable".into()))
    );
    assert_eq!(
        ask("err_unknown_model.json"),
        rejected(Rejection::UnknownModel("google_weathernext3_ensemble".into()))
    );
    assert_eq!(ask("err_latitude.json"), rejected(Rejection::Other));
}

#[test]
fn outages_back_off() {
    for failure in
        [Err(TransportError::Timeout), Ok(HttpResponse { status: 503, headers: vec![], body: vec![] })]
    {
        let fake = Fake::new(|_, _| failure.clone());
        let client = OpenMeteoClient::new(&fake, Endpoint::free());
        let mut throttle = Throttle::new(Caps::FREE);
        let query = JobKind::UkDetail.query(cells(JobKind::UkDetail)).unwrap();
        assert!(now_or_panic(client.ensemble(&query, &mut throttle, NOW)).is_err());
        assert_eq!(throttle.blocked_until(), Some(NOW + 30));
    }
}

#[test]
fn the_key_goes_in_the_url_and_nowhere_else() {
    let endpoint =
        Endpoint::from_settings(Some("customer-ensemble-api.open-meteo.com"), Some("SECRETKEY")).unwrap();
    let query = JobKind::UkDetail.query(cells(JobKind::UkDetail)).unwrap();
    let request = query.request(&endpoint);
    assert!(request.url().starts_with("https://customer-ensemble-api.open-meteo.com/v1/ensemble?"));
    assert!(request.url().ends_with("&apikey=SECRETKEY"));
    let fake = Fake::new(|_, _| answer(400, "err_latitude.json"));
    let client = OpenMeteoClient::new(&fake, endpoint);
    let error = now_or_panic(client.ensemble(&query, &mut Throttle::new(Caps::FREE), NOW)).unwrap_err();
    let printed = format!(
        "{client_endpoint:?} {request:?} {error:?} {error}",
        client_endpoint =
            Endpoint::from_settings(Some("customer-ensemble-api.open-meteo.com"), Some("SECRETKEY"))
    );
    for secret in ["SECRETKEY", "55.9", "-3.2"] {
        assert!(!printed.contains(secret), "{printed}");
    }
    assert!(!query.request(&Endpoint::free()).url().contains("apikey"));
}

#[test]
fn damaged_responses_are_errors_not_panics() {
    let good = String::from_utf8(read("rec_UkDetail.json")).unwrap();
    let query = JobKind::UkDetail.query(cells(JobKind::UkDetail)).unwrap();
    let broken = [
        String::new(),
        "[]".to_owned(),
        "null".to_owned(),
        "<html>busy</html>".to_owned(),
        good.get(..good.len() / 2).unwrap().to_owned(),
        good.replacen("\"%\"", "\"fraction\"", 1),
        good.replacen("unixtime", "iso8601", 1),
        good.replacen("\"cloud_cover\"", "\"surprise\"", 2),
        good.replacen("1798156800,", "", 1),
        good.replacen("1798156800,", "1798156801,", 1),
        good.replacen("1798156800,", "null,", 1),
    ];
    for (i, body) in broken.iter().enumerate() {
        assert_ne!(*body, good, "case {i} changed nothing");
        assert!(matches!(parse_ensemble(&query, body.as_bytes()), Err(ProviderError::Decode(_))), "case {i}");
    }
    assert!(parse_ensemble(&query, good.as_bytes()).is_ok());
}

/// Needs the recorded WeatherNext 3 files, which must stay out of the public repository for now.
#[test]
#[ignore = "raw WeatherNext 3 fixtures are private until 2027-01-08"]
fn real_weathernext3_response() {
    let kind = JobKind::WeatherNext3;
    let fake = Fake::new(|_, _| answer(200, &format!("{PRIVATE}rec_WeatherNext3.json")));
    let client = OpenMeteoClient::new(&fake, Endpoint::free());
    let got = now_or_panic(Wn3Forecast::fetch(
        Wn3Mode::On,
        &client,
        cells(kind),
        &run(),
        &mut Throttle::new(Caps::FREE),
        NOW,
    ))
    .unwrap();
    assert_eq!(got.len(), 2);
    let everything_present = got.iter().all(|f| {
        f.times().iter().all(|t| {
            Quantity::ALL.iter().filter(|q| **q != Quantity::RainChance).all(|q| f.value(*q, *t).is_some())
                && f.rain_chance(*t, 1, RainAmount::HALF_MM).is_some()
        })
    });
    assert!(everything_present);
    assert!(Wn3Forecast::from_private_bytes(&got[0].to_private_bytes().unwrap()).unwrap() == got[0]);

    // Variables it does not have: 200 with nulls.
    let raw: serde_json::Value =
        serde_json::from_slice(&read(&format!("{PRIVATE}wn3_unsupported_are_null.json"))).unwrap();
    for name in ["wind_gusts_10m", "visibility", "uv_index", "cape", "snow_depth"] {
        assert_eq!(raw["hourly_units"][name], "undefined");
        assert!(raw["hourly"][name].as_array().unwrap().iter().all(serde_json::Value::is_null));
    }
}
