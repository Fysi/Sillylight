//! Which laser scans exist, where they live, and who to credit.

use super::{
    england::EnglishFile,
    osgrid::{self, TileSize},
};
use serde::{Deserialize, Serialize};
use sl_core::{Error, LicenceClass, Result, Source, scan, source::credit};
use sl_patch::raster::Bbox;
use std::sync::OnceLock;

/// Built by `scripts/build_scan_index.py`.
static SCOTTISH_INDEX: &[u8] = include_bytes!("../../assets/srsp_index.bin");
static ENGLISH_INDEX: &[u8] = include_bytes!("england_index.bin");

const SCOTTISH_BUCKET: &str = "https://srsp-open-data.s3.eu-west-2.amazonaws.com";
const OGL: &str = "Open Government Licence v3.0";
const OGL_URL: &str = "https://www.nationalarchives.gov.uk/doc/open-government-licence/version/3/";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Model {
    /// Ground plus buildings and trees.
    Surface,
    /// Bare ground.
    Ground,
}

/// A survey and what must be shown beside anything made from it.
#[derive(Debug, PartialEq)]
pub struct Survey {
    id: &'static str,
    name: &'static str,
    /// When it was flown, as far as its publisher says. Most English squares have their own years as well.
    flown: &'static str,
    credit: &'static str,
    url: &'static str,
    tiles: TileSize,
    pub cell_m: f64,
    /// Folder and file name endings in the Scottish bucket.
    path: Option<(&'static str, &'static str, &'static str)>,
}

/// What the licence asks for when the publisher gives no wording of its own.
const PLAIN_CREDIT: &str = "Scottish Government and partners. Contains public sector information licensed under \
                            the Open Government Licence v3.0.";

const fn scottish(
    id: &'static str,
    name: &'static str,
    flown: &'static str,
    credit: &'static str,
    tiles: TileSize,
    path: (&'static str, &'static str, &'static str),
) -> Survey {
    let cell_m = if matches!(tiles, TileSize::Km10) { 1.0 } else { 0.5 };
    let url = "https://remotesensingdata.gov.scot/";
    Survey { id, name, flown, credit, url, tiles, cell_m, path: Some(path) }
}

/// Newest first. Where they overlap, gaps in one are filled from the next. The order must match
/// `scripts/build_scan_index.py`.
static SCOTTISH: [Survey; 8] = [
    scottish(
        "gb-sct-national",
        "Scottish National LiDAR Programme",
        "2025 onwards",
        PLAIN_CREDIT,
        TileSize::Km1,
        ("national-lidar-programme", "_50cm_DSM_ScotlandNationalLiDAR", "_50cm_DTM_ScotlandNationalLiDAR"),
    ),
    scottish(
        "gb-sct-coastal",
        "Scottish coastal LiDAR",
        "2025 to 2026",
        PLAIN_CREDIT,
        TileSize::Km1,
        ("coastal/coastal-2025-2026", "_50CM_DSM_COASTAL20252026", "_50CM_DTM_COASTAL20252026"),
    ),
    scottish(
        "gb-sct-phase-6",
        "Scottish LiDAR phase 6",
        "not stated",
        PLAIN_CREDIT,
        TileSize::Km5,
        ("phase-6", "_50CM_DSM_PHASE6", "_50CM_DTM_PHASE6"),
    ),
    scottish(
        "gb-sct-phase-5",
        "Scottish LiDAR phase 5",
        "2020 to 2021",
        "Crown copyright Scottish Government, SEPA and Fugro",
        TileSize::Km5,
        ("phase-5", "_50CM_DSM_PHASE5", "_50CM_DTM_PHASE5"),
    ),
    scottish(
        "gb-sct-phase-4",
        "Scottish LiDAR phase 4",
        "not stated",
        PLAIN_CREDIT,
        TileSize::Km5,
        ("phase-4", "_50CM_DSM_PHASE4", "_50CM_DTM_PHASE4"),
    ),
    scottish(
        "gb-sct-phase-3",
        "Scottish LiDAR phase 3",
        "2015 to 2019",
        PLAIN_CREDIT,
        TileSize::Km5,
        ("phase-3", "_50CM_DSM_PHASE3", "_50CM_DTM_PHASE3"),
    ),
    scottish(
        "gb-sct-phase-2",
        "Scottish LiDAR phase 2",
        "not stated",
        PLAIN_CREDIT,
        TileSize::Km10,
        ("phase-2", "_1M_DSM_PHASE2", "_1M_DTM_PHASE2"),
    ),
    scottish(
        "gb-sct-phase-1",
        "Scottish LiDAR phase 1",
        "from 2011",
        PLAIN_CREDIT,
        TileSize::Km10,
        ("phase-1", "_1M_DSM_PHASE1", "_1M_DTM_PHASE1"),
    ),
];

static ENGLISH: Survey = Survey {
    id: "gb-eng-composite-2022",
    name: "Environment Agency LIDAR Composite 2022",
    flown: "2022 or earlier",
    credit: "\u{a9} Environment Agency copyright and/or database right 2022. All rights reserved.",
    url: "https://environment.data.gov.uk/survey",
    tiles: TileSize::Km5,
    cell_m: 1.0,
    path: None,
};

/// Credit for the hills beyond the laser scan.
pub fn hills_source() -> Source {
    Source {
        id: "copernicus-dem-glo-30".into(),
        name: "Copernicus DEM GLO-30".into(),
        credit: "Produced using Copernicus WorldDEM-30 \u{a9} DLR e.V. 2010-2014 and \u{a9} Airbus Defence and \
                 Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved"
            .into(),
        licence: "Copernicus DEM licence".into(),
        licence_url: "https://dataspace.copernicus.eu/explore-data/data-collections/\
                      copernicus-contributing-missions/collections-description/COP-DEM"
            .into(),
        url: "https://registry.opendata.aws/copernicus-dem/".into(),
        class: LicenceClass::Open,
        modified: true,
    }
}

/// First and last year.
type Years = (u32, u32);

/// One file name of one survey. It stands for up to two files: the surface and the ground.
#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    pub survey: &'static Survey,
    col: u32,
    row: u32,
    pub has_surface: bool,
    pub has_ground: bool,
    years: Option<Years>,
}

/// Where one file is read from.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    /// A public bucket that answers range requests.
    Public(String),
    /// Our own copy: the Environment Agency only sends whole files.
    Copied(EnglishFile),
}

