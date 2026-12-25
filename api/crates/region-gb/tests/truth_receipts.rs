//! From the recorded forecasts, stations and radar to the receipts of a place and the score of the region.
//!
//! The recorded forecast is for 25 December 2026. The stations are those of the 24th, moved by a day. What was said
//! comes from h5py: the chance of 0.2 mm lies two thirds of the way from that of 0.1 to that of 0.25 mm, and that of
//! 0.5 mm is published. What fell comes from adding up the station files, and the radar frame, in Python.

#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

mod spot_bucket;
mod truth_bucket;

use sl_core::{
    Bucket, Check, LatLon, RainEvent, Receipts, Region, Truth, UnixTime,
    time::{DAY, HOUR, MINUTE},
};
use sl_region_gb::Gb;
use sl_testkit::reply;
use truth_bucket::{DAY_ZERO, EVENING_BEFORE, Uk, cell, t};

const EDINBURGH: (f64, f64) = (55.95, -3.19);
const ST_JAMES: (f64, f64) = (51.50, -0.13);
const MANCHESTER: (f64, f64) = (53.48, -2.25);
const GREENWICH: (f64, f64) = (51.48, 0.0);
const CARDIGAN: (f64, f64) = (52.0, -4.7);
const EDINBURGH_SAID: f64 = 0.565_10;
const EDINBURGH_GAUGE: &str = "edinburgh_royal_botanic_garden_no_2";

/// The window ends at 20:00. This is when it is first scored, and when it is closed.
const FIRST: &str = "20261225T2200Z";
const CLOSED: &str = "20261226T2000Z";

async fn receipts(uk: &Uk, (lat, lon): (f64, f64)) -> Option<Receipts> {
    Gb::default().receipts(&uk.world.ports(), cell(lat, lon), uk.now()).await.unwrap()
}

/// The receipt for [`DAY_ZERO`].
async fn check(uk: &Uk, place: (f64, f64)) -> Check {
    let receipts = receipts(uk, place).await.unwrap();
    receipts.here.into_iter().find(|check| check.date == DAY_ZERO).unwrap()
}

fn gauge(check: &Check) -> (&str, f32) {
    match check.truth.as_ref().unwrap() {
        Truth::Gauge { name, distance_km } => (name, *distance_km),
        Truth::Radar => panic!("measured by radar"),
    }
}

/// The forecast archived in time, the recorded stations a day later, and radar.
async fn uk_with_radar() -> Uk {
    let uk = Uk::with_forecast(EVENING_BEFORE).await;
    uk.record(1);
    uk
}

/// Only the first radar frame of the window exists. Unpacking all 48 takes seconds in a debug build.
async fn uk() -> Uk {
    let uk = uk_with_radar().await;
    uk.no_radar.lock().unwrap().extend((1..48).map(|n| t("20261225T0800Z").plus(n * 15 * MINUTE)));
    uk
}

/// Leaves the wettest place in the recorded frame to the radar.
fn without_the_gauge_in_cardigan(uk: &Uk) {
    uk.files.lock().unwrap().retain(|file| !file.key.contains("whitechurch"));
}

/// How many gauges counted, and how many missed too much.
fn gauges(uk: &Uk) -> (i64, i64) {
    let state = uk.world.state();
    let (_, numbers) = state.events.iter().rfind(|(name, _)| *name == "gb.truth.score").unwrap();
    let number = |wanted| numbers.iter().find(|(name, _)| *name == wanted).unwrap().1;
    (number("gauges"), number("gauges_undecided"))
}

/// Takes the last `minutes` lines out of the file for an hour.
fn drop_minutes(uk: &Uk, start: &str, minutes: usize) -> Vec<String> {
    let mut dropped = Vec::new();
    uk.change(EDINBURGH_GAUGE, start, |file| dropped = file.lines.split_off(file.lines.len() - minutes));
    dropped
}

