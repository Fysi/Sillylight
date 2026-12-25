//! ETRS89 latitude and longitude to British National Grid and back, using OSTN15.
//!
//! The full 1 km OSTN15 grid is thinned to 5 km and stored to the nearest centimetre.
//! Against Ordnance Survey's own 40 test points that costs at most 0.23 m.
//!
//! OSTN15 is (c) Ordnance Survey and the Ministry of Defence 2016, BSD-style licence:
//! see `assets/OSTN15_LICENSE.txt`.

use sl_core::LatLon;
use sl_patch::PatchError;
use std::sync::OnceLock;

const COLUMNS: usize = 141;
const ROWS: usize = 251;
const SPACING: f64 = 5000.0;
static PACKED: &[u8] = include_bytes!("../../assets/ostn15_5km.bin");

const A: f64 = 6_378_137.0;
const B: f64 = 6_356_752.314_140;
const F0: f64 = 0.999_601_271_7;
const LAT0: f64 = 49.0;
const LON0: f64 = -2.0;
const E0: f64 = 400_000.0;
const N0: f64 = -100_000.0;

/// British National Grid position in metres (EPSG:27700).
///
/// Deliberately has no `Debug`, `Display` or serialisation: an exact pin is personal
/// data, and this type is what keeps it out of logs and storage.
#[derive(Clone, Copy, PartialEq)]
pub struct GridPoint {
    pub e: f64,
    pub n: f64,
}

fn shifts() -> Result<&'static [(i16, i16)], PatchError> {
    static GRID: OnceLock<Option<Vec<(i16, i16)>>> = OnceLock::new();
    GRID.get_or_init(unpack).as_deref().ok_or(PatchError::BadAsset("ostn15"))
}

/// The asset is zlib over two planes (east, north) of row-wise differences, each split
/// into high and low bytes.
fn unpack() -> Option<Vec<(i16, i16)>> {
    let raw = miniz_oxide::inflate::decompress_to_vec_zlib(PACKED).ok()?;
    let cells = COLUMNS * ROWS;
    if raw.len() != cells * 4 {
        return None;
    }
    let plane = |k: usize| -> Option<Vec<i16>> {
        let hi = raw.get(k * 2 * cells..(k * 2 + 1) * cells)?;
        let lo = raw.get((k * 2 + 1) * cells..(k * 2 + 2) * cells)?;
        let deltas: Vec<i16> = hi.iter().zip(lo).map(|(h, l)| i16::from_be_bytes([*h, *l])).collect();
        Some(
            deltas
                .chunks_exact(COLUMNS)
                .flat_map(|row| {
                    row.iter().scan(0i16, |acc, d| {
                        *acc = acc.wrapping_add(*d);
                        Some(*acc)
                    })
                })
                .collect(),
        )
    };
    Some(plane(0)?.into_iter().zip(plane(1)?).collect())
}

/// OSTN15 shift in metres at an ETRS89 grid position.
fn shift_at(e: f64, n: f64) -> Result<(f64, f64), PatchError> {
    let (x, y) = (e / SPACING, n / SPACING);
    if !(x >= 0.0 && y >= 0.0 && x <= (COLUMNS - 1) as f64 && y <= (ROWS - 1) as f64) {
        return Err(PatchError::OutsideGreatBritain);
    }
    let ix = (x as usize).min(COLUMNS - 2);
    let iy = (y as usize).min(ROWS - 2);
    let (tx, ty) = (x - ix as f64, y - iy as f64);
    let grid = shifts()?;
    let node = |dx: usize, dy: usize| -> Result<(f64, f64), PatchError> {
        let (de, dn) = grid.get((iy + dy) * COLUMNS + ix + dx).ok_or(PatchError::BadAsset("ostn15"))?;
        Ok((f64::from(*de) / 100.0, f64::from(*dn) / 100.0))
    };
    let (sw, se, nw, ne) = (node(0, 0)?, node(1, 0)?, node(0, 1)?, node(1, 1)?);
    let mix = |sw: f64, se: f64, nw: f64, ne: f64| {
        (sw * (1.0 - tx) + se * tx) * (1.0 - ty) + (nw * (1.0 - tx) + ne * tx) * ty
    };
    Ok((mix(sw.0, se.0, nw.0, ne.0), mix(sw.1, se.1, nw.1, ne.1)))
}

