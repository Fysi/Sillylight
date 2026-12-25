//! Made-up scans in the shape of the real ones, where the right answers are plain geometry.

#![allow(dead_code, reason = "each test binary uses part of this")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "helpers outside #[test] functions, which clippy.toml does not exempt"
)]

use sl_core::{
    ExactPin, Job, LatLon, Patch, PatchMaker, Ports, Preview, Region, Result, Scan,
    scan::{PatchPoint, StandingOn},
};
use sl_patch::solar::sun_position;
use sl_region_gb::Gb;
use sl_testkit::{NOON, World, reply};

pub const SCOTLAND: &str = "https://srsp-open-data.s3.eu-west-2.amazonaws.com/";
pub const HILLS: &str = "https://copernicus-dem-30m.s3.eu-central-1.amazonaws.com/";
pub const AGENCY: &str = "https://environment.data.gov.uk/";
pub const STORE: &str = "gb/lidar/england-2022/";
/// How S3 says that there is no such file.
pub const NO_SUCH_KEY: &str = "<Error><Code>NoSuchKey</Code></Error>";

/// Metres above sea level of every made-up lawn.
pub const GROUND: f32 = 30.0;

/// National Grid position of a middle that scenes are built around, and its latitude and longitude. Those come from
/// Ordnance Survey's full 1 km OSTN15 file and PROJ's Transverse Mercator, not from the code under test.
#[derive(Clone, Copy)]
pub struct Spot {
    pub e: f64,
    pub n: f64,
    at: LatLon,
    /// Degrees of latitude and longitude for 100 m east, then for 100 m north.
    east: (f64, f64),
    north: (f64, f64),
}

/// The Royal Observatory, inside England's square TQ3575.
pub const GREENWICH: Spot = Spot {
    e: 538_888.5,
    n: 177_320.5,
    at: LatLon { lat: 51.477_800_73, lon: -0.001_397_30 },
    east: (-0.000_024_52, 0.001_439_00),
    north: (0.000_898_62, 0.000_039_31),
};

/// The water of West India South Dock at Canary Wharf, 4.5 m inside TQ3575 with TQ3580 to the north.
pub const SEAM: Spot = Spot {
    e: 537_600.5,
    n: 179_995.5,
    at: LatLon { lat: 51.502_153_56, lon: -0.018_889_49 },
    east: (-0.000_024_36, 0.001_439_84),
    north: (0.000_898_64, 0.000_039_00),
};

/// The top of Arthur's Seat in Holyrood Park, Edinburgh, inside Scotland's phase 5 square NT27SE.
pub const HOLYROOD: Spot = Spot {
    e: 327_540.25,
    n: 672_940.25,
    at: LatLon { lat: 55.944_015_53, lon: -3.161_710_32 },
    east: (0.000_015_05, 0.001_600_68),
    north: (0.000_898_27, -0.000_026_91),
};

impl Spot {
    /// The pin that many metres east and north of the middle.
    pub fn pin(&self, east: f64, north: f64) -> ExactPin {
        let shift = |e: f64, n: f64| (east * e + north * n) / 100.0;
        let (lat, lon) = (shift(self.east.0, self.north.0), shift(self.east.1, self.north.1));
        ExactPin::new(self.at.lat + lat, self.at.lon + lon).unwrap()
    }

    pub fn grid(&self) -> (f64, f64) {
        (self.e, self.n)
    }

    pub fn lat_lon(&self) -> LatLon {
        self.at
    }
}

/// A test world with the scans in it, and the country that reads them.
pub struct Scans {
    pub world: World,
    pub gb: Gb,
}

impl Scans {
    /// No scans, and sea instead of hills.
    pub fn none() -> Self {
        let world = World::new();
        world.on(HILLS, |_| Ok(reply(404, NO_SUCH_KEY)));
        Self { world, gb: Gb::default() }
    }

    /// Greenwich, already copied. Heights are metres above the lawn, by metres east and north of [`GREENWICH`].
    pub fn greenwich(above: impl Fn(f64, f64) -> f32) -> Self {
        let scans = Self::none();
        let surface = |e: f64, n: f64| GROUND + above(e - GREENWICH.e, n - GREENWICH.n);
        scans.copied("TQ3575", "surface", english(535_000.0, 175_000.0, GREENWICH, surface));
        scans.copied("TQ3575", "ground", english(535_000.0, 175_000.0, GREENWICH, |_, _| GROUND));
        scans
    }

