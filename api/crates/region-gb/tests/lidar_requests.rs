//! What leaves the building while a patch is made: nothing that gives the pin away, and never too much.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "helpers outside #[test] functions, which clippy.toml does not exempt"
)]

mod common;

use async_trait::async_trait;
use bytes::Bytes;
use common::{
    AGENCY, GREENWICH, GROUND, HILLS, HOLYROOD, NO_SUCH_KEY, SCOTLAND, Scans, english, geotiff, height_at,
    ready, zip,
};
use sl_core::{
    Error, ExactPin, Fault, Patch, Ports, Preview, Region, Result, Scan,
    ports::{BlobStore, ByteStream, HttpClient, HttpReply, HttpRequest, Upload},
    scan::StandingOn,
};
use sl_region_gb::Gb;
use sl_testkit::reply;
use std::{
    ops::Range,
    sync::{Arc, Mutex},
};

/// Two spots 300 m apart, in one 500 m square and one public park, as metres from the scene's middle.
const PAIR: [(f64, f64); 2] = [(-30.0, -230.0), (100.0, 40.0)];

/// Our own bucket, writing down which bytes of which file were read. Cloudflare sees those too.
struct Watched {
    blobs: Box<dyn BlobStore>,
    reads: Arc<Mutex<Vec<String>>>,
}

#[async_trait]
impl BlobStore for Watched {
    async fn get(&self, key: &str) -> Result<Option<Bytes>> {
        self.reads.lock().unwrap().push(key.to_owned());
        self.blobs.get(key).await
    }

    async fn get_range(&self, key: &str, range: Range<u64>) -> Result<Option<Bytes>> {
        self.reads.lock().unwrap().push(format!("{key} {range:?}"));
        self.blobs.get_range(key, range).await
    }

    async fn put(&self, key: &str, value: Bytes) -> Result<()> {
        self.blobs.put(key, value).await
    }

    async fn delete(&self, keys: &[String]) -> Result<()> {
        self.blobs.delete(keys).await
    }

    async fn list(&self, prefix: &str) -> Result<Vec<String>> {
        self.blobs.list(prefix).await
    }

    async fn upload(&self, key: &str) -> Result<Box<dyn Upload>> {
        self.blobs.upload(key).await
    }
}

/// Everything that either bucket was asked while a preview and a patch were made at one pin.
async fn asked(scans: &Scans, pin: &ExactPin) -> Vec<String> {
    let reads = Arc::new(Mutex::new(Vec::new()));
    let mut ports = scans.ports();
    ports.blobs = Box::new(Watched { blobs: ports.blobs, reads: reads.clone() });
    ready(scans.maker().preview(&ports, pin).await);
    ready(scans.maker().build(&ports, pin, StandingOn::Ground).await);
    let requests = std::mem::take(&mut scans.world.state().requests);
    let mut all: Vec<String> = requests.iter().map(|r| format!("{} {:?}", r.url, r.headers)).collect();
    all.append(&mut reads.lock().unwrap());
    all
}

/// Hills in one-second cells and tiles 16 cells wide, so that a box that moves 300 m touches other tiles.
fn small_tiles_of_hills(scans: &Scans, west: f64, south: f64) {
    let second = 1.0 / 3600.0;
    let hills =
        geotiff::<16>(west, south, 1.0, &[second, 2.0 * second, 4.0 * second], (0.0, 0.0), &|_, _| 90.0);
    let corner = sl_patch::far::tile_key(south as i32, west as i32);
    scans.world.serve(&format!("{HILLS}{corner}"), 200, hills);
}

