//! Forecast sites. Data is always keyed by Met Office site ID, never by position in a file.

use crate::grid::{LatLon, distance_km};
use crate::{Error, Result};
use std::collections::HashMap;
use std::fmt;

/// Eight-character `met_office_site_id`, for example `00352533`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SiteId(pub [u8; 8]);

impl SiteId {
    /// Reads an ID from text.
    pub fn parse(s: &str) -> Result<Self> {
        match s.as_bytes().try_into() {
            Ok(id) if s.bytes().all(|b| b.is_ascii_graphic()) => Ok(Self(id)),
            _ => Err(Error::parse("site ID", s)),
        }
    }
}

impl fmt::Display for SiteId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0.escape_ascii())
    }
}

impl fmt::Debug for SiteId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SiteId({self})")
    }
}

/// One forecast site.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Site {
    /// Identifier.
    pub id: SiteId,
    /// Position.
    pub place: LatLon,
    /// Height above sea level in metres.
    pub altitude: f32,
}

/// All sites, in the order their rows are stored.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SiteTable {
    sites: Vec<Site>,
}

/// Bytes per site in [`SiteTable::to_bytes`].
const RECORD: usize = 20;

impl SiteTable {
    /// Builds a table, rejecting repeated IDs.
    pub fn new(sites: Vec<Site>) -> Result<Self> {
        let mut seen: Vec<_> = sites.iter().map(|s| s.id).collect();
        seen.sort_unstable();
        if seen.windows(2).any(|w| matches!(w, [a, b] if a == b)) {
            return Err(Error::Corrupt { what: "site table (repeated ID)" });
        }
        Ok(Self { sites })
    }

    /// Sites in row order.
    pub fn sites(&self) -> &[Site] {
        &self.sites
    }

    /// Row of each ID.
    pub fn rows(&self) -> HashMap<SiteId, usize> {
        self.sites.iter().enumerate().map(|(i, s)| (s.id, i)).collect()
    }

    /// The `n` closest sites with their row and distance in kilometres, nearest first.
    pub fn nearest(&self, place: LatLon, n: usize) -> Vec<(usize, Site, f64)> {
        let mut all: Vec<_> =
            self.sites.iter().enumerate().map(|(i, s)| (i, *s, distance_km(place, s.place))).collect();
        let by_distance = |a: &(usize, Site, f64), b: &(usize, Site, f64)| a.2.total_cmp(&b.2);
        if n < all.len() {
            all.select_nth_unstable_by(n, by_distance);
            all.truncate(n);
        }
        all.sort_unstable_by(by_distance);
        all
    }

    /// Short fingerprint of the IDs and their order. A stored series names the table it was built with.
    pub fn fingerprint(&self) -> String {
        // FNV-1a: stable across builds, and a clash only has to be unlikely, not impossible.
        let h = self
            .sites
            .iter()
            .flat_map(|s| s.id.0)
            .fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
        format!("{h:016x}")
    }

    /// Compact form: per site, 8 ID bytes, then latitude, longitude and altitude as little-endian floats.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.sites.len() * RECORD);
        for s in &self.sites {
            out.extend_from_slice(&s.id.0);
            for v in [s.place.lat as f32, s.place.lon as f32, s.altitude] {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
        out
    }

    /// Reads [`SiteTable::to_bytes`].
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let (records, []) = bytes.as_chunks::<RECORD>() else {
            return Err(Error::Truncated { what: "site table" });
        };
        let sites = records
            .iter()
            .filter_map(|r| {
                let (id, rest) = r.split_first_chunk::<8>()?;
                let [lat, lon, alt] = rest.as_chunks::<4>().0 else { return None };
                let place =
                    LatLon { lat: f32::from_le_bytes(*lat).into(), lon: f32::from_le_bytes(*lon).into() };
                Some(Site { id: SiteId(*id), place, altitude: f32::from_le_bytes(*alt) })
            })
            .collect();
        Self::new(sites)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(id: &str, lat: f64, lon: f64) -> Site {
        Site { id: SiteId::parse(id).unwrap(), place: LatLon { lat, lon }, altitude: 1.0 }
    }

    #[test]
    fn nearest_is_sorted_and_bounded() {
        let t = SiteTable::new(vec![
            site("00000001", 55.0, -3.0),
            site("00000002", 51.0, 0.0),
            site("00000003", 52.0, 0.0),
        ])
        .unwrap();
        let near = t.nearest(LatLon { lat: 51.1, lon: 0.0 }, 2);
        assert_eq!(near.iter().map(|n| n.0).collect::<Vec<_>>(), [1, 2]);
        assert_eq!(t.nearest(LatLon { lat: 51.1, lon: 0.0 }, 99).len(), 3);
        assert_eq!(SiteTable::from_bytes(&t.to_bytes()).unwrap(), t);
        assert!(SiteTable::from_bytes(&t.to_bytes()[1..]).is_err());
    }

    #[test]
    fn repeated_ids_are_rejected() {
        assert!(SiteTable::new(vec![site("00000001", 55.0, -3.0), site("00000001", 51.0, 0.0)]).is_err());
        assert!(SiteId::parse("3").is_err());
    }
}
