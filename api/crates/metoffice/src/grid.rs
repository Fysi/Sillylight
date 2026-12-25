//! The two map grids in use: the Met Office 2 km model grid and the 1 km British National Grid radar.

pub use sl_core::{LatLon, distance_km};

/// Metres on a projected plane.
#[derive(Debug, Clone, Copy, PartialEq)]
#[allow(missing_docs)]
pub struct Metres {
    pub x: f64,
    pub y: f64,
}

/// Column and row of a grid cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(missing_docs)]
pub struct Cell {
    pub col: usize,
    pub row: usize,
}

struct Ellipsoid {
    a: f64,
    b: f64,
}

const GRS80: Ellipsoid = Ellipsoid { a: 6_378_137.0, b: 6_356_752.314_140_36 };
const AIRY: Ellipsoid = Ellipsoid { a: 6_377_563.396, b: 6_356_256.909 };

impl Ellipsoid {
    fn e2(&self) -> f64 {
        1.0 - (self.b * self.b) / (self.a * self.a)
    }
}

/// Projects onto the model's Lambert azimuthal equal-area plane, centred on 54.9 N 2.5 W.
///
/// The ellipsoid is GRS80, as the files themselves declare. Treating the Earth as a sphere here moves
/// points by up to 1.2 km and picks the wrong cell about one time in three.
pub fn model_plane(p: LatLon) -> Metres {
    let e2 = GRS80.e2();
    let e = e2.sqrt();
    // Snyder, Map Projections: A Working Manual, equations 3-11, 3-12 and 24-17 to 24-20.
    let q = |s: f64| (1.0 - e2) * (s / (1.0 - e2 * s * s) + ((1.0 + e * s) / (1.0 - e * s)).ln() / (2.0 * e));
    let qp = q(1.0);
    let beta = |lat: f64| (q(lat.sin()) / qp).clamp(-1.0, 1.0).asin();
    let lat0 = 54.9f64.to_radians();
    let (b0, b) = (beta(lat0), beta(p.lat.to_radians()));
    let dl = (p.lon + 2.5).to_radians();
    let rq = GRS80.a * (qp / 2.0).sqrt();
    let d = GRS80.a * lat0.cos() / (1.0 - e2 * lat0.sin().powi(2)).sqrt() / (rq * b0.cos());
    let k = rq * (2.0 / (1.0 + b0.sin() * b.sin() + b0.cos() * b.cos() * dl.cos())).sqrt();
    Metres { x: k * d * b.cos() * dl.sin(), y: k / d * (b0.cos() * b.sin() - b0.sin() * b.cos() * dl.cos()) }
}

/// Columns in the 2 km model grid.
pub const MODEL_COLS: usize = 1042;
/// Rows in the 2 km model grid, south to north.
pub const MODEL_ROWS: usize = 970;

fn index(v: f64, len: usize) -> Option<usize> {
    (v >= 0.0 && v < len as f64).then_some(v as usize)
}

/// Nearest cell of the 2 km model grid.
pub fn model_cell(p: LatLon) -> Option<Cell> {
    let m = model_plane(p);
    // Coordinates are cell centres, so round.
    Some(Cell {
        col: index(((m.x + 1_158_000.0) / 2000.0).round(), MODEL_COLS)?,
        row: index(((m.y + 1_036_000.0) / 2000.0).round(), MODEL_ROWS)?,
    })
}

/// Converts WGS84 degrees to British National Grid metres, within about 5 m.
pub fn national_grid(p: LatLon) -> Metres {
    let (lat, lon) = wgs84_to_osgb36(p);
    // Ordnance Survey, A Guide to Coordinate Systems in Great Britain, annexe C.
    let (a, b, e2) = (AIRY.a, AIRY.b, AIRY.e2());
    let (f0, lat0, lon0) = (0.999_601_271_7, 49f64.to_radians(), (-2f64).to_radians());
    let (e0, n0) = (400_000.0, -100_000.0);
    let n = (a - b) / (a + b);
    let (s, c, t) = (lat.sin(), lat.cos(), lat.tan());
    let nu = a * f0 / (1.0 - e2 * s * s).sqrt();
    let rho = a * f0 * (1.0 - e2) / (1.0 - e2 * s * s).powf(1.5);
    let eta2 = nu / rho - 1.0;
    let (dm, sm) = (lat - lat0, lat + lat0);
    let m = b
        * f0
        * ((1.0 + n + 1.25 * n * n + 1.25 * n.powi(3)) * dm
            - (3.0 * n + 3.0 * n * n + 2.625 * n.powi(3)) * dm.sin() * sm.cos()
            + (1.875 * n * n + 1.875 * n.powi(3)) * (2.0 * dm).sin() * (2.0 * sm).cos()
            - 35.0 / 24.0 * n.powi(3) * (3.0 * dm).sin() * (3.0 * sm).cos());
    let d = lon - lon0;
    let t2 = t * t;
    let i = m + n0;
    let ii = nu / 2.0 * s * c;
    let iii = nu / 24.0 * s * c.powi(3) * (5.0 - t2 + 9.0 * eta2);
    let iiia = nu / 720.0 * s * c.powi(5) * (61.0 - 58.0 * t2 + t2 * t2);
    let iv = nu * c;
    let v = nu / 6.0 * c.powi(3) * (nu / rho - t2);
    let vi = nu / 120.0 * c.powi(5) * (5.0 - 18.0 * t2 + t2 * t2 + 14.0 * eta2 - 58.0 * t2 * eta2);
    Metres {
        x: e0 + iv * d + v * d.powi(3) + vi * d.powi(5),
        y: i + ii * d * d + iii * d.powi(4) + iiia * d.powi(6),
    }
}