    /// Holyrood, in half-metre cells with the publisher's smaller versions.
    pub fn holyrood(above: impl Fn(f64, f64) -> f32) -> Self {
        let scans = Self::none();
        let square = |at: &dyn Fn(f64, f64) -> f32| {
            geotiff::<128>(325_000.0, 670_000.0, 5000.0, &[0.5, 1.0], HOLYROOD.grid(), at)
        };
        let surface = square(&|e, n| GROUND + above(e - HOLYROOD.e, n - HOLYROOD.n));
        let phase_5 = format!("{SCOTLAND}lidar/phase-5/");
        scans.world.serve(&format!("{phase_5}dsm/27700/gridded/NT27SE_50CM_DSM_PHASE5.tif"), 200, surface);
        let ground = square(&|_, _| GROUND);
        scans.world.serve(&format!("{phase_5}dtm/27700/gridded/NT27SE_50CM_DTM_PHASE5.tif"), 200, ground);
        scans
    }

    /// The surface of the same square as an older survey saw it.
    pub fn older_holyrood(&self, above: impl Fn(f64, f64) -> f32) {
        let at = |e: f64, n: f64| GROUND + above(e - HOLYROOD.e, n - HOLYROOD.n);
        let tif = geotiff::<128>(325_000.0, 670_000.0, 5000.0, &[0.5, 1.0], HOLYROOD.grid(), &at);
        let url = format!("{SCOTLAND}lidar/phase-3/dsm/27700/gridded/NT27SE_50CM_DSM_PHASE3.tif");
        self.world.serve(&url, 200, tif);
    }

