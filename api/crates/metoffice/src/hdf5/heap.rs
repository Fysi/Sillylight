//! Fractal heaps, where HDF5 keeps links and attributes once an object has more than eight.

use super::bytes::{Cursor, ReadAt};
use super::header::{Dense, UNDEFINED};
use crate::{Error, Result};

const CORRUPT: Error = Error::Corrupt { what: "fractal heap" };

struct Heap {
    offset_size: usize,
    length_size: usize,
    /// (first heap offset, size, file address) of every direct block.
    blocks: Vec<(u64, u64, u64)>,
}

impl Heap {
    fn open<R: ReadAt + ?Sized>(src: &R, address: u64) -> Result<Self> {
        let mut c = Cursor::new(src.read_at(address, 142)?, "fractal heap");
        c.expect(b"FRHP\0")?;
        c.take(2)?; // heap ID length
        if c.u16()? != 0 {
            return Err(Error::Unsupported { what: "filtered fractal heap" });
        }
        c.take(1)?;
        let max_object = c.uint(4)?;
        c.take(96)?;
        let width = c.uint(2)?;
        let start = c.u64()?;
        let max_direct = c.u64()?;
        let heap_bits = c.u16()?;
        c.take(2)?;
        let root = c.u64()?;
        let rows = c.uint(2)?;
        if width == 0
            || start == 0
            || !start.is_power_of_two()
            || !max_direct.is_power_of_two()
            || root == UNDEFINED
        {
            return Err(CORRUPT);
        }
        // Same two roundings as the HDF5 library: they differ when the size is a power of 256.
        let offset_size = heap_bits.div_ceil(8);
        let mut heap = Self {
            offset_size,
            length_size: (max_direct.ilog2() as usize)
                .div_ceil(8)
                .min(max_object.max(1).ilog2() as usize / 8 + 1),
            blocks: Vec::new(),
        };
        if rows == 0 {
            heap.blocks.push((0, start, root));
            return Ok(heap);
        }
        // Rows 0 and 1 hold blocks of the starting size; every later row doubles it.
        let direct_rows = u64::from(max_direct.ilog2().saturating_sub(start.ilog2())) + 2;
        if rows > direct_rows {
            return Err(Error::Unsupported { what: "deep fractal heap" });
        }
        let entries = rows.checked_mul(width).ok_or(CORRUPT)?;
        let head = 13 + offset_size;
        let len = usize::try_from(entries).ok().and_then(|n| n.checked_mul(8)).ok_or(CORRUPT)?;
        let mut c = Cursor::new(src.read_at(root, head.saturating_add(len))?, "fractal heap");
        c.expect(b"FHIB\0")?;
        c.take(8 + offset_size)?;
        let mut at = 0u64;
        for row in 0..rows {
            let size = start.checked_shl(row.saturating_sub(1) as u32).ok_or(CORRUPT)?;
            for _ in 0..width {
                let address = c.u64()?;
                if address != UNDEFINED {
                    heap.blocks.push((at, size, address));
                }
                at = at.checked_add(size).ok_or(CORRUPT)?;
            }
        }
        Ok(heap)
    }

    fn object<'a, R: ReadAt + ?Sized>(&self, src: &'a R, id: &[u8]) -> Result<&'a [u8]> {
        let mut c = Cursor::new(id, "heap ID");
        if c.u8()? & 0x30 != 0 {
            return Err(Error::Unsupported { what: "huge or tiny heap object" });
        }
        let offset = c.uint(self.offset_size)?;
        let len = c.uint(self.length_size)?;
        let (start, size, address) = self
            .blocks
            .iter()
            .copied()
            .find(|(start, size, _)| offset >= *start && offset - start < *size)
            .ok_or(CORRUPT)?;
        // Offsets count from the start of the block, header included.
        let within = offset - start;
        if within.saturating_add(len) > size {
            return Err(CORRUPT);
        }
        let len = usize::try_from(len).map_err(|_| CORRUPT)?;
        src.read_at(address.checked_add(within).ok_or(CORRUPT)?, len)
    }
}

/// Every object in a densely stored collection, in name-hash order.
pub(super) fn dense_objects<R: ReadAt + ?Sized>(src: &R, dense: Dense) -> Result<Vec<&[u8]>> {
    let mut c = Cursor::new(src.read_at(dense.index, 38)?, "B-tree index");
    c.expect(b"BTHD\0")?;
    let kind = c.u8()?;
    c.take(4)?;
    let record = c.u16()?;
    if c.u16()? != 0 {
        return Err(Error::Unsupported { what: "deep B-tree index" });
    }
    c.take(2)?;
    let root = c.u64()?;
    let count = c.u16()?;
    // Link records put the name hash first, attribute records put the heap ID first.
    let (skip, id) = match kind {
        5 => (4, 7),
        8 => (0, 8),
        _ => return Err(Error::Unsupported { what: "B-tree index type" }),
    };
    if record < skip + id {
        return Err(Error::Corrupt { what: "B-tree index" });
    }
    if count == 0 {
        return Ok(Vec::new());
    }
    let heap = Heap::open(src, dense.heap)?;
    let mut c = Cursor::new(src.read_at(root, 6 + record * count)?, "B-tree index");
    c.expect(b"BTLF\0")?;
    c.take(1)?;
    (0..count)
        .map(|_| {
            let mut r = Cursor::new(c.take(record)?, "B-tree index");
            r.take(skip)?;
            heap.object(src, r.take(id)?)
        })
        .collect()
}
