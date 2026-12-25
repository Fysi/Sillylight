//! From the recorded buckets to a forecast, through the public face of the country.

#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

mod spot_bucket;

use sl_core::{
    Cell, Error, Fault, Hour, Input, LatLon, LicenceClass, NearForecast, Region, Result, Spread, UnixTime,
    ports::HttpRequest,
    time::{HOUR, MINUTE},
};
use sl_region_gb::Gb;
use sl_testkit::{World, reply};
use spot_bucket::{BEN_NEVIS_SITE, Bucket, GREENWICH_SITE, NOW, at_greenwich, at_site, fixture};

/// The Royal Observatory.
fn greenwich() -> Cell {
    Cell::containing(LatLon { lat: 51.4779, lon: -0.0015 })
}

fn t(text: &str) -> UnixTime {
    UnixTime::parse(text).unwrap()
}

fn world_at(now: &str) -> (World, Bucket) {
    let world = World::new();
    world.set_now(t(now));
    let bucket = Bucket::open(&world);
    (world, bucket)
}

async fn run(world: &World, job: serde_json::Value) -> Result<()> {
    Gb::default().run_job(&world.ports(), job, t_now(world)).await
}

fn t_now(world: &World) -> UnixTime {
    UnixTime(world.state().now_ms / 1000)
}

async fn planned(world: &World) -> Vec<serde_json::Value> {
    Gb::default().plan_jobs(&world.ports(), t_now(world)).await.unwrap()
}

/// Lists now and returns the load jobs that were queued.
async fn listed(world: &World, reach: &str) -> Vec<serde_json::Value> {
    run(world, serde_json::json!({ "spot": { "list": reach } })).await.unwrap();
    let queued = std::mem::take(&mut world.state().jobs);
    queued.into_iter().map(region_job).collect()
}

fn region_job(job: sl_core::Job) -> serde_json::Value {
    match job {
        sl_core::Job::Region { region, job } if region == "gb" => job,
        other => panic!("{other:?}"),
    }
}

fn load_of(jobs: &[serde_json::Value], param: &str) -> serde_json::Value {
    jobs.iter().find(|j| j["spot"]["load"]["param"] == param).unwrap().clone()
}

fn files(job: &serde_json::Value) -> Vec<(UnixTime, UnixTime)> {
    serde_json::from_value(job["spot"]["load"]["files"].clone()).unwrap()
}

async fn load_everything(world: &World, reach: &str) {
    for job in listed(world, reach).await {
        run(world, job).await.unwrap();
    }
}

/// Just enough for a forecast to exist.
const ESSENTIAL: [&str; 2] = ["temperature_at_screen_level", "precipitation_accumulation-PT01H"];

async fn load_essentials(world: &World) {
    let jobs = listed(world, "all").await;
    for param in ESSENTIAL {
        run(world, load_of(&jobs, param)).await.unwrap();
    }
}

async fn forecast(world: &World) -> Result<NearForecast> {
    forecast_at(world, greenwich()).await
}

async fn forecast_at(world: &World, cell: Cell) -> Result<NearForecast> {
    Gb::default().forecast(&world.ports(), cell, t_now(world)).await
}

fn too_old() -> Error {
    Error::upstream("met-office-spot", Fault::Incomplete("the stored forecast is too old"))
}

fn downloads(world: &World) -> Vec<HttpRequest> {
    let state = world.state();
    state.requests.iter().filter(|r| !r.url.contains("list-type")).cloned().collect()
}

/// The value h5py reads at a level.
fn wanted(file: &str, level: f64) -> f64 {
    let near = |(l, _): &&(f64, f64)| (l - level).abs() <= level * 1e-4;
    at_greenwich(file).iter().find(near).unwrap().1
}

fn close(got: f32, want: f64, step: f64) {
    assert!((f64::from(got) - want).abs() <= step * 0.51, "{got} is not {want}");
}

fn spread(got: Option<Spread>, file: &str, convert: fn(f64) -> f64, step: f64) {
    let s = got.unwrap();
    for (got, level) in [(s.p10, 10.0), (s.p25, 25.0), (s.p50, 50.0), (s.p75, 75.0), (s.p90, 90.0)] {
        close(got, convert(wanted(file, level)), step);
    }
}

