//! The object that is stored: one parameter, every site, every hour.
//!
//! ```text
//! 0      "SLS2", u32 length of the JSON header, JSON, zero padding
//! 8192   site 0: 8-byte site ID, then i16 values [time][level], little-endian
//!        site 1: ...
//! ```
//!
//! A request for one site needs the header (the same for everyone) and one short range. Each row starts with its
//! site ID, so a row can never be mistaken for another site's.

use crate::param::{MISSING, Packing, Product, Spec};
use crate::site::{SiteId, SiteTable};
use crate::spot::{Axis, Direction, SpotFile};
use crate::time::{HOUR, UnixTime};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ops::Range;

/// Bytes reserved for the header.
pub const HEADER_LEN: usize = 8192;
const MAGIC: &[u8; 4] = b"SLS2";
const ID_LEN: usize = 8;
const HEADER: Error = Error::Corrupt { what: "series header" };
const ROW: Error = Error::Truncated { what: "series row" };

/// Describes a stored series.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Header {
    pub param: String,
    /// Copied from the [`Spec`], so that an object stays readable when the settings change.
    pub levels: Vec<f32>,
    pub packing: Packing,
    /// [`SiteTable::fingerprint`] of the table that gives the row order.
    pub site_table: String,
    /// Number of rows.
    pub sites: usize,
    /// When this object was built.
    pub made_at: UnixTime,
    /// The first valid time. The others follow hour by hour.
    pub first: UnixTime,
    /// Blend time behind each valid time. `None` where no file could be read.
    pub blends: Vec<Option<UnixTime>>,
}

/// One time step for one site.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    /// Valid time.
    pub valid: UnixTime,
    /// When the forecast was blended.
    pub blend: UnixTime,
    /// One value per level.
    pub values: Vec<Option<f32>>,
}

impl Header {
    fn step_len(&self) -> usize {
        self.levels.len().max(1) * 2
    }

    /// Bytes per site.
    fn row_len(&self) -> usize {
        ID_LEN + self.blends.len() * self.step_len()
    }

    /// Where a site's row is. `row` comes from the site table with the same fingerprint.
    pub fn row_range(&self, row: usize) -> Option<Range<usize>> {
        let start = HEADER_LEN + row * self.row_len();
        (row < self.sites).then(|| start..start + self.row_len())
    }

    /// Position of a valid time in each row.
    fn position(&self, valid: UnixTime) -> Option<usize> {
        let ahead = valid.since(self.first);
        let hours = usize::try_from(ahead.div_euclid(HOUR)).ok()?;
        (ahead % HOUR == 0 && hours < self.blends.len()).then_some(hours)
    }

    /// Blend time of the file behind a valid time, if there is one.
    pub fn blend(&self, valid: UnixTime) -> Option<UnixTime> {
        self.blends.get(self.position(valid)?).copied().flatten()
    }

    fn to_bytes(&self) -> Result<Vec<u8>> {
        let json = serde_json::to_vec(self).map_err(|_| HEADER)?;
        let len = u32::try_from(json.len()).map_err(|_| HEADER)?;
        let mut out = Vec::with_capacity(HEADER_LEN);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&json);
        if out.len() > HEADER_LEN {
            return Err(Error::Unsupported { what: "series header over 8 KB" });
        }
        out.resize(HEADER_LEN, 0);
        Ok(out)
    }

    fn parse(bytes: &[u8]) -> Result<Self> {
        let (magic, rest) = bytes.split_first_chunk::<4>().ok_or(HEADER)?;
        let (len, rest) = rest.split_first_chunk::<4>().ok_or(HEADER)?;
        let len = usize::try_from(u32::from_le_bytes(*len)).map_err(|_| HEADER)?;
        if magic != MAGIC {
            return Err(HEADER);
        }
        serde_json::from_slice(rest.get(..len).ok_or(HEADER)?).map_err(|_| HEADER)
    }

    /// Decodes the bytes at [`Header::row_range`], checking they belong to the wanted site. Hours without a file are
    /// left out.
    pub fn read_row(&self, bytes: &[u8], wanted: SiteId) -> Result<Vec<Step>> {
        let (id, data) = bytes.split_first_chunk::<ID_LEN>().ok_or(ROW)?;
        if *id != wanted.0 {
            return Err(Error::Corrupt { what: "series row (another site)" });
        }
        if bytes.len() != self.row_len() {
            return Err(ROW);
        }
        let unpack = |b: &[u8; 2]| self.packing.unpack(i16::from_le_bytes(*b));
        let steps = data.chunks_exact(self.step_len()).zip(&self.blends).enumerate();
        let step = |(i, (values, blend)): (usize, (&[u8], &Option<UnixTime>))| {
            Some(Step {
                valid: self.first.plus(i64::try_from(i).ok()? * HOUR),
                blend: (*blend)?,
                values: values.as_chunks::<2>().0.iter().map(unpack).collect(),
            })
        };
        Ok(steps.filter_map(step).collect())
    }
}