#[tokio::test]
async fn a_day_is_scored_at_real_places() {
    let uk = uk().await;
    assert_eq!(receipts(&uk, EDINBURGH).await, None, "nothing stored");
    assert_eq!(uk.catch_up(t(FIRST)).await, []);

    let edinburgh = check(&uk, EDINBURGH).await;
    assert_eq!((edinburgh.window.from, edinburgh.window.to), (t("20261225T0800Z"), t("20261225T2000Z")));
    assert_eq!(edinburgh.event, RainEvent::over(12));
    assert!((edinburgh.said.get() - EDINBURGH_SAID).abs() < 2e-4, "{:?}", edinburgh.said);
    // 0.2 mm between 11 and 12 and 0.2 mm between 14 and 15.
    assert_eq!((edinburgh.happened, edinburgh.pending, edinburgh.replayed), (Some(true), false, false));
    let (name, km) = gauge(&edinburgh);
    assert_eq!(name, "Edinburgh Royal Botanic Garden No 2");
    assert!((km - 2.55).abs() < 0.01, "{km}");
    assert!((t("20261224T0900Z")..t("20261224T1800Z")).contains(&edinburgh.issued_at));

    let london = check(&uk, ST_JAMES).await;
    assert!((london.said.get() - 0.050_13).abs() < 2e-4, "{:?}", london.said);
    assert_eq!((london.happened, gauge(&london).0), (Some(false), "London St Jamess Park"));
}

/// The forecast site that stands for a place can be kilometres from it, on the other side from the gauge.
#[tokio::test]
async fn a_gauge_is_as_far_away_as_it_is_from_whoever_asks() {
    let uk = uk().await;
    uk.catch_up(t(FIRST)).await;
    // The same site in Edinburgh stands for this place in the hills to the south. Great circles worked out in Python.
    let hills = check(&uk, (55.90, -3.19)).await;
    assert_eq!(hills.said, check(&uk, EDINBURGH).await.said);
    let (name, km) = gauge(&hills);
    assert_eq!(name, "Edinburgh Royal Botanic Garden No 2");
    assert!((km - 7.88).abs() < 0.01, "{km}");
}

#[tokio::test]
async fn the_nearest_of_two_gauges_speaks() {
    let uk = uk().await;
    // 4.8 km east of the site, and dry. The botanic garden is 2.4 km away, and was wet.
    for h in 0..12 {
        uk.add_hour("another", LatLon { lat: 55.95, lon: -3.11 }, t("20261225T0800Z").plus(h * HOUR), 8.0);
    }
    uk.catch_up(t(FIRST)).await;
    let edinburgh = check(&uk, EDINBURGH).await;
    assert_eq!(gauge(&edinburgh).0, "Edinburgh Royal Botanic Garden No 2");
    assert_eq!((edinburgh.happened, gauges(&uk)), (Some(true), (5, 0)));
}

#[tokio::test]
async fn one_tip_of_the_gauge_is_rain_and_none_is_not() {
    let both = ["202612251100", "202612251400"];
    for (without, rained) in [(&both[..1], true), (&both[..], false)] {
        let uk = uk().await;
        for start in without {
            uk.change(EDINBURGH_GAUGE, start, |file| {
                let tip = file.lines.iter_mut().find(|line| line.contains("|0.2|")).unwrap();
                *tip = tip.replacen("|0.2|", "|0.0|", 1);
            });
        }
        uk.catch_up(t(FIRST)).await;
        assert_eq!(check(&uk, EDINBURGH).await.happened, Some(rained));
    }
}

#[tokio::test]
async fn where_there_is_no_gauge_the_radar_judges_half_a_millimetre() {
    let uk = uk_with_radar().await;
    without_the_gauge_in_cardigan(&uk);
    uk.catch_up(t(FIRST)).await;
    // The recorded frame repeated over 12 hours is 1.74 mm at the first, 0.58 mm at the second and nothing at the third.
    for (place, said, happened) in
        [(CARDIGAN, 0.239_26, Some(true)), (MANCHESTER, 0.660_16, None), (GREENWICH, 0.005_86, Some(false))]
    {
        let check = check(&uk, place).await;
        assert_eq!((check.happened, &check.truth, check.pending), (happened, &Some(Truth::Radar), false));
        assert_eq!(check.event, RainEvent { min_mm_e2: 50, period_h: 12 }, "a gauge judges 0.2 mm");
        assert!((check.said.get() - said).abs() < 2e-4, "{:?} is not the chance of 0.5 mm", check.said);
    }
    // Usk has a gauge, 5.12 km away, and it stayed dry.
    assert_eq!(check(&uk, (51.74, -2.98)).await.truth, Some(Truth::Radar));
    // A forecast site that no British radar can see.
    let far = check(&uk, (51.58, 5.06)).await;
    assert_eq!((far.happened, far.truth, far.pending), (None, None, false));
}

