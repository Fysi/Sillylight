//! From a pin to a [`Patch`]: decide what to read, read it, work out the geometry.

use crate::lidar::coords::{GridPoint, grid_convergence, to_latlon};
use crate::lidar::survey::{self, Model, ObjectKey, Store, Survey};
use futures_util::future::{join3, try_join_all};
use sl_core::LatLon;
use sl_patch::PatchError;
use sl_patch::far::{self, FarTerrain};
use sl_patch::hillshade;
use sl_patch::horizon::{Eye, steepest_slope};
use sl_patch::raster::{Bbox, Raster};
use sl_patch::shelter::REACH_M;
use sl_patch::skyline::Skyline;
use sl_patch::source::RangeSource;
use sl_patch::tiff::Tiff;

/// Height of the eye above the ground: somebody standing, or the top of a windscreen.
pub const EYE_M: f64 = 1.5;
/// Half-metre detail out to here, where a roof edge moves the answer most.
const DETAIL_M: f64 = 100.0;
const DETAIL_CELL: f64 = 0.5;
const SCAN_M: f64 = far::NEAR_EDGE_M;
const SCAN_CELL: f64 = 1.0;
/// Taller than this at the pin means a roof or a tree, not a patio.
const ON_TOP_OF_M: f64 = 2.0;
/// Cables, lamp posts and masts taller than this are not walls.
const THIN_M: f32 = 4.0;
/// Distance to the eight extra points.
const NEIGHBOUR_M: f64 = 1.0;
const PREVIEW_MIN_M: f64 = 64.0;
const PREVIEW_MAX_M: f64 = 512.0;