fn matches_the_files(hour: &Hour) {
    let same = |v: f64| v;
    let celsius = |k: f64| k - 273.15;
    spread(hour.temp_c, "temperature.nc", celsius, 0.011);
    spread(hour.feels_c, "feels_like.nc", celsius, 0.011);
    spread(hour.wind_ms, "wind.nc", same, 0.01);
    spread(hour.gust_ms, "gust.nc", same, 0.01);
    spread(hour.humidity, "humidity.nc", same, 1e-4);
    spread(hour.cloud, "cloud.nc", same, 1e-4);
    spread(hour.low_cloud, "low_cloud.nc", same, 1e-4);
    spread(hour.visibility_m, "visibility.nc", same, 10.0);
    close(hour.pressure_hpa.unwrap(), wanted("pressure.nc", 50.0) / 100.0, 0.01);
    close(hour.uv.unwrap(), wanted("uv.nc", 50.0), 0.001);
    close(hour.wind_from_deg.unwrap(), wanted("wind_direction.nc", 0.0), 0.1);
    assert!((hour.snow.unwrap().get() - wanted("snow.nc", 0.0001)).abs() < 1e-4);
    assert!((hour.lightning.unwrap().get() - wanted("lightning.nc", 0.0)).abs() < 1e-4);
    for (mm, p) in hour.rain.as_ref().unwrap().curve() {
        close(*p, wanted("rain_chance.nc", f64::from(*mm) / 1000.0), 1e-4);
    }
}

#[tokio::test]
async fn a_full_refresh_becomes_a_forecast() {
    let (world, _bucket) = world_at(NOW);
    assert!(planned(&world).await.contains(&serde_json::json!({ "spot": { "list": "all" } })));
    load_everything(&world, "all").await;
    let got = forecast(&world).await.unwrap();

    assert_eq!((got.site.id.as_str(), got.calibrated), (GREENWICH_SITE, true));
    assert!(got.site.distance_km < 1.0 && got.site.altitude_m > 0.0);
    assert_eq!(got.hours.len(), 120);
    for (i, hour) in got.hours.iter().enumerate() {
        assert_eq!(hour.at, t("20261225T1000Z").plus(i as i64 * HOUR));
    }
    matches_the_files(&got.hours[0]);
    matches_the_files(&got.hours[119]);
    assert_eq!(got.missing, []);

    // Every hour from now has a window of 3, 6, 12 and 24 hours, as long as it ends within 120.
    assert_eq!(got.windows.len(), 118 + 115 + 109 + 97);
    for w in &got.windows {
        assert!(w.window.from >= t("20261225T1000Z") && w.window.to <= t("20261230T1000Z"));
        assert_eq!(w.window.seconds(), i64::from(w.odds.period_h) * HOUR);
        let file = format!("rain_{}h.nc", w.odds.period_h);
        for (mm, p) in w.odds.curve() {
            close(*p, wanted(&file, f64::from(*mm) / 1000.0), 1e-4);
        }
    }

    // The newest base time in the listings is 10:30, and 8 hours is as far back as we look.
    assert_eq!(got.issued_at, t("20261225T1030Z"));
    assert!((t("20261225T0245Z")..t("20261225T0800Z")).contains(&got.oldest_at), "{:?}", got.oldest_at);
    let [source] = &got.sources[..] else { panic!("one source") };
    assert_eq!((source.class, source.licence.as_ref()), (LicenceClass::ShareAlike, "CC BY-SA 4.0"));
    assert!(source.credit.contains("British Crown copyright") && source.modified);
    world.assert_no_strays();
}

