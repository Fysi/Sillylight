//! Copying England's scan: one square at a time, politely, and never mistaking "not here" for "nothing there".

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "helpers outside #[test] functions, which clippy.toml does not exempt"
)]

mod common;

use common::{AGENCY, GREENWICH, GROUND, STORE, Scans, english, zip};
use sl_core::{Error, ExactPin, Fault, Region, Result, Scan, scan::StandingOn};

const SURFACE_URL: &str =
    "https://environment.data.gov.uk/tiles/collections/survey/lidar_composite_first_return_dsm/2022/1/TQ3575";
const GROUND_URL: &str =
    "https://environment.data.gov.uk/tiles/collections/survey/lidar_composite_dtm/2022/1/TQ3575";
/// Both recorded from the Agency on 25 December 2026. The second came for NY2520, a square that it has.
const NOT_FOUND: &str =
    r#"{"message":"No data available for tile 'TV9000'","statusCode":404,"code":"not_found"}"#;
const CANNOT_GET: &str = "<!DOCTYPE html>\n\
                          <html lang=\"en\">\n\
                          <head>\n\
                          <meta charset=\"utf-8\">\n\
                          <title>Error</title>\n\
                          </head>\n\
                          <body>\n\
                          <pre>Cannot GET /tiles/collections/survey/lidar_composite_dtm/2022/1/NY2520</pre>\n\
                          </body>\n\
                          </html>\n";

fn greenwich_tif() -> Vec<u8> {
    english(535_000.0, 175_000.0, GREENWICH, |_, _| GROUND)
}

fn greenwich_zip() -> Vec<u8> {
    zip(&[("TQ37ne.tfw", b"1.0"), ("TQ37ne.tif", &greenwich_tif()), ("TQ37ne.tif.xml", b"<x/>")])
}

fn preparing<T>(secs: u32) -> Result<Scan<T>> {
    Ok(Scan::Preparing { retry_after_secs: secs })
}

fn pin() -> ExactPin {
    GREENWICH.pin(0.0, 0.0)
}

impl Scans {
    fn downloads(&self) -> usize {
        self.world.state().requests.iter().filter(|r| r.url.starts_with(AGENCY)).count()
    }

    fn stored(&self) -> Vec<String> {
        self.world.state().blobs.keys().cloned().collect()
    }
}

#[tokio::test]
async fn a_new_square_is_copied_once_and_then_read_from_our_own_bucket() {
    let scans = Scans::none();
    scans.world.serve(AGENCY, 200, greenwich_zip());
    // Two people, and one who keeps asking.
    assert_eq!(scans.check(&pin()).await, preparing(60));
    assert_eq!(scans.check(&GREENWICH.pin(150.0, -100.0)).await, preparing(60));
    assert_eq!(scans.check(&pin()).await, preparing(60));
    assert_eq!(scans.world.state().jobs.len(), 2, "one for the surface and one for the ground");
    assert_eq!(scans.downloads(), 0, "a request never waits for the Agency");

    assert_eq!(scans.run_jobs().await, [Ok(()), Ok(())]);
    let urls: Vec<String> = scans.world.state().requests.iter().map(|r| r.url.clone()).collect();
    assert_eq!(urls, [SURFACE_URL, GROUND_URL]);
    let keys = ["ground.tif", "surface.tif"].map(|file| format!("{STORE}TQ3575/{file}"));
    assert_eq!(scans.stored(), keys);
    assert_eq!(scans.world.state().blobs[&keys[0]], greenwich_tif());

    assert_eq!(scans.check(&pin()).await, Ok(Scan::Ready(())));
    let patch = scans.build(&pin()).await;
    assert!(patch.points[0].sky_view > 0.999 && patch.coverage == 1.0);
    assert_eq!(scans.downloads(), 2);
}

/// The queue may deliver a job twice.
#[tokio::test]
async fn the_same_job_twice_downloads_once() {
    let scans = Scans::none();
    scans.world.serve(AGENCY, 200, greenwich_zip());
    let _ = scans.check(&pin()).await;
    let jobs = scans.world.state().jobs.clone();
    scans.world.state().jobs.extend(jobs);
    assert_eq!(scans.run_jobs().await, [Ok(()), Ok(()), Ok(()), Ok(())]);
    assert_eq!(scans.downloads(), 2);
}