/// A whole object in memory. It can be read, moved on in time, and filled file by file.
pub struct Series {
    header: Header,
    /// Header space, then the rows.
    bytes: Vec<u8>,
}

impl Series {
    /// An object with every value missing, for valid times that follow `first` hour by hour.
    pub fn empty(spec: &Spec, sites: &SiteTable, first: UnixTime, hours: u8, made_at: UnixTime) -> Self {
        let header = Header {
            param: spec.param.to_owned(),
            levels: spec.levels.to_vec(),
            packing: spec.packing,
            site_table: sites.fingerprint(),
            sites: sites.sites().len(),
            made_at,
            first,
            blends: vec![None; usize::from(hours)],
        };
        let mut bytes = vec![0; HEADER_LEN];
        bytes.reserve_exact(header.sites * header.row_len());
        for site in sites.sites() {
            bytes.extend_from_slice(&site.id.0);
            bytes.resize(bytes.len() + header.row_len() - ID_LEN, 0);
        }
        let mut series = Self { header, bytes };
        series.blank(0..usize::from(hours));
        series
    }

    /// Takes over a stored object.
    pub fn open(bytes: Vec<u8>) -> Result<Self> {
        let header = Header::parse(&bytes)?;
        let size = header.sites.checked_mul(header.row_len()).and_then(|n| n.checked_add(HEADER_LEN));
        if size == Some(bytes.len()) { Ok(Self { header, bytes }) } else { Err(ROW) }
    }

    pub fn header(&self) -> &Header {
        &self.header
    }

    /// Whether it was built with these settings.
    pub fn follows(&self, spec: &Spec) -> bool {
        let h = &self.header;
        h.param == spec.param
            && h.levels == spec.levels
            && h.packing == spec.packing
            && h.blends.len() == usize::from(spec.hours())
    }

    /// One site's row, by position in the site table. For callers that hold the whole object.
    pub fn site(&self, id: SiteId) -> Option<Vec<Step>> {
        let row = self.rows().find(|row| row.starts_with(&id.0))?;
        self.header.read_row(row, id).ok()
    }

    fn rows(&self) -> impl Iterator<Item = &[u8]> {
        self.bytes.get(HEADER_LEN..).unwrap_or_default().chunks_exact(self.header.row_len())
    }

    fn rows_mut(&mut self) -> impl Iterator<Item = &mut [u8]> {
        self.bytes.get_mut(HEADER_LEN..).unwrap_or_default().chunks_exact_mut(self.header.row_len())
    }

    /// Marks steps as missing at every site.
    fn blank(&mut self, steps: Range<usize>) {
        let len = self.header.step_len();
        let cells = ID_LEN + steps.start * len..ID_LEN + steps.end * len;
        for row in self.rows_mut() {
            row.get_mut(cells.clone()).unwrap_or_default().as_chunks_mut::<2>().0.fill(MISSING.to_le_bytes());
        }
    }

    /// Drops the hours before `first` and makes room at the end. An older `first` changes nothing.
    pub fn move_on(&mut self, first: UnixTime, made_at: UnixTime) {
        self.header.made_at = made_at;
        let hours = self.header.blends.len();
        let gone = usize::try_from(first.since(self.header.first).div_euclid(HOUR)).unwrap_or(0).min(hours);
        if gone == 0 {
            return;
        }
        let shift = gone * self.header.step_len();
        for row in self.rows_mut() {
            row.copy_within(ID_LEN + shift.., ID_LEN);
        }
        self.header.first = first;
        self.header.blends.drain(..gone);
        self.header.blends.resize(hours, None);
        self.blank(hours - gone..hours);
    }

