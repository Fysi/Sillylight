//! Object headers (versions 1 and 2) and the messages inside them.

use super::bytes::{Cursor, ReadAt};
use crate::{Error, Result};

/// Marks an address that was never allocated.
pub(super) const UNDEFINED: u64 = u64::MAX;
/// More header blocks than any sane object needs; stops malicious loops.
const MAX_BLOCKS: usize = 64;

/// Element type of a dataset or attribute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DType {
    /// Little-endian IEEE float.
    F32,
    /// Little-endian IEEE double.
    F64,
    /// Little-endian signed integer.
    I32,
    /// Little-endian signed integer.
    I64,
    /// Fixed-length string of this many bytes.
    Str(usize),
    /// Anything else, with its size.
    Other(usize),
}

impl DType {
    /// Bytes per element.
    pub fn size(self) -> usize {
        match self {
            Self::F32 | Self::I32 => 4,
            Self::F64 | Self::I64 => 8,
            Self::Str(n) | Self::Other(n) => n,
        }
    }

    fn parse(bytes: &[u8]) -> Result<Self> {
        let mut c = Cursor::new(bytes, "datatype");
        let class = c.u8()? & 15;
        let flags = c.uint(3)?;
        let size = c.u32()?;
        let big_endian = flags & 1 != 0;
        let signed = flags & 8 != 0;
        Ok(match (class, size) {
            (1, 4) if !big_endian => Self::F32,
            (1, 8) if !big_endian => Self::F64,
            (0, 4) if !big_endian && signed => Self::I32,
            (0, 8) if !big_endian && signed => Self::I64,
            (3, n) => Self::Str(n),
            (_, n) => Self::Other(n),
        })
    }
}

/// Where a dataset's bytes are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Layout {
    Compact(Vec<u8>),
    Contiguous { address: u64, size: u64 },
    Chunked { btree: u64, chunk: Vec<u64> },
}

/// Chunk filters this reader can undo, in the order they were applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Filter {
    Deflate,
    Shuffle,
}

/// A small value attached to a group or dataset.
#[derive(Debug, Clone, PartialEq)]
pub struct Attribute {
    /// Attribute name.
    pub name: String,
    dtype: DType,
    data: Vec<u8>,
}

impl Attribute {
    /// Text value, without trailing NULs or spaces.
    pub fn text(&self) -> Option<&str> {
        let DType::Str(_) = self.dtype else { return None };
        let s = std::str::from_utf8(&self.data).ok()?;
        Some(s.trim_end_matches(['\0', ' ']))
    }

    /// First element as a number.
    pub fn number(&self) -> Option<f64> {
        match self.dtype {
            DType::F64 => Some(f64::from_le_bytes(*self.data.first_chunk()?)),
            DType::F32 => Some(f64::from(f32::from_le_bytes(*self.data.first_chunk()?))),
            DType::I32 => Some(f64::from(i32::from_le_bytes(*self.data.first_chunk()?))),
            DType::I64 => Some(i64::from_le_bytes(*self.data.first_chunk()?) as f64),
            _ => None,
        }
    }
}

/// Heap address and name index of a densely stored collection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Dense {
    pub heap: u64,
    pub index: u64,
}

/// Everything this reader wants to know about one object.
#[derive(Debug, Clone, Default)]
pub(super) struct Header {
    pub dims: Option<Vec<u64>>,
    pub dtype: Option<DType>,
    pub fill: Option<Vec<u8>>,
    pub layout: Option<Layout>,
    pub filters: Vec<Filter>,
    pub attributes: Vec<Attribute>,
    pub dense_attributes: Option<Dense>,
    pub links: Vec<(String, u64)>,
    pub dense_links: Option<Dense>,
}

struct Block {
    address: u64,
    len: usize,
}

impl Header {
    pub fn read<R: ReadAt + ?Sized>(src: &R, address: u64) -> Result<Self> {
        let mut out = Self::default();
        if src.read_at(address, 4)? == b"OHDR" {
            out.read_v2(src, address)?
        } else {
            out.read_v1(src, address)?
        }
        Ok(out)
    }