#[tokio::test]
async fn frames_that_came_out_late_count_at_the_next_look() {
    // Half of the 48 frames are out at first, which makes 0.87 mm in Cardigan.
    let uk = uk_with_radar().await;
    without_the_gauge_in_cardigan(&uk);
    uk.no_radar.lock().unwrap().extend((24..48).map(|n| t("20261225T0800Z").plus(n * 15 * MINUTE)));
    uk.catch_up(t(FIRST)).await;
    assert_eq!(check(&uk, CARDIGAN).await.happened, None);
    let greenwich = check(&uk, GREENWICH).await;
    assert_eq!(
        (greenwich.happened, greenwich.pending),
        (None, false),
        "it can have rained in the other half"
    );
    uk.no_radar.lock().unwrap().clear();
    uk.catch_up(t("20261226T0500Z")).await;
    assert_eq!(check(&uk, CARDIGAN).await.happened, Some(true));
    assert_eq!(check(&uk, GREENWICH).await.happened, Some(false));

    let late_frame = |url: &String| url.contains("radar/2026/12/25/202612251500");
    assert!(uk.requests().iter().any(late_frame));
    uk.catch_up(t(CLOSED)).await;
    assert!(!uk.requests().iter().any(late_frame), "a complete day is not downloaded again");
}

/// It could have been the one with the rain in it.
#[tokio::test]
async fn a_day_with_a_frame_that_nobody_can_read_was_not_dry() {
    let uk = uk_with_radar().await;
    uk.trouble(|url| url.contains("/202612251500_").then(|| Ok(reply(200, "not a frame"))));
    uk.catch_up(t(FIRST)).await;
    assert_eq!(check(&uk, GREENWICH).await.happened, None);
}

#[tokio::test]
async fn the_region_is_scored_on_gauges_alone() {
    let uk = uk().await;
    // On the summit of Ben Nevis, where we said 0.99805. It stays dry.
    for h in 0..12 {
        uk.add_hour("summit", LatLon { lat: 56.80, lon: -5.00 }, t("20261225T0800Z").plus(h * HOUR), 1.0);
    }
    uk.catch_up(t(FIRST)).await;
    let region = receipts(&uk, GREENWICH).await.unwrap().region;
    let [day] = &region[..] else { panic!("{region:?}") };
    assert_eq!((day.date.as_str(), day.replayed, day.event), (DAY_ZERO, false, RainEvent::over(12)));
    // St James's Park 0.05013 dry, Leeming 0.34277 dry, Whitechurch 0.36491 wet, Edinburgh 0.56510 wet. Usk is too far
    // from any site here, and Aonach Mor has no gauge.
    let mut want = [Bucket::default(); 10];
    want[0] = Bucket { said: 1, happened: 0, sum: 0.050_13 };
    want[3] = Bucket { said: 2, happened: 1, sum: 0.707_68 };
    want[5] = Bucket { said: 1, happened: 1, sum: 0.565_10 };
    want[9] = Bucket { said: 1, happened: 0, sum: 0.998_05 };
    for (got, want) in day.buckets.iter().zip(want) {
        assert_eq!((got.said, got.happened), (want.said, want.happened));
        assert!((got.sum - want.sum).abs() < 3e-4, "{got:?}");
    }
    assert!((day.squared_error - 1.708_58).abs() < 1e-3, "{}", day.squared_error);
    assert_eq!(gauges(&uk), (5, 0));
}

/// The scores of a day are read, changed and written back, so two jobs at once would lose one of them.
#[tokio::test]
async fn a_day_is_scored_by_one_job_at_a_time() {
    let uk = uk().await;
    let ports = uk.world.ports();
    assert!(ports.db.lease("gb.truth.score", 3 * 3600, t(FIRST)).await.unwrap());
    uk.catch_up(t(FIRST)).await;
    assert_eq!(receipts(&uk, EDINBURGH).await, None);
    ports.db.release("gb.truth.score").await.unwrap();
    uk.catch_up(t(FIRST)).await;
    assert_eq!(check(&uk, EDINBURGH).await.happened, Some(true));
}