impl Tile {
    #[must_use]
    pub fn bbox(&self) -> Bbox {
        let size = f64::from(self.survey.tiles.metres());
        let (west, south) = (f64::from(self.col) * size, f64::from(self.row) * size);
        Bbox { west, south, east: west + size, north: south + size }
    }

    /// Where to read one model. `None` when nobody published it.
    #[must_use]
    pub fn place(&self, model: Model) -> Option<Place> {
        let (exists, kind) = match model {
            Model::Surface => (self.has_surface, "dsm"),
            Model::Ground => (self.has_ground, "dtm"),
        };
        if !exists {
            return None;
        }
        let Some((folder, surface, ground)) = self.survey.path else {
            return Some(Place::Copied(EnglishFile { col: self.col, row: self.row, model }));
        };
        let ending = if model == Model::Surface { surface } else { ground };
        let name = osgrid::name(self.survey.tiles, self.col, self.row)?;
        Some(Place::Public(format!(
            "{SCOTTISH_BUCKET}/lidar/{folder}/{kind}/27700/gridded/{name}{ending}.tif"
        )))
    }

    #[must_use]
    pub fn describe(&self) -> scan::Survey {
        scan::Survey {
            id: self.survey.id.to_owned(),
            name: self.survey.name.to_owned(),
            flown: self.flown(self.years),
            cell_m: self.survey.cell_m as f32,
        }
    }

    fn flown(&self, years: Option<Years>) -> String {
        match years {
            Some((first, last)) if first == last => first.to_string(),
            Some((first, last)) => format!("{first} to {last}"),
            None => self.survey.flown.to_owned(),
        }
    }

    fn source(&self, years: Option<Years>) -> Source {
        Source {
            id: self.survey.id.into(),
            name: format!("{}, flown {}", self.survey.name, self.flown(years)).into(),
            credit: self.survey.credit.into(),
            licence: OGL.into(),
            licence_url: OGL_URL.into(),
            url: self.survey.url.into(),
            class: LicenceClass::Open,
            modified: true,
        }
    }
}

/// One credit for each survey among `tiles`, in their order. Squares of one survey can have been flown in
/// different years, so it names the first and the last.
pub fn sources(tiles: &[&Tile]) -> Vec<Source> {
    let mut list = Vec::new();
    for tile in tiles {
        let years = tiles.iter().filter(|t| t.survey == tile.survey).filter_map(|t| t.years);
        let years = years.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)));
        credit(&mut list, [tile.source(years)]);
    }
    list
}

