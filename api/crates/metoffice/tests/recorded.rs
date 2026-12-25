//! Replays real responses and compares with values read by h5py and Python's csv module.

#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use serde::Deserialize;
use sl_metoffice::catalog::{SpotKey, list_base};
use sl_metoffice::ensemble::{self, Access, PRECIPITATION_1H};
use sl_metoffice::grid::{LatLon, model_cell};
use sl_metoffice::http::{Body, Fetch, Origin, Range};
use sl_metoffice::ingest::ingest;
use sl_metoffice::landobs::{self, StationFile};
use sl_metoffice::param::{Product, spec};
use sl_metoffice::radar;
use sl_metoffice::series::{HEADER_LEN, Header};
use sl_metoffice::site::SiteId;
use sl_metoffice::spot::{Axis, SpotFile};
use sl_metoffice::time::{HOUR, UnixTime};
use sl_metoffice::{Error, Result};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::PathBuf;

const CASTLE: LatLon = LatLon { lat: 55.9486, lon: -3.1999 };
const LIBRARY: LatLon = LatLon { lat: 53.478, lon: -2.2447 };

fn fixture(path: &str) -> PathBuf {
    [env!("CARGO_MANIFEST_DIR"), "fixtures", path].iter().collect()
}

fn read(path: &str) -> Vec<u8> {
    std::fs::read(fixture(path)).unwrap()
}

#[derive(Deserialize)]
struct Recorded {
    url: String,
    range: Option<String>,
    status: u16,
    content_range: String,
    file: String,
}

/// Answers exactly the recorded requests. Anything else is a 404, as in the bucket.
struct Replay {
    known: Vec<Recorded>,
    requests: Cell<usize>,
}

impl Replay {
    fn new() -> Self {
        let index = String::from_utf8(read("http/index.jsonl")).unwrap();
        let mut known: Vec<Recorded> = index.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        for s in spot_files() {
            known.push(Recorded {
                url: s.source,
                range: None,
                status: 200,
                content_range: String::new(),
                file: format!("../spot/{}", s.file),
            });
        }
        Self { known, requests: Cell::new(0) }
    }
}

impl Fetch for Replay {
    async fn get(&self, url: &str, range: Option<Range>) -> Result<Body> {
        self.requests.set(self.requests.get() + 1);
        let range = range.map(Range::header);
        match self.known.iter().find(|r| r.url == url && r.range == range) {
            Some(r) if r.status < 300 => Ok(Body {
                bytes: read(&format!("http/{}", r.file)),
                placed: Body::parse_content_range(&r.content_range),
            }),
            other => Err(Error::Http { status: other.map_or(404, |r| r.status), url: url.to_owned() }),
        }
    }
}

struct Status(u16);

impl Fetch for Status {
    async fn get(&self, url: &str, _: Option<Range>) -> Result<Body> {
        Err(Error::Http { status: self.0, url: url.to_owned() })
    }
}

#[derive(Deserialize)]
struct Expected {
    sites: usize,
    valid: i64,
    blend: i64,
    axis: Vec<f32>,
    values: BTreeMap<String, Vec<Option<f32>>>,
}

#[derive(Deserialize)]
struct SpotFixture {
    file: String,
    source: String,
    expected: Expected,
}

fn spot_files() -> Vec<SpotFixture> {
    serde_json::from_slice(&read("spot/index.json")).unwrap()
}

fn t(s: &str) -> UnixTime {
    UnixTime::parse(s).unwrap()
}

#[test]
fn spot_files_match_h5py() {
    for f in spot_files() {
        let (bytes, mut scratch) = (read(&format!("spot/{}", f.file)), Vec::new());
        let got = SpotFile::parse(&bytes, &mut scratch).unwrap_or_else(|e| panic!("{}: {e}", f.file));
        let want = f.expected;
        assert_eq!(
            (got.valid.0, got.blend.0, got.ids().len()),
            (want.valid, want.blend, want.sites),
            "{}",
            f.file
        );
        let axis = match &got.axis {
            Axis::Single => &vec![],
            Axis::Percentiles(v) | Axis::Thresholds { values: v, .. } => v,
        };
        assert_eq!(axis, &want.axis, "{}", f.file);
        for (id, values) in want.values {
            let site = got.ids().iter().position(|i| i == id.as_bytes()).unwrap();
            let found: Vec<_> = (0..values.len()).map(|row| got.value(row, site).unwrap()).collect();
            assert_eq!(found, values, "{} {id}", f.file);
        }
    }
}