#[tokio::test]
async fn two_pins_in_one_square_ask_for_exactly_the_same_bytes() {
    let greenwich = Scans::greenwich(|_, _| 0.0);
    small_tiles_of_hills(&greenwich, 0.0, 51.0);
    small_tiles_of_hills(&greenwich, -1.0, 51.0);
    // With a hole that an older survey fills.
    let hole = |e: f64, n: f64| (30.0..90.0).contains(&e) && (-100.0..40.0).contains(&n);
    let holyrood = Scans::holyrood(move |e, n| if hole(e, n) { f32::NAN } else { 0.0 });
    holyrood.older_holyrood(|_, _| 0.0);
    small_tiles_of_hills(&holyrood, -4.0, 55.0);
    for (scans, spot) in [(greenwich, GREENWICH), (holyrood, HOLYROOD)] {
        let [first, second] = PAIR.map(|(east, north)| spot.pin(east, north));
        let (first, second) = (asked(&scans, &first).await, asked(&scans, &second).await);
        assert!(first.len() > 10, "{first:#?}");
        let differs = first.iter().zip(&second).find(|(a, b)| a != b);
        assert_eq!((first.len(), differs), (second.len(), None));
        // The next square over is a different place, so the test can fail.
        let elsewhere = asked(&scans, &spot.pin(PAIR[1].0 + 500.0, PAIR[1].1)).await;
        assert_ne!(first, elsewhere);
        scans.world.assert_no_strays();
    }
}

/// Water often has no reading. Asking for less there would say which pins are on it.
#[tokio::test]
async fn a_pin_on_a_gap_asks_for_the_same_bytes_as_its_neighbours() {
    let pond = |e: f64, n: f64| if (e - PAIR[1].0).hypot(n - PAIR[1].1) < 8.0 { f32::NAN } else { 0.0 };
    let scans = Scans::holyrood(pond);
    scans.older_holyrood(pond);
    let mut asked = Vec::new();
    for (pin, answered) in PAIR.map(|(east, north)| HOLYROOD.pin(east, north)).iter().zip([true, false]) {
        let preview = scans.maker().preview(&scans.ports(), pin).await;
        let patch = scans.maker().build(&scans.ports(), pin, StandingOn::Ground).await;
        assert_eq!(
            (matches!(preview, Ok(Scan::Ready(_))), matches!(patch, Ok(Scan::Ready(_)))),
            (answered, answered)
        );
        let requests = std::mem::take(&mut scans.world.state().requests);
        asked.push(requests.iter().map(|r| format!("{} {:?}", r.url, r.headers)).collect::<Vec<_>>());
    }
    assert!(asked[0].len() > 10);
    assert_eq!(asked[0], asked[1]);
}

/// From the first question to the finished patch, with a download and a failure on the way.
#[tokio::test]
async fn the_pin_is_never_said_or_written_down() {
    // Digits that nothing else would have: 51.477345, 0.003219.
    let pin = ExactPin::new(51.477_345, 0.003_219).unwrap();
    let scans = Scans::none();
    let tif = english(535_000.0, 175_000.0, GREENWICH, |_, _| GROUND);
    scans.world.serve(AGENCY, 200, zip(&[("TQ37ne.tif", &tif)]));
    assert!(matches!(scans.check(&pin).await, Ok(Scan::Preparing { .. })));
    scans.run_jobs().await;
    scans.build(&pin).await;
    scans.preview(&pin).await;
    scans.world.on(HILLS, |_| Err(Fault::Timeout));
    let broken = scans.maker().build(&scans.ports(), &pin, StandingOn::Roof).await;
    assert!(matches!(broken, Ok(Scan::Busy { .. })));

    let said = scans.world.everything_said();
    assert!(said.contains("TQ3575") && said.contains("gb.lidar.read"));
    // Latitude and longitude to four places, and the National Grid position (539210.4, 177278.6) to ten metres.
    for digits in ["51.477", "477345", "0.0032", "003219", "53921", "17727"] {
        assert!(!said.contains(digits), "{digits} is in there");
    }
    let state = scans.world.state();
    assert!(state.cache.is_empty());
    assert_eq!(state.blobs.len(), 2, "only the two files of the square");
}