struct Index {
    /// Sorted tile ids for each survey, in the order of [`SCOTTISH`].
    scottish: Vec<Vec<u32>>,
    /// Sorted by tile id.
    english: Vec<(u32, Option<Years>)>,
}

fn index() -> Result<&'static Index> {
    static PARSED: OnceLock<Option<Index>> = OnceLock::new();
    PARSED.get_or_init(parse_index).as_ref().ok_or(Error::Internal("scan index"))
}

fn parse_index() -> Option<Index> {
    let mut scotland =
        Numbers(miniz_oxide::inflate::decompress_to_vec_zlib(SCOTTISH_INDEX).ok()?.into_iter());
    let mut england = Numbers(miniz_oxide::inflate::decompress_to_vec_zlib(ENGLISH_INDEX).ok()?.into_iter());
    let plain = |_: &mut Numbers| Some(());
    let ids = |rows: Vec<(u32, ())>| rows.into_iter().map(|(id, ())| id).collect();
    let scottish = SCOTTISH.iter().map(|_| scotland.tiles(plain).map(ids)).collect::<Option<_>>()?;
    let english = england.tiles(|years| {
        let (first, last) = (years.next()?, years.next()?);
        Some((last > 0).then_some((2000 + first, 2000 + last)))
    })?;
    Some(Index { scottish, english })
}

/// Variable-length integers, seven bits to a byte.
struct Numbers(std::vec::IntoIter<u8>);

impl Numbers {
    fn next(&mut self) -> Option<u32> {
        let mut value = 0u32;
        for shift in [0, 7, 14, 21, 28] {
            let byte = self.0.next()?;
            value |= u32::from(byte & 127) << shift;
            if byte < 128 {
                return Some(value);
            }
        }
        None
    }

    /// A count, then for each tile the step from the last id and whatever `extra` reads.
    fn tiles<T>(&mut self, extra: impl Fn(&mut Self) -> Option<T>) -> Option<Vec<(u32, T)>> {
        let mut id = 0u32;
        let count = self.next()?;
        (0..count)
            .map(|_| {
                id = id.checked_add(self.next()?)?;
                Some((id, extra(self)?))
            })
            .collect()
    }
}

