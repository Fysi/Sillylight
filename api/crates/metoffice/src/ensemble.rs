//! MOGREPS-UK members at one 2 km cell and its neighbourhood.
//!
//! Each hourly run carries three members, and consecutive runs carry different ones, so six runs give 18.
//! Whole files of hourly rain are about 1.6 MB and take one request. Ranged reads move a tenth of that but take
//! about eight requests. [`Access`] picks; whole files are the better default in a Worker.

use crate::grid::{Cell, MODEL_COLS, MODEL_ROWS};
use crate::hdf5::{Chunk, File, Object, ReadAt, Rect, Sparse};
use crate::http::{Body, Fetch, Origin, Range, get_optional};
use crate::time::{HOUR, UnixTime};
use crate::{Error, Result};
use futures_util::future::{try_join, try_join_all};

/// A field in the ensemble bucket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Field {
    /// Name in the key.
    pub file: &'static str,
    /// Name of the variable inside the file.
    pub variable: &'static str,
    /// Unit it must declare.
    pub units: &'static str,
}

/// Rain and melted snow in the hour ending at the valid time, in metres of water. No file for lead 0.
///
/// Stored in steps of 2^-17 m: there is a value at 0.198 mm and one at 0.206 mm, none at exactly 0.2 mm.
pub const PRECIPITATION_1H: Field = Field {
    file: "precipitation_accumulation-PT01H",
    variable: "lwe_thickness_of_precipitation_amount",
    units: "m",
};

/// Bucket name.
pub const BUCKET: &str = "met-office-uk-ensemble-model-data";

/// Key of one field at one valid time in one run.
pub fn key(run: UnixTime, valid: UnixTime, field: &Field) -> Result<String> {
    let lead = valid.0 - run.0;
    if lead < 0 {
        return Err(Error::Missing("forecast before the run started".to_owned()));
    }
    let stamp = run.stamp();
    let time = stamp.split_once('T').map_or("", |(_, t)| t);
    Ok(format!(
        "uk-ensemble/{}/T{time}/{}-PT{:04}H{:02}M-{}.nc",
        run.day_path(),
        valid.stamp(),
        lead / HOUR,
        lead % HOUR / 60,
        field.file
    ))
}

/// Values around one cell for every member in a file.
#[derive(Debug, Clone, PartialEq)]
pub struct Window {
    /// Run start.
    pub run: UnixTime,
    /// Valid time.
    pub valid: UnixTime,
    /// Member numbers, distinct across consecutive runs.
    pub realizations: Vec<i64>,
    /// Cells covered, clipped at the edge of the model.
    pub rect: Rect,
    centre: usize,
    members: Vec<Vec<Option<f32>>>,
}

impl Window {
    /// Each member's value at the cell itself.
    pub fn centre(&self) -> Vec<Option<f32>> {
        self.members.iter().map(|m| m.get(self.centre).copied().flatten()).collect()
    }

    /// Each member's cells, row by row from the south-west.
    pub fn members(&self) -> &[Vec<Option<f32>>] {
        &self.members
    }

    /// Cells at or over a threshold and cells with data, across members and neighbourhood.
    pub fn count_at_least(&self, threshold: f32) -> (usize, usize) {
        let values = self.members.iter().flatten().flatten();
        values.fold((0, 0), |(hit, n), v| (hit + usize::from(*v >= threshold), n + 1))
    }
}

/// How to download.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// One request for the whole file.
    Whole,
    /// Only the pieces needed.
    Ranged,
}

/// Reads a window from a file already in memory.
pub fn window<R: ReadAt + ?Sized>(src: &R, field: &Field, cell: Cell, radius: usize) -> Result<Window> {
    let file = File::open(src)?;
    let data = data(&file, field)?;
    let rect = Rect::around(cell.row, cell.col, radius, (MODEL_ROWS, MODEL_COLS))?;
    let one = |name: &str| {
        file.object(name)?
            .i64s()?
            .first()
            .copied()
            .map(UnixTime)
            .ok_or_else(|| Error::Missing(name.to_owned()))
    };
    let realizations = file.object("realization")?.i64s()?;
    let mut scratch = Vec::new();
    let members = (0..member_count(&data))
        .map(|m| data.window(&[m], &rect, &mut scratch))
        .collect::<Result<Vec<_>>>()?;
    if members.len() != realizations.len() {
        return Err(Error::Corrupt { what: "member list" });
    }
    let centre = (cell.row - rect.rows.start) * rect.cols.len() + (cell.col - rect.cols.start);
    Ok(Window {
        run: one("forecast_reference_time")?,
        valid: one("time")?,
        realizations,
        rect,
        centre,
        members,
    })
}

fn member_count<R: ReadAt + ?Sized>(data: &Object<'_, R>) -> u64 {
    data.dims().first().copied().unwrap_or(0)
}