    /// Puts an English file in our bucket as if a job had copied it.
    pub fn copied(&self, square: &str, model: &str, tif: Vec<u8>) {
        let key = format!("{STORE}{square}/{model}");
        let row = format!(r#"{{"stored":{{"bytes":{}}}}}"#, tif.len());
        let mut state = self.world.state();
        state.blobs.insert(format!("{key}.tif"), tif.into());
        state.db.states.insert(key, (row, NOON));
    }

    pub fn ports(&self) -> Ports {
        self.world.ports()
    }

    pub fn maker(&self) -> &dyn PatchMaker {
        self.gb.patch_maker().unwrap()
    }

    pub async fn check(&self, pin: &ExactPin) -> Result<Scan<()>> {
        self.maker().check(&self.ports(), pin).await
    }

    pub async fn preview(&self, pin: &ExactPin) -> Preview {
        ready(self.maker().preview(&self.ports(), pin).await)
    }

    pub async fn build(&self, pin: &ExactPin) -> Patch {
        ready(self.maker().build(&self.ports(), pin, StandingOn::Ground).await)
    }

    /// Runs what is on the queue now, and says how each job ended.
    pub async fn run_jobs(&self) -> Vec<Result<()>> {
        let jobs = std::mem::take(&mut self.world.state().jobs);
        let mut ended = Vec::new();
        for job in jobs {
            let Job::Region { region, job } = job else { panic!("not a region's job") };
            assert_eq!(region, "gb");
            let ports = self.ports();
            let now = ports.clock.now();
            ended.push(self.gb.run_job(&ports, job, now).await);
        }
        ended
    }
}

pub fn ready<T>(answer: Result<Scan<T>>) -> T {
    match answer {
        Ok(Scan::Ready(made)) => made,
        other => panic!("not ready: {:?}", other.map(|scan| scan.map(|_| "ready"))),
    }
}

/// Skyline height in degrees at a true bearing, by the nearest reading.
pub fn height_at(point: &PatchPoint, bearing: f64) -> f64 {
    let i = (bearing.rem_euclid(360.0) * 2.0).round() as usize % Patch::BEARINGS;
    f64::from(point.skyline_cdeg[i]) / 100.0
}

/// 21 June and 21 December 2027, from midnight UTC.
pub const JUNE: i64 = 1_813_536_000;
pub const DECEMBER: i64 = 1_829_347_200;

/// Minutes in one day when the middle of the sun is above the skyline.
pub fn sun_minutes(point: &PatchPoint, day: i64, at: LatLon) -> usize {
    let suns = (0..1440).map(|minute| sun_position(day + minute * 60, at));
    suns.filter(|sun| sun.altitude > height_at(point, sun.azimuth)).filter(|sun| sun.altitude > 0.0).count()
}

/// An English 5 km square of 1 m cells, by its south-west corner.
pub fn english(west: f64, south: f64, near: Spot, at: impl Fn(f64, f64) -> f32) -> Vec<u8> {
    geotiff::<128>(west, south, 5000.0, &[1.0], (near.e, near.n), &at)
}

/// Writes a GeoTIFF in tiles `T` cells wide, with one level for each cell size, uncompressed. Only the 1.2 km around `near` is worked
/// out, or 240 m where a coarser level follows. Beyond that is whatever stands in the north-west corner.
pub fn geotiff<const T: usize>(
    west: f64,
    south: f64,
    size_m: f64,
    cells: &[f64],
    near: (f64, f64),
    at: &dyn Fn(f64, f64) -> f32,
) -> Vec<u8> {
    const TAGS: usize = 13;
    let north = south + size_m;
    let mut out = b"II*\0\0\0\0\0".to_vec();
    let far_at = out.len();
    out.extend((0..T * T).flat_map(|_| at(west + 0.25, north - 0.25).to_le_bytes()));
    // Where the last index said the next one is.
    let mut link = 4;
    for (level, cell) in cells.iter().enumerate() {
        let across = (size_m / cell) as usize;
        let tiles = across.div_ceil(T);
        let reach = if level + 1 < cells.len() { 120.0 } else { 600.0 };
        let mut offsets = Vec::new();
        for (row, col) in (0..tiles).flat_map(|row| (0..tiles).map(move |col| (row, col))) {
            let width = T as f64 * cell;
            let (left, top) = (west + col as f64 * width, north - row as f64 * width);
            let far = left > near.0 + reach
                || left + width < near.0 - reach
                || top < near.1 - reach
                || top - width > near.1 + reach;
            if far {
                offsets.push(far_at);
                continue;
            }
            offsets.push(out.len());
            for i in 0..T * T {
                let (x, y) = ((i % T) as f64 + 0.5, (i / T) as f64 + 0.5);
                out.extend(at(left + x * cell, top - y * cell).to_le_bytes());
            }
        }
        let offsets_at = out.len();
        offsets.iter().for_each(|o| out.extend((*o as u32).to_le_bytes()));
        let counts_at = out.len();
        offsets.iter().for_each(|_| out.extend(((T * T * 4) as u32).to_le_bytes()));
        let place_at = out.len();
        for v in [*cell, *cell, 0.0, 0.0, 0.0, 0.0, west, north, 0.0] {
            out.extend(v.to_le_bytes());
        }
        let index_at = out.len() as u32;
        out[link..link + 4].copy_from_slice(&index_at.to_le_bytes());
        out.extend((TAGS as u16).to_le_bytes());
        let mut tag = |id: u16, kind: u16, count: usize, value: usize| {
            out.extend(id.to_le_bytes());
            out.extend(kind.to_le_bytes());
            out.extend((count as u32).to_le_bytes());
            out.extend((value as u32).to_le_bytes());
        };
        tag(256, 4, 1, across);
        tag(257, 4, 1, across);
        tag(258, 3, 1, 32);
        tag(259, 3, 1, 1);
        tag(277, 3, 1, 1);
        tag(317, 3, 1, 1);
        tag(322, 3, 1, T);
        tag(323, 3, 1, T);
        tag(324, 4, offsets.len(), offsets_at);
        tag(325, 4, offsets.len(), counts_at);
        tag(339, 3, 1, 3);
        tag(33550, 12, 3, place_at);
        tag(33922, 12, 6, place_at + 24);
        link = out.len();
        out.extend(0u32.to_le_bytes());
    }
    out
}

/// A zip laid out the way the Environment Agency's server writes them.
pub fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    for (name, body) in files {
        let packed = miniz_oxide::deflate::compress_to_vec(body, 1);
        out.extend(b"PK\x03\x04");
        out.extend([20, 0, 8, 0, 8, 0, 0, 0, 0, 0]);
        out.extend([0; 12]);
        out.extend((name.len() as u16).to_le_bytes());
        out.extend([0, 0]);
        out.extend(name.as_bytes());
        out.extend(&packed);
        out.extend(b"PK\x07\x08");
        out.extend(crc32(body).to_le_bytes());
        out.extend((packed.len() as u32).to_le_bytes());
        out.extend((body.len() as u32).to_le_bytes());
    }
    out
}

fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0u32, |crc, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |c, _| if c & 1 == 1 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 })
    })
}
