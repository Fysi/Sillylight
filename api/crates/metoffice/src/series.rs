//! The object stored in R2: one parameter, every site, every hour.
//!
//! ```text
//! 0      "SLS1", u32 length of the JSON header, JSON, zero padding
//! 8192   site 0: 8-byte site ID, then i16 values [time][level], little-endian
//!        site 1: ...
//! ```
//!
//! A request for one site needs the header (the same for everyone, so cache it) and one short range.
//! Each row starts with its site ID, so a row can never be mistaken for another site's.

use crate::param::{MISSING, Spec};
use crate::site::{SiteId, SiteTable};
use crate::spot::{Axis, Direction, SpotFile};
use crate::time::UnixTime;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ops::Range;

/// Bytes reserved for the header.
pub const HEADER_LEN: usize = 8192;
const MAGIC: &[u8; 4] = b"SLS1";
const ID_LEN: usize = 8;

/// Describes a stored series.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Header {
    /// What was stored and how it was packed.
    pub spec: Spec,
    /// For probabilities, which side of the thresholds they refer to.
    pub direction: Option<Direction>,
    /// [`SiteTable::fingerprint`] of the table that gives the row order.
    pub site_table: String,
    /// Number of rows.
    pub sites: usize,
    /// Valid times, ascending.
    pub times: Vec<UnixTime>,
    /// Blend time behind each valid time. `None` where no file could be read.
    pub blends: Vec<Option<UnixTime>>,
}

/// One time step for one site.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    /// Valid time.
    pub valid: UnixTime,
    /// When the forecast was blended.
    pub blend: Option<UnixTime>,
    /// One value per level.
    pub values: Vec<Option<f32>>,
}

impl Header {
    fn levels(&self) -> usize {
        self.spec.levels.len().max(1)
    }

    /// Bytes per site.
    pub fn row_len(&self) -> usize {
        ID_LEN + self.times.len() * self.levels() * 2
    }

    /// Where a site's row is. `row` comes from the site table with the same fingerprint.
    pub fn row_range(&self, row: usize) -> Option<Range<usize>> {
        let start = HEADER_LEN + row * self.row_len();
        (row < self.sites).then(|| start..start + self.row_len())
    }

    fn to_bytes(&self) -> Result<Vec<u8>> {
        let json = serde_json::to_vec(self).map_err(|_| Error::Corrupt { what: "series header" })?;
        let mut out = Vec::with_capacity(HEADER_LEN);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&(json.len() as u32).to_le_bytes());
        out.extend_from_slice(&json);
        if out.len() > HEADER_LEN {
            return Err(Error::Unsupported { what: "series header over 8 KB" });
        }
        out.resize(HEADER_LEN, 0);
        Ok(out)
    }

    /// Reads the first [`HEADER_LEN`] bytes of an object.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        const WHAT: Error = Error::Corrupt { what: "series header" };
        let (magic, rest) = bytes.split_first_chunk::<4>().ok_or(WHAT)?;
        let (len, rest) = rest.split_first_chunk::<4>().ok_or(WHAT)?;
        if magic != MAGIC {
            return Err(WHAT);
        }
        let json = rest.get(..u32::from_le_bytes(*len) as usize).ok_or(WHAT)?;
        let header: Self = serde_json::from_slice(json).map_err(|_| WHAT)?;
        if header.times.len() != header.blends.len() { Err(WHAT) } else { Ok(header) }
    }

    /// Decodes the bytes at [`Header::row_range`], checking they belong to the wanted site.
    pub fn read_row(&self, bytes: &[u8], wanted: SiteId) -> Result<Vec<Step>> {
        const WHAT: Error = Error::Truncated { what: "series row" };
        let (id, data) = bytes.split_first_chunk::<ID_LEN>().ok_or(WHAT)?;
        if *id != wanted.0 {
            return Err(Error::SiteMismatch { wanted: wanted.to_string(), found: SiteId(*id).to_string() });
        }
        if bytes.len() != self.row_len() {
            return Err(WHAT);
        }
        let unpack = |b: &[u8; 2]| self.spec.packing.unpack(i16::from_le_bytes(*b));
        let steps = data.as_chunks::<2>().0.chunks_exact(self.levels());
        Ok(self
            .times
            .iter()
            .zip(&self.blends)
            .zip(steps)
            .map(|((valid, blend), values)| Step {
                valid: *valid,
                blend: *blend,
                values: values.iter().map(unpack).collect(),
            })
            .collect())
    }
}

/// Assembles an object file by file. Holds the finished object plus one small row buffer.
pub struct Builder {
    header: Header,
    ids: Vec<[u8; 8]>,
    bytes: Vec<u8>,
    /// Packed values of the current file, `[site][level]`.
    slice: Vec<i16>,
    clamped: usize,
}