fn data<'a, R: ReadAt + ?Sized>(file: &File<'a, R>, field: &Field) -> Result<Object<'a, R>> {
    let data = file.object(field.variable)?;
    match data.dims() {
        [m, rows, cols] if *m <= 64 && (*rows, *cols) == (MODEL_ROWS as u64, MODEL_COLS as u64) => {}
        _ => return Err(Error::Unsupported { what: "ensemble grid shape" }),
    }
    let found = data.text("units")?;
    if found != field.units {
        return Err(Error::parse("expected unit", &found));
    }
    Ok(data)
}

/// Downloads and reads a window. `Ok(None)` means the file does not exist (yet, or any more).
pub async fn fetch_window<F: Fetch>(
    fetch: &F,
    origin: &Origin,
    key: &str,
    field: &Field,
    cell: Cell,
    radius: usize,
    access: Access,
) -> Result<Option<Window>> {
    let url = origin.url(key);
    match access {
        Access::Whole => {
            let Some(body) = get_optional(fetch, &url, None).await? else { return Ok(None) };
            window(body.bytes.as_slice(), field, cell, radius).map(Some)
        }
        Access::Ranged => {
            let Some(file) = fetch_pieces(fetch, &url, field, cell, radius).await? else { return Ok(None) };
            window(&file, field, cell, radius).map(Some)
        }
    }
}

/// Object headers and the root of the chunk index sit at the start, names and coordinates at the end.
const HEAD: u64 = 12 << 10;
const TAIL: u64 = 40 << 10;
/// Smallest follow-up request: one node of the chunk index.
const NODE: u64 = 4 << 10;
/// Reading through a gap this small is cheaper than another request.
const GAP: u64 = 32 << 10;
/// Follow-up requests allowed while finding the chunks. Real files need about three.
const MAX_ROUNDS: usize = 16;

fn place(file: &mut Sparse, body: Body) {
    let (offset, size) = body.placed.unwrap_or((0, body.bytes.len() as u64));
    file.set_size(size);
    file.insert(offset, body.bytes);
}

async fn fetch_pieces<F: Fetch>(
    fetch: &F,
    url: &str,
    field: &Field,
    cell: Cell,
    radius: usize,
) -> Result<Option<Sparse>> {
    let head = get_optional(fetch, url, Some(Range::At { offset: 0, len: HEAD }));
    let tail = get_optional(fetch, url, Some(Range::Last(TAIL)));
    let (Some(head), Some(tail)) = try_join(head, tail).await? else { return Ok(None) };
    let mut file = Sparse::default();
    place(&mut file, head);
    place(&mut file, tail);

    let rect = Rect::around(cell.row, cell.col, radius, (MODEL_ROWS, MODEL_COLS))?;
    let mut rounds = 0;
    let chunks = loop {
        match locate(&file, field, &rect) {
            Err(Error::NeedBytes { offset, len }) if rounds < MAX_ROUNDS => {
                rounds += 1;
                let left = file.size().unwrap_or(u64::MAX).saturating_sub(offset);
                let len = NODE.max(len as u64).min(left);
                place(&mut file, fetch.get(url, Some(Range::At { offset, len })).await?);
            }
            other => break other?,
        }
    };
    let ranges = join_ranges(chunks.iter().map(|c| (c.address, c.size as u64)).collect(), GAP);
    for body in
        try_join_all(ranges.into_iter().map(|(offset, len)| fetch.get(url, Some(Range::At { offset, len }))))
            .await?
    {
        place(&mut file, body);
    }
    Ok(Some(file))
}

fn locate(src: &Sparse, field: &Field, rect: &Rect) -> Result<Vec<Chunk>> {
    let data = data(&File::open(src)?, field)?;
    let mut out = Vec::new();
    for m in 0..member_count(&data) {
        out.extend(data.tiles(&[m], rect)?.into_iter().filter_map(|t| t.chunk));
    }
    Ok(out)
}

/// Merges (offset, length) pairs separated by at most `gap` bytes.
fn join_ranges(mut ranges: Vec<(u64, u64)>, gap: u64) -> Vec<(u64, u64)> {
    ranges.sort_unstable();
    let mut out: Vec<(u64, u64)> = Vec::new();
    for (offset, len) in ranges {
        let end = offset.saturating_add(len);
        match out.last_mut() {
            Some((start, n)) if offset <= start.saturating_add(*n).saturating_add(gap) => {
                *n = end.saturating_sub(*start).max(*n)
            }
            _ => out.push((offset, len)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_matches_the_bucket() {
        let run = UnixTime::parse("20261225T0600Z").unwrap();
        let k = key(run, run.plus(6 * HOUR), &PRECIPITATION_1H).unwrap();
        assert_eq!(
            k,
            "uk-ensemble/2026/12/25/T0600Z/20261225T1200Z-PT0006H00M-precipitation_accumulation-PT01H.nc"
        );
        assert!(key(run, run.plus(-1), &PRECIPITATION_1H).is_err());
    }

    #[test]
    fn close_ranges_become_one_request() {
        assert_eq!(join_ranges(vec![(100, 10), (0, 10), (15, 5), (12, 2)], 5), [(0, 20), (100, 10)]);
        assert_eq!(join_ranges(vec![(0, 100), (10, 5)], 0), [(0, 100)]);
        assert!(join_ranges(vec![], 5).is_empty());
    }
}
