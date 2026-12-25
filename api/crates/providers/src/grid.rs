use serde::{Deserialize, Serialize};

use crate::error::ProviderError;

/// Size of the shared cache cell, in hundredths of a degree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GridSize {
    /// 0.1 degree, WeatherNext 3's own grid for everything except temperature and dew point.
    Tenth,
    /// 0.25 degree, the grid of the ECMWF, NCEP and Canadian ensembles.
    Quarter,
}

impl GridSize {
    fn centi(self) -> i32 {
        match self {
            Self::Tenth => 10,
            Self::Quarter => 25,
        }
    }
}

/// A grid cell shared by everyone in it. The exact position is dropped on construction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct GridCell {
    lat_centi: i32,
    lon_centi: i32,
}

impl GridCell {
    pub fn containing(lat: f64, lon: f64, size: GridSize) -> Result<Self, ProviderError> {
        if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
            return Err(ProviderError::BadRequest("coordinate out of range"));
        }
        let step = size.centi();
        let snap = |deg: f64| (deg * 100.0 / f64::from(step)).round() as i32 * step;
        // 0.25 and 0.1 both divide 90 and 180, so snapping cannot leave the valid range.
        Ok(Self { lat_centi: snap(lat), lon_centi: snap(lon) })
    }

    pub fn latitude(self) -> f64 {
        f64::from(self.lat_centi) / 100.0
    }

    pub fn longitude(self) -> f64 {
        f64::from(self.lon_centi) / 100.0
    }

    /// Stable storage key, such as `5590,-320`.
    pub fn key(self) -> String {
        format!("{},{}", self.lat_centi, self.lon_centi)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn edinburgh_castle_snaps() {
        let c = GridCell::containing(55.9486, -3.1999, GridSize::Tenth).unwrap();
        assert_eq!((c.latitude(), c.longitude(), c.key().as_str()), (55.9, -3.2, "5590,-320"));
        let c = GridCell::containing(55.9486, -3.1999, GridSize::Quarter).unwrap();
        assert_eq!((c.latitude(), c.longitude()), (56.0, -3.25));
    }

    #[test]
    fn refuses_nonsense() {
        for (a, b) in [(95.0, 0.0), (f64::NAN, 0.0), (0.0, f64::INFINITY), (0.0, -181.0)] {
            assert!(GridCell::containing(a, b, GridSize::Tenth).is_err());
        }
    }

    proptest! {
        #[test]
        fn stays_close_and_is_stable(lat in -90.0f64..=90.0, lon in -180.0f64..=180.0, q: bool) {
            let size = if q { GridSize::Quarter } else { GridSize::Tenth };
            let c = GridCell::containing(lat, lon, size).unwrap();
            let half = f64::from(size.centi()) / 200.0 + 1e-9;
            prop_assert!((c.latitude() - lat).abs() <= half && (c.longitude() - lon).abs() <= half);
            prop_assert_eq!(GridCell::containing(c.latitude(), c.longitude(), size).unwrap(), c);
        }
    }
}
