//! Which laser scans exist, where they live, and who to credit.

use crate::lidar::osgrid::{self, TileSize};
use sl_patch::PatchError;
use sl_patch::raster::Bbox;
use std::sync::OnceLock;

static INDEX: &[u8] = include_bytes!("../../assets/srsp_index.bin");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    /// Ground plus buildings and trees.
    Surface,
    /// Bare ground.
    Ground,
}

/// Where an object lives. The worker maps each to a bucket or a base URL.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Store {
    /// Public S3 bucket `srsp-open-data`, eu-west-2. Range requests work.
    ScottishRemoteSensing,
    /// Our own copy: the Environment Agency has no range requests, so its files are
    /// downloaded once per 5 km square and kept. See `zip_stream`.
    England,
    /// Public S3 bucket `copernicus-dem-30m`, eu-central-1.
    Copernicus30,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectKey {
    pub store: Store,
    pub key: String,
}

/// A survey and what must be shown beside anything made from it.
#[derive(Debug, PartialEq)]
pub struct Survey {
    pub id: &'static str,
    pub name: &'static str,
    /// When it was flown, as far as its publisher says.
    pub flown: &'static str,
    pub attribution: &'static str,
    pub tiles: TileSize,
    pub cell_m: f64,
    store: Store,
    folder: &'static str,
    suffix: (&'static str, &'static str),
}

const SCOTLAND: &str = "Crown copyright Scottish Government, SEPA and Fugro";

const fn scottish(
    id: &'static str,
    name: &'static str,
    flown: &'static str,
    tiles: TileSize,
    cell_m: f64,
    folder: &'static str,
    suffix: (&'static str, &'static str),
) -> Survey {
    Survey {
        id,
        name,
        flown,
        attribution: SCOTLAND,
        tiles,
        cell_m,
        store: Store::ScottishRemoteSensing,
        folder,
        suffix,
    }
}

/// Newest first. Where they overlap, gaps in one are filled from the next. The order must
/// match `scripts/build_srsp_index.py`.
static SCOTTISH: [Survey; 9] = [
    scottish(
        "gb-sct-national",
        "Scottish National LiDAR Programme",
        "2025 onwards",
        TileSize::Km1,
        0.5,
        "national-lidar-programme",
        ("_50cm_DSM_ScotlandNationalLiDAR", "_50cm_DTM_ScotlandNationalLiDAR"),
    ),
    scottish(
        "gb-sct-coastal",
        "Scottish coastal LiDAR",
        "2025 to 2026",
        TileSize::Km1,
        0.5,
        "coastal/coastal-2025-2026",
        ("_50CM_DSM_COASTAL20252026", "_50CM_DTM_COASTAL20252026"),
    ),
    scottish(
        "gb-sct-orkney",
        "Orkney Islands Council LiDAR",
        "2023",
        TileSize::Km1,
        0.5,
        "orkney-islands-council-23",
        ("_50CM_DSM_ORKNEY2023", "_50CM_DTM_ORKNEY2023"),
    ),
    scottish(
        "gb-sct-phase-6",
        "Scottish LiDAR phase 6",
        "not stated",
        TileSize::Km5,
        0.5,
        "phase-6",
        ("_50CM_DSM_PHASE6", "_50CM_DTM_PHASE6"),
    ),
    scottish(
        "gb-sct-phase-5",
        "Scottish LiDAR phase 5",
        "2020 to 2021",
        TileSize::Km5,
        0.5,
        "phase-5",
        ("_50CM_DSM_PHASE5", "_50CM_DTM_PHASE5"),
    ),
    scottish(
        "gb-sct-phase-4",
        "Scottish LiDAR phase 4",
        "not stated",
        TileSize::Km5,
        0.5,
        "phase-4",
        ("_50CM_DSM_PHASE4", "_50CM_DTM_PHASE4"),
    ),
    scottish(
        "gb-sct-phase-3",
        "Scottish LiDAR phase 3",
        "2015 to 2019",
        TileSize::Km5,
        0.5,
        "phase-3",
        ("_50CM_DSM_PHASE3", "_50CM_DTM_PHASE3"),
    ),
    scottish(
        "gb-sct-phase-2",
        "Scottish LiDAR phase 2",
        "not stated",
        TileSize::Km10,
        1.0,
        "phase-2",
        ("_1M_DSM_PHASE2", "_1M_DTM_PHASE2"),
    ),
    scottish(
        "gb-sct-phase-1",
        "Scottish LiDAR phase 1",
        "from 2011",
        TileSize::Km10,
        1.0,
        "phase-1",
        ("_1M_DSM_PHASE1", "_1M_DTM_PHASE1"),
    ),
];

