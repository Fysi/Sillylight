//! A read-only HDF5 subset covering what the Met Office writes: superblocks 0, 2 and 3, object headers
//! 1 and 2, compact and dense links and attributes, contiguous data, and chunked data behind a
//! version 1 B-tree with deflate and shuffle.
//!
//! The reader is synchronous and works on a [`ReadAt`]. Given a whole file it just reads. Given a
//! [`Sparse`] file it fails with [`Error::NeedBytes`], the caller downloads that range and calls again.

mod bytes;
mod header;
mod heap;
mod window;

pub use bytes::{ReadAt, Sparse};
pub use header::{Attribute, DType};
pub use window::{Rect, Tile};

use bytes::Cursor;
use header::{Filter, Header, Layout, UNDEFINED};

use crate::{Error, Result};

/// Refuse to expand anything larger than this. The biggest real chunk is under 3 MB.
const MAX_CHUNK: u64 = 32 << 20;
/// Deepest chunk B-tree accepted.
const MAX_DEPTH: usize = 8;

/// An open file.
#[derive(Clone, Copy)]
pub struct File<'a, R: ReadAt + ?Sized> {
    src: &'a R,
    root: u64,
}

/// A group or dataset.
pub struct Object<'a, R: ReadAt + ?Sized> {
    src: &'a R,
    header: Header,
}

/// One stored chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chunk {
    /// Offset in the file.
    pub address: u64,
    /// Stored size in bytes.
    pub size: usize,
    /// Filters skipped for this chunk, one bit each.
    pub skipped: u32,
}

impl<'a, R: ReadAt + ?Sized> File<'a, R> {
    /// Checks the superblock and finds the root group.
    pub fn open(src: &'a R) -> Result<Self> {
        let mut c = Cursor::new(src.read_at(0, 72)?, "superblock");
        c.expect(b"\x89HDF\r\n\x1a\n")?;
        let version = c.u8()?;
        c.take(match version {
            0 | 1 => 4,
            2 | 3 => 0,
            _ => return Err(Error::Unsupported { what: "superblock version" }),
        })?;
        if (c.u8()?, c.u8()?) != (8, 8) {
            return Err(Error::Unsupported { what: "offset size" });
        }
        c.take(match version {
            0 => 9,
            1 => 13,
            _ => 1,
        })?;
        if c.u64()? != 0 {
            return Err(Error::Unsupported { what: "superblock base address" });
        }
        // Versions 0 and 1: free space, end of file, driver block, root link name. Later: extension, end of file.
        c.take(if version < 2 { 32 } else { 16 })?;
        Ok(Self { src, root: c.u64()? })
    }

    /// The root group.
    pub fn root(&self) -> Result<Object<'a, R>> {
        Object::read(self.src, self.root)
    }

    /// Follows a `/`-separated path.
    pub fn object(&self, path: &str) -> Result<Object<'a, R>> {
        let mut at = self.root()?;
        for part in path.split('/').filter(|p| !p.is_empty()) {
            let address = at.children()?.into_iter().find(|(name, _)| name == part).map(|(_, a)| a);
            at = Object::read(self.src, address.ok_or_else(|| Error::Missing(path.to_owned()))?)?;
        }
        Ok(at)
    }

    /// Opens an object by the address from [`Object::children`].
    pub fn at(&self, address: u64) -> Result<Object<'a, R>> {
        Object::read(self.src, address)
    }
}

impl<'a, R: ReadAt + ?Sized> Object<'a, R> {
    fn read(src: &'a R, address: u64) -> Result<Self> {
        Ok(Self { src, header: Header::read(src, address)? })
    }

    /// Names and addresses of the members of a group.
    pub fn children(&self) -> Result<Vec<(String, u64)>> {
        let mut out = self.header.links.clone();
        if let Some(dense) = self.header.dense_links {
            for body in heap::dense_objects(self.src, dense)? {
                out.extend(header::link(body)?);
            }
        }
        Ok(out)
    }

    /// Finds an attribute by name.
    pub fn attribute(&self, name: &str) -> Result<Option<Attribute>> {
        if let Some(a) = self.header.attributes.iter().find(|a| a.name == name) {
            return Ok(Some(a.clone()));
        }
        let Some(dense) = self.header.dense_attributes else { return Ok(None) };
        for body in heap::dense_objects(self.src, dense)? {
            if let Some(a) = header::attribute(body)?.filter(|a| a.name == name) {
                return Ok(Some(a));
            }
        }
        Ok(None)
    }

    /// A text attribute that must exist.
    pub fn text(&self, name: &str) -> Result<String> {
        self.attribute(name)?
            .as_ref()
            .and_then(Attribute::text)
            .map(str::to_owned)
            .ok_or_else(|| Error::Missing(name.to_owned()))
    }