impl Builder {
    /// Starts an object with every value missing. `times` must be ascending without repeats.
    pub fn new(
        spec: Spec,
        direction: Option<Direction>,
        sites: &SiteTable,
        times: Vec<UnixTime>,
    ) -> Result<Self> {
        if times.is_empty() || !times.is_sorted_by(|a, b| a < b) {
            return Err(Error::Corrupt { what: "series times" });
        }
        let ids: Vec<_> = sites.sites().iter().map(|s| s.id.0).collect();
        let header = Header {
            direction,
            site_table: sites.fingerprint(),
            sites: ids.len(),
            blends: vec![None; times.len()],
            times,
            spec,
        };
        let row_len = header.row_len();
        let mut bytes = vec![0; HEADER_LEN + ids.len() * row_len];
        let (_, rows) = bytes.split_at_mut_checked(HEADER_LEN).ok_or(Error::Corrupt { what: "series" })?;
        for (row, id) in rows.chunks_exact_mut(row_len).zip(&ids) {
            let (head, data) = row.split_at_mut(ID_LEN);
            head.copy_from_slice(id);
            data.as_chunks_mut::<2>().0.fill(MISSING.to_le_bytes());
        }
        Ok(Self { header, ids, bytes, slice: Vec::new(), clamped: 0 })
    }

    /// Copies one file into its time slot. Returns how many of its sites are not in the table.
    pub fn add(&mut self, file: &SpotFile<'_>) -> Result<usize> {
        let time = self
            .header
            .times
            .binary_search(&file.valid)
            .map_err(|_| Error::Corrupt { what: "valid time" })?;
        let spec = &self.header.spec;
        if file.units != spec.units {
            return Err(Error::Parse {
                what: "expected unit",
                value: format!("{} (wanted {})", file.units, spec.units),
            });
        }
        let direction = match &file.axis {
            Axis::Thresholds { direction, .. } => Some(*direction),
            _ => None,
        };
        if direction != self.header.direction {
            return Err(Error::Corrupt { what: "threshold direction" });
        }
        let rows: Vec<usize> = match file.axis {
            Axis::Single if spec.levels.is_empty() => vec![0],
            _ if spec.levels.is_empty() => {
                return Err(Error::Unsupported { what: "levels for this parameter" });
            }
            _ => spec.levels.iter().map(|l| file.axis.row(*l)).collect::<Result<_>>()?,
        };

        // Files share one site order in practice. If that ever changes, match by ID.
        let (place, strangers) = if file.ids() == self.ids {
            (None, 0)
        } else {
            let index: HashMap<_, _> = self.ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
            let place: Vec<Option<usize>> = file.ids().iter().map(|id| index.get(id).copied()).collect();
            let strangers = place.iter().filter(|p| p.is_none()).count();
            (Some(place), strangers)
        };

        let levels = self.header.levels();
        self.slice.clear();
        self.slice.resize(self.ids.len() * levels, MISSING);
        let (slice, clamped) = (&mut self.slice, &mut self.clamped);
        for (level, row) in rows.iter().enumerate() {
            file.row(*row, |site, value| {
                let Some(site) = place.as_ref().map_or(Some(site), |p| p.get(site).copied().flatten()) else {
                    return;
                };
                let (packed, over) = spec.packing.pack(value);
                *clamped += usize::from(over);
                if let Some(cell) = slice.get_mut(site * levels + level) {
                    *cell = packed;
                }
            })?;
        }

        let row_len = self.header.row_len();
        let at = ID_LEN + time * levels * 2;
        let rows = self.bytes.get_mut(HEADER_LEN..).unwrap_or_default().chunks_exact_mut(row_len);
        for (row, values) in rows.zip(self.slice.chunks_exact(levels)) {
            let cells = row.get_mut(at..at + levels * 2).unwrap_or_default().as_chunks_mut::<2>().0;
            for (cell, value) in cells.iter_mut().zip(values) {
                *cell = value.to_le_bytes();
            }
        }
        if let Some(blend) = self.header.blends.get_mut(time) {
            *blend = Some(file.blend);
        }
        Ok(strangers)
    }

    /// Values that did not fit their packing and were clamped. Should be zero.
    pub fn clamped(&self) -> usize {
        self.clamped
    }

    /// Writes the header and hands over the object.
    pub fn finish(mut self) -> Result<Vec<u8>> {
        let header = self.header.to_bytes()?;
        self.bytes.get_mut(..HEADER_LEN).ok_or(Error::Corrupt { what: "series" })?.copy_from_slice(&header);
        Ok(self.bytes)
    }
}
