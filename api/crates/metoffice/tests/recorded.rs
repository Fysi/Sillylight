//! Reads real files and compares with values read by h5py and Python's csv module.

#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use pollster::block_on;
use serde::Deserialize;
use sl_core::{Fault, LatLon, UnixTime, ports::HttpReply, time::HOUR};
use sl_metoffice::bucket;
use sl_metoffice::catalog::list_base;
use sl_metoffice::ensemble;
use sl_metoffice::grid::model_cell;
use sl_metoffice::ingest::{self, Outcome};
use sl_metoffice::landobs::{self, StationFile};
use sl_metoffice::param::{self, Product, SPECS, Spec, TEMPERATURE};
use sl_metoffice::radar::{Frame, Pixel};
use sl_metoffice::series::Series;
use sl_metoffice::site::SiteId;
use sl_metoffice::spot::{Axis, SpotFile};
use sl_metoffice::{Error, Result};
use sl_testkit::{World, reply};
use std::collections::BTreeMap;
use std::path::PathBuf;

const CASTLE: LatLon = LatLon { lat: 55.9486, lon: -3.1999 };
const LIBRARY: LatLon = LatLon { lat: 53.478, lon: -2.2447 };
const OBSERVATORY: LatLon = LatLon { lat: 51.4779, lon: -0.0015 };
const GREENWICH_SITE: &str = "00352533";
const PERCENTILES: &str = "https://met-office-uk-spot-percentiles.s3.eu-west-2.amazonaws.com/";

fn read(path: &str) -> Vec<u8> {
    let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "fixtures", path].iter().collect();
    std::fs::read(path).unwrap()
}

#[derive(Deserialize)]
struct Recorded {
    url: String,
    status: u16,
    file: String,
}

/// Answers the recorded requests.
fn replay() -> World {
    let world = World::new();
    for line in String::from_utf8(read("http/index.jsonl")).unwrap().lines() {
        let r: Recorded = serde_json::from_str(line).unwrap();
        world.serve(&r.url, r.status, read(&format!("http/{}", r.file)));
    }
    world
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
    param: String,
    product: String,
    expected: Expected,
}

fn spot_files() -> Vec<SpotFixture> {
    serde_json::from_slice(&read("spot/index.json")).unwrap()
}

/// The recorded file for a parameter we load.
fn recorded(spec: &Spec) -> SpotFixture {
    let product = if spec.product == Product::Percentiles { "percentiles" } else { "probabilities" };
    spot_files()
        .into_iter()
        .find(|f| f.param == spec.param && f.product == product && f.expected.sites == 28)
        .unwrap_or_else(|| panic!("no recorded {}", spec.param))
}

fn t(s: &str) -> UnixTime {
    UnixTime::parse(s).unwrap()
}

fn id(s: &str) -> SiteId {
    SiteId::parse(s).unwrap()
}