fn meridian_arc(phi: f64) -> f64 {
    let n = (A - B) / (A + B);
    let (n2, n3) = (n * n, n * n * n);
    let phi0 = LAT0.to_radians();
    let (d, s) = (phi - phi0, phi + phi0);
    B * F0
        * ((1.0 + n + 1.25 * n2 + 1.25 * n3) * d - (3.0 * n + 3.0 * n2 + 2.625 * n3) * d.sin() * s.cos()
            + (1.875 * n2 + 1.875 * n3) * (2.0 * d).sin() * (2.0 * s).cos()
            - (35.0 / 24.0) * n3 * (3.0 * d).sin() * (3.0 * s).cos())
}

struct Radii {
    nu: f64,
    rho: f64,
    eta2: f64,
}

fn radii(phi: f64) -> Radii {
    let e2 = (A * A - B * B) / (A * A);
    let w = 1.0 - e2 * phi.sin().powi(2);
    let nu = A * F0 / w.sqrt();
    let rho = A * F0 * (1.0 - e2) / w.powf(1.5);
    Radii { nu, rho, eta2: nu / rho - 1.0 }
}

/// Transverse Mercator on GRS80 with National Grid parameters (Ordnance Survey's formulas).
fn project(p: LatLon) -> (f64, f64) {
    let (phi, dl) = (p.lat.to_radians(), (p.lon - LON0).to_radians());
    let Radii { nu, rho, eta2 } = radii(phi);
    let (s, c, t2) = (phi.sin(), phi.cos(), phi.tan().powi(2));
    let (c3, c5) = (c.powi(3), c.powi(5));
    let north = meridian_arc(phi)
        + N0
        + nu / 2.0 * s * c * dl.powi(2)
        + nu / 24.0 * s * c3 * (5.0 - t2 + 9.0 * eta2) * dl.powi(4)
        + nu / 720.0 * s * c5 * (61.0 - 58.0 * t2 + t2 * t2) * dl.powi(6);
    let east = E0
        + nu * c * dl
        + nu / 6.0 * c3 * (nu / rho - t2) * dl.powi(3)
        + nu / 120.0 * c5 * (5.0 - 18.0 * t2 + t2 * t2 + 14.0 * eta2 - 58.0 * t2 * eta2) * dl.powi(5);
    (east, north)
}

fn unproject(east: f64, north: f64) -> LatLon {
    let mut phi = LAT0.to_radians() + (north - N0) / (A * F0);
    for _ in 0..8 {
        phi += (north - N0 - meridian_arc(phi)) / (A * F0);
    }
    let Radii { nu, rho, eta2 } = radii(phi);
    let (t, sec) = (phi.tan(), 1.0 / phi.cos());
    let (t2, t4) = (t * t, t.powi(4));
    let x = east - E0;
    let lat = phi - t / (2.0 * rho * nu) * x.powi(2)
        + t / (24.0 * rho * nu.powi(3)) * (5.0 + 3.0 * t2 + eta2 - 9.0 * t2 * eta2) * x.powi(4)
        - t / (720.0 * rho * nu.powi(5)) * (61.0 + 90.0 * t2 + 45.0 * t4) * x.powi(6);
    let lon = LON0.to_radians() + sec / nu * x - sec / (6.0 * nu.powi(3)) * (nu / rho + 2.0 * t2) * x.powi(3)
        + sec / (120.0 * nu.powi(5)) * (5.0 + 28.0 * t2 + 24.0 * t4) * x.powi(5)
        - sec / (5040.0 * nu.powi(7)) * (61.0 + 662.0 * t2 + 1320.0 * t4 + 720.0 * t2 * t4) * x.powi(7);
    LatLon { lat: lat.to_degrees(), lon: lon.to_degrees() }
}