#[test]
fn nearest_site_to_a_landmark() {
    let (bytes, mut scratch) = (read("spot/temperature_full.nc"), Vec::new());
    let sites = SpotFile::parse(&bytes, &mut scratch).unwrap().sites().unwrap();
    let (row, site, km) = sites.nearest(LIBRARY, 1)[0];
    assert_eq!((row, site.id.to_string().as_str()), (493, "00310013"));
    assert!((0.1..0.25).contains(&km), "{km} km");
}

#[test]
fn a_missing_file_leaves_one_gap_and_is_reported() {
    let fetch = Replay::new();
    let fixture = spot_files().into_iter().find(|f| f.file == "temperature_full.nc").unwrap();
    let path = fixture.source.split_once(".com/").unwrap().1;
    let here = SpotKey::parse(Product::Percentiles, path).unwrap();
    let gone = SpotKey { valid: here.valid.plus(HOUR), ..here.clone() };
    let spec = spec(Product::Percentiles, &here.param).unwrap();
    let origin = Origin::bucket(&Product::Percentiles.bucket());

    let got = pollster::block_on(ingest(&fetch, &origin, &spec, &[here.clone(), gone.clone()], 6)).unwrap();
    assert!(matches!(&got.failed[..], [(key, Error::Http { status: 404, .. })] if *key == gone));
    assert_eq!((got.clamped, got.strangers), (0, 0));

    let header = Header::parse(&got.object[..HEADER_LEN]).unwrap();
    let id = SiteId::parse("00352533").unwrap();
    let row = got.sites.rows()[&id];
    let steps = header.read_row(&got.object[header.row_range(row).unwrap()], id).unwrap();
    assert_eq!(steps[0].blend, Some(here.base));
    let want = &fixture.expected.values["00352533"];
    for (level, value) in spec.levels.iter().zip(&steps[0].values) {
        let i = fixture.expected.axis.iter().position(|a| a == level).unwrap();
        assert!((value.unwrap() - want[i].unwrap()).abs() < 0.0051);
    }
    assert_eq!((steps[1].blend, steps[1].values.iter().flatten().count()), (None, 0));

    // The neighbour's row must be refused, whatever caused the mix-up.
    let other = header.row_range(row + 1).unwrap();
    assert!(matches!(header.read_row(&got.object[other], id), Err(Error::SiteMismatch { .. })));

    // Nothing at all is an error, not an empty forecast.
    assert!(pollster::block_on(ingest(&fetch, &origin, &spec, &[gone], 6)).is_err());
}

#[test]
fn lists_a_base_time() {
    let origin = Origin::bucket(&Product::Percentiles.bucket());
    let keys =
        pollster::block_on(list_base(&Replay::new(), &origin, Product::Percentiles, t("20261225T0900Z")))
            .unwrap();
    assert_eq!(keys.len(), 67);
    assert!(keys.iter().all(|k| k.base == t("20261225T0900Z")));
}

#[test]
fn ranged_ensemble_read_matches_h5py() {
    let (fetch, origin) = (Replay::new(), Origin::bucket(ensemble::BUCKET));
    let run = t("20261225T0600Z");
    let key = ensemble::key(run, run.plus(6 * HOUR), &PRECIPITATION_1H).unwrap();
    let cell = model_cell(CASTLE).unwrap();
    let w = pollster::block_on(ensemble::fetch_window(
        &fetch,
        &origin,
        &key,
        &PRECIPITATION_1H,
        cell,
        5,
        Access::Ranged,
    ))
    .unwrap()
    .unwrap();
    assert_eq!((w.run, w.valid, &w.realizations[..]), (run, run.plus(6 * HOUR), &[3, 4, 5][..]));
    // h5py: d[:, 576, 557] and d[:, 571:582, 552:563]
    assert_eq!(w.centre(), [Some(0.000_831_604), Some(0.000_457_763_67), Some(0.0)]);
    assert_eq!(w.count_at_least(0.0002), (226, 363));
    assert_eq!(fetch.requests.get(), 8);
}