    /// Copies one file into its hour, replacing what was there. Refuses a file with a value that no real place has,
    /// and then changes nothing.
    pub fn add(&mut self, spec: &Spec, file: &SpotFile<'_>) -> Result<()> {
        let hour = self.header.position(file.valid).ok_or(Error::Corrupt { what: "valid time" })?;
        let packed = self.pack(spec, file)?;
        let len = self.header.step_len();
        let cells = ID_LEN + hour * len..ID_LEN + (hour + 1) * len;
        for (row, values) in self.rows_mut().zip(packed.chunks_exact(len / 2)) {
            let cells = row.get_mut(cells.clone()).unwrap_or_default().as_chunks_mut::<2>().0;
            for (cell, value) in cells.iter_mut().zip(values) {
                *cell = value.to_le_bytes();
            }
        }
        if let Some(blend) = self.header.blends.get_mut(hour) {
            *blend = Some(file.blend);
        }
        Ok(())
    }

    /// The wanted levels of a file, `[site][level]` in our own row order.
    fn pack(&self, spec: &Spec, file: &SpotFile<'_>) -> Result<Vec<i16>> {
        let levels = self.header.step_len() / 2;
        let place = self.places(file);
        let mut packed = vec![MISSING; self.header.sites * levels];
        let (mut missing, mut wild) = (0, false);
        for (level, row) in wanted_rows(spec, file)?.into_iter().enumerate() {
            file.row(row, |site, value| {
                missing += usize::from(value.is_none());
                wild |= value.is_some_and(|v| !spec.limits.contains(&v));
                let site = place.as_ref().map_or(Some(site), |p| p.get(site).copied().flatten());
                if let Some(cell) = site.and_then(|s| packed.get_mut(s * levels + level)) {
                    *cell = spec.packing.pack(value);
                }
            })?;
        }
        if wild {
            return Err(Error::Implausible(spec.param));
        }
        // Real files have no gaps at all.
        if missing > file.ids().len() * levels / 10 {
            return Err(Error::Implausible("number of sites without a value"));
        }
        Ok(packed)
    }

    /// Our row for each site of the file. `None` when the file has the same sites in the same order, as it nearly
    /// always does. Sites that we do not know are skipped.
    fn places(&self, file: &SpotFile<'_>) -> Option<Vec<Option<usize>>> {
        let ours = || self.rows().filter_map(|row| row.first_chunk::<ID_LEN>());
        if ours().eq(file.ids()) {
            return None;
        }
        let index: HashMap<_, _> = ours().enumerate().map(|(i, id)| (id, i)).collect();
        Some(file.ids().iter().map(|id| index.get(id).copied()).collect())
    }

    /// Writes the header and hands over the object.
    pub fn into_bytes(mut self) -> Result<Vec<u8>> {
        let header = self.header.to_bytes()?;
        self.bytes.get_mut(..HEADER_LEN).ok_or(HEADER)?.copy_from_slice(&header);
        Ok(self.bytes)
    }
}

/// The rows of a file that hold the levels we keep, after checking that it is what we expect.
fn wanted_rows(spec: &Spec, file: &SpotFile<'_>) -> Result<Vec<usize>> {
    if file.units != spec.units {
        return Err(Error::Unsupported { what: "unit" });
    }
    let expected = match &file.axis {
        Axis::Thresholds { direction, .. } => {
            spec.product == Product::Probabilities && *direction == Direction::Above
        }
        _ => spec.product == Product::Percentiles,
    };
    if !expected {
        return Err(Error::Unsupported { what: "kind of value for this parameter" });
    }
    match file.axis {
        Axis::Single if spec.levels.is_empty() => Ok(vec![0]),
        _ if spec.levels.is_empty() => Err(Error::Unsupported { what: "levels for this parameter" }),
        _ => spec.levels.iter().map(|l| file.axis.row(*l)).collect(),
    }
}