    fn read_v1<R: ReadAt + ?Sized>(&mut self, src: &R, address: u64) -> Result<()> {
        let mut c = Cursor::new(src.read_at(address, 16)?, "object header");
        c.expect(&[1, 0])?;
        let mut left = c.u16()?;
        c.take(4)?;
        let len = c.u32()?;
        let mut blocks = vec![Block { address: address.saturating_add(16), len }];
        let mut done = 0;
        while let Some(b) = blocks.pop() {
            done += 1;
            if done > MAX_BLOCKS {
                return Err(Error::Corrupt { what: "object header" });
            }
            let mut c = Cursor::new(src.read_at(b.address, b.len)?, "object header");
            while left > 0 && c.left() >= 8 {
                let kind = c.u16()?;
                let size = c.u16()?;
                let flags = c.u8()?;
                c.take(3)?;
                let body = c.take(size)?;
                left -= 1;
                if kind == 0x10 {
                    blocks.push(continuation(body)?);
                } else {
                    self.message(kind, flags, body)?;
                }
            }
        }
        Ok(())
    }

    fn read_v2<R: ReadAt + ?Sized>(&mut self, src: &R, address: u64) -> Result<()> {
        let mut c = Cursor::new(src.read_at(address, 6)?, "object header");
        c.expect(b"OHDR\x02")?;
        let flags = c.u8()?;
        let mut skip = 6;
        skip += if flags & 0x20 != 0 { 16 } else { 0 };
        skip += if flags & 0x10 != 0 { 4 } else { 0 };
        let width = 1usize << (flags & 3);
        let mut c = Cursor::new(src.read_at(address.saturating_add(skip), width)?, "object header");
        let len = usize::try_from(c.uint(width)?).map_err(|_| Error::Corrupt { what: "object header" })?;
        let first = Block { address: address.saturating_add(skip).saturating_add(width as u64), len };
        let order = if flags & 4 != 0 { 2 } else { 0 };
        let mut blocks = vec![first];
        let mut done = 0;
        while let Some(b) = blocks.pop() {
            done += 1;
            if done > MAX_BLOCKS {
                return Err(Error::Corrupt { what: "object header" });
            }
            let mut c = Cursor::new(src.read_at(b.address, b.len)?, "object header");
            if done > 1 {
                c.expect(b"OCHK")?;
            }
            // Continuation blocks end with a checksum; the first block's checksum lies outside `len`.
            let tail = if done > 1 { 4 } else { 0 };
            while c.left() >= 4 + order + tail {
                let kind = usize::from(c.u8()?);
                let size = c.u16()?;
                let flags = c.u8()?;
                c.take(order)?;
                let body = c.take(size)?;
                if kind == 0x10 {
                    blocks.push(continuation(body)?);
                } else {
                    self.message(kind, flags, body)?;
                }
            }
        }
        Ok(())
    }

    fn message(&mut self, kind: usize, flags: u8, body: &[u8]) -> Result<()> {
        let shared = flags & 2 != 0;
        match kind {
            0x01 | 0x03 | 0x08 | 0x0b if shared => {
                return Err(Error::Unsupported { what: "shared header message" });
            }
            0x01 => self.dims = Some(dataspace(body)?),
            0x02 => self.dense_links = dense(body, 8)?,
            0x03 => self.dtype = Some(DType::parse(body)?),
            0x05 => self.fill = fill_value(body)?,
            0x06 => self.links.extend(link(body)?),
            0x08 => self.layout = Some(layout(body)?),
            0x0b => self.filters = filters(body)?,
            0x0c if !shared => self.attributes.extend(attribute(body)?),
            0x11 => return Err(Error::Unsupported { what: "old-style HDF5 group" }),
            0x15 => self.dense_attributes = dense(body, 2)?,
            _ => {}
        }
        Ok(())
    }
}

fn continuation(body: &[u8]) -> Result<Block> {
    let mut c = Cursor::new(body, "header continuation");
    let address = c.u64()?;
    let len = usize::try_from(c.u64()?).map_err(|_| Error::Corrupt { what: "header continuation" })?;
    Ok(Block { address, len })
}

fn dataspace(body: &[u8]) -> Result<Vec<u64>> {
    let mut c = Cursor::new(body, "dataspace");
    let version = c.u8()?;
    let rank = c.u8()?;
    c.take(match version {
        1 => 6,
        2 => 2,
        _ => return Err(Error::Unsupported { what: "dataspace version" }),
    })?;
    (0..rank).map(|_| c.u64()).collect()
}

fn dense(body: &[u8], order_width: usize) -> Result<Option<Dense>> {
    let mut c = Cursor::new(body, "link or attribute info");
    c.expect(&[0])?;
    let flags = c.u8()?;
    if flags & 1 != 0 {
        c.take(order_width)?;
    }
    let d = Dense { heap: c.u64()?, index: c.u64()? };
    Ok((d.heap != UNDEFINED && d.index != UNDEFINED).then_some(d))
}

