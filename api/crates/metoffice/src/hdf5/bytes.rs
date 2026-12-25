//! Byte sources and a bounds-checked cursor.

use crate::{Error, Result};

/// Random access to a file that may be only partly in memory.
pub trait ReadAt {
    /// Borrows `len` bytes at `offset`. A [`Sparse`] file answers [`Error::NeedBytes`] for gaps.
    fn read_at(&self, offset: u64, len: usize) -> Result<&[u8]>;
}

impl ReadAt for [u8] {
    fn read_at(&self, offset: u64, len: usize) -> Result<&[u8]> {
        let start = usize::try_from(offset).map_err(|_| Error::Truncated { what: "file" })?;
        let end = start.checked_add(len).ok_or(Error::Truncated { what: "file" })?;
        self.get(start..end).ok_or(Error::Truncated { what: "file" })
    }
}

/// A file known only in pieces, filled by range requests.
#[derive(Debug, Clone, Default)]
pub struct Sparse {
    pieces: Vec<(u64, Vec<u8>)>,
    size: Option<u64>,
}

impl Sparse {
    /// Records the size of the whole object, so reads past the end fail instead of asking for more.
    pub fn set_size(&mut self, size: u64) {
        self.size = Some(size);
    }

    /// Size of the whole object, once known.
    pub fn size(&self) -> Option<u64> {
        self.size
    }

    /// Adds a downloaded piece, joining it to pieces it touches or overlaps.
    pub fn insert(&mut self, offset: u64, bytes: Vec<u8>) {
        let end = |p: &(u64, Vec<u8>)| p.0.saturating_add(p.1.len() as u64);
        let mut new = (offset, bytes);
        let mut kept = Vec::with_capacity(self.pieces.len() + 1);
        for old in self.pieces.drain(..) {
            if end(&old) < new.0 || end(&new) < old.0 {
                kept.push(old);
                continue;
            }
            let (mut first, second) = if old.0 <= new.0 { (old, new) } else { (new, old) };
            let overlap = end(&first).saturating_sub(second.0);
            let skip = usize::try_from(overlap).unwrap_or(usize::MAX);
            first.1.extend_from_slice(second.1.get(skip..).unwrap_or_default());
            new = first;
        }
        kept.push(new);
        self.pieces = kept;
    }

    /// Total bytes held.
    pub fn loaded(&self) -> usize {
        self.pieces.iter().map(|p| p.1.len()).sum()
    }
}

impl ReadAt for Sparse {
    fn read_at(&self, offset: u64, len: usize) -> Result<&[u8]> {
        let end = offset.checked_add(len as u64).ok_or(Error::Corrupt { what: "file offset" })?;
        if self.size.is_some_and(|size| end > size) {
            return Err(Error::Truncated { what: "file" });
        }
        self.pieces
            .iter()
            .find_map(|(start, bytes)| {
                let from = usize::try_from(offset.checked_sub(*start)?).ok()?;
                bytes.get(from..from.checked_add(len)?)
            })
            .ok_or(Error::NeedBytes { offset, len })
    }
}

/// Little-endian reader over a slice.
#[derive(Clone, Copy)]
pub(super) struct Cursor<'a> {
    rest: &'a [u8],
    what: &'static str,
}

impl<'a> Cursor<'a> {
    pub fn new(bytes: &'a [u8], what: &'static str) -> Self {
        Self { rest: bytes, what }
    }

    pub fn left(&self) -> usize {
        self.rest.len()
    }

    pub fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (head, tail) = self.rest.split_at_checked(n).ok_or(Error::Truncated { what: self.what })?;
        self.rest = tail;
        Ok(head)
    }

    /// Unsigned integer of 0 to 8 bytes.
    pub fn uint(&mut self, n: usize) -> Result<u64> {
        if n > 8 {
            return Err(Error::Corrupt { what: self.what });
        }
        Ok(self.take(n)?.iter().rev().fold(0, |v, b| v << 8 | u64::from(*b)))
    }

    pub fn u8(&mut self) -> Result<u8> {
        self.take(1)?.first().copied().ok_or(Error::Truncated { what: self.what })
    }

    pub fn u16(&mut self) -> Result<usize> {
        Ok(self.uint(2)? as usize)
    }

    pub fn u32(&mut self) -> Result<usize> {
        Ok(self.uint(4)? as usize)
    }

    pub fn u64(&mut self) -> Result<u64> {
        self.uint(8)
    }

    pub fn expect(&mut self, magic: &[u8]) -> Result<()> {
        if self.take(magic.len())? == magic { Ok(()) } else { Err(Error::Corrupt { what: self.what }) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn sparse_reports_the_gap() {
        let mut s = Sparse::default();
        s.insert(10, vec![1, 2, 3]);
        assert_eq!(s.read_at(11, 2), Ok(&[2, 3][..]));
        assert_eq!(s.read_at(11, 3), Err(Error::NeedBytes { offset: 11, len: 3 }));
        s.set_size(13);
        assert_eq!(s.read_at(11, 3), Err(Error::Truncated { what: "file" }));
    }

    proptest! {
        #[test]
        fn sparse_equals_the_whole_file(spans in prop::collection::vec((0usize..200, 1usize..60), 1..20), at in 0usize..200, len in 0usize..60) {
            let whole: Vec<u8> = (0..260).map(|i| i as u8).collect();
            let mut s = Sparse::default();
            let mut have = [false; 260];
            for (a, n) in spans {
                let b = a + n;
                s.insert(a as u64, whole[a..b].to_vec());
                have[a..b].fill(true);
            }
            let covered = have[at..at + len].iter().all(|h| *h);
            match s.read_at(at as u64, len) {
                Ok(got) => prop_assert_eq!(got, &whole[at..at + len]),
                Err(_) => prop_assert!(!covered || len == 0),
            }
            prop_assert_eq!(s.loaded(), have.iter().filter(|h| **h).count());
        }
    }
}
