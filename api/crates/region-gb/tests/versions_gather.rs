//! From an hour somebody watches to 18 versions of it.
//!
//! The ensemble files are recorded: six runs for the hour before noon on Christmas Day 2026. For other hours their
//! times are changed.

#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use sl_core::{
    Between, Cell, Error, Fault, LatLon, LicenceClass, Region, Result, UnixTime, Versions, ports::HttpReply,
    time::HOUR,
};
use sl_region_gb::Gb;
use sl_testkit::{World, reply};
use std::sync::{Arc, Mutex};

/// Edinburgh Castle.
const CASTLE: LatLon = LatLon { lat: 55.9486, lon: -3.1999 };
/// The Royal Observatory in Greenwich.
const OBSERVATORY: LatLon = LatLon { lat: 51.4779, lon: -0.0015 };
const NOON: &str = "20261225T1200Z";

/// The members of the runs of 03:00 to 08:00 at the middle of the castle's cell, in the files' steps of 2^-17 m, as
/// h5py reads them where pyproj puts that point on the grid.
const AT_CASTLE: [[f32; 3]; 6] =
    [[0., 37., 0.], [4., 0., 3.], [0., 0., 11.], [105., 56., 1.], [10., 0., 0.], [0., 11., 0.]];

fn t(text: &str) -> UnixTime {
    UnixTime::parse(text).unwrap()
}