#[tokio::test]
async fn stations_abroad_are_not_part_of_the_region() {
    let uk = uk().await;
    // Beside the forecast site in the Netherlands, where it stays dry.
    for h in 0..12 {
        uk.add_hour("abroad", LatLon { lat: 51.58, lon: 5.06 }, t("20261225T0800Z").plus(h * HOUR), 8.0);
    }
    uk.catch_up(t(FIRST)).await;
    assert_eq!(gauges(&uk), (4, 0));
}

/// Edinburgh was wet that day. An hour with too few minutes leaves the day undecided all the same.
#[tokio::test]
async fn a_gauge_that_missed_minutes_decides_nothing() {
    for (missing, decided) in [(5, true), (6, false)] {
        let uk = uk().await;
        drop_minutes(&uk, "202612251700", missing); // It was dry between 17 and 18.
        uk.catch_up(t(FIRST)).await;
        let edinburgh = check(&uk, EDINBURGH).await;
        assert_eq!(edinburgh.happened.is_some(), decided, "{missing} minutes missing");
        assert_eq!((edinburgh.truth.is_some(), edinburgh.pending), (decided, !decided));
        assert_eq!(gauges(&uk), if decided { (4, 0) } else { (3, 1) });
    }
}

#[tokio::test]
async fn late_minutes_settle_a_day() {
    let uk = uk().await;
    let late = drop_minutes(&uk, "202612251700", 20);
    uk.catch_up(t(FIRST)).await;
    assert!(check(&uk, EDINBURGH).await.pending);

    // They come out at 23:30, inside the folder that was there all along.
    let mut file =
        uk.files.lock().unwrap().iter().find(|file| file.key.contains(EDINBURGH_GAUGE)).unwrap().clone();
    let folder = "202612251859_202612251700_202612251759";
    file.key = format!("{folder}/{EDINBURGH_GAUGE}_automatic_weather_station_late.csv");
    file.published = t("20261225T2330Z");
    file.lines.truncate(1);
    file.lines.extend(late);
    uk.files.lock().unwrap().push(file);

    uk.requests();
    uk.catch_up(t("20261226T0500Z")).await;
    let edinburgh = check(&uk, EDINBURGH).await;
    assert_eq!((edinburgh.happened, edinburgh.pending), (Some(true), false));
    assert_eq!(gauges(&uk), (4, 0));
    // Only the station with something new was downloaded again: both of its files.
    let read = uk.requests();
    let again = |hour: &str| read.iter().filter(|url| url.ends_with(".csv") && url.contains(hour)).count();
    assert_eq!((again("_202612251700_"), again("_202612251600_")), (2, 0));
}

/// A station that sent nothing all day is late if it was there the day before. The radar must not speak for it yet.
#[tokio::test]
async fn a_station_that_is_silent_all_day_is_waited_for() {
    let uk = uk().await;
    uk.record(0);
    for file in uk.files.lock().unwrap().iter_mut() {
        if file.key.contains(EDINBURGH_GAUGE) && file.key.contains("_20261225") {
            file.published = t("20261226T0300Z");
        }
    }
    uk.catch_up(t("20261225T0500Z")).await;
    uk.catch_up(t(FIRST)).await;
    let edinburgh = check(&uk, EDINBURGH).await;
    assert_eq!((edinburgh.happened, edinburgh.truth, edinburgh.pending), (None, None, true));
    assert_eq!(gauges(&uk), (3, 1));

    // The last hour is read for the last time at 19:00.
    uk.catch_up(t("20261226T1900Z")).await;
    uk.catch_up(t(CLOSED)).await;
    let edinburgh = check(&uk, EDINBURGH).await;
    assert_eq!(edinburgh.happened, Some(true));
    assert_eq!(gauge(&edinburgh).0, "Edinburgh Royal Botanic Garden No 2");
    assert_eq!(gauges(&uk), (4, 0));
}

#[tokio::test]
async fn a_day_waits_for_an_hour_that_is_not_out_yet() {
    let uk = uk().await;
    // The hour from 19:00 comes out at 22:30 instead of 21:00.
    uk.delay("202612251900", t("20261225T2230Z"));
    uk.catch_up(t(FIRST)).await;
    let edinburgh = check(&uk, EDINBURGH).await;
    assert_eq!((edinburgh.happened, edinburgh.pending), (None, true));
    // The region's score has to wait. A place without a gauge does not.
    assert_eq!(receipts(&uk, EDINBURGH).await.unwrap().region, []);
    assert_eq!(check(&uk, MANCHESTER).await.truth, Some(Truth::Radar));
    uk.catch_up(t("20261225T2300Z")).await;
    assert_eq!(check(&uk, EDINBURGH).await.happened, Some(true));
}