#[tokio::test]
async fn hills_come_from_the_full_size_model_through_the_whole_pipeline() {
    // Edinburgh Castle's esplanade, 107.97 m above sea level by the phase 5 ground model.
    let pin = ExactPin::new(55.9487, -3.1980).unwrap();
    let scans = Scans::none();
    for (name, west) in [("NT27SE", 325_000.0), ("NT27SW", 320_000.0)] {
        for (kind, model) in [("dsm", "DSM"), ("dtm", "DTM")] {
            let flat =
                geotiff::<128>(west, 670_000.0, 5000.0, &[0.5, 1.0], (325_282.77, 673_500.23), &|_, _| {
                    107.97
                });
            let url = format!("{SCOTLAND}lidar/phase-5/{kind}/27700/gridded/{name}_50CM_{model}_PHASE5.tif");
            scans.world.serve(&url, 200, flat);
        }
    }
    // Four kilometres of the real model, with the publisher's averages at half and a quarter size.
    let real = include_bytes!("fixtures/glo30_arthurs_seat.tif").as_slice();
    scans.world.serve(&format!("{HILLS}Copernicus_DSM_COG_10_N55_00_W004_00_DEM/"), 200, real);
    let patch = scans.build(&pin).await;
    let top = (180..260).map(|i| (height_at(&patch.points[0], f64::from(i) / 2.0), i / 2)).fold(
        (0.0, 0),
        |a, b| {
            if b.0 > a.0 { b } else { a }
        },
    );
    // 3.02 degrees at a bearing of 107, by reading the full-size file with rasterio and walking the geodesic with
    // PROJ. The quarter-size average gives 2.84. A map's 251 m summit would be 3.47.
    assert!((top.0 - 3.02).abs() < 0.04 && (106..=108).contains(&top.1), "{top:?}");
    let ids: Vec<&str> = patch.sources.iter().map(|s| s.id.as_ref()).collect();
    assert_eq!(ids, ["gb-sct-phase-5", "copernicus-dem-glo-30"]);
}

async fn holyrood_with(answer: impl Fn(&HttpRequest) -> Result<HttpReply, Fault> + Send + 'static) -> Scans {
    let scans = Scans::holyrood(|_, _| 0.0);
    scans.world.on(&format!("{SCOTLAND}lidar/phase-5/dsm"), answer);
    scans
}

async fn build(scans: &Scans) -> Result<Scan<Patch>> {
    scans.maker().build(&scans.ports(), &HOLYROOD.pin(0.0, 0.0), StandingOn::Ground).await
}

#[tokio::test]
async fn a_publisher_that_is_down_means_wait() {
    let limited = Fault::Limited { retry_after_secs: Some(17) };
    for (fault, wait, tries) in [
        (Err(Fault::Timeout), 60, 2),
        (Err(Fault::Network), 60, 2),
        (Ok(503), 60, 2),
        (Ok(403), 60, 1),
        // Not S3's own words for a file that is not there.
        (Ok(404), 60, 1),
        (Err(limited), 17, 1),
    ] {
        let scans = holyrood_with(move |_| fault.map(|status| reply(status, "<html>sorry</html>"))).await;
        assert_eq!(build(&scans).await, Ok(Scan::Busy { retry_after_secs: wait }), "{fault:?}");
        let state = scans.world.state();
        assert_eq!(state.requests.len(), tries, "{fault:?}");
        assert_eq!(state.faults.len(), 1);
    }
}

#[tokio::test]
async fn a_listed_file_that_is_gone_or_broken_is_an_error_and_not_open_sky() {
    let scans = holyrood_with(|_| Ok(reply(404, NO_SUCH_KEY))).await;
    let gone = Error::upstream("laser scans", Fault::Incomplete("a listed file"));
    assert_eq!(build(&scans).await, Err(gone));
    let scans = holyrood_with(|_| Ok(reply(206, vec![7; 32 * 1024]))).await;
    assert!(matches!(build(&scans).await, Err(Error::Upstream { fault: Fault::Unreadable(_), .. })));
    // The whole file in answer to a request for a part.
    let scans = holyrood_with(|_| Ok(reply(200, vec![7; 32 * 1024]))).await;
    let ignored = Error::upstream("terrain files", Fault::Unreadable("no partial answers"));
    assert_eq!(build(&scans).await, Err(ignored));
}