/// The same file, as if it were for another hour or from another blend.
fn retimed(bytes: &[u8], valid: (i64, i64), blend: (i64, i64)) -> Vec<u8> {
    let mut out = bytes.to_vec();
    for (old, new) in [valid, blend] {
        let old = old.to_le_bytes();
        let places: Vec<_> = (0..out.len() - 7).filter(|i| out[*i..*i + 8] == old).collect();
        assert!((1..=2).contains(&places.len()), "a time and perhaps the end of its bounds");
        for at in places {
            out[at..at + 8].copy_from_slice(&new.to_le_bytes());
        }
    }
    out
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

/// Loads one recorded file into an empty series that starts at its hour.
fn load(spec: &'static Spec, world: &World) -> (Series, Outcome, SpotFixture) {
    let f = recorded(spec);
    let (valid, base) = (UnixTime(f.expected.valid), UnixTime(f.expected.blend));
    let http = world.ports().http;
    let sites = block_on(ingest::sites(&*http, spec, (valid, base))).unwrap();
    let mut series = Series::empty(spec, &sites, valid, spec.hours(), base);
    let outcome = block_on(ingest::fill(&*http, spec, &mut series, vec![(valid, base)]));
    (series, outcome, f)
}

#[test]
fn every_parameter_survives_storage() {
    for spec in SPECS {
        let world = World::new();
        world.serve("https://met-office-uk-spot-", 200, read(&format!("spot/{}", recorded(spec).file)));
        let (series, outcome, f) = load(spec, &world);
        assert_eq!((outcome.added, outcome.first_error), (1, None), "{}", spec.param);

        let stored = Series::open(series.into_bytes().unwrap()).unwrap();
        for (site, want) in &f.expected.values {
            let step = &stored.site(id(site)).unwrap()[0];
            assert_eq!((step.valid.0, step.blend.0), (f.expected.valid, f.expected.blend));
            let levels = if spec.levels.is_empty() { &[0.0][..] } else { spec.levels };
            for (level, got) in levels.iter().zip(&step.values) {
                let i = f.expected.axis.iter().position(|a| (a - level).abs() <= level * 1e-4).unwrap_or(0);
                let error = got.unwrap() - want[i].unwrap();
                assert!(error.abs() <= spec.packing.scale * 0.51, "{} {site} {level}: {error}", spec.param);
            }
        }
    }
}

/// MUST FIX 1 and 6: what fails keeps its old value, and no download may hang.
#[test]
fn an_hour_whose_file_fails_keeps_what_it_had() {
    let world = World::new();
    world.serve(PERCENTILES, 200, read("spot/temperature.nc"));
    let (mut series, _, f) = load(&TEMPERATURE, &world);
    let (valid, old) = (UnixTime(f.expected.valid), UnixTime(f.expected.blend));
    let before = series.site(id(GREENWICH_SITE)).unwrap();

    let next = valid.plus(HOUR);
    let new = old.plus(900);
    let bytes = read("spot/temperature.nc");
    let newer = retimed(&bytes, (valid.0, next.0), (old.0, new.0));
    world.on(PERCENTILES, move |request| {
        if request.url.contains(&next.stamp()) { Ok(reply(200, newer.clone())) } else { Err(Fault::Timeout) }
    });
    let http = world.ports().http;
    let outcome = block_on(ingest::fill(&*http, &TEMPERATURE, &mut series, vec![(valid, new), (next, new)]));
    assert_eq!((outcome.added, outcome.failed), (1, 1));
    assert_eq!(outcome.first_error, Some(Error::Download(Fault::Timeout)));
    assert_eq!(series.header().blend(valid), Some(old));
    assert_eq!(series.header().blend(next), Some(new));
    let after = series.site(id(GREENWICH_SITE)).unwrap();
    assert_eq!((&after[..1], &after[1].values), (&before[..], &before[0].values));

    for request in &world.state().requests {
        assert!(request.timeout_ms <= 30_000 && request.max_bytes <= 8 << 20);
    }
}

#[test]
fn time_moves_on_without_losing_hours() {
    let world = World::new();
    world.serve(PERCENTILES, 200, read("spot/temperature.nc"));
    let (mut series, _, f) = load(&TEMPERATURE, &world);
    let valid = UnixTime(f.expected.valid);
    let before = series.site(id(GREENWICH_SITE)).unwrap();
    // Back to a series that begins five hours earlier, then forward again.
    let http = world.ports().http;
    let file = (valid, UnixTime(f.expected.blend));
    let sites = block_on(ingest::sites(&*http, &TEMPERATURE, file)).unwrap();
    let mut early = Series::empty(&TEMPERATURE, &sites, valid.plus(-5 * HOUR), 120, valid);
    block_on(ingest::fill(&*http, &TEMPERATURE, &mut early, vec![file]));
    early.move_on(valid.plus(-2 * HOUR), valid);
    assert_eq!(early.site(id(GREENWICH_SITE)).unwrap(), before);
    assert_eq!(early.header().first, valid.plus(-2 * HOUR));

    series.move_on(valid.plus(HOUR), valid);
    assert!(series.site(id(GREENWICH_SITE)).unwrap().is_empty(), "that hour has passed");
    series.move_on(valid.plus(999 * HOUR), valid);
    assert_eq!(series.header().blends.len(), 120);
}

#[test]
fn a_changed_site_list_is_matched_by_id() {
    let world = World::new();
    world.serve(PERCENTILES, 200, read("spot/temperature_full.nc"));
    let f = recorded(&TEMPERATURE);
    let file = (UnixTime(f.expected.valid), UnixTime(f.expected.blend));
    let http = world.ports().http;
    // The table is from the short file, the values from the one with all 8,667 sites.
    let (short, mut scratch) = (read("spot/temperature.nc"), Vec::new());
    let sites = SpotFile::parse(&short, &mut scratch).unwrap().sites().unwrap();
    let mut series = Series::empty(&TEMPERATURE, &sites, file.0, 120, file.1);
    let outcome = block_on(ingest::fill(&*http, &TEMPERATURE, &mut series, vec![file]));
    assert_eq!(outcome.added, 1);
    for (site, want) in &f.expected.values {
        let median = series.site(id(site)).unwrap()[0].values[2].unwrap();
        let i = f.expected.axis.iter().position(|a| *a == 50.0).unwrap();
        assert!((median - want[i].unwrap()).abs() < 0.0051, "{site}");
    }
}

#[test]
fn values_no_place_has_are_refused() {
    let world = World::new();
    world.serve(PERCENTILES, 200, read("spot/temperature.nc"));
    // Nowhere in the file is it warmer than 17 °C, so limits that start there must trip.
    let strict = Spec { limits: 290.0..=323.15, ..TEMPERATURE.clone() };
    let f = recorded(&TEMPERATURE);
    let file = (UnixTime(f.expected.valid), UnixTime(f.expected.blend));
    let http = world.ports().http;
    let sites = block_on(ingest::sites(&*http, &TEMPERATURE, file)).unwrap();
    let mut series = Series::empty(&TEMPERATURE, &sites, file.0, 120, file.1);
    let outcome = block_on(ingest::fill(&*http, &strict, &mut series, vec![file]));
    assert_eq!(outcome.first_error, Some(Error::Implausible(TEMPERATURE.param)));
    assert_eq!(series.header().blend(file.0), None);
}

/// What a file does to an empty series that expects it.
fn outcome_of(spec: &Spec, bytes: Vec<u8>, valid: UnixTime) -> Option<Error> {
    let world = World::new();
    let sites = SpotFile::parse(&bytes, &mut Vec::new()).unwrap().sites().unwrap();
    world.serve("https://met-office-uk-spot-", 200, bytes);
    let mut series = Series::empty(spec, &sites, valid, spec.hours(), valid);
    let outcome = block_on(ingest::fill(&*world.ports().http, spec, &mut series, vec![(valid, valid)]));
    assert_eq!(outcome.added, usize::from(outcome.first_error.is_none()));
    outcome.first_error
}

#[test]
fn files_that_are_not_what_we_asked_for_are_refused() {
    let valid = |spec| UnixTime(recorded(spec).expected.valid);
    let (warm, warm_at) = (read("spot/temperature.nc"), valid(&TEMPERATURE));
    assert_eq!(outcome_of(&TEMPERATURE, warm.clone(), warm_at), None);
    let celsius = Spec { units: "degC", ..TEMPERATURE.clone() };
    let unit = Error::Unsupported { what: "unit" };
    assert_eq!(outcome_of(&celsius, warm.clone(), warm_at), Some(unit));
    let time = Error::Corrupt { what: "valid time" };
    // The series has room for the hour that the file is really about.
    assert_eq!(outcome_of(&TEMPERATURE, warm, warm_at.plus(-HOUR)), Some(time));

    // The chance of less than an amount, not of more.
    let mut dry = read("spot/rain_chance.nc");
    assert_eq!(outcome_of(&param::RAIN, dry.clone(), valid(&param::RAIN)), None);
    let at = dry.windows(12).position(|b| b == b"greater_than").unwrap();
    dry[at..at + 12].copy_from_slice(b"less_than\0\0\0");
    let kind = Error::Unsupported { what: "kind of value for this parameter" };
    assert_eq!(outcome_of(&param::RAIN, dry, valid(&param::RAIN)), Some(kind));

    // Under a clear sky there is no cloud base.
    let f = spot_files().into_iter().find(|f| f.file == "cloud_base.nc").unwrap();
    let base = Spec { param: "cloud_base", units: "m", limits: 0.0..=30_000.0, ..param::VISIBILITY.clone() };
    let gaps = Error::Implausible("number of sites without a value");
    assert_eq!(outcome_of(&base, read("spot/cloud_base.nc"), UnixTime(f.expected.valid)), Some(gaps));
}

#[test]
fn lists_a_base_time() {
    let base = t("20261225T0900Z");
    let keys = block_on(list_base(&*replay().ports().http, Product::Percentiles, base)).unwrap();
    assert_eq!(keys.len(), 67);
    assert!(keys.iter().all(|(key, published)| key.base == base && *published > base));
}

#[derive(Deserialize)]
struct EnsembleFixture {
    file: String,
    source: String,
    run: i64,
    valid: i64,
    metres: BTreeMap<String, Vec<f32>>,
}

/// The original files with the chunks away from three landmarks zeroed, so that they compress.
fn ensemble_file(f: &EnsembleFixture) -> Vec<u8> {
    miniz_oxide::inflate::decompress_to_vec_zlib(&read(&format!("ensemble/{}", f.file))).unwrap()
}

#[test]
fn ensemble_members_match_h5py() {
    let world = World::new();
    let files: Vec<EnsembleFixture> = serde_json::from_slice(&read("ensemble/index.json")).unwrap();
    let cells = [OBSERVATORY, CASTLE, LIBRARY].map(|p| model_cell(p).unwrap());
    let names = ["Royal Observatory Greenwich", "Edinburgh Castle", "Manchester Central Library"];
    for f in &files {
        world.serve(&f.source, 200, ensemble_file(f));
        let (run, valid) = (UnixTime(f.run), UnixTime(f.valid));
        let rain = block_on(ensemble::rain(&*world.ports().http, run, valid, &cells)).unwrap().unwrap();
        for (name, got) in names.iter().zip(&rain.metres) {
            let want: Vec<_> = f.metres[*name].iter().copied().map(Some).collect();
            assert_eq!(got, &want, "{} {name}", f.file);
        }
    }
    assert_eq!(files.len(), 6);
    world.assert_no_strays();
}

#[test]
fn not_published_yet_differs_from_broken() {
    let run = t("20261225T0600Z");
    let ask = |status| {
        let world = World::new();
        world.serve("https://", status, "");
        block_on(ensemble::rain(&*world.ports().http, run, run.plus(HOUR), &[]))
    };
    assert_eq!(ask(404), Ok(None));
    assert_eq!(ask(503), Err(Error::Download(Fault::Status(503))));
}

#[test]
fn a_late_drop_completes_the_hour() {
    let world = replay();
    let (http, hour) = (world.ports().http, t("202612250700"));
    let load = |station| -> Result<Vec<StationFile>> {
        block_on(async {
            let mut parts = Vec::new();
            for drop in landobs::drops_for_hour(&*http, hour).await? {
                for file in landobs::files(&*http, &drop, Some(station)).await? {
                    assert_eq!(landobs::station(&file.key), Some(station));
                    let body = bucket::get(&*http, landobs::BUCKET, &file.key, 1 << 20).await?.unwrap();
                    parts.push(StationFile::parse(std::str::from_utf8(&body).unwrap())?);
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
    let frame = Frame::open(&bytes).unwrap();
    assert_eq!(frame.time, t("202612250945"));
    let place = |lat, lon| LatLon { lat, lon };
    let places =
        [LIBRARY, place(51.4779, -0.0015), place(50.0657, -5.7132), place(60.153, -1.1493), place(40.0, 0.0)];
    // h5py: data[1152, 788], data[1372, 943], data[1524, 539], data[408, 852] == nodata. The last is off the grid.
    let want = [Some(0.259_654_1), Some(0.0), Some(0.020_187_262), None, None];
    assert_eq!(frame.at(&places).unwrap(), want);
    for (place, want) in places.iter().zip(want).take(4) {
        assert_eq!(frame.around(*place, 0).unwrap()[0].rate, want);
    }
    assert!(matches!(frame.around(places[4], 0), Err(Error::OutsideGrid)));
}

#[test]
fn radar_pixels_know_where_they_are() {
    let bytes = read("http/013.bin");
    let around = Frame::open(&bytes).unwrap().around(LatLon { lat: 53.48, lon: -2.24 }, 12).unwrap();
    assert_eq!(around.len(), 25 * 25);
    let distance = |p: &Pixel| p.east_km.hypot(p.north_km);
    let mut wet: Vec<_> =
        around.into_iter().filter(|p| p.rate.is_some_and(|r| r > 0.0) && distance(p) <= 10.0).collect();
    wet.sort_by(|a, b| distance(a).total_cmp(&distance(b)));
    // h5py for the rates, and pyproj's Geod for the distances from there to the middle of each pixel.
    assert_eq!(wet.len(), 214);
    for (p, (km, rate)) in wet.iter().zip([(0.468, 0.308), (0.746, 0.2138)]) {
        assert!((distance(p) - km).abs() < 0.01, "{p:?}");
        assert!((f64::from(p.rate.unwrap()) - rate).abs() < 1e-4, "{p:?}");
    }
    assert!((distance(&wet[213]) - 9.95).abs() < 0.01);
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
    let try_spot = |b: &[u8]| {
        let mut scratch = Vec::new();
        if let Ok(f) = SpotFile::parse(b, &mut scratch) {
            let _ = f.sites();
        }
    };
    for f in spot_files().iter().filter(|f| f.expected.sites < 100).take(5) {
        let clean = read(&format!("spot/{}", f.file));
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
    let ends = |b: &mut Vec<u8>, at: usize, value: u8| {
        // Structure sits at both ends; the middle is compressed rain.
        let len = b.len();
        b[if at < 16384 { at } else { len - 1 - (at - 16384) }] = value;
    };
    let radar = read("http/013.bin");
    for _ in 0..400 {
        let mut b = radar.clone();
        ends(&mut b, next(32768), next(256) as u8);
        if let Ok(frame) = Frame::open(&b) {
            let _ = (frame.around(LIBRARY, 3), frame.at(&[LIBRARY]));
        }
    }
    let files: Vec<EnsembleFixture> = serde_json::from_slice(&read("ensemble/index.json")).unwrap();
    let (clean, cells) = (ensemble_file(&files[0]), [model_cell(CASTLE).unwrap()]);
    let (run, valid) = (UnixTime(files[0].run), UnixTime(files[0].valid));
    for _ in 0..200 {
        let mut b = clean.clone();
        ends(&mut b, next(32768), next(256) as u8);
        let world = World::new();
        world.serve("https://", 200, b);
        let _ = block_on(ensemble::rain(&*world.ports().http, run, valid, &cells));
    }
}

#[test]
fn a_damaged_series_is_an_error() {
    let world = World::new();
    world.serve(PERCENTILES, 200, read("spot/temperature.nc"));
    let bytes = load(&TEMPERATURE, &world).0.into_bytes().unwrap();
    assert!(Series::open(bytes.clone()).is_ok());
    assert!(Series::open(bytes[..bytes.len() - 1].to_vec()).is_err());
    assert!(Series::open(b"SLS1".to_vec()).is_err());

    // The neighbour's row must be refused, whatever caused the mix-up.
    let series = Series::open(bytes.clone()).unwrap();
    let (first, second) = (series.header().row_range(0).unwrap(), series.header().row_range(1).unwrap());
    let owner = SiteId(bytes[first.clone()][..8].try_into().unwrap());
    assert!(series.header().read_row(&bytes[first], owner).is_ok());
    assert!(series.header().read_row(&bytes[second], owner).is_err());
    assert_eq!(series.header().row_range(28), None);
}

#[test]
fn errors_never_quote_the_data() {
    let http = replay().ports().http;
    let error = block_on(ingest::sites(&*http, &param::RAIN, (UnixTime(0), UnixTime(0)))).unwrap_err();
    assert_eq!(Fault::from(error), Fault::Network, "an unstubbed address");
    let world = World::new();
    world.on("https://", |_| Ok(HttpReply { status: 200, headers: vec![], body: "<secret>".into() }));
    let error = block_on(ingest::sites(&*world.ports().http, &param::RAIN, (UnixTime(0), UnixTime(0))));
    assert!(!format!("{error:?}").contains("secret"));
}
