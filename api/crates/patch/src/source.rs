use crate::PatchError;
use core::future::Future;
use core::ops::Range;

/// Two byte ranges closer than this are fetched together.
pub const COALESCE_GAP: u64 = 32 * 1024;
/// No single request asks for more than this.
pub const COALESCE_MAX: u64 = 4 * 1024 * 1024;

/// Something that can hand back pieces of one file: S3, R2, or bytes in a test.
///
/// Rules for implementers:
/// - return one buffer per range, in the same order;
/// - a range that runs past the end of the file returns a short buffer, not an error;
/// - a missing object is [`PatchError::NotFound`];
/// - a server that ignores `Range` and sends the whole file must be treated as an error.
pub trait RangeSource {
    fn read(&self, ranges: Vec<Range<u64>>) -> impl Future<Output = Result<Vec<Vec<u8>>, PatchError>>;
}

/// Merges sorted or unsorted ranges into as few requests as the limits allow.
#[must_use]
pub fn coalesce(mut ranges: Vec<Range<u64>>, gap: u64, max: u64) -> Vec<Range<u64>> {
    ranges.retain(|r| r.end > r.start);
    ranges.sort_by_key(|r| r.start);
    let mut out: Vec<Range<u64>> = Vec::new();
    for r in ranges {
        match out.last_mut() {
            Some(last)
                if r.start <= last.end.saturating_add(gap) && r.end.max(last.end) - last.start <= max =>
            {
                last.end = last.end.max(r.end);
            }
            _ => out.push(r),
        }
    }
    out
}

/// Pieces of a file already fetched.
#[derive(Default)]
pub struct Spans {
    parts: Vec<(u64, Vec<u8>)>,
}

impl Spans {
    pub fn add(&mut self, start: u64, bytes: Vec<u8>) {
        self.parts.push((start, bytes));
    }

    /// The bytes for `range` if one fetched piece holds all of it.
    #[must_use]
    pub fn get(&self, range: &Range<u64>) -> Option<&[u8]> {
        self.parts.iter().find_map(|(start, bytes)| {
            let a = usize::try_from(range.start.checked_sub(*start)?).ok()?;
            let b = usize::try_from(range.end.checked_sub(*start)?).ok()?;
            bytes.get(a..b)
        })
    }
}

/// An in-memory file, for tests and for data already loaded.
impl RangeSource for &[u8] {
    async fn read(&self, ranges: Vec<Range<u64>>) -> Result<Vec<Vec<u8>>, PatchError> {
        let clamp = |v: u64| usize::try_from(v).unwrap_or(usize::MAX).min(self.len());
        Ok(ranges.iter().map(|r| self.get(clamp(r.start)..clamp(r.end)).unwrap_or(&[]).to_vec()).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbours_merge_and_strangers_do_not() {
        let got = coalesce(vec![100..200, 0..90, 5000..6000], 10, 1000);
        assert_eq!(got, vec![0..200, 5000..6000]);
    }

    #[test]
    fn a_merged_request_never_passes_the_limit() {
        let got = coalesce(vec![0..600, 600..1200, 1200..1500], 0, 1000);
        assert_eq!(got, vec![0..600, 600..1500]);
    }

    #[test]
    fn overlapping_ranges_collapse() {
        assert_eq!(coalesce(vec![0..10, 2..5, 9..12, 90..99], 0, 100), vec![0..12, 90..99]);
        assert!(coalesce(vec![7..7, 9..9], 0, 100).is_empty());
    }

    #[test]
    fn spans_only_answer_from_one_piece() {
        let mut s = Spans::default();
        s.add(10, vec![1, 2, 3, 4]);
        assert_eq!(s.get(&(11..13)), Some(&[2u8, 3][..]));
        assert_eq!(s.get(&(9..11)), None);
        assert_eq!(s.get(&(13..15)), None);
    }
}