/// Opens files by key. The worker implements this over fetch and R2.
pub trait Files {
    type Source: RangeSource;
    fn open(&self, key: &ObjectKey) -> Self::Source;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum StandingOn {
    /// Eye 1.5 m above bare ground.
    #[default]
    Ground,
    /// Eye 1.5 m above whatever the scan saw: a roof terrace.
    Surface,
}

/// Everything worth keeping about one spot. Contains no coordinate.
#[derive(Clone)]
pub struct Patch {
    /// The pin first, then up to eight points a metre away.
    pub skylines: Vec<Skyline>,
    /// Only what stands within 100 m of the pin, for wind.
    pub nearby: Skyline,
    pub ground_m: f64,
    /// Height of the roof or tree over the pin, when there is one.
    pub covered_by_m: Option<f64>,
    pub survey: &'static Survey,
    /// Share of the 500 m circle's square that has laser data, 0 to 1.
    pub scan_coverage: f64,
}

/// A picture to place a pin on. `west` and `north` are the outer top-left corner.
pub struct Preview {
    pub png: Vec<u8>,
    pub west: f64,
    pub north: f64,
    pub cell_m: f64,
    pub width: u32,
    pub height: u32,
    pub survey: &'static Survey,
}

/// Draws the relief around a point. `cell_m` is 0.5 or 1; where the scan is coarser than
/// that, the picture is drawn at the scan's own size rather than stretched.
pub async fn preview<F: Files>(
    files: &F,
    centre: GridPoint,
    size_m: f64,
    cell_m: f64,
) -> Result<Preview, PatchError> {
    if !(PREVIEW_MIN_M..=PREVIEW_MAX_M).contains(&size_m) || !(0.5..=1.0).contains(&cell_m) {
        return Err(PatchError::TooLarge("preview"));
    }
    let west = (centre.e - size_m / 2.0).round();
    let south = (centre.n - size_m / 2.0).round();
    let area = Bbox { west, south, east: west + size_m, north: south + size_m };
    let finest = survey::tiles(area)?.iter().map(|t| t.survey.cell_m).fold(f64::INFINITY, f64::min);
    let cell_m = if finest.is_finite() { cell_m.max(finest) } else { cell_m };
    let mut picture = [Raster::covering(area, cell_m)?];
    let survey = mosaic(files, Model::Surface, &mut picture, centre).await?;
    let [r] = picture;
    Ok(Preview {
        png: hillshade::png(&r)?,
        west: r.x0,
        north: r.y0,
        cell_m,
        width: r.w as u32,
        height: r.h as u32,
        survey: survey.ok_or(PatchError::NoCoverage)?,
    })
}

/// Works out one patch. The pin is used here and not returned.
pub async fn build<F: Files>(files: &F, pin: GridPoint, standing: StandingOn) -> Result<Patch, PatchError> {
    let at = to_latlon(pin)?;
    let gamma = grid_convergence(at)?;
    let mut surface = [
        Raster::covering(Bbox::around(pin.e, pin.n, DETAIL_M), DETAIL_CELL)?,
        Raster::covering(Bbox::around(pin.e, pin.n, SCAN_M), SCAN_CELL)?,
    ];
    let mut ground = [Raster::covering(Bbox::around(pin.e, pin.n, 4.0), DETAIL_CELL)?];
    let (surveyed, grounded, hills) = join3(
        mosaic(files, Model::Surface, &mut surface, pin),
        mosaic(files, Model::Ground, &mut ground, pin),
        hills(files, at),
    )
    .await;
    grounded?;
    let survey = surveyed?.ok_or(PatchError::NoCoverage)?;
    let hills = hills?;
    let ([mut detail, mut wide], [ground]) = (surface, ground);
    detail.drop_thin_objects(THIN_M);
    wide.drop_thin_objects(THIN_M);

    let top = detail.at(pin.e, pin.n).map(f64::from);
    let floor = nearest_height(&ground, pin).or(top).ok_or(PatchError::NoCoverage)?;
    let cover = top.map(|t| t - floor).filter(|c| *c > ON_TOP_OF_M);
    let base = |p: GridPoint| match standing {
        StandingOn::Ground => nearest_height(&ground, p).unwrap_or(floor),
        StandingOn::Surface => detail.at(p.e, p.n).map_or(floor, f64::from),
    };

    // Hills are far enough away that one reading serves all nine points.
    let hills = Skyline::from_slopes(|b| hills.steepest_slope(at, floor + EYE_M, b));
    let look = |p: GridPoint| {
        let eye = Eye { e: p.e, n: p.n, z: base(p) + EYE_M };
        let near = Skyline::from_slopes(|b| steepest_slope(&detail, eye, b + gamma, 0.0, REACH_M));
        let rest = Skyline::from_slopes(|b| steepest_slope(&wide, eye, b + gamma, REACH_M, SCAN_M));
        (near.highest(&rest).highest(&hills), near)
    };
    let (centre, nearby) = look(pin);
    let mut skylines = vec![centre];
    for p in neighbours(pin) {
        // A point inside next door's wall says nothing about the patio beside it.
        let height = detail.at(p.e, p.n).map_or(0.0, |t| f64::from(t) - base(p));
        if standing == StandingOn::Ground && cover.is_none() && height > ON_TOP_OF_M {
            continue;
        }
        skylines.push(look(p).0);
    }
    Ok(Patch {
        skylines,
        nearby,
        ground_m: floor,
        covered_by_m: cover,
        survey,
        scan_coverage: wide.coverage(wide.bbox()),
    })
}

fn neighbours(p: GridPoint) -> impl Iterator<Item = GridPoint> {
    (0..8).map(move |i| {
        let (sin, cos) = (f64::from(i) * 45.0).to_radians().sin_cos();
        GridPoint { e: p.e + NEIGHBOUR_M * sin, n: p.n + NEIGHBOUR_M * cos }
    })
}

/// Ground height at a point, or the closest reading within the small ground window.
fn nearest_height(ground: &Raster, p: GridPoint) -> Option<f64> {
    if let Some(h) = ground.at(p.e, p.n) {
        return Some(f64::from(h));
    }
    let (cx, cy) = ground.cell_of(p.e, p.n);
    let reach = ground.w.max(ground.h) as i64;
    (-reach..=reach)
        .flat_map(|dy| (-reach..=reach).map(move |dx| (dx, dy)))
        .filter_map(|(dx, dy)| Some((dx * dx + dy * dy, ground.get(cx + dx, cy + dy)?)))
        .min_by_key(|(d, _)| *d)
        .map(|(_, h)| f64::from(h))
}

/// Fills every raster from the surveys covering the largest one, newest first. Returns the
/// survey that supplied the pin's own cell, or failing that the first that supplied anything.
async fn mosaic<F: Files>(
    files: &F,
    model: Model,
    targets: &mut [Raster],
    pin: GridPoint,
) -> Result<Option<&'static Survey>, PatchError> {
    let Some(area) = targets.iter().map(Raster::bbox).reduce(union) else { return Ok(None) };
    let has_pin = |t: &[Raster]| t.first().is_some_and(|r| r.at(pin.e, pin.n).is_some());
    let (mut any, mut at_pin) = (None, None);
    for tile in survey::tiles(area)? {
        let bounds = tile.bbox();
        let gap = |r: &Raster| {
            let b = intersection(r.bbox(), bounds);
            b.is_some_and(|b| r.coverage(b) < 1.0)
        };
        if !targets.iter().any(gap) {
            continue;
        }
        let Some(key) = tile.key(model) else { continue };
        let file = match Tiff::open(files.open(&key)).await {
            Ok(f) => f,
            Err(PatchError::NotFound) => continue,
            Err(e) => return Err(e),
        };
        let had_pin = has_pin(targets);
        // Widest first, so a file with one resolution is read once and used for both.
        let mut read: Vec<(f64, Raster)> = Vec::new();
        for target in targets.iter_mut().rev() {
            if !gap(target) {
                continue;
            }
            let Some(level) = file.level_for(target.sx) else { continue };
            if let Some((_, done)) = read.iter().find(|(cell, _)| *cell == level.sx) {
                target.fill_from(done);
            } else if let Some(fresh) = file.read(level, target.bbox()).await? {
                target.fill_from(&fresh);
                read.push((level.sx, fresh));
            }
        }
        let useful = read.iter().any(|(_, r)| r.cells().iter().any(|c| !c.is_nan()));
        if useful {
            any = any.or(Some(tile.survey));
        }
        if !had_pin && has_pin(targets) {
            at_pin = Some(tile.survey);
        }
    }
    Ok(at_pin.or(any))
}