/// An index whose every tile claims to be 6 MB. Reading what it says would fetch over 800 MB.
#[tokio::test]
async fn one_request_never_reads_more_than_its_share() {
    let mut greedy = geotiff::<128>(325_000.0, 670_000.0, 5000.0, &[1.0], HOLYROOD.grid(), &|_, _| GROUND);
    let tiles = 40 * 40;
    let table = greedy.len() - (9 * 8 + 2 + 13 * 12 + 4) - tiles * 8;
    for i in 0..tiles {
        let (at, size) = (100_000_000 + i as u32 % 600 * 6_000_000, 6_000_000u32);
        greedy[table + i * 4..][..4].copy_from_slice(&at.to_le_bytes());
        greedy[table + (tiles + i) * 4..][..4].copy_from_slice(&size.to_le_bytes());
    }
    let scans = holyrood_with(move |request| {
        let (_, range) = request.headers.iter().find(|(name, _)| *name == "range").unwrap();
        let (from, to) = range.strip_prefix("bytes=").unwrap().split_once('-').unwrap();
        let (from, to): (usize, usize) = (from.parse().unwrap(), to.parse::<usize>().unwrap() + 1);
        let real = greedy.get(from..to.min(greedy.len())).unwrap_or(&[]);
        let mut body = real.to_vec();
        body.resize(if from < greedy.len() { real.len() } else { to - from }, 0);
        Ok(reply(206, body))
    })
    .await;
    assert_eq!(build(&scans).await, Err(Error::upstream("terrain files", Fault::TooLarge)));
    let asked: usize = scans.world.state().requests.iter().map(|r| r.max_bytes).sum();
    assert!(asked <= 96 * 1024 * 1024, "{asked}");
}

/// Answers on the second look, so that several builds are under way together.
struct Slow(Box<dyn HttpClient>);

#[async_trait]
impl HttpClient for Slow {
    async fn send(&self, request: HttpRequest) -> Result<HttpReply, Fault> {
        tokio::task::yield_now().await;
        self.0.send(request).await
    }

    async fn stream(&self, request: HttpRequest) -> Result<(u16, Box<dyn ByteStream>), Fault> {
        self.0.stream(request).await
    }
}

/// Eight at once took 106 MB of the 128 MB that every request in an isolate shares. The Worker makes a new [`Gb`]
/// for each request, so counting inside one would count nothing.
#[tokio::test]
async fn two_patches_at_once_and_the_third_is_told_before_it_pays() {
    let scans = Scans::holyrood(|_, _| 0.0);
    let mut ports: Ports = scans.ports();
    ports.http = Box::new(Slow(ports.http));
    let pin = HOLYROOD.pin(0.0, 0.0);
    let requests: [Gb; 5] = std::array::from_fn(|_| Gb::default());
    let [a, b, c, preview, check] = requests.each_ref().map(|gb| gb.patch_maker().unwrap());
    let ground = StandingOn::Ground;
    let (a, b, c, preview, check) = tokio::join!(
        a.build(&ports, &pin, ground),
        b.build(&ports, &pin, ground),
        c.build(&ports, &pin, ground),
        preview.preview(&ports, &pin),
        check.check(&ports, &pin)
    );
    assert!(matches!(a, Ok(Scan::Ready(_))) && matches!(b, Ok(Scan::Ready(_))));
    let full = Error::Busy { retry_after_secs: 3 };
    assert_eq!((c, preview), (Err::<Scan<Patch>, _>(full.clone()), Err::<Scan<Preview>, _>(full.clone())));
    // `check` comes before the day's allowance is spent.
    assert_eq!(check, Err(full));
    assert_eq!(scans.check(&pin).await, Ok(Scan::Ready(())));
}

#[tokio::test]
async fn a_patch_takes_few_requests() {
    let scans = Scans::holyrood(|_, _| 0.0);
    let patch = scans.build(&HOLYROOD.pin(0.0, 0.0)).await;
    assert!(patch.points.len() <= Patch::MAX_POINTS);
    let requests = scans.world.state().requests.len();
    assert!(requests <= 40, "{requests}");
}
