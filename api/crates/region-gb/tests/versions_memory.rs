//! What one look at the ensemble costs in memory on a day that everybody watches. In a file of its own, because it
//! counts every allocation of the process.

#![allow(clippy::unwrap_used, unsafe_code, reason = "counting what is allocated takes an allocator")]

use sl_core::{Between, Cell, LatLon, Region, UnixTime, time::HOUR};
use sl_region_gb::Gb;
use sl_testkit::World;
use std::{
    alloc::{GlobalAlloc, Layout, System},
    collections::BTreeMap,
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
};

struct Counted;
static NOW: AtomicUsize = AtomicUsize::new(0);
static MOST: AtomicUsize = AtomicUsize::new(0);

#[global_allocator]
static COUNTED: Counted = Counted;

unsafe impl GlobalAlloc for Counted {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        MOST.fetch_max(NOW.fetch_add(layout.size(), Relaxed) + layout.size(), Relaxed);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        NOW.fetch_sub(layout.size(), Relaxed);
        unsafe { System.dealloc(at, layout) }
    }
}

/// An hour's file has the rain at every watched place. With 24 of them open at once, 4,000 places on a bank holiday
/// took 83 MB, and an isolate has 128 for everything it is doing.
#[tokio::test]
async fn a_day_that_thousands_watch_does_not_fill_the_memory() {
    let world = World::new();
    let (now, ports) = (UnixTime::parse("20261225T1110Z").unwrap(), world.ports());
    let from = UnixTime::parse("20261226T0000Z").unwrap();
    let day = Between::new(from, from.plus(24 * HOUR));
    // Around the Royal Observatory in Greenwich.
    let place = |n: i32| {
        Cell::containing(LatLon { lat: 51.48 + 0.01 * f64::from(n / 50), lon: 0.01 * f64::from(n % 50) })
    };
    let run = |back: i64| UnixTime::parse("20261225T0800Z").unwrap().plus(-back * HOUR);
    let everybody: BTreeMap<Cell, [u16; 3]> = (0..2_000).map(|n| (place(n), [0, 40, 0])).collect();
    let runs: BTreeMap<UnixTime, _> = (0..12).map(|back| (run(back), &everybody)).collect();
    let file = bytes::Bytes::from(serde_json::to_vec(&runs).unwrap());
    for hour in 1..=24 {
        let key = format!("gb/versions/{}", from.plus(hour * HOUR).stamp());
        ports.blobs.put(&key, file.clone()).await.unwrap();
    }

    let before = NOW.load(Relaxed);
    MOST.store(before, Relaxed);
    let gb = Gb::default();
    gb.gather_versions(&ports, place(7), day, now).await.unwrap();
    let versions = gb.versions(&ports, place(7), day, now).await.unwrap().unwrap();
    let most = MOST.load(Relaxed) - before;
    assert_eq!(versions.members.len(), 18);
    assert!(most < 10_000_000, "{most} bytes");
}