static ENGLISH: Survey = Survey {
    id: "gb-eng-composite-2022",
    name: "Environment Agency LIDAR Composite 2022 (first return)",
    flown: "2016 to 2022",
    attribution: "\u{a9} Environment Agency copyright and/or database right 2022. All rights reserved.",
    tiles: TileSize::Km5,
    cell_m: 1.0,
    store: Store::England,
    folder: "ea/2022",
    suffix: ("", ""),
};

/// One file of one survey.
#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    pub survey: &'static Survey,
    col: u32,
    row: u32,
    has_ground: bool,
}

impl Tile {
    #[must_use]
    pub fn bbox(&self) -> Bbox {
        let size = f64::from(self.survey.tiles.metres());
        let (west, south) = (f64::from(self.col) * size, f64::from(self.row) * size);
        Bbox { west, south, east: west + size, north: south + size }
    }

    /// Where to read this tile. `None` when the survey published no ground model for it.
    #[must_use]
    pub fn key(&self, model: Model) -> Option<ObjectKey> {
        if model == Model::Ground && !self.has_ground {
            return None;
        }
        let s = self.survey;
        let kind = match model {
            Model::Surface => "dsm",
            Model::Ground => "dtm",
        };
        let key = if s.store == Store::England {
            format!("{}/{kind}/{}.tif", s.folder, self.environment_agency_name()?)
        } else {
            let suffix = if model == Model::Surface { s.suffix.0 } else { s.suffix.1 };
            let name = osgrid::name(s.tiles, self.col, self.row)?;
            format!("lidar/{}/{kind}/27700/gridded/{name}{suffix}.tif", s.folder)
        };
        Some(ObjectKey { store: s.store, key })
    }

    /// Download name for English tiles, for example `TQ3575`.
    #[must_use]
    pub fn environment_agency_name(&self) -> Option<String> {
        (self.survey.store == Store::England)
            .then(|| osgrid::environment_agency_name(self.col, self.row))
            .flatten()
    }
}

/// Path on `environment.data.gov.uk` of the zip holding one English 5 km square.
#[must_use]
pub fn environment_agency_path(tile: &str, model: Model) -> String {
    let product = match model {
        Model::Surface => "lidar_composite_first_return_dsm",
        Model::Ground => "lidar_composite_dtm",
    };
    format!("/tiles/collections/survey/{product}/2022/1/{tile}")
}

/// Sorted tile ids per survey, in the order of [`SCOTTISH`].
fn index() -> Result<&'static [Vec<u32>], PatchError> {
    static PARSED: OnceLock<Option<Vec<Vec<u32>>>> = OnceLock::new();
    PARSED.get_or_init(parse_index).as_deref().ok_or(PatchError::BadAsset("survey index"))
}

fn parse_index() -> Option<Vec<Vec<u32>>> {
    let raw = miniz_oxide::inflate::decompress_to_vec_zlib(INDEX).ok()?;
    let mut bytes = raw.iter();
    let mut varint = || -> Option<u32> {
        let mut v = 0u32;
        for shift in [0, 7, 14, 21, 28] {
            let b = *bytes.next()?;
            v |= u32::from(b & 127) << shift;
            if b < 128 {
                return Some(v);
            }
        }
        None
    };
    SCOTTISH
        .iter()
        .map(|_| {
            let n = varint()?;
            let mut id = 0u32;
            (0..n)
                .map(|_| {
                    id = id.checked_add(varint()?)?;
                    Some(id)
                })
                .collect()
        })
        .collect()
}