fn fill_value(body: &[u8]) -> Result<Option<Vec<u8>>> {
    let mut c = Cursor::new(body, "fill value");
    let version = c.u8()?;
    let defined = match version {
        1 | 2 => {
            c.take(2)?;
            c.u8()? != 0
        }
        3 => c.u8()? & 0x20 != 0,
        _ => return Err(Error::Unsupported { what: "fill value version" }),
    };
    if !defined || c.left() < 4 {
        return Ok(None);
    }
    let n = c.u32()?;
    Ok((n > 0).then_some(c.take(n)?.to_vec()))
}

pub(super) fn link(body: &[u8]) -> Result<Option<(String, u64)>> {
    let mut c = Cursor::new(body, "link");
    c.expect(&[1])?;
    let flags = c.u8()?;
    let kind = if flags & 8 != 0 { c.u8()? } else { 0 };
    if flags & 4 != 0 {
        c.take(8)?;
    }
    if flags & 16 != 0 {
        c.take(1)?;
    }
    let n = usize::try_from(c.uint(1 << (flags & 3))?).map_err(|_| Error::Corrupt { what: "link" })?;
    let name = String::from_utf8_lossy(c.take(n)?).into_owned();
    Ok(if kind == 0 { Some((name, c.u64()?)) } else { None })
}

fn layout(body: &[u8]) -> Result<Layout> {
    let mut c = Cursor::new(body, "data layout");
    if c.u8()? != 3 {
        return Err(Error::Unsupported { what: "data layout version" });
    }
    match c.u8()? {
        0 => {
            let n = c.u16()?;
            Ok(Layout::Compact(c.take(n)?.to_vec()))
        }
        1 => Ok(Layout::Contiguous { address: c.u64()?, size: c.u64()? }),
        2 => {
            let rank = usize::from(c.u8()?);
            let btree = c.u64()?;
            let mut chunk = (0..rank).map(|_| c.uint(4)).collect::<Result<Vec<_>>>()?;
            chunk.pop(); // the last entry is the element size
            Ok(Layout::Chunked { btree, chunk })
        }
        _ => Err(Error::Unsupported { what: "data layout class" }),
    }
}

fn filters(body: &[u8]) -> Result<Vec<Filter>> {
    let mut c = Cursor::new(body, "filter pipeline");
    let version = c.u8()?;
    let n = c.u8()?;
    if version == 1 {
        c.take(6)?;
    }
    let mut out = Vec::with_capacity(usize::from(n));
    for _ in 0..n {
        let id = c.u16()?;
        let name = if version == 1 || id >= 256 { c.u16()? } else { 0 };
        c.take(2)?;
        let values = c.u16()?;
        c.take(if version == 1 { name.next_multiple_of(8) } else { name })?;
        c.take(4 * values)?;
        if version == 1 && values % 2 == 1 {
            c.take(4)?;
        }
        out.push(match id {
            1 => Filter::Deflate,
            2 => Filter::Shuffle,
            _ => return Err(Error::Unsupported { what: "chunk filter" }),
        });
    }
    Ok(out)
}

pub(super) fn attribute(body: &[u8]) -> Result<Option<Attribute>> {
    let mut c = Cursor::new(body, "attribute");
    let version = c.u8()?;
    let flags = c.u8()?;
    let (name, dtype, space) = (c.u16()?, c.u16()?, c.u16()?);
    if version == 3 {
        c.take(1)?;
    }
    let pad = |n: usize| if version == 1 { n.next_multiple_of(8) } else { n };
    let name = c.take(pad(name))?;
    let dtype = c.take(pad(dtype))?;
    let space = c.take(pad(space))?;
    if version > 1 && flags & 3 != 0 {
        return Ok(None); // type or shape stored elsewhere; nothing we need does this
    }
    let name = String::from_utf8_lossy(name.split(|b| *b == 0).next().unwrap_or_default()).into_owned();
    let dtype = DType::parse(dtype)?;
    let count = dataspace(space)?.iter().try_fold(1u64, |a, d| a.checked_mul(*d));
    let len = count
        .and_then(|n| n.checked_mul(dtype.size() as u64))
        .and_then(|n| usize::try_from(n).ok())
        .ok_or(Error::Corrupt { what: "attribute" })?;
    Ok(Some(Attribute { name, dtype, data: c.take(len)?.to_vec() }))
}