fn union(a: Bbox, b: Bbox) -> Bbox {
    Bbox {
        west: a.west.min(b.west),
        south: a.south.min(b.south),
        east: a.east.max(b.east),
        north: a.north.max(b.north),
    }
}

fn intersection(a: Bbox, b: Bbox) -> Option<Bbox> {
    a.intersects(&b).then(|| Bbox {
        west: a.west.max(b.west),
        south: a.south.max(b.south),
        east: a.east.min(b.east),
        north: a.north.min(b.north),
    })
}

async fn hills<F: Files>(files: &F, at: LatLon) -> Result<FarTerrain, PatchError> {
    let wide = far::degrees_around(at, far::FAR_EDGE_M + 500.0);
    let close = far::degrees_around(at, far::FINE_EDGE_M + 500.0);
    let read = far::tiles(wide).into_iter().map(|(lat, lon)| async move {
        let key = ObjectKey { store: Store::Copernicus30, key: far::tile_key(lat, lon) };
        let file = match Tiff::open(files.open(&key)).await {
            Ok(f) => f,
            // The publisher leaves out tiles that are all sea.
            Err(PatchError::NotFound) => return Ok((None, None)),
            Err(e) => return Err(e),
        };
        // Finest first: full, /2, /4, /8.
        let level = |back: usize| file.levels.iter().rev().nth(back);
        let (Some(coarse), Some(fine)) = (level(0), level(1)) else {
            return Err(PatchError::BadTiff("no overviews"));
        };
        let coarse = file.read(coarse, wide).await?;
        let fine = file.read(fine, close).await?;
        Ok((fine, coarse))
    });
    let mut out = FarTerrain::default();
    for (fine, coarse) in try_join_all(read).await? {
        out.fine.extend(fine);
        out.coarse.extend(coarse);
    }
    Ok(out)
}