#[tokio::test]
async fn waiting_ends_after_a_day() {
    let uk = uk().await;
    drop_minutes(&uk, "202612251700", 20);
    uk.catch_up(t(FIRST)).await;
    uk.set_clock(t(CLOSED).plus(-1));
    assert!(check(&uk, EDINBURGH).await.pending);
    // Even if the job that closes the day has not run.
    uk.set_clock(t(CLOSED));
    let edinburgh = check(&uk, EDINBURGH).await;
    assert_eq!((edinburgh.happened, edinburgh.pending, edinburgh.truth), (None, false, None));

    // Then the radar speaks for the place. It saw nothing there, but most of its frames are missing.
    uk.catch_up(t(CLOSED)).await;
    let edinburgh = check(&uk, EDINBURGH).await;
    assert_eq!((edinburgh.happened, edinburgh.pending), (None, false));
    assert_eq!(edinburgh.truth, Some(Truth::Radar));
    assert_eq!(gauges(&uk), (3, 1));
}

#[tokio::test]
async fn a_forecast_put_together_afterwards_is_a_replay() {
    for (archived_at, replayed) in [("20261225T0800Z", false), ("20261225T0801Z", true)] {
        let uk = uk().await;
        uk.world.state().blobs.retain(|key, _| !key.starts_with("gb/spot-archive/"));
        uk.world.state().db.states.remove("gb.spot.done.archive");
        uk.set_clock(t(archived_at));
        uk.run(serde_json::json!({ "spot": "archive" })).await.unwrap();
        uk.catch_up(t(FIRST)).await;
        let receipts = receipts(&uk, EDINBURGH).await.unwrap();
        assert_eq!((receipts.here[0].replayed, receipts.region[0].replayed), (replayed, replayed));
    }
}

#[tokio::test]
async fn a_new_installation_catches_up_with_the_newest_first() {
    let uk = uk().await;
    uk.set_clock(t("20261227T1010Z"));
    let hours = |jobs: &[serde_json::Value]| -> Vec<UnixTime> {
        let start = |job: &serde_json::Value| Some(UnixTime(job["truth"]["hour"]["start"].as_i64()?));
        jobs.iter().filter_map(start).collect()
    };
    let planned = hours(&uk.planned().await);
    // The hour from 9 to 10 comes out at 11.
    let newest: Vec<_> = (0..12).map(|h| t("20261227T0800Z").plus(-h * 3600)).collect();
    assert_eq!(planned, newest);

    uk.catch_up(t("20261227T1010Z")).await;
    let edinburgh = check(&uk, EDINBURGH).await;
    assert_eq!((edinburgh.happened, edinburgh.replayed), (Some(true), false));
    // Nothing but the forecasts that are not archived is asked for again, an hour later.
    assert_eq!(uk.planned().await, Vec::<serde_json::Value>::new());

    // It looked at every day of the last fortnight that is over.
    let tried: Vec<_> = kept(&uk)
        .into_iter()
        .filter_map(|key| key.strip_prefix("gb.truth.day.").map(str::to_owned))
        .collect();
    assert_eq!(tried, (13..=26).map(|day| format!("2026-12-{day}")).collect::<Vec<_>>());
}

/// `/healthz` watches this row. Reading older hours again, or finding nothing, must not make it look younger.
#[tokio::test]
async fn the_newest_station_hour_is_noted() {
    let uk = uk().await;
    let watched = "gb.truth.stations";
    assert!(Gb::default().vitals().iter().any(|vital| vital.state_key == watched));
    let newest = async || uk.world.ports().db.state(watched).await.unwrap().map(|row| row.updated_at);
    let hour = |start| serde_json::json!({ "truth": { "hour": { "start": t(start).0 } } });
    uk.set_clock(t("20261225T1302Z"));
    uk.run(hour("20261225T1100Z")).await.unwrap();
    assert_eq!(newest().await, Some(t("20261225T1200Z")));
    uk.run(hour("20261225T1000Z")).await.unwrap();
    assert_eq!(newest().await, Some(t("20261225T1200Z")), "an older hour");

    uk.delay("202612251200", t("20261225T1700Z"));
    uk.set_clock(t("20261225T1402Z"));
    uk.run(hour("20261225T1200Z")).await.unwrap();
    assert_eq!(newest().await, Some(t("20261225T1200Z")), "an hour that is not out");
    uk.set_clock(t("20261225T1702Z"));
    uk.run(hour("20261225T1200Z")).await.unwrap();
    assert_eq!(newest().await, Some(t("20261225T1300Z")));
}