    /// A numeric attribute that must exist.
    pub fn number(&self, name: &str) -> Result<f64> {
        self.attribute(name)?
            .as_ref()
            .and_then(Attribute::number)
            .ok_or_else(|| Error::Missing(name.to_owned()))
    }

    /// Dataset shape. Empty for scalars and groups.
    pub fn dims(&self) -> &[u64] {
        self.header.dims.as_deref().unwrap_or_default()
    }

    /// Element type, or an error for groups.
    pub fn dtype(&self) -> Result<DType> {
        self.header.dtype.ok_or_else(|| Error::Missing("datatype".to_owned()))
    }

    /// Chunk shape, when the dataset is chunked.
    pub fn chunk_dims(&self) -> Option<&[u64]> {
        match &self.header.layout {
            Some(Layout::Chunked { chunk, .. }) => Some(chunk),
            _ => None,
        }
    }

    /// The value that stands for "missing", for float datasets.
    pub fn fill_f32(&self) -> Option<f32> {
        let bytes = self.header.fill.as_deref()?;
        (self.header.dtype == Some(DType::F32))
            .then(|| bytes.first_chunk().map(|b| f32::from_le_bytes(*b)))?
    }

    /// The value that stands for "missing", for 32-bit integer datasets.
    pub fn fill_i32(&self) -> Option<i32> {
        let bytes = self.header.fill.as_deref()?;
        (self.header.dtype == Some(DType::I32))
            .then(|| bytes.first_chunk().map(|b| i32::from_le_bytes(*b)))?
    }

    /// Bytes of an unchunked dataset.
    pub fn raw(&self) -> Result<&[u8]> {
        let elements = self.dims().iter().try_fold(1u64, |a, d| a.checked_mul(*d));
        let want = elements.and_then(|n| n.checked_mul(self.dtype().ok()?.size() as u64));
        match self.header.layout.as_ref() {
            Some(Layout::Compact(b)) if Some(b.len() as u64) == want => Ok(b),
            Some(Layout::Contiguous { address, size }) if *address != UNDEFINED && Some(*size) == want => {
                self.src.read_at(
                    *address,
                    usize::try_from(*size).map_err(|_| Error::Corrupt { what: "data layout" })?,
                )
            }
            Some(Layout::Chunked { .. }) => Err(Error::Unsupported { what: "raw read of chunked data" }),
            _ => Err(Error::Corrupt { what: "data layout" }),
        }
    }

    /// An unchunked 32-bit float array.
    pub fn f32s(&self) -> Result<Vec<f32>> {
        if self.dtype()? != DType::F32 {
            return Err(Error::Unsupported { what: "expected 32-bit floats" });
        }
        Ok(self.raw()?.as_chunks().0.iter().map(|b| f32::from_le_bytes(*b)).collect())
    }

    /// An unchunked integer array, 32 or 64 bits wide.
    pub fn i64s(&self) -> Result<Vec<i64>> {
        let raw = self.raw()?;
        match self.dtype()? {
            DType::I32 => Ok(raw.as_chunks().0.iter().map(|b| i64::from(i32::from_le_bytes(*b))).collect()),
            DType::I64 => Ok(raw.as_chunks().0.iter().map(|b| i64::from_le_bytes(*b)).collect()),
            _ => Err(Error::Unsupported { what: "expected integers" }),
        }
    }

    /// Finds the chunk whose first element has these indices. `None` means it was never written.
    ///
    /// Reads only the B-tree nodes on the way down, so it is cheap on a [`Sparse`] file.
    pub fn chunk(&self, first: &[u64]) -> Result<Option<Chunk>> {
        const WHAT: &str = "chunk index";
        let Some(Layout::Chunked { btree, chunk }) = &self.header.layout else {
            return Err(Error::Unsupported { what: "chunk lookup on unchunked data" });
        };
        if first.len() != chunk.len() {
            return Err(Error::Corrupt { what: "chunk coordinates" });
        }
        let key_len = 8 + 8 * (chunk.len() + 1);
        let mut node = *btree;
        for _ in 0..MAX_DEPTH {
            if node == UNDEFINED {
                return Ok(None);
            }
            let mut c = Cursor::new(self.src.read_at(node, 24)?, WHAT);
            c.expect(b"TREE\x01")?;
            let level = c.u8()?;
            let count = c.u16()?;
            let mut c = Cursor::new(self.src.read_at(node.saturating_add(24), count * (key_len + 8))?, WHAT);
            let mut best: Option<(Vec<u64>, Chunk)> = None;
            for _ in 0..count {
                let size = c.u32()?;
                let skipped = c.uint(4)? as u32;
                let at = (0..chunk.len()).map(|_| c.u64()).collect::<Result<Vec<_>>>()?;
                c.take(8)?;
                let address = c.u64()?;
                if at.as_slice() > first {
                    break;
                }
                best = Some((at, Chunk { address, size, skipped }));
            }
            let Some((at, found)) = best else { return Ok(None) };
            if level == 0 {
                return Ok((at == first).then_some(found));
            }
            node = found.address;
        }
        Err(Error::Corrupt { what: WHAT })
    }

