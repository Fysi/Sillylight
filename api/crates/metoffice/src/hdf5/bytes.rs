//! Bounds-checked reading.

use crate::{Error, Result};

/// `len` bytes at `offset`.
pub(super) fn slice(file: &[u8], offset: u64, len: usize) -> Result<&[u8]> {
    const SHORT: Error = Error::Truncated { what: "file" };
    let start = usize::try_from(offset).map_err(|_| SHORT)?;
    file.get(start..start.checked_add(len).ok_or(SHORT)?).ok_or(SHORT)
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