/// Greenwich was dry, so rain, snow and fog are checked where they were.
#[tokio::test]
async fn a_wet_summit_gets_its_own_rain_and_snow() {
    let (world, _bucket) = world_at(NOW);
    load_everything(&world, "all").await;
    let ben_nevis = Cell::containing(LatLon { lat: 56.7969, lon: -5.0036 });
    let got = forecast_at(&world, ben_nevis).await.unwrap();
    assert_eq!(got.site.id, BEN_NEVIS_SITE);
    let wanted = |file, level: f64| {
        let values = at_site(BEN_NEVIS_SITE, file);
        values.iter().find(|(l, _)| (l - level).abs() <= level * 1e-4).unwrap().1
    };
    let hour = &got.hours[0];
    let curve = hour.rain.as_ref().unwrap().curve();
    assert_eq!(curve.len(), 8);
    for (mm, p) in curve {
        close(*p, wanted("rain_chance.nc", f64::from(*mm) / 1000.0), 1e-4);
    }
    // 0.2 mm is two thirds of the way from 0.1 to 0.25.
    let two_tenths = (wanted("rain_chance.nc", 0.0001) + 2.0 * wanted("rain_chance.nc", 0.00025)) / 3.0;
    assert!((hour.rain_chance().unwrap().get() - two_tenths).abs() < 1e-4);
    assert!((hour.snow.unwrap().get() - wanted("snow.nc", 0.0001)).abs() < 1e-4);
    assert_eq!(hour.lightning.unwrap().get(), 0.0);
    assert!(wanted("humidity.nc", 90.0) > 1.0);
    assert_eq!(hour.humidity.unwrap().p90, 1.0);
}

#[tokio::test]
async fn a_period_is_filed_under_its_start() {
    let (world, bucket) = world_at(NOW);
    // The files valid at 14:00 cover the time up to then, or are about that moment.
    let two = t("20261225T1400Z");
    bucket.trouble(|url| url.contains("/20261225T1400Z-B").then(|| Ok(reply(404, ""))));
    for job in listed(&world, "all").await {
        // The windows of 6 hours and more end later.
        let _ = run(&world, job).await;
    }
    let got = forecast(&world).await.unwrap();
    let lacking = |has: fn(&Hour) -> bool| -> Vec<UnixTime> {
        got.hours.iter().filter(|h| !has(h)).map(|h| h.at).collect()
    };
    let periods: [fn(&Hour) -> bool; 4] =
        [|h| h.rain.is_some(), |h| h.gust_ms.is_some(), |h| h.snow.is_some(), |h| h.lightning.is_some()];
    for has in periods {
        assert_eq!(lacking(has), [two.plus(-HOUR)]);
    }
    let moments: [fn(&Hour) -> bool; 10] = [
        |h| h.temp_c.is_some(),
        |h| h.feels_c.is_some(),
        |h| h.wind_ms.is_some(),
        |h| h.wind_from_deg.is_some(),
        |h| h.humidity.is_some(),
        |h| h.cloud.is_some(),
        |h| h.low_cloud.is_some(),
        |h| h.visibility_m.is_some(),
        |h| h.pressure_hpa.is_some(),
        |h| h.uv.is_some(),
    ];
    for has in moments {
        assert_eq!(lacking(has), [two]);
    }
    let three_hours = |to| got.windows.iter().filter(|w| w.odds.period_h == 3 && w.window.to == to).count();
    assert_eq!((three_hours(two), three_hours(two.plus(HOUR))), (0, 1));
    assert!(got.missing.contains(&Input::Rain), "one gap in the first day is worth saying");
}

/// MUST FIX 1: 113 failures out of 119 used to replace a complete object with six hours.
#[tokio::test]
async fn an_outage_never_replaces_a_better_forecast() {
    let (world, bucket) = world_at("20261225T0745Z");
    load_essentials(&world).await;
    world.set_now(t(NOW));
    let job = load_of(&listed(&world, "all").await, ESSENTIAL[0]);
    let kept: Vec<String> =
        files(&job)[..6].iter().map(|(valid, _)| format!("/{}-B", valid.stamp())).collect();
    let up = kept.clone();
    bucket.trouble(move |url| {
        (!url.contains("list-type") && !up.iter().any(|k| url.contains(k))).then_some(Err(Fault::Timeout))
    });
    let error = run(&world, job.clone()).await.unwrap_err();
    assert_eq!(error, Error::upstream("met-office-spot", Fault::Timeout), "so that the queue tries again");

    let got = forecast(&world).await.unwrap();
    // The old object reached 07:00 + 119 h, which is 117 hours from now.
    assert_eq!(got.hours.iter().filter(|h| h.temp_c.is_some()).count(), 117);
    assert_eq!(got.issued_at, files(&job)[..6].iter().map(|f| f.1).max().unwrap());
    assert!(got.oldest_at < t("20261225T0800Z"));

    // The next attempt asks only for what is still missing.
    bucket.trouble(|_| None);
    let before = downloads(&world).len();
    run(&world, job.clone()).await.unwrap();
    // One more than the rest, to see whether the list of sites has changed.
    assert_eq!(downloads(&world).len() - before, files(&job).len() - 6 + 1);
    assert_eq!(forecast(&world).await.unwrap().hours.len(), 120);
}