fn wgs84_to_osgb36(p: LatLon) -> (f64, f64) {
    let (lat, lon) = (p.lat.to_radians(), p.lon.to_radians());
    let e2 = GRS80.e2();
    let nu = GRS80.a / (1.0 - e2 * lat.sin().powi(2)).sqrt();
    let (x, y, z) = (nu * lat.cos() * lon.cos(), nu * lat.cos() * lon.sin(), (1.0 - e2) * nu * lat.sin());
    // Published WGS84 to OSGB36 Helmert parameters.
    let (tx, ty, tz, s) = (-446.448, 125.157, -542.060, 1.0 + 20.4894e-6);
    let sec = |v: f64| (v / 3600.0).to_radians();
    let (rx, ry, rz) = (sec(-0.1502), sec(-0.2470), sec(-0.8421));
    let x2 = tx + s * x - rz * y + ry * z;
    let y2 = ty + rz * x + s * y - rx * z;
    let z2 = tz - ry * x + rx * y + s * z;
    let e2 = AIRY.e2();
    let h = x2.hypot(y2);
    let mut lat = z2.atan2(h * (1.0 - e2));
    for _ in 0..6 {
        let nu = AIRY.a / (1.0 - e2 * lat.sin().powi(2)).sqrt();
        lat = (z2 + e2 * nu * lat.sin()).atan2(h);
    }
    (lat, y2.atan2(x2))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// name, lat, lon, model x and y, National Grid easting and northing. From pyproj 3 (EPSG:27700).
    const LANDMARKS: [(&str, f64, f64, f64, f64, f64, f64); 7] = [
        ("Royal Observatory Greenwich", 51.4779, -0.0015, 173607.4, -377742.1, 538882.9, 177331.4),
        ("Edinburgh Castle", 55.9486, -3.1999, -43728.5, 116958.0, 325163.8, 673490.6),
        ("Manchester Central Library", 53.478, -2.2447, 16951.1, -158248.0, 383857.0, 397947.3),
        ("Land's End", 50.0657, -5.7132, -230156.0, -532616.5, 134369.6, 25005.1),
        ("John o' Groats", 58.6373, -3.0689, -33060.3, 416216.6, 338044.1, 972651.0),
        ("Lerwick Town Hall", 60.153, -1.1493, 75101.5, 585522.2, 447331.6, 1141249.8),
        ("Guildhall Derry", 54.9976, -7.3203, -308216.6, 21458.3, 59903.4, 579957.1),
    ];

    #[test]
    fn matches_pyproj_at_landmarks() {
        for (name, lat, lon, x, y, e, n) in LANDMARKS {
            let m = model_plane(LatLon { lat, lon });
            assert!((m.x - x).abs() < 0.1 && (m.y - y).abs() < 0.1, "{name}: {m:?}");
            let g = national_grid(LatLon { lat, lon });
            assert!((g.x - e).abs() < 6.0 && (g.y - n).abs() < 6.0, "{name}: {g:?}");
        }
    }

    #[test]
    fn uses_the_ellipsoid_not_a_sphere() {
        // On a sphere of radius 6,371,229 m Lerwick Town Hall lands in column 616, row 810.
        let c = model_cell(LatLon { lat: 60.153, lon: -1.1493 }).unwrap();
        assert_eq!(c, Cell { col: 617, row: 811 });
    }

    #[test]
    fn places_off_the_grid_have_no_cell() {
        assert_eq!(model_cell(LatLon { lat: 40.0, lon: -2.5 }), None);
        assert_eq!(model_cell(LatLon { lat: f64::NAN, lon: -2.5 }), None);
    }
}