/// Position on the National Grid.
pub fn to_grid(p: LatLon) -> Result<GridPoint, PatchError> {
    if !(p.lat > 49.0 && p.lat < 62.0 && p.lon > -9.5 && p.lon < 3.0) {
        return Err(PatchError::OutsideGreatBritain);
    }
    let (e, n) = project(p);
    let (de, dn) = shift_at(e, n)?;
    Ok(GridPoint { e: e + de, n: n + dn })
}

/// Latitude and longitude of a National Grid position.
pub fn to_latlon(p: GridPoint) -> Result<LatLon, PatchError> {
    let (mut e, mut n) = (p.e, p.n);
    // The shift changes by centimetres per kilometre, so this settles in two or three rounds.
    for _ in 0..4 {
        let (de, dn) = shift_at(e, n)?;
        (e, n) = (p.e - de, p.n - dn);
    }
    Ok(unproject(e, n))
}

/// Grid bearing of true north, in degrees. `grid azimuth = true azimuth + this`.
pub fn grid_convergence(p: LatLon) -> Result<f64, PatchError> {
    let here = to_grid(p)?;
    let north = to_grid(LatLon { lat: p.lat + 0.001, lon: p.lon })?;
    Ok((north.e - here.e).atan2(north.n - here.n).to_degrees())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os_points() -> Vec<(LatLon, GridPoint)> {
        include_str!("../../tests/fixtures/os_ostn15_points.csv")
            .lines()
            .filter(|l| !l.starts_with('#'))
            .map(|l| {
                let v: Vec<f64> = l.split(',').skip(1).map(|x| x.parse().unwrap()).collect();
                (LatLon { lat: v[0], lon: v[1] }, GridPoint { e: v[2], n: v[3] })
            })
            .collect()
    }

    #[test]
    fn ordnance_survey_points_within_a_quarter_of_a_metre() {
        let pts = os_points();
        assert_eq!(pts.len(), 40);
        let mut errors: Vec<f64> = Vec::new();
        for (ll, want) in &pts {
            let Ok(got) = to_grid(*ll) else { continue };
            errors.push((got.e - want.e).hypot(got.n - want.n));
        }
        errors.sort_by(f64::total_cmp);
        assert_eq!(errors.len(), 40, "every point must convert");
        let worst = errors.last().unwrap();
        assert!(*worst < 0.25, "worst {worst:.3} m");
        assert!(errors[20] < 0.02, "median {:.3} m", errors[20]);
    }

    #[test]
    fn the_way_back_agrees() {
        // Centimetres are enough: this feeds the sun's position and the hills, never a pin.
        for (_, grid) in os_points() {
            let again = to_grid(to_latlon(grid).unwrap()).unwrap();
            let off = (again.e - grid.e).hypot(again.n - grid.n);
            assert!(off < 0.01, "{off:.4} m");
        }
    }

    #[test]
    fn grid_north_correction() {
        for (place, lat, lon, want) in [
            ("Edinburgh Castle", 55.9486, -3.1999, 0.99),
            ("George Square, Glasgow", 55.8611, -4.2502, 1.86),
            ("The Old Fort, Fort William", 56.8207, -5.1070, 2.60),
            ("Penlee House, Penzance", 50.1174, -5.5404, 2.72),
            ("Lews Castle, Stornoway", 58.2113, -6.3950, 3.73),
            ("Ness Point, Lowestoft", 52.4811, 1.7629, -2.98),
            ("Royal Observatory Greenwich", 51.4779, -0.0015, -1.56),
        ] {
            let got = grid_convergence(LatLon { lat, lon }).unwrap();
            // First-order theory, independent of the projection code.
            let theory = (LON0 - lon) * lat.to_radians().sin();
            assert!((got - want).abs() < 0.03, "{place}: {got:.3}, expected {want}");
            assert!((got - theory).abs() < 0.02, "{place}: {got:.3}, theory {theory:.3}");
        }
    }

    #[test]
    fn places_outside_britain_are_refused() {
        for (lat, lon) in [(48.85, 2.35), (0.0, 0.0), (f64::NAN, 0.0), (55.0, 12.0)] {
            assert_eq!(to_grid(LatLon { lat, lon }).err(), Some(PatchError::OutsideGreatBritain));
        }
        assert!(to_latlon(GridPoint { e: -5.0, n: 1e9 }).is_err());
    }
}
