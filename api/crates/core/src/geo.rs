//! Places. An exact pin is somebody's home, so it is a different type from everything else.

use crate::{Error, Result};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use std::fmt;

/// Degrees north and east (WGS 84). For stations, forecast sites and cell centres.
///
/// Never build one from a user's exact position: that is [`ExactPin`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LatLon {
    pub lat: f64,
    pub lon: f64,
}

/// Where a user says they are, to the metre.
///
/// It can be received and used, and nothing else: it cannot be serialised, displayed or logged, and its
/// `Debug` form hides the position.
#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(try_from = "RawPin")]
pub struct ExactPin(LatLon);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPin {
    lat: f64,
    lon: f64,
}

impl TryFrom<RawPin> for ExactPin {
    type Error = Error;

    fn try_from(raw: RawPin) -> Result<Self> {
        Self::new(raw.lat, raw.lon)
    }
}

impl ExactPin {
    pub fn new(lat: f64, lon: f64) -> Result<Self> {
        if (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon) {
            Ok(Self(LatLon { lat, lon }))
        } else {
            Err(Error::InvalidInput("lat must be within 90 and lon within 180 degrees"))
        }
    }

    /// The exact position, for geometry only. Do not put it in a URL, key, log or database.
    pub const fn expose(&self) -> LatLon {
        self.0
    }

    pub fn cell(&self) -> Cell {
        Cell::containing(self.0)
    }
}

impl fmt::Debug for ExactPin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ExactPin(hidden)")
    }
}

/// A place rounded to 0.01 degrees, about 1.1 km by 0.7 km in the UK. Safe in URLs, keys and logs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Cell {
    lat_e2: i32,
    lon_e2: i32,
}

impl Cell {
    #[allow(clippy::cast_possible_truncation, reason = "both ends are bounded first")]
    pub fn containing(p: LatLon) -> Self {
        let e2 = |v: f64, limit: f64| (v.clamp(-limit, limit) * 100.0).round() as i32;
        Self { lat_e2: e2(p.lat, 90.0), lon_e2: e2(p.lon, 180.0) }
    }

    /// Reads the text of two query values. More than two decimals is refused, so that nobody's exact
    /// position ends up in a URL by accident.
    pub fn parse(lat: &str, lon: &str) -> Result<Self> {
        Ok(Self { lat_e2: hundredths(lat, 9_000)?, lon_e2: hundredths(lon, 18_000)? })
    }

    pub fn centre(self) -> LatLon {
        LatLon { lat: f64::from(self.lat_e2) / 100.0, lon: f64::from(self.lon_e2) / 100.0 }
    }

    /// `51.48,-0.13`: for cache keys and database rows.
    pub fn key(self) -> String {
        let LatLon { lat, lon } = self.centre();
        format!("{lat:.2},{lon:.2}")
    }

    pub fn from_key(key: &str) -> Result<Self> {
        let (lat, lon) = key.split_once(',').ok_or(Error::InvalidInput("not a cell key"))?;
        Self::parse(lat, lon)
    }
}

/// `-0.1` as -10. Text in, integers out, so 51.48 never becomes 51.47999.
fn hundredths(text: &str, limit: i32) -> Result<i32> {
    let bad = || Error::InvalidInput("lat and lon are decimal degrees, such as 51.48");
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
    let numeric = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if whole.is_empty() || whole.len() > 3 || !numeric(whole) || !numeric(fraction) {
        return Err(bad());
    }
    if fraction.len() > 2 {
        return Err(Error::InvalidInput(
            "round lat and lon to 2 decimal places; only the `pin` of a patch request may be exact",
        ));
    }
    let value: i32 = format!("{whole}{fraction:0<2}").parse().map_err(|_| bad())?;
    if value > limit {
        return Err(Error::InvalidInput("lat must be within 90 and lon within 180 degrees"));
    }
    Ok(if negative { -value } else { value })
}

impl Serialize for Cell {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.key())
    }
}

impl<'de> Deserialize<'de> for Cell {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Self::from_key(&String::deserialize(d)?).map_err(de::Error::custom)
    }
}

/// A latitude and longitude box. Regions use it to refuse far-away places before any upstream call.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Bounds {
    pub south: f64,
    pub west: f64,
    pub north: f64,
    pub east: f64,
}

impl Bounds {
    pub fn contains(&self, p: LatLon) -> bool {
        (self.south..=self.north).contains(&p.lat) && (self.west..=self.east).contains(&p.lon)
    }
}

/// Great-circle distance.
pub fn distance_km(a: LatLon, b: LatLon) -> f64 {
    let (la, lb) = (a.lat.to_radians(), b.lat.to_radians());
    let (dlat, dlon) = ((lb - la) / 2.0, (b.lon - a.lon).to_radians() / 2.0);
    let h = dlat.sin().powi(2) + la.cos() * lb.cos() * dlon.sin().powi(2);
    2.0 * 6371.0088 * h.sqrt().min(1.0).asin()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn cells_read_and_print_the_same_text() {
        for (lat, lon, key) in
            [("51.48", "0", "51.48,0.00"), ("51.5", "-0.1", "51.50,-0.10"), ("-0.05", "180", "-0.05,180.00")]
        {
            let cell = Cell::parse(lat, lon).unwrap();
            assert_eq!(cell.key(), key);
            assert_eq!(Cell::from_key(key).unwrap(), cell);
        }
    }

    #[test]
    fn exact_positions_and_nonsense_are_refused() {
        for (lat, lon) in [
            ("51.4779", "0"),
            ("51.48", "-0.0015"),
            ("", "0"),
            ("NaN", "0"),
            ("1e1", "0"),
            ("+51", "0"),
            ("90.01", "0"),
            ("51", "181"),
            ("--1", "0"),
            ("51.", " 0"),
        ] {
            assert!(Cell::parse(lat, lon).is_err(), "{lat} {lon}");
        }
    }

    #[test]
    fn a_pin_never_shows_itself() {
        // Royal Observatory, Greenwich.
        let pin: ExactPin = serde_json::from_str(r#"{"lat":51.4779,"lon":-0.0015}"#).unwrap();
        assert_eq!(format!("{pin:?}"), "ExactPin(hidden)");
        assert_eq!(pin.cell().key(), "51.48,0.00");
        assert!(serde_json::from_str::<ExactPin>(r#"{"lat":91,"lon":0}"#).is_err());
    }

    #[test]
    fn distance_matches_a_known_pair() {
        // Greenwich to Edinburgh Castle, worked out separately in Python.
        let d = distance_km(LatLon { lat: 51.4779, lon: -0.0015 }, LatLon { lat: 55.9486, lon: -3.1999 });
        assert!((d - 539.699).abs() < 0.001, "{d}");
    }

    proptest! {
        #[test]
        fn every_cell_survives_its_key(lat in -90.0f64..=90.0, lon in -180.0f64..=180.0) {
            let cell = Cell::containing(LatLon { lat, lon });
            prop_assert_eq!(Cell::from_key(&cell.key()).unwrap(), cell);
            prop_assert!((cell.centre().lat - lat).abs() <= 0.005 + 1e-9);
        }

        #[test]
        fn parsing_never_panics(lat in ".*", lon in ".*") {
            let _ = Cell::parse(&lat, &lon);
        }
    }
}
