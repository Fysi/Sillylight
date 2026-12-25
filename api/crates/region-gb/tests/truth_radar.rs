//! From the radar bucket to the rain around a place.

#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

mod spot_bucket;
mod truth_bucket;

use serde_json::json;
use sl_core::{Error, RadarLook, Region, UnixTime, time::MINUTE};
use sl_region_gb::Gb;
use sl_testkit::reply;
use truth_bucket::{Uk, cell, t};

async fn look(uk: &Uk, lat: f64, lon: f64) -> Option<RadarLook> {
    Gb::default().radar(&uk.world.ports(), cell(lat, lon), uk.now()).await.unwrap()
}

async fn fetch(uk: &Uk, at: UnixTime) -> Result<(), Error> {
    uk.set_clock(at);
    uk.run(json!({ "truth": "frame" })).await
}

fn wants_frame(jobs: &[serde_json::Value]) -> bool {
    jobs.contains(&json!({ "truth": "frame" }))
}

#[tokio::test]
async fn rain_near_a_place_has_a_distance_and_a_true_bearing() {
    let uk = Uk::new().await;
    fetch(&uk, t("20261225T0951Z")).await.unwrap();

    // Manchester Central Library. h5py for the rates, pyproj's Geod for distances and bearings.
    let radar = look(&uk, 53.48, -2.24).await.unwrap();
    assert_eq!(radar.at, t("20261225T0945Z"));
    assert!((radar.here_mm_h.unwrap() - 0.308_03).abs() < 1e-4);
    assert_eq!(radar.nearby.len(), 214);
    let nearest = [(0.468, 44.72, 0.308_0), (0.746, 153.52, 0.213_8)];
    let farthest = [(9.949, 309.35, 0.107_1), (9.950, 283.36, 0.180_4)];
    let got = [&radar.nearby[..2], &radar.nearby[212..]].concat();
    for (got, (km, bearing, mm_h)) in got.iter().zip([nearest, farthest].concat()) {
        assert!((got.distance_km - km).abs() < 0.01, "{got:?}");
        // Six metres of error in the grid position turn the nearest pixel by up to a degree.
        assert!((got.bearing_deg - bearing).abs() < 1.0, "{got:?}");
        assert!((got.mm_h - mm_h).abs() < 1e-3, "{got:?}");
    }
    assert_eq!(radar.sources[0].licence, "CC BY-SA 4.0");

    // At Land's End, 3.7 degrees west of the grid's own meridian, grid north is 2.8 degrees off.
    let radar = look(&uk, 50.07, -5.71).await.unwrap();
    assert_eq!(radar.nearby.len(), 59);
    let last = radar.nearby[58];
    assert!((last.distance_km - 7.919).abs() < 0.01 && (last.bearing_deg - 306.55).abs() < 0.1, "{last:?}");
}

#[tokio::test]
async fn dry_and_out_of_sight_are_not_the_same() {
    let uk = Uk::new().await;
    fetch(&uk, t("20261225T0951Z")).await.unwrap();
    // The Royal Observatory in Greenwich, and Lerwick Town Hall, where h5py finds the value for no data.
    let greenwich = look(&uk, 51.48, 0.0).await.unwrap();
    assert_eq!((greenwich.here_mm_h, greenwich.nearby.len()), (Some(0.0), 0));
    let lerwick = look(&uk, 60.15, -1.15).await.unwrap();
    assert_eq!((lerwick.here_mm_h, lerwick.nearby.len()), (None, 0));
}

#[tokio::test]
async fn an_old_frame_is_no_radar() {
    let uk = Uk::new().await;
    assert_eq!(look(&uk, 51.48, 0.0).await, None, "nothing stored yet");
    fetch(&uk, t("20261225T0951Z")).await.unwrap();
    uk.set_clock(t("20261225T1030Z"));
    assert!(look(&uk, 51.48, 0.0).await.is_some());
    uk.set_clock(t("20261225T1031Z"));
    assert_eq!(look(&uk, 51.48, 0.0).await, None);
}

#[tokio::test]
async fn a_frame_is_asked_for_until_it_comes_out() {
    let uk = Uk::new().await;
    // It comes out at 09:50:40.
    uk.set_clock(t("20261225T095005Z"));
    assert!(wants_frame(&uk.planned().await));
    let busy = Err(Error::Busy { retry_after_secs: 30 });
    assert_eq!(fetch(&uk, t("20261225T095005Z")).await, busy);
    assert_eq!(fetch(&uk, t("20261225T095035Z")).await, busy);
    assert_eq!(fetch(&uk, t("20261225T095135Z")).await, Ok(()));
    assert!(look(&uk, 51.48, 0.0).await.is_some());
    assert!(!wants_frame(&uk.planned().await));

    // Nobody asks for the same frame twice.
    uk.requests();
    assert_eq!(fetch(&uk, t("20261225T095200Z")).await, Ok(()));
    assert_eq!(uk.requests(), Vec::<String>::new());
    uk.set_clock(t("20261225T1000Z"));
    assert!(!wants_frame(&uk.planned().await), "the next one cannot be out yet");
    uk.set_clock(t("20261225T1005Z"));
    assert!(wants_frame(&uk.planned().await));
}

#[tokio::test]
async fn a_frame_that_never_comes_is_not_a_failed_job() {
    let uk = Uk::new().await;
    uk.no_radar.lock().unwrap().push(t("20261225T1000Z"));
    fetch(&uk, t("20261225T0951Z")).await.unwrap();
    assert!(fetch(&uk, t("20261225T1007Z")).await.is_err());
    // From now on only the planner asks, and it goes on asking.
    assert_eq!(fetch(&uk, t("20261225T1008Z")).await, Ok(()));
    assert!(wants_frame(&uk.planned().await));
    assert_eq!(look(&uk, 51.48, 0.0).await.unwrap().at, t("20261225T0945Z"));
}

#[tokio::test]
async fn a_damaged_frame_does_not_replace_a_good_one() {
    let uk = Uk::new().await;
    fetch(&uk, t("20261225T0951Z")).await.unwrap();
    uk.trouble(|_| Some(Ok(reply(200, "<html>sorry</html>"))));
    assert!(fetch(&uk, t("20261225T1006Z")).await.is_err());
    assert_eq!(look(&uk, 51.48, 0.0).await.unwrap().at, t("20261225T0945Z"));
}

#[tokio::test]
async fn an_old_frame_is_deleted() {
    let uk = Uk::new().await;
    let stored = |uk: &Uk| uk.world.state().blobs.contains_key("gb/truth/radar/newest");
    let start = t("20261225T0951Z");
    fetch(&uk, start).await.unwrap();
    for (later, there) in [(24 * 60, true), (24 * 60 + 1, false)] {
        uk.set_clock(start.plus(later * MINUTE));
        uk.run(json!({ "truth": "tidy" })).await.unwrap();
        assert_eq!(stored(&uk), there);
    }
}

/// All of 689 real frames say the time that is in their name.
#[tokio::test]
async fn a_frame_of_another_time_is_not_the_newest() {
    let uk = Uk::new().await;
    fetch(&uk, t("20261225T0951Z")).await.unwrap();
    // The recorded frame is that of 09:45, now under the name of 10:00.
    let old = spot_bucket::fixture("http/013.bin");
    uk.trouble(move |_| Some(Ok(reply(200, old.clone()))));
    assert!(fetch(&uk, t("20261225T1006Z")).await.is_err());
    assert!(wants_frame(&uk.planned().await));
}