#[tokio::test]
async fn a_failed_download_loses_nothing_and_is_tried_again() {
    let uk = uk().await;
    uk.set_clock(t("20261225T1302Z"));
    let hour = serde_json::json!({ "truth": { "hour": { "start": t("20261225T1100Z").0 } } });
    uk.trouble(|url| url.contains("/leeming_").then_some(Err(sl_core::Fault::Timeout)));
    assert!(uk.run(hour.clone()).await.is_err());
    assert!(uk.planned().await.contains(&hour));

    uk.trouble(|_| None);
    uk.requests();
    assert_eq!(uk.run(hour.clone()).await, Ok(()));
    let read: Vec<_> = uk.requests().into_iter().filter(|url| url.ends_with(".csv")).collect();
    assert!(matches!(&read[..], [url] if url.contains("/leeming_")), "{read:?}");
    assert!(!uk.planned().await.contains(&hour));
}

#[tokio::test]
async fn a_file_that_makes_no_sense_stops_only_its_own_station() {
    let uk = uk().await;
    uk.change(EDINBURGH_GAUGE, "202612251700", |file| file.lines[30] = "sorry".to_owned());
    assert_eq!(uk.catch_up(t(FIRST)).await, []);
    assert_eq!(gauges(&uk), (3, 1));
    let faults = &uk.world.state().faults;
    assert!(faults.iter().all(|(what, _)| *what == "gb.truth.station") && !faults.is_empty(), "{faults:?}");
}

#[tokio::test]
async fn receipts_show_two_weeks_here_and_ninety_days_of_the_region() {
    let uk = uk().await;
    uk.catch_up(t(CLOSED)).await;
    let count = |receipts: Option<Receipts>| receipts.map(|r| (r.here.len(), r.region.len()));
    let day = t("20261225T1200Z");
    for (days, want) in [(14, Some((1, 1))), (15, Some((0, 1))), (90, Some((0, 1))), (91, None)] {
        uk.set_clock(day.plus(days * DAY));
        assert_eq!(count(receipts(&uk, EDINBURGH).await), want, "after {days} days");
    }
}

#[tokio::test]
async fn a_new_score_replaces_the_old_one_and_drops_days_past_their_date() {
    let uk = uk().await;
    uk.catch_up(t(FIRST)).await;
    // Edinburgh's site is 00351351.
    let key = "gb/truth/receipts/51";
    let read = || -> serde_json::Map<String, serde_json::Value> {
        serde_json::from_slice(&uk.world.state().blobs[key]).unwrap()
    };
    let mut days = read();
    let day = days[DAY_ZERO].clone();
    // On 26 December two weeks go back to the 12th.
    days.extend(["2026-12-11", "2026-12-12"].map(|date| (date.to_owned(), day.clone())));
    uk.world.state().blobs.insert(key.to_owned(), serde_json::to_vec(&days).unwrap().into());
    uk.catch_up(t("20261226T0500Z")).await;
    assert_eq!(read().keys().collect::<Vec<_>>(), ["2026-12-12", DAY_ZERO]);
}

/// Without any stations the region has no score, and the radar's receipts are still worth keeping.
#[tokio::test]
async fn receipts_from_radar_alone_are_kept() {
    let uk = Uk::with_forecast(EVENING_BEFORE).await;
    uk.catch_up(t("20261226T2000Z")).await;
    assert_eq!(check(&uk, GREENWICH).await.happened, Some(false));
    tidy(&uk).await;
    assert_eq!(check(&uk, GREENWICH).await.happened, Some(false));
}

/// Everything this part writes, apart from what it notes about its own last run.
fn kept(uk: &Uk) -> Vec<String> {
    let state = uk.world.state();
    let blobs = state.blobs.keys().filter(|key| key.starts_with("gb/truth/"));
    let rows = state
        .db
        .states
        .keys()
        .filter(|key| key.starts_with("gb.truth.day") || key.starts_with("gb.truth.hour"));
    blobs.chain(rows).cloned().collect()
}