/// Every file that might hold data in `area`, newest survey first, England last.
///
/// Scottish tiles are known to exist. English ones may not have been copied yet, or may be
/// sea: the store then answers `NotFound`.
pub fn tiles(area: Bbox) -> Result<Vec<Tile>, PatchError> {
    if !(area.west >= 0.0 && area.south >= 0.0 && area.east < 700_000.0 && area.north < 1_300_000.0) {
        return Err(PatchError::OutsideGreatBritain);
    }
    let mut out = Vec::new();
    for (survey, ids) in SCOTTISH.iter().zip(index()?) {
        for (col, row) in cells(survey.tiles, area) {
            let id = (row * 1000 + col) * 2;
            if let Ok(i) = ids.binary_search(&id).or_else(|_| ids.binary_search(&(id + 1))) {
                let has_ground = ids.get(i).is_some_and(|v| v & 1 == 1);
                out.push(Tile { survey, col, row, has_ground });
            }
        }
    }
    // Extent the Environment Agency publishes for its composite.
    let england = Bbox { west: 80_000.0, south: 4_000.0, east: 656_000.0, north: 657_601.0 };
    if area.intersects(&england) {
        let found = cells(ENGLISH.tiles, area);
        out.extend(found.map(|(col, row)| Tile { survey: &ENGLISH, col, row, has_ground: true }));
    }
    Ok(out)
}

fn cells(size: TileSize, a: Bbox) -> impl Iterator<Item = (u32, u32)> {
    let m = f64::from(size.metres());
    let span = move |lo: f64, hi: f64| (lo / m).floor() as u32..(hi / m).ceil() as u32;
    let cols = span(a.west, a.east);
    span(a.south, a.north).flat_map(move |r| cols.clone().map(move |c| (c, r)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(e: f64, n: f64) -> Vec<Tile> {
        tiles(Bbox::around(e, n, 0.4)).unwrap()
    }

    fn keys(e: f64, n: f64) -> Vec<String> {
        at(e, n).iter().map(|t| t.key(Model::Surface).unwrap().key).collect()
    }

    #[test]
    fn index_holds_every_published_tile() {
        let sizes: Vec<usize> = index().unwrap().iter().map(Vec::len).collect();
        assert_eq!(sizes, [5994, 1169, 1655, 77, 250, 420, 674, 232, 382]);
        let grounds = index().unwrap()[0].iter().filter(|id| *id & 1 == 1).count();
        assert_eq!(grounds, 5933);
    }

    #[test]
    fn edinburgh_castle_prefers_phase_5_over_phase_3() {
        let k = keys(325_160.5, 673_490.5);
        let five = k.iter().position(|k| k.ends_with("NT27SE_50CM_DSM_PHASE5.tif")).unwrap();
        let three = k.iter().position(|k| k.ends_with("NT27SE_50CM_DSM_PHASE3.tif")).unwrap();
        assert!(five < three, "{k:?}");
        assert_eq!(
            at(325_160.5, 673_490.5)[five].key(Model::Ground).unwrap().key,
            "lidar/phase-5/dtm/27700/gridded/NT27SE_50CM_DTM_PHASE5.tif"
        );
    }

    #[test]
    fn covered_and_uncovered_places() {
        for (name, e, n) in [
            ("Kelvingrove, Glasgow", 256_800.5, 666_300.5),
            ("Marischal College, Aberdeen", 394_300.5, 806_500.5),
            ("St Magnus Cathedral, Kirkwall", 344_900.5, 1_010_900.5),
            ("Inverness Castle", 266_600.5, 845_100.5),
        ] {
            assert!(!at(e, n).is_empty(), "{name}");
        }
        assert!(at(148_300.5, 843_600.5).is_empty(), "Portree has no scan yet");
    }

    #[test]
    fn greenwich_uses_our_english_copy() {
        let t = at(538_890.5, 177_330.5);
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].key(Model::Surface).unwrap().key, "ea/2022/dsm/TQ3575.tif");
        assert_eq!(t[0].survey.id, "gb-eng-composite-2022");
        assert_eq!(
            environment_agency_path("TQ3575", Model::Ground),
            "/tiles/collections/survey/lidar_composite_dtm/2022/1/TQ3575"
        );
    }

    #[test]
    fn a_window_across_a_corner_finds_four_tiles() {
        let t = tiles(Bbox::around(540_000.0, 180_000.0, 500.0)).unwrap();
        assert_eq!(t.len(), 4);
        assert!(tiles(Bbox::around(-900.0, 5.0, 10.0)).is_err());
    }
}