#[test]
fn not_published_yet_differs_from_broken() {
    let origin = Origin::bucket(ensemble::BUCKET);
    let cell = model_cell(CASTLE).unwrap();
    for access in [Access::Whole, Access::Ranged] {
        let run = |status| {
            pollster::block_on(ensemble::fetch_window(
                &Status(status),
                &origin,
                "x",
                &PRECIPITATION_1H,
                cell,
                0,
                access,
            ))
        };
        assert_eq!(run(404).unwrap(), None);
        assert!(matches!(run(503), Err(Error::Http { status: 503, .. })));
    }
}

#[test]
fn a_late_drop_completes_the_hour() {
    let (fetch, origin, hour) = (Replay::new(), Origin::bucket(landobs::BUCKET), t("202612250700"));
    let load = |station| -> Result<Vec<StationFile>> {
        pollster::block_on(async {
            let mut parts = Vec::new();
            for drop in landobs::drops_for_hour(&fetch, &origin, hour).await? {
                for key in landobs::files(&fetch, &origin, &drop, Some(station)).await? {
                    assert_eq!(landobs::station(&key), Some(station));
                    let body = fetch.get(&origin.url(&key), None).await?;
                    parts.push(StationFile::parse(std::str::from_utf8(&body.bytes).unwrap())?);
                }
            }
            Ok(parts)
        })
    };
    let mut parts = load("coton_in_the_elms").unwrap().into_iter();
    let mut station = parts.next().unwrap();
    assert_eq!(station.hour(hour).rain.good, 59);
    for late in parts {
        station.merge(late).unwrap();
    }
    assert_eq!(station.hour(hour).rain.good, 60);
    assert_eq!(station.hour(hour).rained(0.2), Some(false));

    // Python csv: 60 good temperatures with mean 11.974943, wind 4.295606 m/s (8.35 kn).
    let heathrow = &load("heathrow").unwrap()[0];
    let h = heathrow.hour(hour);
    assert!(heathrow.in_uk_box() && h.temperature.complete());
    assert!((h.temperature.mean().unwrap() - 11.974_943).abs() < 1e-3);
    assert!((h.wind_speed.mean().unwrap() - 4.295_606).abs() < 1e-3);
}

#[test]
fn radar_tells_rain_dry_and_no_coverage_apart() {
    let bytes = read("http/013.bin");
    let rate = |lat, lon| radar::read(&bytes, LatLon { lat, lon }, 0).unwrap().rate();
    // h5py: data[1152, 788], data[1372, 943], data[408, 852] == nodata
    assert_eq!(rate(LIBRARY.lat, LIBRARY.lon), Some(0.259_654_1));
    assert_eq!(rate(51.4779, -0.0015), Some(0.0));
    assert_eq!(rate(60.153, -1.1493), None);
    assert!(matches!(radar::read(&bytes, LatLon { lat: 40.0, lon: 0.0 }, 0), Err(Error::OutsideGrid)));
}

/// Damaged files must give an error or a value, never a panic or a runaway allocation.
#[test]
fn damaged_files_never_panic() {
    let mut seed = 0x2545_f491_4f6c_dd1d_u64;
    let mut next = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let spots: Vec<_> = spot_files()
        .iter()
        .filter(|f| f.file != "temperature_full.nc")
        .map(|f| read(&format!("spot/{}", f.file)))
        .collect();
    let radar = read("http/013.bin");
    let try_spot = |b: &[u8]| {
        let mut scratch = Vec::new();
        if let Ok(f) = SpotFile::parse(b, &mut scratch) {
            let _ = f.sites();
        }
    };
    for clean in &spots {
        for _ in 0..3000 {
            let mut b = clean.clone();
            for _ in 0..=next(4) {
                let at = next(b.len());
                b[at] = [0, 0xff, 0x7f, next(256) as u8][next(4)];
            }
            try_spot(&b);
        }
        for _ in 0..200 {
            try_spot(&clean[..next(clean.len())]);
        }
    }
    for _ in 0..400 {
        let mut b = radar.clone();
        // Structure sits at both ends; the middle is compressed rain.
        let at = [next(16384), b.len() - 1 - next(16384)][next(2)];
        b[at] = next(256) as u8;
        let _ = radar::read(&b, LIBRARY, 3);
    }
}