#[tokio::test]
async fn one_download_at_a_time_whoever_asks() {
    let scans = Scans::none();
    scans.world.serve(AGENCY, 200, greenwich_zip());
    let _ = scans.check(&pin()).await;
    let jobs = scans.world.state().jobs.clone();
    let ports = scans.ports();
    let now = ports.clock.now();
    assert!(ports.db.lease("gb/lidar/download", 600, now).await.unwrap());
    // The queue tries again after the delay in the error.
    let busy = Err(Error::Busy { retry_after_secs: 30 });
    assert_eq!(scans.run_jobs().await, [busy.clone(), busy]);
    assert_eq!(scans.downloads(), 0);
    ports.db.release("gb/lidar/download").await.unwrap();
    scans.world.state().jobs = jobs;
    assert_eq!(scans.run_jobs().await, [Ok(()), Ok(())]);
}

/// A job that finds another one downloading comes back every half minute. That must not use up the pace, or an hour
/// of waiting would stop all downloads.
#[tokio::test]
async fn waiting_for_another_download_costs_nothing() {
    let scans = Scans::none();
    scans.world.serve(AGENCY, 200, greenwich_zip());
    let _ = scans.check(&pin()).await;
    let jobs = scans.world.state().jobs.clone();
    let ports = scans.ports();
    let now = ports.clock.now();
    assert!(ports.db.lease("gb/lidar/download", 60, now).await.unwrap());
    for _ in 0..100 {
        scans.world.state().jobs = jobs.clone();
        assert_eq!(scans.run_jobs().await[0], Err(Error::Busy { retry_after_secs: 30 }));
    }
    ports.db.release("gb/lidar/download").await.unwrap();
    scans.world.state().jobs = jobs;
    assert_eq!(scans.run_jobs().await, [Ok(()), Ok(())]);
}

/// The Agency's own "no data" is believed, for a month.
#[tokio::test]
async fn a_square_the_agency_does_not_have_is_confirmed_empty() {
    let scans = Scans::none();
    scans.world.serve(AGENCY, 404, NOT_FOUND);
    let _ = scans.check(&pin()).await;
    assert_eq!(scans.run_jobs().await, [Ok(()), Ok(())]);
    let build = scans.maker().build(&scans.ports(), &pin(), StandingOn::Ground).await;
    assert_eq!(build, Ok(Scan::NotCovered));
    assert!(scans.world.state().jobs.is_empty());
    scans.world.advance(31 * 86_400);
    assert_eq!(scans.check(&pin()).await, preparing(60));
}

/// A bare 404 means nothing: the Agency's proxy sends web pages with that status for squares that it has.
#[tokio::test]
async fn a_404_web_page_is_a_failure_and_not_an_empty_square() {
    let scans = Scans::none();
    scans.world.serve(AGENCY, 404, CANNOT_GET);
    let _ = scans.check(&pin()).await;
    assert_eq!(scans.run_jobs().await, [Ok(()), Ok(())]);
    assert_eq!(scans.world.state().faults.len(), 2);
    // Not open sky, not "nobody has flown here": wait and try again.
    assert_eq!(scans.check(&pin()).await, Ok(Scan::Busy { retry_after_secs: 60 }));
    assert!(scans.world.state().jobs.is_empty(), "nothing is asked for before its time");

    scans.world.serve(AGENCY, 200, greenwich_zip());
    scans.world.advance(60);
    assert_eq!(scans.check(&pin()).await, preparing(60));
    assert_eq!(scans.run_jobs().await, [Ok(()), Ok(())]);
    assert_eq!(scans.check(&pin()).await, Ok(Scan::Ready(())));
}

/// One of three downloads stopped at 50.7 of 66.3 MB.
#[tokio::test]
async fn a_download_that_stops_early_leaves_nothing_behind_and_waits_longer_each_time() {
    let scans = Scans::none();
    let whole = greenwich_zip();
    scans.world.serve(AGENCY, 200, whole[..whole.len() * 3 / 4].to_vec());
    for wait in [60, 240, 960, 3840, 15_360, 21_600, 21_600] {
        assert_eq!(scans.check(&pin()).await, preparing(60));
        assert_eq!(scans.run_jobs().await, [Ok(()), Ok(())]);
        assert_eq!(scans.stored(), Vec::<String>::new());
        assert_eq!(scans.check(&pin()).await, Ok(Scan::Busy { retry_after_secs: wait }));
        scans.world.advance(i64::from(wait));
    }
    let faults = scans.world.state().faults.clone();
    let cut = Error::upstream("Environment Agency", Fault::Incomplete("download"));
    assert_eq!(faults[0], ("gb.lidar.copy", cut));
}