    /// Expands one chunk into `out`, reusing its memory.
    pub fn read_chunk(&self, chunk: &Chunk, out: &mut Vec<u8>) -> Result<Values> {
        const WHAT: &str = "chunk";
        let dtype = self.dtype()?;
        let elements = self.chunk_dims().unwrap_or_default().iter().try_fold(1u64, |a, d| a.checked_mul(*d));
        let len = elements
            .and_then(|n| n.checked_mul(dtype.size() as u64))
            .filter(|n| *n <= MAX_CHUNK)
            .and_then(|n| usize::try_from(n).ok())
            .ok_or(Error::Corrupt { what: WHAT })?;
        let stored = self.src.read_at(chunk.address, chunk.size)?;
        let used = |i: usize| i >= 32 || chunk.skipped & (1 << i) == 0;
        let mut active = self.header.filters.iter().enumerate().filter(|(i, _)| used(*i)).map(|(_, f)| *f);
        // Written as shuffle then deflate, so undone the other way round. Shuffle stays in place: callers
        // that want a few rows need not pay for undoing it everywhere.
        let (shuffled, deflated) = match (active.next(), active.next(), active.next()) {
            (None, ..) => (false, false),
            (Some(Filter::Deflate), None, _) => (false, true),
            (Some(Filter::Shuffle), None, _) => (true, false),
            (Some(Filter::Shuffle), Some(Filter::Deflate), None) => (true, true),
            _ => return Err(Error::Unsupported { what: "chunk filter order" }),
        };
        out.clear();
        if deflated {
            out.resize(len, 0);
            let written = miniz_oxide::inflate::decompress_slice_iter_to_slice(
                out,
                std::iter::once(stored),
                true,
                false,
            )
            .map_err(|_| Error::Corrupt { what: WHAT })?;
            if written != len {
                return Err(Error::Truncated { what: WHAT });
            }
        } else if stored.len() == len {
            out.extend_from_slice(stored);
        } else {
            return Err(Error::Truncated { what: WHAT });
        }
        Ok(Values { dtype, shuffled, fill_f32: self.fill_f32(), fill_i32: self.fill_i32() })
    }
}

/// How to read numbers out of an expanded chunk.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Values {
    dtype: DType,
    shuffled: bool,
    fill_f32: Option<f32>,
    fill_i32: Option<i32>,
}

impl Values {
    /// Visits `count` consecutive elements starting at `first`. Missing ones arrive as `None`.
    ///
    /// Works for 32-bit floats and integers; integers are converted to float.
    pub fn for_each(
        &self,
        chunk: &[u8],
        first: usize,
        count: usize,
        mut each: impl FnMut(usize, Option<f32>),
    ) -> Result<()> {
        const WHAT: Error = Error::Truncated { what: "chunk" };
        let convert = |b: [u8; 4]| match self.dtype {
            DType::F32 => {
                let v = f32::from_le_bytes(b);
                (Some(v) != self.fill_f32 && v.is_finite()).then_some(v)
            }
            _ => {
                let v = i32::from_le_bytes(b);
                (Some(v) != self.fill_i32).then_some(v as f32)
            }
        };
        if !matches!(self.dtype, DType::F32 | DType::I32) {
            return Err(Error::Unsupported { what: "chunk element type" });
        }
        let end = first.checked_add(count).ok_or(WHAT)?;
        if self.shuffled {
            let plane = chunk.len() / 4;
            let (a, rest) = chunk.split_at_checked(plane).ok_or(WHAT)?;
            let (b, rest) = rest.split_at_checked(plane).ok_or(WHAT)?;
            let (c, d) = rest.split_at_checked(plane).ok_or(WHAT)?;
            let part = |p: &'_ [u8]| -> Result<std::ops::Range<usize>> {
                if end <= p.len() { Ok(first..end) } else { Err(WHAT) }
            };
            let span = part(a)?;
            let rows = [a, b, c, d].map(|p| p.get(span.clone()).unwrap_or_default());
            let [a, b, c, d] = rows;
            for (i, (((a, b), c), d)) in a.iter().zip(b).zip(c).zip(d).enumerate() {
                each(i, convert([*a, *b, *c, *d]));
            }
        } else {
            let span = chunk.as_chunks().0.get(first..end).ok_or(WHAT)?;
            for (i, b) in span.iter().enumerate() {
                each(i, convert(*b));
            }
        }
        Ok(())
    }

    /// One element.
    pub fn at(&self, chunk: &[u8], index: usize) -> Result<Option<f32>> {
        let mut out = None;
        self.for_each(chunk, index, 1, |_, v| out = v)?;
        Ok(out)
    }
}
