//! Whether it has frozen since the summer. The readings are made up; the sites and their heights are the real 8,667.

#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

mod spot_bucket;
mod truth_bucket;

use sl_core::{
    LatLon, Region, UnixTime,
    time::{DAY, HOUR, MINUTE},
};
use sl_metoffice::spot::SpotFile;
use sl_region_gb::Gb;
use truth_bucket::{Uk, cell, t};

/// The weather station at Leeming. Its own forecast site is 0.44 km away and 32 m high.
const LEEMING: (f64, f64) = (54.30, -1.53);
/// The summit has a site 1,344 m high. The one in Glen Nevis is 44 m high and 4.3 km from it.
const BEN_NEVIS: (f64, f64) = (56.80, -5.00);
const GLEN_NEVIS: (f64, f64) = (56.81, -5.07);

const FIRST_NOON: &str = "20260701T1200Z";

async fn uk() -> Uk {
    let uk = Uk::new().await;
    let whole = spot_bucket::fixture("spot/temperature_full.nc");
    let sites = SpotFile::parse(&whole, &mut Vec::new()).unwrap().sites().unwrap();
    let mut state = uk.world.state();
    let stored = state.blobs.iter_mut().find(|(key, _)| key.starts_with("gb/spot/sites/")).unwrap();
    *stored.1 = sites.to_bytes().into();
    drop(state);
    uk
}

async fn frost_seen(uk: &Uk, (lat, lon): (f64, f64)) -> Option<bool> {
    let record = Gb::default().frost(&uk.world.ports(), cell(lat, lon), uk.now()).await.unwrap()?;
    assert_eq!(record.sources[0].licence, "CC BY-SA 4.0", "whoever says so wants credit");
    Some(record.seen)
}

/// One station's readings from one noon to the next, then the jobs of that afternoon. `hours` is how many of the 24
/// were measured.
async fn night(uk: &Uk, station: &str, (lat, lon): (f64, f64), end: UnixTime, hours: i64, celsius: f32) {
    for h in 0..hours {
        let start = end.plus((h - 24) * HOUR);
        uk.add_hour(station, LatLon { lat, lon }, start, celsius);
    }
    uk.catch_up(end.plus(65 * MINUTE)).await;
}

fn noon(nights: i64) -> UnixTime {
    t(FIRST_NOON).plus(nights * DAY)
}

#[tokio::test]
async fn the_first_frost_ends_a_season_without_one() {
    let uk = uk().await;
    uk.set_clock(noon(0));
    assert_eq!(frost_seen(&uk, LEEMING).await, None);
    for n in 1..=4 {
        // Exactly 0 is not below 0.
        night(&uk, "leeming", LEEMING, noon(n), 24, 0.0).await;
        assert_eq!(frost_seen(&uk, LEEMING).await, Some(false), "after {n} nights");
    }
    night(&uk, "leeming", LEEMING, noon(5), 24, -0.1).await;
    assert_eq!(frost_seen(&uk, LEEMING).await, Some(true));
    night(&uk, "leeming", LEEMING, noon(6), 24, 9.0).await;
    assert_eq!(frost_seen(&uk, LEEMING).await, Some(true), "once is enough");
}

#[tokio::test]
async fn nobody_says_not_yet_who_has_not_been_watching() {
    for (missed, want) in [(3, Some(false)), (4, None)] {
        let uk = uk().await;
        for n in missed + 1..=missed + 3 {
            night(&uk, "leeming", LEEMING, noon(n), 24, 8.0).await;
        }
        assert_eq!(frost_seen(&uk, LEEMING).await, want, "{missed} nights missed");
    }
}

#[tokio::test]
async fn a_night_counts_when_nearly_all_of_it_was_measured() {
    for (hours, want) in [(22, Some(false)), (21, None)] {
        let uk = uk().await;
        for n in 1..=4 {
            night(&uk, "leeming", LEEMING, noon(n), hours, 8.0).await;
        }
        assert_eq!(frost_seen(&uk, LEEMING).await, want, "{hours} hours a night");
    }
}

/// The queue delivers some jobs twice.
#[tokio::test]
async fn a_night_that_is_added_again_still_counts_once() {
    let uk = uk().await;
    night(&uk, "leeming", LEEMING, noon(1), 24, 8.0).await;
    for _ in 0..4 {
        uk.run(serde_json::json!({ "truth": { "frost": { "end": noon(1).0 } } })).await.unwrap();
    }
    uk.set_clock(noon(5));
    assert_eq!(frost_seen(&uk, LEEMING).await, None, "four of the five nights were missed");
}

#[tokio::test]
async fn a_service_that_starts_in_winter_knows_only_the_frosts_it_sees() {
    let uk = uk().await;
    let end = t("20261225T1200Z");
    night(&uk, "leeming", LEEMING, end, 24, 3.0).await;
    assert_eq!(frost_seen(&uk, LEEMING).await, None);
    night(&uk, "leeming", LEEMING, end.plus(DAY), 24, -3.0).await;
    assert_eq!(frost_seen(&uk, LEEMING).await, Some(true));

    // The next season starts at noon on 1 July.
    uk.set_clock(t("20270701T1159Z"));
    assert_eq!(frost_seen(&uk, LEEMING).await, Some(true));
    uk.set_clock(t("20270701T1200Z"));
    assert_eq!(frost_seen(&uk, LEEMING).await, None);
}

#[tokio::test]
async fn a_summit_does_not_speak_for_the_glen() {
    let uk = uk().await;
    night(&uk, "summit", BEN_NEVIS, noon(1), 24, -5.0).await;
    assert_eq!(frost_seen(&uk, BEN_NEVIS).await, Some(true));
    assert_eq!(frost_seen(&uk, GLEN_NEVIS).await, None);
    // Nor does Leeming for Northallerton, at the same height but 8 km away.
    night(&uk, "leeming", LEEMING, noon(2), 24, -5.0).await;
    assert_eq!(frost_seen(&uk, LEEMING).await, Some(true));
    assert_eq!(frost_seen(&uk, (54.34, -1.43)).await, None);
}