/// Every tile that might hold data in `area`, newest survey first, England last. Wales, Northern Ireland and
/// Orkney have none.
pub fn tiles(area: Bbox) -> Result<Vec<Tile>> {
    if !(area.west >= 0.0 && area.south >= 0.0 && area.east < 700_000.0 && area.north < 1_300_000.0) {
        return Err(Error::NotCovered);
    }
    let index = index()?;
    let mut out = Vec::new();
    for (survey, ids) in SCOTTISH.iter().zip(&index.scottish) {
        for (col, row) in cells(survey.tiles, area) {
            if let Ok(at) = ids.binary_search_by_key(&(row * 1000 + col), |id| id / 2) {
                let has_ground = ids.get(at).is_some_and(|id| id % 2 == 1);
                out.push(Tile { survey, col, row, has_surface: true, has_ground, years: None });
            }
        }
    }
    for (col, row) in cells(ENGLISH.tiles, area) {
        if let Ok(at) = index.english.binary_search_by_key(&(row * 1000 + col), |(id, _)| id / 2) {
            let (id, years) = index.english.get(at).copied().unwrap_or_default();
            let has_ground = id % 2 == 1;
            out.push(Tile { survey: &ENGLISH, col, row, has_surface: true, has_ground, years });
        }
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
        tiles(Bbox { west: e, south: n, east: e, north: n }.grown(0.4)).unwrap()
    }

    fn urls(e: f64, n: f64, model: Model) -> Vec<String> {
        let places = at(e, n).into_iter().filter_map(|t| t.place(model));
        places.filter_map(|p| if let Place::Public(url) = p { Some(url) } else { None }).collect()
    }

    /// Counts from the bucket's own listing and the Agency's catalogue, as the build script printed them.
    #[test]
    fn the_indexes_hold_every_published_tile() {
        let index = index().unwrap();
        let sizes: Vec<usize> = index.scottish.iter().map(Vec::len).collect();
        assert_eq!(sizes, [5994, 1169, 77, 250, 420, 674, 232, 376]);
        let with_ground = |ids: &mut dyn Iterator<Item = u32>| ids.filter(|id| id % 2 == 1).count();
        assert_eq!(with_ground(&mut index.scottish[0].iter().copied()), 5933);
        assert_eq!(index.english.len(), 5734);
        assert_eq!(with_ground(&mut index.english.iter().map(|(id, _)| *id)), 5725);
    }

    #[test]
    fn edinburgh_castle_prefers_phase_5_over_phase_3() {
        let surface = urls(325_160.5, 673_490.5, Model::Surface);
        let place = |ending: &str| surface.iter().position(|url| url.ends_with(ending)).unwrap();
        assert!(place("NT27SE_50CM_DSM_PHASE5.tif") < place("NT27SE_50CM_DSM_PHASE3.tif"), "{surface:?}");
        let ground = "https://srsp-open-data.s3.eu-west-2.amazonaws.com/lidar/phase-5/dtm/27700/gridded/\
                      NT27SE_50CM_DTM_PHASE5.tif";
        assert!(urls(325_160.5, 673_490.5, Model::Ground).contains(&ground.to_owned()));
    }

    #[test]
    fn covered_and_uncovered_places() {
        for (name, covered, e, n) in [
            ("Kelvingrove, Glasgow", true, 256_800.5, 666_300.5),
            // There is a file, but its flight stopped 3.5 km short. Only reading it tells.
            ("Marischal College, Aberdeen", true, 394_300.5, 806_500.5),
            ("Inverness Castle", true, 266_600.5, 845_100.5),
            ("Keswick Museum", true, 326_900.5, 523_700.5),
            ("Truro Cathedral", true, 182_600.5, 44_900.5),
            ("Portree has no scan yet", false, 148_300.5, 843_600.5),
            ("St Magnus Cathedral, Kirkwall", false, 344_900.5, 1_010_900.5),
            ("Cardiff Castle", false, 318_100.5, 176_600.5),
            ("Caernarfon Castle", false, 247_700.5, 362_600.5),
            ("Belfast City Hall", false, 146_300.5, 529_400.5),
        ] {
            assert_eq!(!at(e, n).is_empty(), covered, "{name}");
        }
    }

    /// 61 national squares were published without a ground model.
    #[test]
    fn ground_comes_from_an_older_survey_or_not_at_all() {
        let by_the_mull_of_galloway = at(216_500.5, 535_500.5);
        assert_eq!(by_the_mull_of_galloway[0].survey.id, "gb-sct-national");
        assert_eq!(by_the_mull_of_galloway[0].place(Model::Ground), None);
        let ground = urls(216_500.5, 535_500.5, Model::Ground);
        assert_eq!(ground.len(), 1);
        assert!(ground[0].contains("/phase-3/dtm/"), "{ground:?}");
        // By the Mull of Kintyre there is nothing older.
        assert_eq!(urls(165_500.5, 606_500.5, Model::Surface).len(), 1);
        assert!(urls(165_500.5, 606_500.5, Model::Ground).is_empty());
    }

    #[test]
    fn greenwich_uses_our_english_copy_and_knows_when_it_was_flown() {
        let tiles = at(538_890.5, 177_330.5);
        assert_eq!(tiles.len(), 1);
        let file = EnglishFile { col: 107, row: 35, model: Model::Surface };
        assert_eq!(tiles[0].place(Model::Surface), Some(Place::Copied(file)));
        // The Agency's survey index lists flights for 2018 and 2020 over this square.
        assert_eq!(tiles[0].describe().flown, "2018 to 2020");
    }

    #[test]
    fn one_credit_covers_squares_flown_in_different_years() {
        let greenwich = &at(538_890.5, 177_330.5)[0];
        let mut later = greenwich.clone();
        later.years = Some((2021, 2022));
        let credits = sources(&[&later, greenwich]);
        assert_eq!(credits.len(), 1);
        assert_eq!(credits[0].name, "Environment Agency LIDAR Composite 2022, flown 2018 to 2022");
    }

    #[test]
    fn a_window_across_a_corner_finds_four_tiles() {
        let corner = |e: f64, n: f64| Bbox { west: e, south: n, east: e, north: n }.grown(500.0);
        assert_eq!(tiles(corner(540_000.0, 180_000.0)).unwrap().len(), 4);
        assert_eq!(tiles(corner(-900.0, 5.0)), Err(Error::NotCovered));
    }
}
