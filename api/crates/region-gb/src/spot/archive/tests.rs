//! The evening-before forecasts that the receipts are scored from.

#[path = "../../../tests/spot_bucket/mod.rs"]
mod spot_bucket;

use super::*;
use crate::Gb;
use sl_core::{Error, Region};
use sl_testkit::{World, reply};
use spot_bucket::{Bucket, GREENWICH_SITE, NOW, at_greenwich};

fn t(text: &str) -> UnixTime {
    UnixTime::parse(text).unwrap()
}

fn world_at(now: &str) -> (World, Bucket) {
    let world = World::new();
    world.set_now(t(now));
    let bucket = Bucket::open(&world);
    (world, bucket)
}

async fn archive(world: &World, now: &str) -> Result<()> {
    world.set_now(t(now));
    Gb::default().run_job(&world.ports(), serde_json::json!({ "spot": "archive" }), t(now)).await
}

fn kept(world: &World) -> Vec<String> {
    let state = world.state();
    let keys = state.blobs.keys().filter_map(|k| k.strip_prefix("gb/spot-archive/"));
    keys.map(str::to_owned).collect()
}

#[tokio::test]
async fn an_evening_is_kept_as_it_was_known_at_six() {
    // The recorded listings hold one evening in full. The older ones cannot be kept, and that is reported.
    let (world, _bucket) = world_at(NOW);
    archive(&world, "20261224T2000Z").await.unwrap();
    assert_eq!(kept(&world), ["2026-12-25"]);
    let gone = Error::upstream("met-office-spot", Fault::Incomplete("no archived files"));
    assert_eq!(world.state().faults, vec![("gb.spot.archive", gone); 4]);

    let ports = world.ports();
    let got = archived(&ports, "2026-12-25").await.unwrap().unwrap();
    assert_eq!(got.made_at(), t("20261224T2000Z"));
    let site = SiteId::parse(GREENWICH_SITE).unwrap();
    let windows = got.windows(site);
    let starts: Vec<_> = windows.iter().map(|(_, w)| w.window.from.stamp()).collect();
    let wanted = ["20261225T0600Z", "20261225T0700Z", "20261225T0800Z", "20261225T0900Z", "20261225T1000Z"];
    assert_eq!(starts, wanted);
    for (issued, w) in &windows {
        assert_eq!(w.window.seconds(), 12 * HOUR);
        // From the recorded listing: the 12-hour files based at 18:15 and later came out after 18:00.
        assert!((t("20261224T0900Z")..t("20261224T1800Z")).contains(issued), "{}", issued.stamp());
        for (mm, p) in w.odds.curve() {
            let level = f64::from(*mm) / 1000.0;
            let file = at_greenwich("rain_12h.nc");
            let want = file.iter().find(|(l, _)| (l - level).abs() <= level * 1e-4).unwrap().1;
            assert!((f64::from(*p) - want).abs() < 1e-4);
        }
    }
    assert!(archived(&ports, "2026-12-24").await.unwrap().is_none());
}

/// Live and replayed evenings must be the same forecast, or the receipts compare two different things.
#[tokio::test]
async fn a_replay_the_next_day_gives_the_same_forecast() {
    let (live, _a) = world_at(NOW);
    let (late, _b) = world_at(NOW);
    archive(&live, "20261224T1801Z").await.unwrap();
    archive(&late, NOW).await.unwrap();
    let site = SiteId::parse(GREENWICH_SITE).unwrap();
    let (live, late) = (live.ports(), late.ports());
    let live = archived(&live, "2026-12-25").await.unwrap().unwrap();
    let late = archived(&late, "2026-12-25").await.unwrap().unwrap();
    assert_eq!(live.windows(site), late.windows(site));
    assert_eq!(live.windows(site).len(), 5);
    assert_ne!(live.made_at(), late.made_at());
}

/// All fifteen in one job made 1,098 requests.
#[tokio::test]
async fn a_long_gap_is_made_up_a_few_evenings_at_a_time() {
    let (world, _bucket) = world_at(NOW);
    let requests = |world: &World| world.state().requests.len();
    archive(&world, "20261224T2000Z").await.unwrap();
    assert!(requests(&world) < 250, "{}", requests(&world));
    let before = requests(&world);
    for day in 11..=24 {
        world.state().blobs.insert(format!("{FOLDER}2026-12-{day}"), Vec::new().into());
    }
    archive(&world, "20261224T2100Z").await.unwrap();
    assert_eq!(requests(&world), before, "nothing left to do");
}