/// Taken at its word, the wrong file would read as open sky wherever it does not reach.
#[tokio::test]
async fn a_file_for_another_square_is_not_kept() {
    let scans = Scans::none();
    let next_door = english(535_000.0, 180_000.0, common::SEAM, |_, _| GROUND);
    scans.world.serve(AGENCY, 200, zip(&[("TQ38se.tif", &next_door)]));
    let _ = scans.check(&pin()).await;
    assert_eq!(scans.run_jobs().await, [Ok(()), Ok(())]);
    assert_eq!(scans.stored(), Vec::<String>::new());
    assert_eq!(scans.check(&pin()).await, Ok(Scan::Busy { retry_after_secs: 60 }));
}

#[tokio::test]
async fn too_many_requests_stops_all_downloads_for_a_while() {
    let scans = Scans::none();
    scans.world.serve(AGENCY, 429, "slow down");
    let _ = scans.check(&pin()).await;
    let ended = scans.run_jobs().await;
    assert_eq!(ended, [Ok(()), Err(Error::RateLimited { retry_after_secs: 900 })]);
    assert_eq!(scans.downloads(), 1);
}

/// The Agency allows a crawler ten requests a minute.
#[tokio::test]
async fn downloads_keep_to_the_agencys_pace() {
    let scans = Scans::none();
    scans.world.serve(AGENCY, 404, NOT_FOUND);
    // Seven squares, by landmarks: Greenwich, Manchester Town Hall, Truro, Dover, Keswick, Chester and Lincoln.
    for (lat, lon) in [
        (51.4778, -0.0014),
        (53.4793, -2.2447),
        (50.2641, -5.0510),
        (51.1295, 1.3214),
        (54.6031, -3.1384),
        (53.1917, -2.8907),
        (53.2344, -0.5361),
    ] {
        let _ = scans.check(&ExactPin::new(lat, lon).unwrap()).await;
    }
    let ended = scans.run_jobs().await;
    assert!(ended.len() >= 14, "{}", ended.len());
    assert_eq!(ended.iter().filter(|e| e.is_ok()).count(), 5);
    assert!(ended[5..].iter().all(|e| *e == Err(Error::RateLimited { retry_after_secs: 60 })), "{ended:?}");
    assert_eq!(scans.downloads(), 5);
}

#[tokio::test]
async fn new_squares_stop_for_the_day_at_the_cap() {
    let scans = Scans::none();
    let ports = scans.ports();
    let caps = sl_core::ports::Caps::daily(1e9);
    let now = ports.clock.now();
    ports.db.spend("gb.lidar.new-files", 99.0, caps, now).await.unwrap();
    // One file is left of a hundred, and Greenwich needs two. Noon to midnight is 12 hours.
    let refused = Error::OverBudget { what: "new squares of the laser scan", retry_after_secs: 12 * 3600 };
    assert_eq!(scans.check(&pin()).await, Err(refused.clone()));
    // Nobody is told to wait for a file that is not on its way.
    assert_eq!(scans.check(&pin()).await, Err(refused));
    assert_eq!(scans.world.state().jobs.len(), 1);
    scans.world.state().jobs.clear();
    scans.world.advance(12 * 3600);
    assert_eq!(scans.check(&pin()).await, preparing(60));
    // Both: the first one has been on its way for too long.
    assert_eq!(scans.world.state().jobs.len(), 2);
}

/// Our bucket can lose a file that its row still promises.
#[tokio::test]
async fn a_lost_copy_is_fetched_again() {
    let scans = Scans::greenwich(|_, _| 0.0);
    scans.world.state().blobs.remove(&format!("{STORE}TQ3575/surface.tif"));
    let build = scans.maker().build(&scans.ports(), &pin(), StandingOn::Ground).await;
    assert_eq!(build, preparing(30));
    assert_eq!(scans.world.state().jobs.len(), 1);
}

