//! Hills beyond the laser scan, from the Copernicus 30 m surface model (GLO-30).

use crate::horizon::NOTHING;
use crate::raster::{Bbox, Raster};
use sl_core::LatLon;

/// Where the laser scan stops and this takes over, in metres.
pub const NEAR_EDGE_M: f64 = 500.0;
pub const FAR_EDGE_M: f64 = 30_000.0;
/// Out to here the finer of the two overviews is used.
pub const FINE_EDGE_M: f64 = 3_000.0;
const EARTH_RADIUS_M: f64 = 6_371_000.0;
/// Curvature less the usual bending of light: hides 61 m at 30 km.
const CURVATURE: f64 = 0.87 / (2.0 * EARTH_RADIUS_M);

/// S3 key of the one-degree tile whose south-west corner is `lat`, `lon`.
#[must_use]
pub fn tile_key(lat: i32, lon: i32) -> String {
    let (ns, ew) = (if lat < 0 { 'S' } else { 'N' }, if lon < 0 { 'W' } else { 'E' });
    let (lat, lon) = (lat.unsigned_abs(), lon.unsigned_abs());
    let name = format!("Copernicus_DSM_COG_10_{ns}{lat:02}_00_{ew}{lon:03}_00_DEM");
    format!("{name}/{name}.tif")
}

/// Box around a point, in degrees.
#[must_use]
pub fn degrees_around(p: LatLon, metres: f64) -> Bbox {
    let dlat = metres / 111_000.0;
    let dlon = dlat / p.lat.to_radians().cos().max(0.1);
    Bbox { west: p.lon - dlon, south: p.lat - dlat, east: p.lon + dlon, north: p.lat + dlat }
}

/// South-west corners of the one-degree tiles touching a box.
#[must_use]
pub fn tiles(b: Bbox) -> Vec<(i32, i32)> {
    let span = |lo: f64, hi: f64| lo.floor() as i32..=hi.floor() as i32;
    span(b.south, b.north).flat_map(|la| span(b.west, b.east).map(move |lo| (la, lo))).collect()
}

/// Terrain read around a point: a fine ring and a coarse one. Gaps are sea.
#[derive(Default)]
pub struct FarTerrain {
    pub fine: Vec<Raster>,
    pub coarse: Vec<Raster>,
}

impl FarTerrain {
    /// Steepest slope (tangent) towards a true bearing between 500 m and 30 km.
    #[must_use]
    pub fn steepest_slope(&self, from: LatLon, eye_z: f64, true_bearing: f64) -> f64 {
        let (sin, cos) = true_bearing.to_radians().sin_cos();
        let mut best = NOTHING;
        let mut d = NEAR_EDGE_M;
        while d <= FAR_EDGE_M {
            let (rings, step) = if d < FINE_EDGE_M { (&self.fine, 60.0) } else { (&self.coarse, 120.0) };
            let lat = from.lat + d * cos / 111_320.0;
            // Halfway latitude keeps the bearing true to about 0.01 degrees at 30 km.
            let mid = ((from.lat + lat) / 2.0).to_radians().cos();
            let lon = from.lon + d * sin / (111_320.0 * mid);
            let height = rings.iter().find_map(|r| r.at(lon, lat)).map_or(0.0, f64::from);
            best = best.max((height - CURVATURE * d * d - eye_z) / d);
            d += step;
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: LatLon = LatLon { lat: 55.5, lon: -3.5 };

    fn plain(height: f32) -> Raster {
        let mut r = Raster::empty(-4.5, 56.5, 1.0 / 240.0, 1.0 / 450.0, 480, 900).unwrap();
        for y in 0..r.h {
            r.row_mut(y).fill(height);
        }
        r
    }

    #[test]
    fn tile_names() {
        assert_eq!(
            tile_key(55, -4),
            "Copernicus_DSM_COG_10_N55_00_W004_00_DEM/Copernicus_DSM_COG_10_N55_00_W004_00_DEM.tif"
        );
        assert!(tile_key(51, 0).starts_with("Copernicus_DSM_COG_10_N51_00_E000_00_DEM/"));
    }

    #[test]
    fn at_most_four_tiles_even_in_shetland() {
        for (lat, lon) in [(60.99, -1.01), (49.96, -5.2), (55.5, -3.5), (51.4779, -0.0015)] {
            let n = tiles(degrees_around(LatLon { lat, lon }, FAR_EDGE_M)).len();
            assert!((1..=4).contains(&n), "{lat},{lon}: {n}");
        }
    }

    #[test]
    fn a_hill_to_the_east_shows_to_the_east_and_curvature_lowers_it() {
        let mut r = plain(0.0);
        let hill_lon = HERE.lon + 20_000.0 / (111_320.0 * HERE.lat.to_radians().cos());
        let (ix, iy) = r.cell_of(hill_lon, HERE.lat);
        for dy in -6..=6 {
            r.set(ix as usize, (iy + dy) as usize, 1000.0);
        }
        let far = FarTerrain { fine: vec![plain(0.0)], coarse: vec![r] };
        let east = far.steepest_slope(HERE, 0.0, 90.0).atan().to_degrees();
        // 1000 m at 20 km is 2.86 degrees flat, about 2.78 after 27 m of curvature.
        assert!((2.72..2.85).contains(&east), "{east}");
        assert!(far.steepest_slope(HERE, 0.0, 270.0) < 0.0);
        assert!(far.steepest_slope(HERE, 0.0, 0.0) < 0.0);
    }

    #[test]
    fn no_tiles_means_sea() {
        let slope = FarTerrain::default().steepest_slope(HERE, 10.0, 200.0);
        assert!(slope < 0.0 && slope.is_finite());
    }
}
