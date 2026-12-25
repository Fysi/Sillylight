//! How high the skyline is in one direction, by exact grid traversal.
//!
//! The ray visits every cell it crosses, and each cell is treated as a block whose
//! distance is where the ray enters it. A 10 m wall 10 m away therefore measures exactly
//! 45 degrees; stepping at fixed intervals gives 44.7.

use crate::raster::Raster;

/// Tangent returned when nothing was found: straight down for all practical purposes.
pub const NOTHING: f64 = f64::NEG_INFINITY;

/// The eye. Has no `Debug` on purpose: it holds an exact pin.
#[derive(Clone, Copy)]
pub struct Eye {
    pub e: f64,
    pub n: f64,
    /// Height above datum in metres.
    pub z: f64,
}

/// Steepest upward slope (tangent) along `grid_azimuth`, looking only at cells the ray
/// enters between `from` and `to` metres. The eye's own cell never blocks its view, and
/// cells without data are ignored.
#[must_use]
pub fn steepest_slope(r: &Raster, eye: Eye, grid_azimuth: f64, from: f64, to: f64) -> f64 {
    let (sin, cos) = grid_azimuth.to_radians().sin_cos();
    let (mut ix, mut iy) = r.cell_of(eye.e, eye.n);
    let axis = |dir: f64, cell: f64, next_edge: f64| {
        if dir.abs() < 1e-12 { (f64::INFINITY, f64::INFINITY) } else { (cell / dir.abs(), next_edge / dir) }
    };
    let (x_edge, y_edge) = (
        r.x0 + (ix + i64::from(sin > 0.0)) as f64 * r.sx - eye.e,
        r.y0 - (iy + i64::from(cos <= 0.0)) as f64 * r.sy - eye.n,
    );
    let (dx, mut tx) = axis(sin, r.sx, x_edge);
    let (dy, mut ty) = axis(cos, r.sy, y_edge);
    let (step_x, step_y) = (if sin > 0.0 { 1 } else { -1 }, if cos > 0.0 { -1 } else { 1 });
    let mut best = NOTHING;
    // Rows and columns crossed can never exceed this, so the loop always ends.
    for _ in 0..(r.w + r.h + 2) {
        let distance = if tx < ty {
            let d = tx;
            tx += dx;
            ix += step_x;
            d
        } else {
            let d = ty;
            ty += dy;
            iy += step_y;
            d
        };
        if distance > to {
            break;
        }
        if distance < from {
            continue;
        }
        if let Some(h) = r.get(ix, iy) {
            // An eye exactly on a cell edge gives zero distance; a millimetre keeps it finite.
            best = best.max((f64::from(h) - eye.z) / distance.max(0.001));
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster::Bbox;

    /// Flat ground with a wall of height 10 running east to west, its near face 10 m south.
    fn wall() -> Raster {
        let b = Bbox { west: -100.0, south: -100.0, east: 100.0, north: 100.0 };
        let mut r = Raster::covering(b, 0.5).unwrap();
        for iy in 0..r.h {
            let north_edge = 100.0 - iy as f64 * 0.5;
            let h = if north_edge <= -10.0 && north_edge > -11.0 { 10.0 } else { 0.0 };
            r.row_mut(iy).fill(h);
        }
        r
    }

    fn angle(r: &Raster, z: f64, azimuth: f64) -> f64 {
        let eye = Eye { e: 0.0, n: 0.0, z };
        steepest_slope(r, eye, azimuth, 0.0, 100.0).atan().to_degrees()
    }

    #[test]
    fn ten_metre_wall_ten_metres_south_is_45_degrees() {
        let r = wall();
        for (azimuth, want) in [(180.0, 45.0), (210.0, 40.893), (225.0, 35.264), (150.0, 40.893)] {
            let got = angle(&r, 0.0, azimuth);
            assert!((got - want).abs() < 0.001, "{azimuth}: {got}");
        }
        assert!(angle(&r, 0.0, 0.0).abs() < 1e-9);
        assert!(angle(&r, 0.0, 90.0).abs() < 1e-9);
    }

    #[test]
    fn standing_eye_at_one_and_a_half_metres() {
        assert!((angle(&wall(), 1.5, 180.0) - 40.365).abs() < 0.001);
    }

    #[test]
    fn distance_limits_are_respected() {
        let (r, eye) = (wall(), Eye { e: 0.0, n: 0.0, z: 1.5 });
        assert!(steepest_slope(&r, eye, 180.0, 0.0, 9.0) < 0.0);
        assert!(steepest_slope(&r, eye, 180.0, 12.0, 50.0) < 0.0);
        assert_eq!(steepest_slope(&r, eye, 180.0, 500.0, 900.0), NOTHING);
    }

    #[test]
    fn every_direction_finds_a_post_where_it_stands() {
        // A single raised cell, seen from the centre of another, in all eight directions.
        for (dx, dy, azimuth) in [
            (0.0, 20.0, 0.0),
            (20.0, 20.0, 45.0),
            (20.0, 0.0, 90.0),
            (20.0, -20.0, 135.0),
            (0.0, -20.0, 180.0),
            (-20.0, -20.0, 225.0),
            (-20.0, 0.0, 270.0),
            (-20.0, 20.0, 315.0),
        ] {
            let b = Bbox { west: 0.0, south: 0.0, east: 101.0, north: 101.0 };
            let mut r = Raster::covering(b, 1.0).unwrap();
            for iy in 0..r.h {
                r.row_mut(iy).fill(0.0);
            }
            let (ix, iy) = r.cell_of(50.5 + dx, 50.5 + dy);
            r.set(ix as usize, iy as usize, 30.0);
            let eye = Eye { e: 50.5, n: 50.5, z: 0.0 };
            let peak = (0..360)
                .max_by(|a, b| {
                    steepest_slope(&r, eye, f64::from(*a), 0.0, 100.0).total_cmp(&steepest_slope(
                        &r,
                        eye,
                        f64::from(*b),
                        0.0,
                        100.0,
                    ))
                })
                .unwrap();
            let off = (f64::from(peak) - azimuth + 540.0).rem_euclid(360.0) - 180.0;
            assert!(off.abs() <= 3.0, "looked {azimuth}, found {peak}");
        }
    }

    #[test]
    fn missing_data_and_eyes_off_the_grid_do_not_panic() {
        let r = Raster::covering(Bbox { west: 0.0, south: 0.0, east: 5.0, north: 5.0 }, 1.0);
        let r = r.unwrap();
        for (e, n) in [(2.5, 2.5), (-1e9, 1e9), (f64::NAN, 0.0)] {
            for azimuth in [0.0, 45.0, 359.9, f64::NAN] {
                let got = steepest_slope(&r, Eye { e, n, z: 0.0 }, azimuth, 0.0, 100.0);
                assert_eq!(got, NOTHING);
            }
        }
    }
}