async fn tidy(uk: &Uk) {
    uk.run(serde_json::json!({ "truth": "tidy" })).await.unwrap();
}

#[tokio::test]
async fn the_planner_asks_for_a_tidy_once_a_day() {
    let uk = uk().await;
    let wanted = serde_json::json!({ "truth": "tidy" });
    assert!(uk.planned().await.contains(&wanted));
    let start = uk.now();
    tidy(&uk).await;
    for (later, due) in [(0, false), (DAY - 1, false), (DAY, true)] {
        uk.set_clock(start.plus(later));
        assert_eq!(uk.planned().await.contains(&wanted), due, "after {later} seconds");
    }
}

#[tokio::test]
async fn everything_stored_is_deleted_in_the_end() {
    let uk = uk().await;
    uk.catch_up(t(CLOSED)).await;
    assert!(kept(&uk).iter().any(|key| key.starts_with("gb/truth/receipts/")));
    uk.set_clock(t(CLOSED).plus(13 * DAY));
    let before = kept(&uk).iter().filter(|key| key.starts_with("gb/truth/receipts/")).count();
    tidy(&uk).await;
    assert_eq!(kept(&uk).iter().filter(|key| key.starts_with("gb/truth/receipts/")).count(), before);

    uk.set_clock(t(CLOSED).plus(17 * DAY));
    tidy(&uk).await;
    let left = kept(&uk);
    assert!(
        left.iter().all(|key| key.starts_with("gb.truth.day.") || key.starts_with("gb/truth/frost/")),
        "{left:?}"
    );
    uk.set_clock(t(CLOSED).plus(400 * DAY));
    tidy(&uk).await;
    assert_eq!(kept(&uk), Vec::<String>::new());
}

/// Otherwise the planner names it every five minutes, and never an older one.
#[tokio::test]
async fn a_day_that_cannot_be_scored_does_not_hold_up_the_others() {
    let uk = uk_with_radar().await;
    uk.trouble(|url| url.contains("radar").then(|| Ok(reply(503, ""))));
    uk.catch_up(t(CLOSED)).await;
    let scores = |jobs: Vec<serde_json::Value>| -> Vec<_> {
        jobs.iter().filter_map(|job| job["truth"]["score"]["date"].as_str().map(str::to_owned)).collect()
    };
    let named = scores(uk.planned().await);
    assert!(!named.contains(&DAY_ZERO.to_owned()), "{named:?} again at once");

    uk.trouble(|_| None);
    assert_eq!(uk.catch_up(t(CLOSED).plus(HOUR)).await, []);
    assert_eq!(check(&uk, EDINBURGH).await.happened, Some(true));
}

/// One picture under 48 names would make 12 dry hours out of a dry moment.
#[tokio::test]
async fn a_frame_of_another_time_says_nothing_about_a_day() {
    let uk = uk_with_radar().await;
    let old = spot_bucket::fixture("http/013.bin");
    uk.trouble(move |url| url.contains("radar").then(|| Ok(reply(200, old.clone()))));
    uk.catch_up(t(FIRST)).await;
    assert_eq!(check(&uk, GREENWICH).await.happened, None);
}

/// The row of a day holds its score, and must not be used to say that a later look failed.
#[tokio::test]
async fn a_day_keeps_its_score_when_a_later_look_fails() {
    let uk = uk().await;
    uk.catch_up(t(FIRST)).await;
    let scored = receipts(&uk, EDINBURGH).await.unwrap().region;
    assert_eq!(scored.len(), 1);

    uk.trouble(|url| url.contains("radar").then(|| Ok(reply(503, ""))));
    assert_ne!(uk.catch_up(t("20261226T0500Z")).await, []);
    assert_eq!(receipts(&uk, EDINBURGH).await.unwrap().region, scored);

    // The queue tries the same job again within the hour, and then it counts.
    uk.trouble(|_| None);
    uk.no_radar.lock().unwrap().clear();
    let job = serde_json::json!({ "truth": { "score": { "date": DAY_ZERO } } });
    assert_eq!(uk.run(job).await, Ok(()));
    assert_eq!(check(&uk, GREENWICH).await.happened, Some(false));
}
