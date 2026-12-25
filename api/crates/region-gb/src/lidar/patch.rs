//! From heights to a [`Patch`]: the skyline from a handful of points around the pin.

use super::{
    coords::{GridPoint, grid_convergence},
    files::Files,
    site::{AT_PIN_M, Heights, SCAN_M, Site},
    stop::Stop,
    survey::{Model, hills_source, sources},
};
use futures_util::try_join;
use sl_core::{
    Patch, Result, UnixTime,
    scan::{PatchPoint, StandingOn},
    source::credit,
};
use sl_patch::{
    far::FarTerrain,
    horizon::{Eye, steepest_slope},
    raster::Raster,
    skyline::Skyline,
};

/// Height of the eye above the ground: somebody standing, or the top of a windscreen.
const EYE_M: f64 = 1.5;
/// Half-metre detail out to here, where a roof edge moves the answer most. The raster is a little larger, so that
/// the outer points see this far too.
const DETAIL_M: f64 = 96.0;
const DETAIL_RASTER_M: f64 = 100.0;
/// Something this much above the ground is overhead, not underfoot: a roof, a tree, a van.
const OVERHEAD_M: f64 = 2.0;
/// Radius in metres and number of points of each ring: with the middle, 25 points over 5 m. In George Square,
/// Glasgow, moving the pin by a metre changed the June sun at one spot by up to 304 minutes, and the average of these
/// by 17. At six landmarks 32 points did little better.
const RINGS: [(f64, u32); 2] = [(1.25, 8), (2.5, 16)];

/// Everything the scans say about the surroundings of one pin.
struct Surroundings {
    /// Half-metre cells, only where a survey has them.
    fine: Raster,
    /// The same with every gap filled from `wide`.
    near: Raster,
    /// 1 m cells out to 500 m.
    wide: Raster,
    ground: Raster,
    hills: FarTerrain,
}

/// [`Stop::NotCovered`] where the files have no surface or no ground at the pin. Without the ground there is no
/// telling a roof from a lawn.
pub async fn build(
    files: &Files<'_>,
    site: &Site,
    standing_on: StandingOn,
    now: UnixTime,
) -> Result<Patch, Stop> {
    let Heights { raster: mut wide, used, at_pin } = site.heights(files, Model::Surface, SCAN_M).await?;
    let (mut fine, ground, hills) = try_join!(
        site.fine_surface(files, &used, DETAIL_RASTER_M),
        site.heights(files, Model::Ground, AT_PIN_M),
        site.hills(files),
    )?;
    let (Some(under_pin), pin) = (at_pin, site.pin) else { return Err(Stop::NotCovered) };
    wide.drop_thin_objects();
    fine.drop_thin_objects();
    let mut near = fine.clone();
    near.fill_from(&wide);
    let around = Surroundings { fine, near, wide, ground: ground.raster, hills };

    let (Some(floor), Some(top)) = (around.ground_at(pin), around.surface_at(pin)) else {
        return Err(Stop::NotCovered);
    };
    let overhead = Some(top - floor).filter(|height| *height > OVERHEAD_M);
    let mut credits = vec![&under_pin];
    credits.extend(used.iter().chain(&ground.used).map(|(tile, _)| tile));
    let mut sources = sources(&credits);
    if !around.hills.is_empty() {
        credit(&mut sources, [hills_source()]);
    }
    Ok(Patch {
        version: Patch::VERSION,
        made_at: now,
        survey: under_pin.describe(),
        sources,
        standing_on,
        covered_by_m: overhead.map(|height| height as f32),
        coverage: around.wide.coverage(around.wide.bbox()) as f32,
        points: around.points(site, standing_on, overhead.is_some())?,
    })
}

impl Surroundings {
    fn ground_at(&self, p: GridPoint) -> Option<f64> {
        self.ground.nearest(p.e, p.n, AT_PIN_M).map(f64::from)
    }

    fn surface_at(&self, p: GridPoint) -> Option<f64> {
        self.near.nearest(p.e, p.n, AT_PIN_M).map(f64::from)
    }

    /// The middle, then every ring point that is not inside something.
    fn points(&self, site: &Site, standing_on: StandingOn, covered: bool) -> Result<Vec<PatchPoint>> {
        let at = site.lat_lon()?;
        let to_grid = grid_convergence(at)?;
        let feet = |p| match standing_on {
            StandingOn::Ground => self.ground_at(p),
            StandingOn::Roof => self.surface_at(p),
        };
        let Some(floor) = feet(site.pin) else { return Ok(Vec::new()) };
        // Hills are far enough away that one look serves every point.
        let hills = Skyline::from_slopes(|bearing| self.hills.steepest_slope(at, floor + EYE_M, bearing));
        let mut points = Vec::new();
        for (east, north) in offsets() {
            let p = GridPoint { e: site.pin.e + east, n: site.pin.n + north };
            let (Some(feet), Some(top)) = (feet(p), self.surface_at(p)) else { continue };
            let elsewhere = match standing_on {
                // Under a tree every point is under something.
                StandingOn::Ground => !covered && top - feet > OVERHEAD_M,
                // Up a chimney, or over the edge.
                StandingOn::Roof => (feet - floor).abs() > OVERHEAD_M,
            };
            if !elsewhere {
                let skyline = self.skyline(p, feet + EYE_M, to_grid).highest(&hills);
                points.push(point(east, north, &skyline));
            }
        }
        Ok(points)
    }

    /// What the scan alone puts on the horizon. `to_grid` turns a true bearing into a grid one.
    fn skyline(&self, p: GridPoint, z: f64, to_grid: f64) -> Skyline {
        let from_survey = if self.fine.at(p.e, p.n).is_some() { &self.fine } else { &self.wide };
        let eye = Eye { e: p.e, n: p.n, z, own: from_survey.cell_around(p.e, p.n) };
        Skyline::from_slopes(|bearing| {
            let near = steepest_slope(&self.near, eye, bearing + to_grid, 0.0, DETAIL_M);
            near.max(steepest_slope(&self.wide, eye, bearing + to_grid, DETAIL_M, SCAN_M))
        })
    }
}

/// Metres east and north of the pin.
fn offsets() -> impl Iterator<Item = (f64, f64)> {
    let rings = RINGS.into_iter().flat_map(|(radius, count)| {
        (0..count).map(move |i| {
            let (sin, cos) = (std::f64::consts::TAU * f64::from(i) / f64::from(count)).sin_cos();
            (radius * sin, radius * cos)
        })
    });
    std::iter::once((0.0, 0.0)).chain(rings)
}

fn point(east: f64, north: f64, skyline: &Skyline) -> PatchPoint {
    PatchPoint {
        east_m: east as f32,
        north_m: north as f32,
        sky_view: skyline.sky_view_factor() as f32,
        skyline_cdeg: skyline.readings().iter().map(|degrees| (degrees * 100.0).round() as u16).collect(),
    }
}