/// MUST FIX 2: a look-back of 3 hours found 2 of 120 UV files, and nobody noticed.
#[tokio::test]
async fn eight_hours_of_lists_are_enough_all_day() {
    for hour in 0..11 {
        // The cron asks at the start of the hour, when that hour's own files are not out yet.
        for minute in [2, 45] {
            let now = t("20261225T1000Z").plus(minute * MINUTE - hour * HOUR);
            let (world, bucket) = world_at(NOW);
            world.set_now(now);
            bucket.as_it_was_at(now);
            let jobs = listed(&world, "all").await;
            assert_eq!(jobs.len(), 18);
            assert_eq!(world.state().faults, [], "{}", now.stamp());
        }
    }
}

#[tokio::test]
async fn a_shortfall_is_reported_and_the_rest_is_loaded() {
    let (world, bucket) = world_at(NOW);
    // Only the last three hours of lists can be read as they are; older ones have lost everything.
    bucket.trouble(|url| {
        let old = ["T02", "T03", "T04", "T05", "T06", "T07"].iter().any(|h| url.contains(&format!("%2F{h}")));
        old.then(|| Ok(reply(200, "<ListBucketResult></ListBucketResult>")))
    });
    let jobs = listed(&world, "all").await;
    let faults = world.state().faults.clone();
    let uv = Error::upstream("met-office-spot", Fault::Incomplete("uv_index"));
    assert!(faults.contains(&("gb.spot.short", uv)), "{faults:?}");
    assert!(files(&load_of(&jobs, "uv_index")).len() < 10);
    assert_eq!(files(&load_of(&jobs, ESSENTIAL[0])).len(), 120);
}

#[tokio::test]
async fn unreadable_lists_are_tried_again() {
    let (world, bucket) = world_at(NOW);
    bucket.trouble(|url| url.contains("T1030Z").then_some(Err(Fault::Status(503))));
    let list = serde_json::json!({ "spot": { "list": "all" } });
    assert!(run(&world, list.clone()).await.is_err());
    assert!(!world.state().jobs.is_empty(), "what was found is loaded meanwhile");
    assert!(planned(&world).await.contains(&list), "not done yet");
    bucket.trouble(|_| None);
    run(&world, list.clone()).await.unwrap();
    assert!(!planned(&world).await.contains(&list));
}

/// MUST FIX 3 and 4: later files cover one hour in three, or stop.
#[tokio::test]
async fn no_parameter_reaches_past_120_hours() {
    let (world, _bucket) = world_at(NOW);
    for job in listed(&world, "all").await {
        let last = files(&job).last().unwrap().0;
        assert!(last <= t("20261225T1000Z").plus(120 * HOUR), "{}", job["spot"]["load"]["param"]);
    }
}

/// MUST FIX 6: a download that hangs held its job until the 15-minute limit.
#[tokio::test]
async fn every_request_has_a_time_limit() {
    let (world, _bucket) = world_at(NOW);
    load_essentials(&world).await;
    let state = world.state();
    assert!(state.requests.len() > 240);
    assert!(
        state.requests.iter().all(|r| i64::from(r.timeout_ms) <= MINUTE * 1000 && r.max_bytes <= 8 << 20)
    );
}