/// A replay can see files that nobody could have read that evening.
#[tokio::test]
async fn files_published_after_six_do_not_count() {
    let (world, bucket) = world_at(NOW);
    // As recorded, the files based at 17:30 came out at 17:52. Say that it was 18:01.
    bucket.trouble(|url| {
        let (_, prefix) = url.split_once("&prefix=")?;
        let prefix = prefix.replace("%2F", "/");
        let files = (18..=22).map(|hour| {
            let key =
                format!("{prefix}20261225T{hour}00Z-B20261224T1730Z-precipitation_accumulation-PT12H.nc");
            let time = "2026-12-24T18:01:00.000Z";
            format!("<Contents><Key>{key}</Key><LastModified>{time}</LastModified></Contents>")
        });
        let xml = format!("<ListBucketResult>{}</ListBucketResult>", files.collect::<String>());
        prefix.ends_with("2026/12/24/T1730Z/").then(|| Ok(reply(200, xml)))
    });
    archive(&world, NOW).await.unwrap();
    let got = archived(&world.ports(), "2026-12-25").await.unwrap().unwrap();
    let windows = got.windows(SiteId::parse(GREENWICH_SITE).unwrap());
    // The files before those, from the recorded listing.
    assert!(windows.iter().all(|(issued, _)| *issued == t("20261224T1615Z")), "{windows:?}");
}

#[tokio::test]
async fn an_evening_that_is_not_over_is_not_kept() {
    let (world, _bucket) = world_at(NOW);
    archive(&world, "20261224T1759Z").await.unwrap();
    assert_eq!(kept(&world), Vec::<String>::new());
}

#[tokio::test]
async fn half_an_evening_is_not_kept() {
    let (world, bucket) = world_at(NOW);
    bucket.trouble(|url| url.contains("/20261225T2000Z-B").then_some(Err(Fault::Timeout)));
    archive(&world, "20261224T1900Z").await.unwrap();
    assert_eq!(kept(&world), Vec::<String>::new());

    // A list that cannot be read may name the newest file.
    bucket.trouble(|url| url.contains("T1600Z%2F").then(|| Ok(reply(503, ""))));
    archive(&world, "20261224T2000Z").await.unwrap();
    assert_eq!(kept(&world), Vec::<String>::new());

    bucket.trouble(|_| None);
    archive(&world, "20261224T2100Z").await.unwrap();
    assert_eq!(kept(&world), ["2026-12-25"]);
}

#[tokio::test]
async fn thirty_days_are_kept() {
    let (world, _bucket) = world_at(NOW);
    for day in ["2026-11-24", "2026-11-25", "2026-12-24"] {
        world.state().blobs.insert(format!("gb/spot-archive/{day}"), Vec::new().into());
    }
    let tidy = serde_json::json!({ "spot": "tidy" });
    Gb::default().run_job(&world.ports(), tidy, t(NOW)).await.unwrap();
    assert_eq!(kept(&world), ["2026-11-25", "2026-12-24"]);
}

#[tokio::test]
async fn the_planner_asks_until_the_work_is_done() {
    let (world, _bucket) = world_at(NOW);
    let plan = |now: &str| {
        let (ports, now) = (world.ports(), t(now));
        async move { Gb::default().plan_jobs(&ports, now).await.unwrap() }
    };
    let archive_job = serde_json::json!({ "spot": "archive" });
    assert!(plan(NOW).await.contains(&archive_job));
    assert!(plan(NOW).await.contains(&archive_job), "asking is not doing");
    archive(&world, NOW).await.unwrap();
    assert!(!plan(NOW).await.contains(&archive_job));
    assert!(plan("20261225T1100Z").await.contains(&archive_job), "for the evenings it could not keep");
}

/// The format has changed before. Whatever reads an evening next must not fail on it for two weeks.
#[tokio::test]
async fn an_evening_kept_by_another_version_is_kept_again() {
    let (world, _bucket) = world_at(NOW);
    archive(&world, "20261224T2000Z").await.unwrap();
    let key = format!("{FOLDER}2026-12-25");
    let mut old = world.state().blobs[&key].to_vec();
    old[..4].copy_from_slice(b"SLS1");
    world.state().blobs.insert(key, old.into());

    assert!(archived(&world.ports(), "2026-12-25").await.unwrap().is_none());
    archive(&world, "20261224T2100Z").await.unwrap();
    let again = archived(&world.ports(), "2026-12-25").await.unwrap().unwrap();
    assert_eq!(again.windows(SiteId::parse(GREENWICH_SITE).unwrap()).len(), 5);
}