/// The squares used longest ago go first, a day's use counts as use, and stray files go.
#[tokio::test]
async fn tidying_keeps_the_bucket_under_its_size() {
    let scans = Scans::none();
    let square = |name: &str, used_days_ago: i64| {
        let mut state = scans.world.state();
        let row = (
            r#"{"stored":{"bytes":15000000000}}"#.to_owned(),
            sl_testkit::NOON.plus(-used_days_ago * 86_400),
        );
        state.db.states.insert(format!("{STORE}{name}"), row);
        state.blobs.insert(format!("{STORE}{name}.tif"), "tif".into());
    };
    square("SJ8095/surface", 9);
    square("TQ3575/surface", 5);
    square("TQ3575/ground", 5);
    square("NY2520/surface", 1);
    scans.world.state().blobs.insert(format!("{STORE}SW8040/surface.tif"), "no row".into());
    // Somebody uses Greenwich today.
    assert_eq!(scans.check(&pin()).await, Ok(Scan::Ready(())));

    let ports = scans.ports();
    let now = ports.clock.now();
    let planned = scans.gb.plan_jobs(&ports, now).await.unwrap();
    assert!(planned.contains(&serde_json::json!({"lidar": "tidy"})), "{planned:?}");
    scans.gb.run_job(&ports, serde_json::json!({"lidar": "tidy"}), now).await.unwrap();
    // 60 GB came down to the 40 GB limit: two squares of 15 GB, not the older two nor the stray.
    assert_eq!(scans.stored(), ["ground", "surface"].map(|m| format!("{STORE}TQ3575/{m}.tif")));
    let state = scans.world.state();
    let rows: Vec<&String> = state.db.states.keys().filter(|key| key.starts_with(STORE)).collect();
    assert_eq!(rows, ["ground", "surface"].map(|m| format!("{STORE}TQ3575/{m}")).each_ref());
}

/// A listing stops at 1,000 names. What was dropped to make room goes anyway.
#[tokio::test]
async fn tidying_removes_files_that_a_listing_does_not_reach() {
    let scans = Scans::none();
    let square = |name: &str, bytes: u64, used_days_ago: i64| {
        let mut state = scans.world.state();
        let used_at = sl_testkit::NOON.plus(-used_days_ago * 86_400);
        state
            .db
            .states
            .insert(format!("{STORE}{name}"), (format!(r#"{{"stored":{{"bytes":{bytes}}}}}"#), used_at));
        state.blobs.insert(format!("{STORE}{name}.tif"), "tif".into());
    };
    for i in 0..1000 {
        square(&format!("NY{i:04}/surface"), 30_000_000, 1);
    }
    square("TQ3575/surface", 15_000_000_000, 9);
    let tidy = serde_json::json!({"lidar": "tidy"});
    scans.gb.run_job(&scans.ports(), tidy, sl_testkit::NOON).await.unwrap();
    assert_eq!(scans.stored().len(), 1000);
    assert!(!scans.stored().contains(&format!("{STORE}TQ3575/surface.tif")));
}

/// A planned job may never run, so it is planned again until it has.
#[tokio::test]
async fn tidying_is_planned_until_it_is_done() {
    let scans = Scans::none();
    let ports = scans.ports();
    let tidy = serde_json::json!({"lidar": "tidy"});
    let day = 86_400;
    for (ran_at, asked_at, planned) in [
        (None, 0, true),
        (None, 300, true),
        (Some(300), 300, false),
        (None, day, false),
        (None, day + 300, true),
    ] {
        if let Some(at) = ran_at {
            scans.gb.run_job(&ports, tidy.clone(), sl_testkit::NOON.plus(at)).await.unwrap();
        }
        let jobs = scans.gb.plan_jobs(&ports, sl_testkit::NOON.plus(asked_at)).await.unwrap();
        assert_eq!(jobs.contains(&tidy), planned, "{asked_at} seconds after noon");
    }
}

/// A copy in progress has no row yet, so tidying waits for it.
#[tokio::test]
async fn tidying_never_runs_during_a_download() {
    let scans = Scans::none();
    let ports = scans.ports();
    let now = ports.clock.now();
    ports.db.lease("gb/lidar/download", 600, now).await.unwrap();
    let ended = scans.gb.run_job(&ports, serde_json::json!({"lidar": "tidy"}), now).await;
    assert_eq!(ended, Err(Error::Busy { retry_after_secs: 30 }));
}

#[tokio::test]
async fn our_own_storage_failing_is_an_error_and_not_open_sky() {
    let scans = Scans::greenwich(|_, _| 0.0);
    scans.world.state().blobs_down = true;
    let build = scans.maker().build(&scans.ports(), &pin(), StandingOn::Ground).await;
    assert_eq!(build, Err(Error::Storage("blobs")));
    scans.world.state().db_down = true;
    assert!(matches!(scans.check(&pin()).await, Err(Error::Storage(_))));
}