#[tokio::test]
async fn the_near_hours_are_refreshed_in_between() {
    let (world, _bucket) = world_at("20261225T0930Z");
    load_everything(&world, "all").await;
    let before = forecast(&world).await.unwrap();
    let near = serde_json::json!({ "spot": { "list": "near" } });
    world.set_now(t("20261225T0958Z"));
    assert!(!planned(&world).await.contains(&near), "the full refresh was this hour's");
    world.set_now(t(NOW));
    let plan = planned(&world).await;
    assert!(plan.contains(&near), "{plan:?}");
    assert!(!plan.contains(&serde_json::json!({ "spot": { "list": "all" } })), "that was at 09:30");

    let jobs = listed(&world, "near").await;
    let params: Vec<_> = jobs.iter().map(|j| j["spot"]["load"]["param"].as_str().unwrap()).collect();
    assert_eq!(params.len(), 13, "{params:?}");
    assert!(!params.contains(&"uv_index") && !params.contains(&"precipitation_accumulation-PT03H"));
    for job in jobs {
        assert!(files(&job).len() <= 18);
        run(&world, job).await.unwrap();
    }
    let after = forecast(&world).await.unwrap();
    assert!(after.issued_at > before.issued_at);
    assert_eq!((after.hours.len(), after.hours[0].at), (119, t("20261225T1000Z")), "none lost");
    assert_eq!(after.missing, []);
}

#[tokio::test]
async fn a_job_that_waited_leaves_out_the_hours_that_are_over() {
    let (world, _bucket) = world_at(NOW);
    let jobs = listed(&world, "all").await;
    world.advance(3 * HOUR);
    for param in ESSENTIAL {
        run(&world, load_of(&jobs, param)).await.unwrap();
    }
    let got = forecast(&world).await.unwrap();
    assert_eq!((got.hours.len(), got.hours[0].at), (117, t("20261225T1300Z")));
}

#[tokio::test]
async fn old_or_absent_forecasts_are_errors() {
    let (world, _bucket) = world_at(NOW);
    let nothing = Error::upstream("met-office-spot", Fault::Incomplete("nothing loaded yet"));
    assert_eq!(forecast(&world).await, Err(nothing));
    load_essentials(&world).await;
    let got = forecast(&world).await.unwrap();
    assert!(got.missing.contains(&Input::Uv) && !got.missing.contains(&Input::Temperature));

    world.set_now(t(NOW).plus(9 * HOUR));
    assert!(forecast(&world).await.is_ok());
    world.set_now(t("20261225T2300Z"));
    assert_eq!(forecast(&world).await, Err(too_old()));

    world.set_now(t(NOW));
    world.state().db_down = true;
    assert!(forecast(&world).await.is_err());
}

#[tokio::test]
async fn one_unreadable_parameter_does_not_take_the_rest_with_it() {
    let (world, _bucket) = world_at(NOW);
    load_essentials(&world).await;
    run(&world, load_of(&listed_again(&world).await, "uv_index")).await.unwrap();
    assert!(forecast(&world).await.unwrap().hours[0].uv.is_some());
    world.state().blobs.retain(|key, _| !key.contains("uv_index"));
    let got = forecast(&world).await.unwrap();
    assert_eq!(got.hours[0].uv, None);
    assert!(got.missing.contains(&Input::Uv));
    assert_eq!(world.state().faults.last().unwrap().0, "gb.spot.read");
}

/// The list job runs once per slot, so a second look has to wait for the next one.
async fn listed_again(world: &World) -> Vec<serde_json::Value> {
    world.state().db.states.remove("gb.spot.done.list-all");
    listed(world, "all").await
}

#[tokio::test]
async fn two_of_the_same_job_do_not_run_together() {
    let (world, _bucket) = world_at(NOW);
    let job = load_of(&listed(&world, "all").await, ESSENTIAL[0]);
    let ports = world.ports();
    let lease = "gb.spot.load.temperature_at_screen_level";
    assert!(ports.db.lease(lease, 60, t_now(&world)).await.unwrap());
    assert!(matches!(run(&world, job.clone()).await, Err(Error::Busy { .. })));
    assert!(downloads(&world).is_empty());
    ports.db.release(lease).await.unwrap();

    run(&world, job.clone()).await.unwrap();
    let (count, objects) = (downloads(&world).len(), world.state().blobs.clone());
    run(&world, job).await.unwrap();
    assert_eq!(downloads(&world).len(), count + 1, "only the look at the list of sites");
    assert_eq!(world.state().blobs, objects);
}