fn hours(from: &str, count: i64) -> Between {
    Between::new(t(from), t(from).plus(count * HOUR))
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/../metoffice/fixtures/ensemble/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

struct File {
    bytes: Vec<u8>,
    run: UnixTime,
}

/// The six recorded runs, 03:00 to 08:00.
fn recorded() -> Vec<File> {
    let index: Vec<serde_json::Value> = serde_json::from_slice(&fixture("index.json")).unwrap();
    let file = |entry: &serde_json::Value| File {
        bytes: miniz_oxide::inflate::decompress_to_vec_zlib(&fixture(entry["file"].as_str().unwrap()))
            .unwrap(),
        run: UnixTime(entry["run"].as_i64().unwrap()),
    };
    index.iter().map(file).collect()
}

/// Which recorded file stands for a run and hour. It differs from hour to hour, so that rows cannot be mixed up
/// unnoticed. At noon it is the real one.
fn stand_in(run: UnixTime, valid: UnixTime) -> usize {
    (run.since(t("20261225T0300Z")) / HOUR + valid.since(t(NOON)) / HOUR).rem_euclid(6) as usize
}

/// Each member's millimetres at the castle.
fn at_castle(run: UnixTime, valid: UnixTime) -> [Option<f32>; 3] {
    AT_CASTLE[stand_in(run, valid)].map(|steps| Some(steps * 1000.0 / 131_072.0))
}

fn retimed(file: &File, run: UnixTime, valid: UnixTime) -> Vec<u8> {
    let mut bytes = file.bytes.clone();
    let find = |t: UnixTime| -> Vec<_> {
        (0..file.bytes.len() - 7).filter(|i| file.bytes[*i..*i + 8] == t.0.to_le_bytes()).collect()
    };
    for (places, new) in [(find(t(NOON)), valid), (find(file.run), run)] {
        assert!((1..=2).contains(&places.len()));
        for at in places {
            bytes[at..at + 8].copy_from_slice(&new.0.to_le_bytes());
        }
    }
    bytes
}

type Trouble = Arc<Mutex<fn(&str) -> Option<Result<HttpReply, Fault>>>>;

/// The bucket, at 11:10 on Christmas Day: the newest run that is out for certain is the one of 08:00.
fn open() -> (World, Trouble) {
    let world = World::new();
    world.set_now(t("20261225T1110Z"));
    let (files, trouble) = (recorded(), Trouble::new(Mutex::new(|_| None)));
    let ask = Arc::clone(&trouble);
    world.on("https://met-office-uk-ensemble-model-data.", move |request| {
        if let Some(answer) = ask.lock().unwrap()(&request.url) {
            return answer;
        }
        // uk-ensemble/2026/12/25/T0800Z/20261225T1200Z-PT0004H00M-precipitation_accumulation-PT01H.nc
        let parts: Vec<_> = request.url.split_once(".com/").unwrap().1.split('/').collect();
        let run = t(&[parts[1], parts[2], parts[3], parts[4]].concat());
        let valid = t(parts[5].split('-').next().unwrap());
        Ok(reply(200, retimed(&files[stand_in(run, valid)], run, valid)))
    });
    (world, trouble)
}

fn now(world: &World) -> UnixTime {
    UnixTime(world.state().now_ms / 1000)
}

async fn gather(world: &World, place: LatLon, window: Between) -> usize {
    Gb::default().gather_versions(&world.ports(), Cell::containing(place), window, now(world)).await.unwrap();
    world.state().jobs.len()
}

/// Runs what is in the queue, and leaves it empty.
async fn work(world: &World) -> Vec<Result<()>> {
    let jobs = std::mem::take(&mut world.state().jobs);
    let mut out = Vec::new();
    for job in jobs {
        let sl_core::Job::Region { region, job } = job else { panic!("{job:?}") };
        assert_eq!(region, "gb");
        out.push(Gb::default().run_job(&world.ports(), job, now(world)).await);
    }
    out
}

async fn versions(world: &World, place: LatLon, window: Between) -> Option<Versions> {
    Gb::default().versions(&world.ports(), Cell::containing(place), window, now(world)).await.unwrap()
}

fn requests(world: &World) -> usize {
    world.state().requests.len()
}

#[tokio::test]
async fn six_runs_make_eighteen_versions() {
    let (world, _) = open();
    let window = hours("20261225T1100Z", 1);
    assert_eq!(versions(&world, CASTLE, window).await, None);
    assert_eq!(gather(&world, CASTLE, window).await, 1);
    assert_eq!(work(&world).await, [Ok(())]);

    let got = versions(&world, CASTLE, window).await.unwrap();
    assert_eq!((got.covers, got.step_h, got.issued_at), (window, 1, t("20261225T0800Z")));
    let newest_first = (0..6).flat_map(|back| at_castle(t("20261225T0800Z").plus(-back * HOUR), t(NOON)));
    assert_eq!(got.members, newest_first.map(|mm| vec![mm]).collect::<Vec<_>>());
    let [source] = &got.sources[..] else { panic!("one source") };
    assert_eq!(source.class, LicenceClass::ShareAlike);
    assert!(source.credit.contains("British Crown copyright") && source.modified);
    world.assert_no_strays();
}

#[tokio::test]
async fn a_member_is_one_story_through_all_hours() {
    let (world, _) = open();
    let window = hours("20261226T0900Z", 4);
    assert_eq!(gather(&world, CASTLE, window).await, 4);
    assert!(work(&world).await.iter().all(Result::is_ok));
    let got = versions(&world, CASTLE, window).await.unwrap();
    assert_eq!(got.members.len(), 18);
    for (i, member) in got.members.iter().enumerate() {
        let run = t("20261225T0800Z").plus(-(i as i64 / 3) * HOUR);
        for (h, mm) in member.iter().enumerate() {
            let valid = window.from.plus((h as i64 + 1) * HOUR);
            assert_eq!(*mm, at_castle(run, valid)[i % 3], "member {i}, hour {h}");
        }
    }
}

#[tokio::test]
async fn everybody_who_waits_for_an_hour_gets_it_from_the_same_files() {
    let (world, _) = open();
    let window = hours("20261225T1100Z", 1);
    gather(&world, CASTLE, window).await;
    gather(&world, OBSERVATORY, window).await;
    assert!(work(&world).await.iter().all(Result::is_ok));
    assert_eq!(requests(&world), 6);
    let wet = |v: Versions| v.members.iter().filter(|m| m[0].unwrap() > 0.0).count();
    assert_eq!(wet(versions(&world, CASTLE, window).await.unwrap()), 9);
    assert_eq!(wet(versions(&world, OBSERVATORY, window).await.unwrap()), 1);
}

/// The forecast itself comes through the same queue. Somebody who asks for one new place after another would keep it
/// waiting for hours: a job per hour and place, each of seconds.
#[tokio::test]
async fn an_hour_waits_in_the_queue_once_however_many_places_want_it() {
    let (world, _) = open();
    let window = hours("20261226T0000Z", 24);
    let place = |n: i32| LatLon { lat: OBSERVATORY.lat + 0.01 * f64::from(n), lon: OBSERVATORY.lon };
    for n in 0..20 {
        assert_eq!(gather(&world, place(n), window).await, 24, "place {n}");
    }
    assert!(work(&world).await.iter().all(Result::is_ok));
    for n in 0..20 {
        assert!(versions(&world, place(n), window).await.is_some(), "place {n}");
    }

    // Whoever comes after that is not forgotten, and neither is somebody whose message never reached the queue.
    world.state().queue_down = true;
    let (gb, ports) = (Gb::default(), world.ports());
    let lost = gb.gather_versions(&ports, Cell::containing(CASTLE), window, now(&world)).await;
    assert_eq!(lost, Err(Error::Storage("queue")));
    world.state().queue_down = false;
    assert_eq!(gather(&world, CASTLE, window).await, 24);
}

#[tokio::test]
async fn only_new_runs_are_fetched() {
    let (world, _) = open();
    let window = hours("20261226T0900Z", 3);
    assert_eq!(gather(&world, CASTLE, window).await, 3);
    work(&world).await;
    assert_eq!(requests(&world), 18);
    assert_eq!(gather(&world, CASTLE, window).await, 0, "everything is there");

    world.advance(HOUR);
    assert_eq!(gather(&world, CASTLE, window).await, 3);
    let stale = versions(&world, CASTLE, window).await.unwrap();
    assert_eq!(stale.issued_at, t("20261225T0800Z"), "the older set answers until the new one is complete");
    work(&world).await;
    assert_eq!(requests(&world), 21);
    let fresh = versions(&world, CASTLE, window).await.unwrap();
    assert_eq!((fresh.issued_at, fresh.members.len()), (t("20261225T0900Z"), 18));
}

/// Half a day without looks, and then an outage: three new runs do not go with three that have the same members.
#[tokio::test]
async fn an_older_complete_set_answers_while_a_newer_one_is_in_pieces() {
    let (world, trouble) = open();
    let window = hours("20261226T1100Z", 1);
    gather(&world, CASTLE, window).await;
    work(&world).await;
    let before = versions(&world, CASTLE, window).await.unwrap();
    assert_eq!(before.issued_at, t("20261225T0800Z"));

    world.advance(14 * HOUR);
    *trouble.lock().unwrap() = |url| url.contains("/T1900Z/").then_some(Err(Fault::Timeout));
    gather(&world, CASTLE, window).await;
    assert!(work(&world).await[0].is_err());
    assert_eq!(requests(&world), 6 + 4, "the runs of 22:00, 21:00 and 20:00 came");
    assert_eq!(versions(&world, CASTLE, window).await, Some(before));
}

#[tokio::test]
async fn two_jobs_for_the_same_hour_do_not_run_together() {
    let (world, _) = open();
    gather(&world, CASTLE, hours("20261225T1100Z", 1)).await;
    let ports = world.ports();
    let lease = "gb.versions.hour.20261225T1200Z";
    assert!(ports.db.lease(lease, 60, now(&world)).await.unwrap());
    assert_eq!(work(&world).await, [Err(Error::Busy { retry_after_secs: 60 })]);
    assert_eq!(requests(&world), 0);
}

/// Its versions must not change any more, and runs that start later do not have its first hours.
#[tokio::test]
async fn a_window_under_way_keeps_the_runs_from_before() {
    let (world, _) = open();
    let window = hours("20261225T0600Z", 6);
    gather(&world, CASTLE, window).await;
    assert!(work(&world).await.iter().all(Result::is_ok));
    assert_eq!(versions(&world, CASTLE, window).await.unwrap().issued_at, t("20261225T0600Z"));
}

#[tokio::test]
async fn a_failed_download_is_tried_again_and_the_rest_is_kept() {
    let (world, trouble) = open();
    let window = hours("20261225T1100Z", 1);
    gather(&world, CASTLE, window).await;
    let queued = world.state().jobs.clone();
    *trouble.lock().unwrap() = |url| url.contains("/T0500Z/").then_some(Err(Fault::Timeout));
    assert_eq!(work(&world).await, [Err(Error::upstream("met-office-ensemble", Fault::Timeout))]);
    assert_eq!(versions(&world, CASTLE, window).await, None, "three runs are not enough");

    *trouble.lock().unwrap() = |_| None;
    let before = requests(&world);
    world.state().jobs = queued;
    assert_eq!(work(&world).await, [Ok(())]);
    assert_eq!(requests(&world) - before, 3);
    assert_eq!(versions(&world, CASTLE, window).await.unwrap().members.len(), 18);
}

#[tokio::test]
async fn a_run_that_never_came_out_is_replaced_by_an_older_one() {
    let (world, trouble) = open();
    let window = hours("20261225T1100Z", 1);
    gather(&world, CASTLE, window).await;
    *trouble.lock().unwrap() = |url| url.contains("/T0500Z/").then(|| Ok(reply(404, "")));
    assert_eq!(work(&world).await, [Ok(())]);
    let got = versions(&world, CASTLE, window).await.unwrap();
    assert_eq!(got.members.len(), 18);
    assert_eq!(got.members[15..].concat(), at_castle(t("20261225T0200Z"), t(NOON)));

    // Nothing at all in half a day is a fault, and never an answer.
    let (world, trouble) = open();
    *trouble.lock().unwrap() = |_| Some(Ok(reply(404, "")));
    gather(&world, CASTLE, window).await;
    let error = Error::upstream("met-office-ensemble", Fault::Incomplete("ensemble runs"));
    assert_eq!(work(&world).await, [Err(error)]);
    assert_eq!(requests(&world), 12);
    assert_eq!(versions(&world, CASTLE, window).await, None);
}

#[tokio::test]
async fn a_window_beyond_the_ensemble_is_left_alone() {
    let (world, _) = open();
    // The oldest of the six runs starts at 03:00 and has 126 hours.
    let last = hours("20261230T0800Z", 1);
    assert_eq!(gather(&world, CASTLE, last).await, 1);
    assert_eq!(work(&world).await, [Ok(())]);
    assert_eq!(gather(&world, CASTLE, hours("20261230T0900Z", 1)).await, 0);
    assert_eq!(versions(&world, CASTLE, hours("20261230T0900Z", 1)).await, None);
}

#[tokio::test]
async fn hours_that_are_over_are_deleted() {
    let (world, _) = open();
    gather(&world, CASTLE, hours("20261225T1100Z", 1)).await;
    gather(&world, CASTLE, hours("20261228T1100Z", 1)).await;
    work(&world).await;
    let stored = |world: &World| {
        let state = world.state();
        let rows = state.db.states.keys().filter(|k| k.starts_with("gb.versions.watch.")).count();
        (state.blobs.keys().filter(|k| k.starts_with("gb/versions/")).count(), rows)
    };
    assert_eq!(stored(&world), (2, 2));
    world.advance(26 * HOUR);
    gather(&world, CASTLE, hours("20261228T1100Z", 1)).await;
    let tidy = serde_json::json!({ "spot": "tidy" });
    world.advance(24 * HOUR);
    Gb::default().run_job(&world.ports(), tidy, now(&world)).await.unwrap();
    assert_eq!(stored(&world), (1, 1));
}