#[tokio::test]
async fn old_objects_go_once_nothing_reads_them() {
    let (world, _bucket) = world_at("20261225T0745Z");
    let count = |world: &World| {
        world.state().blobs.keys().filter(|k| k.starts_with("gb/spot/series/temperature")).count()
    };
    for (now, objects) in [("20261225T0745Z", 1), ("20261225T0845Z", 2), ("20261225T0945Z", 2)] {
        world.set_now(t(now));
        run(&world, load_of(&listed_again(&world).await, ESSENTIAL[0])).await.unwrap();
        // The one before stays for requests that are already under way.
        assert_eq!(count(&world), objects, "{now}");
    }
}

#[tokio::test]
async fn a_new_list_of_sites_replaces_the_old_only_when_complete() {
    let (world, bucket) = world_at("20261225T0745Z");
    load_essentials(&world).await;
    let sites = |world: &World| {
        world.state().blobs.keys().filter(|k| k.starts_with("gb/spot/sites/")).cloned().collect::<Vec<_>>()
    };
    let old = sites(&world);
    assert_eq!(old.len(), 1);

    // The full file has 8,667 sites instead of 28. It is only right for its own hour.
    world.set_now(t(NOW));
    let job = load_of(&listed(&world, "all").await, ESSENTIAL[0]);
    let full = fixture("spot/temperature_full.nc");
    bucket.trouble(move |url| {
        url.contains("B2026").then(|| {
            if url.contains("T1000Z-B") { Ok(reply(200, full.clone())) } else { Err(Fault::Network) }
        })
    });
    let error = run(&world, job).await.unwrap_err();
    assert_eq!(error, Error::upstream("met-office-spot", Fault::Incomplete("fewer hours than are stored")));
    assert_eq!(forecast(&world).await.unwrap().hours.len(), 117);
}

async fn tidy(world: &World) {
    world.state().db.states.remove("gb.spot.done.tidy");
    run(world, serde_json::json!({ "spot": "tidy" })).await.unwrap();
}

fn site_lists(world: &World) -> usize {
    world.state().blobs.keys().filter(|k| k.starts_with("gb/spot/sites/")).count()
}

/// The Met Office's own description says 7,213 sites in April 2026. In December there were 8,667.
#[tokio::test]
async fn a_new_list_of_sites_is_taken_over_one_parameter_at_a_time() {
    let (world, bucket) = world_at("20261225T0745Z");
    load_essentials(&world).await;
    bucket.rename_site(GREENWICH_SITE, "00399999");
    world.set_now(t(NOW));
    let jobs = listed(&world, "all").await;

    run(&world, load_of(&jobs, ESSENTIAL[1])).await.unwrap();
    tidy(&world).await;
    assert_eq!(site_lists(&world), 2, "both are in use");
    assert_eq!(forecast(&world).await, Err(too_old()), "rain has no such site any more");

    run(&world, load_of(&jobs, ESSENTIAL[0])).await.unwrap();
    tidy(&world).await;
    assert_eq!(site_lists(&world), 1);
    let got = forecast(&world).await.unwrap();
    assert_eq!((got.site.id.as_str(), got.hours.len()), ("00399999", 120));
    spread(got.hours[0].temp_c, "temperature.nc", |k| k - 273.15, 0.011);
}

#[tokio::test]
async fn a_lost_list_of_sites_comes_back_with_the_next_refresh() {
    let (world, _bucket) = world_at("20261225T0745Z");
    load_essentials(&world).await;
    world.state().blobs.retain(|key, _| !key.starts_with("gb/spot/sites/"));
    assert!(forecast(&world).await.is_err());
    world.set_now(t(NOW));
    load_essentials(&world).await;
    assert_eq!(forecast(&world).await.unwrap().hours.len(), 120);
}
