//! A small TIFF reader that fetches only the bytes it needs.
//!
//! It reads classic and BigTIFF, tiles and strips, one 32-bit float band, compression
//! 1 (none), 5 (LZW) and 8/32946 (deflate), predictors 1 and 3, and the GeoTIFF tags that
//! place the grid. The index may sit anywhere in the file: Scottish files keep it in the
//! first 32 KB, English ones in the last 15 KB. For very large files only the index entries
//! covering the requested window are fetched.

use crate::PatchError;
use crate::codec::{Compression, Predictor, decode_chunk};
use crate::raster::{Bbox, Raster};
use crate::source::{COALESCE_GAP, COALESCE_MAX, RangeSource, Spans, coalesce};
use core::ops::Range;

/// First read. Every Scottish file opened so far has its whole index inside this.
const HEAD: u64 = 32 * 1024;
/// Smallest follow-up read, so a scattered index does not become many tiny requests.
const MIN_READ: u64 = 16 * 1024;
const MAX_IFDS: usize = 12;
const MAX_TAGS: u64 = 256;
/// Bounds the open loop on hostile or broken files.
const MAX_OPEN_READS: usize = 16;
/// Largest chunk unpacked: 4 MB, which is a tile of GLO-30. A 300-byte file can claim one of a gigabyte.
const MAX_CHUNK_CELLS: u64 = 1024 * 1024;
const MAX_CHUNK_BYTES: u64 = 8 * 1024 * 1024;

/// Offsets or byte counts, left in the file until a window needs them.
#[derive(Clone, Debug)]
struct Table {
    width: u64,
    count: u64,
    at: u64,
}

impl Table {
    fn entry(&self, i: u64) -> Result<Range<u64>, PatchError> {
        if i >= self.count {
            return Err(PatchError::BadTiff("chunk index"));
        }
        let start = i
            .checked_mul(self.width)
            .and_then(|o| self.at.checked_add(o))
            .ok_or(PatchError::BadTiff("table offset"))?;
        Ok(start..start.checked_add(self.width).ok_or(PatchError::BadTiff("table offset"))?)
    }
}

/// One resolution level.
#[derive(Clone, Debug)]
pub struct Level {
    pub width: u32,
    pub height: u32,
    pub chunk_w: u32,
    pub chunk_h: u32,
    /// Tiles are always stored full size; the last strip is stored short.
    tiled: bool,
    compression: Compression,
    predictor: Predictor,
    offsets: Table,
    counts: Table,
    pub x0: f64,
    pub y0: f64,
    pub sx: f64,
    pub sy: f64,
    pub nodata: Option<f32>,
}

/// A parsed file: its levels, finest first.
pub struct Tiff<S> {
    source: S,
    little_endian: bool,
    pub levels: Vec<Level>,
    spans: Spans,
}

enum Miss {
    Need(Range<u64>),
    Fatal(PatchError),
}

impl From<PatchError> for Miss {
    fn from(e: PatchError) -> Self {
        Self::Fatal(e)
    }
}

impl<S: RangeSource> Tiff<S> {
    /// Reads the header and index.
    pub async fn open(source: S) -> Result<Self, PatchError> {
        let mut spans = Spans::default();
        let mut next = 0..HEAD;
        for _ in 0..MAX_OPEN_READS {
            let mut got = source.read(vec![next.clone()]).await?;
            let bytes = got.pop().unwrap_or_default();
            if bytes.is_empty() {
                return Err(PatchError::Truncated);
            }
            spans.add(next.start, bytes);
            match parse(&spans) {
                Ok((little_endian, levels)) => {
                    return Ok(Self { source, little_endian, levels, spans });
                }
                Err(Miss::Fatal(e)) => return Err(e),
                Err(Miss::Need(r)) if r.start < next.start || r.start >= next.end => {
                    next = r.start..r.end.max(r.start.saturating_add(MIN_READ));
                }
                // Asked for something that starts inside the last read: either the read was cut
                // short by the end of the file, or the item straddles its edge.
                Err(Miss::Need(r)) if r.end > next.end => {
                    next = r.start..r.end.max(r.start.saturating_add(MIN_READ));
                }
                Err(Miss::Need(_)) => return Err(PatchError::Truncated),
            }
        }
        Err(PatchError::BadTiff("index is scattered over too many places"))
    }

    /// The coarsest level whose cells are no larger than `res`, else the finest.
    #[must_use]
    pub fn level_for(&self, res: f64) -> Option<&Level> {
        self.levels
            .iter()
            .filter(|l| l.sx <= res * 1.01)
            .max_by(|a, b| a.sx.total_cmp(&b.sx))
            .or(self.levels.first())
    }

    /// Fetches every chunk of `level` that touches `area`, and unpacks the part inside `keep`. The server sees
    /// `area` only, so make it one that says nothing about a pin. `None` when nothing is left to unpack.
    pub async fn read(&self, level: &Level, area: Bbox, keep: Bbox) -> Result<Option<Raster>, PatchError> {
        let Some(asked) = level.window(area) else { return Ok(None) };
        let chunks = level.chunks(&asked);
        let index = self.chunk_ranges(level, &chunks).await?;
        let wanted: Vec<Range<u64>> = index.iter().flatten().cloned().collect();
        let requests = coalesce(wanted, COALESCE_GAP, COALESCE_MAX);
        let mut data = Spans::default();
        let bodies = self.source.read(requests.clone()).await?;
        for (r, body) in requests.iter().zip(bodies) {
            data.add(r.start, body);
        }
        let Some(win) = level.window(keep) else { return Ok(None) };
        let mut out = win.raster(level)?;
        let kept = level.chunks(&win);
        for ((cx, cy), range) in chunks.into_iter().zip(index) {
            // A zero-length chunk is a hole: leave it as no data.
            let Some(range) = range.filter(|_| kept.contains(&(cx, cy))) else { continue };
            let raw = data.get(&range).ok_or(PatchError::Truncated)?;
            let rows = level.stored_rows(cy);
            let cells = decode_chunk(
                raw,
                level.compression,
                level.predictor,
                self.little_endian,
                level.chunk_w as usize,
                rows as usize,
            )?;
            paste(&mut out, &win, level, (cx, cy), &cells);
        }
        Ok(Some(out))
    }

    async fn chunk_ranges(
        &self,
        level: &Level,
        chunks: &[(u32, u32)],
    ) -> Result<Vec<Option<Range<u64>>>, PatchError> {
        let across = u64::from(level.width.div_ceil(level.chunk_w));
        let mut entries = Vec::with_capacity(chunks.len());
        for (cx, cy) in chunks {
            let i = u64::from(*cy) * across + u64::from(*cx);
            entries.push((level.offsets.entry(i)?, level.counts.entry(i)?));
        }
        let missing: Vec<Range<u64>> = entries
            .iter()
            .flat_map(|(a, b)| [a, b])
            .filter(|r| self.spans.get(r).is_none())
            .cloned()
            .collect();
        let mut extra = Spans::default();
        if !missing.is_empty() {
            let requests = coalesce(missing, COALESCE_GAP, COALESCE_MAX);
            let bodies = self.source.read(requests.clone()).await?;
            for (r, body) in requests.iter().zip(bodies) {
                extra.add(r.start, body);
            }
        }
        let value = |r: &Range<u64>| {
            let bytes = self.spans.get(r).or_else(|| extra.get(r)).ok_or(PatchError::Truncated)?;
            Ok::<u64, PatchError>(uint(bytes, self.little_endian))
        };
        entries
            .iter()
            .map(|(o, c)| {
                let (offset, count) = (value(o)?, value(c)?);
                if count == 0 {
                    return Ok(None);
                }
                if count > MAX_CHUNK_BYTES {
                    return Err(PatchError::TooLarge("compressed chunk"));
                }
                let end = offset.checked_add(count).ok_or(PatchError::BadTiff("chunk offset"))?;
                Ok(Some(offset..end))
            })
            .collect()
    }
}

/// A rectangle of pixels within a level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Window {
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
}

impl Window {
    fn raster(&self, l: &Level) -> Result<Raster, PatchError> {
        Raster::empty(
            l.x0 + f64::from(self.x0) * l.sx,
            l.y0 - f64::from(self.y0) * l.sy,
            l.sx,
            l.sy,
            (self.x1 - self.x0) as usize,
            (self.y1 - self.y0) as usize,
        )
    }
}

impl Level {
    fn window(&self, a: Bbox) -> Option<Window> {
        // A cell that only touches the edge by rounding noise is not wanted.
        let eps = 1e-6;
        let clamp = |v: f64, max: u32| v.clamp(0.0, f64::from(max)) as u32;
        let w = Window {
            x0: clamp(((a.west - self.x0) / self.sx + eps).floor(), self.width),
            x1: clamp(((a.east - self.x0) / self.sx - eps).ceil(), self.width),
            y0: clamp(((self.y0 - a.north) / self.sy + eps).floor(), self.height),
            y1: clamp(((self.y0 - a.south) / self.sy - eps).ceil(), self.height),
        };
        (w.x1 > w.x0 && w.y1 > w.y0).then_some(w)
    }

    fn chunks(&self, w: &Window) -> Vec<(u32, u32)> {
        let xs = w.x0 / self.chunk_w..w.x1.div_ceil(self.chunk_w);
        let ys = w.y0 / self.chunk_h..w.y1.div_ceil(self.chunk_h);
        ys.flat_map(|y| xs.clone().map(move |x| (x, y))).collect()
    }

    fn stored_rows(&self, cy: u32) -> u32 {
        if self.tiled {
            self.chunk_h
        } else {
            self.chunk_h.min(self.height.saturating_sub(cy.saturating_mul(self.chunk_h)))
        }
    }

    #[must_use]
    pub fn bbox(&self) -> Bbox {
        Bbox {
            west: self.x0,
            north: self.y0,
            east: self.x0 + self.sx * f64::from(self.width),
            south: self.y0 - self.sy * f64::from(self.height),
        }
    }
}

fn paste(out: &mut Raster, win: &Window, level: &Level, chunk: (u32, u32), cells: &[f32]) {
    let (left, top) = (chunk.0 * level.chunk_w, chunk.1 * level.chunk_h);
    let (x0, x1) = (win.x0.max(left), win.x1.min(left.saturating_add(level.chunk_w)));
    if x1 <= x0 {
        return;
    }
    for (row, line) in cells.chunks_exact(level.chunk_w as usize).enumerate() {
        let y = top.saturating_add(row as u32);
        if y < win.y0 || y >= win.y1 {
            continue;
        }
        let src = line.get((x0 - left) as usize..(x1 - left) as usize).unwrap_or(&[]);
        let dst = out
            .row_mut((y - win.y0) as usize)
            .get_mut((x0 - win.x0) as usize..(x1 - win.x0) as usize)
            .unwrap_or(&mut []);
        for (d, s) in dst.iter_mut().zip(src) {
            // Heights outside this range are no-data markers nobody declared.
            let real = *s > -500.0 && *s < 9000.0 && level.nodata != Some(*s);
            *d = if real { *s } else { f32::NAN };
        }
    }
}

// ---- header parsing: pure, over whatever bytes have arrived so far ----

fn uint(bytes: &[u8], little_endian: bool) -> u64 {
    let fold = |acc: u64, b: &u8| (acc << 8) | u64::from(*b);
    if little_endian { bytes.iter().rev().fold(0, fold) } else { bytes.iter().fold(0, fold) }
}

struct Reader<'a> {
    spans: &'a Spans,
    le: bool,
}

impl<'a> Reader<'a> {
    fn bytes(&self, at: u64, len: u64) -> Result<&'a [u8], Miss> {
        let end = at.checked_add(len).ok_or(PatchError::BadTiff("offset"))?;
        self.spans.get(&(at..end)).ok_or(Miss::Need(at..end))
    }
    fn uint(&self, at: u64, len: u64) -> Result<u64, Miss> {
        Ok(uint(self.bytes(at, len)?, self.le))
    }
}

#[derive(Clone, Copy)]
struct Tag {
    kind: u64,
    count: u64,
    at: u64,
}

impl Tag {
    fn width(&self) -> Result<u64, PatchError> {
        match self.kind {
            1 | 2 | 6 | 7 => Ok(1),
            3 | 8 => Ok(2),
            4 | 9 | 11 | 13 => Ok(4),
            5 | 10 | 12 | 16 | 17 | 18 => Ok(8),
            _ => Err(PatchError::BadTiff("tag type")),
        }
    }
}

struct Ifd<'a> {
    r: &'a Reader<'a>,
    tags: Vec<(u64, Tag)>,
}

impl Ifd<'_> {
    fn tag(&self, id: u64) -> Option<Tag> {
        self.tags.iter().find(|(t, _)| *t == id).map(|(_, v)| *v)
    }

    fn number(&self, id: u64) -> Result<Option<u64>, Miss> {
        let Some(t) = self.tag(id) else { return Ok(None) };
        if !matches!(t.kind, 3 | 4 | 16) || t.count == 0 {
            return Err(PatchError::BadTiff("expected a whole number").into());
        }
        self.r.uint(t.at, t.width()?).map(Some)
    }

    fn required(&self, id: u64, what: &'static str) -> Result<u32, Miss> {
        let v = self.number(id)?.ok_or(PatchError::BadTiff(what))?;
        Ok(u32::try_from(v).map_err(|_| PatchError::BadTiff(what))?)
    }

    fn doubles<const N: usize>(&self, id: u64) -> Result<Option<[f64; N]>, Miss> {
        let Some(t) = self.tag(id) else { return Ok(None) };
        if t.kind != 12 || t.count < N as u64 {
            return Err(PatchError::BadTiff("expected doubles").into());
        }
        let mut out = [0.0; N];
        for (i, v) in out.iter_mut().enumerate() {
            *v = f64::from_bits(self.r.uint(t.at + i as u64 * 8, 8)?);
        }
        Ok(Some(out))
    }

    fn table(&self, id: u64) -> Result<Option<Table>, Miss> {
        let Some(t) = self.tag(id) else { return Ok(None) };
        if !matches!(t.kind, 3 | 4 | 16) {
            return Err(PatchError::BadTiff("chunk table type").into());
        }
        Ok(Some(Table { width: t.width()?, count: t.count, at: t.at }))
    }

    /// GeoKey 1025: 2 means heights sit on cell corners, so the grid starts half a cell earlier.
    fn pixel_is_point(&self) -> Result<bool, Miss> {
        let Some(t) = self.tag(34735).filter(|t| t.kind == 3) else { return Ok(false) };
        let keys = (t.count / 4).min(128);
        for k in 1..keys {
            let at = t.at + k * 8;
            if self.r.uint(at, 2)? == 1025 {
                return Ok(self.r.uint(at + 6, 2)? == 2);
            }
        }
        Ok(false)
    }

    fn nodata(&self) -> Result<Option<f32>, Miss> {
        let Some(t) = self.tag(42113).filter(|t| t.kind == 2) else { return Ok(None) };
        let raw = self.r.bytes(t.at, t.count.min(64))?;
        let text = core::str::from_utf8(raw).unwrap_or("");
        Ok(text.trim_matches(['\0', ' ']).parse::<f64>().ok().map(|v| v as f32))
    }
}

fn parse(spans: &Spans) -> Result<(bool, Vec<Level>), Miss> {
    let magic = spans.get(&(0..4)).ok_or(PatchError::Truncated)?;
    let (le, big) = match magic {
        b"II*\0" => (true, false),
        b"MM\0*" => (false, false),
        b"II+\0" => (true, true),
        b"MM\0+" => (false, true),
        _ => return Err(PatchError::BadTiff("magic number").into()),
    };
    let r = Reader { spans, le };
    let mut at = if big { r.uint(8, 8)? } else { r.uint(4, 4)? };
    let mut levels = Vec::new();
    for _ in 0..MAX_IFDS {
        if at == 0 {
            break;
        }
        let (ifd, next) = read_ifd(&r, at, big)?;
        // Overviews carry no position of their own: they inherit the full-resolution one.
        if let Some(level) = read_level(&ifd, levels.first())? {
            levels.push(level);
        }
        at = next;
    }
    if levels.is_empty() {
        return Err(PatchError::BadTiff("no image").into());
    }
    levels.sort_by(|a: &Level, b: &Level| a.sx.total_cmp(&b.sx));
    Ok((le, levels))
}

fn read_ifd<'a>(r: &'a Reader<'a>, at: u64, big: bool) -> Result<(Ifd<'a>, u64), Miss> {
    let (head, entry, inline, word) = if big { (8, 20, 8, 8) } else { (2, 12, 4, 4) };
    let n = r.uint(at, head)?;
    if n == 0 || n > MAX_TAGS {
        return Err(PatchError::BadTiff("tag count").into());
    }
    let start = at + head;
    // One request for the whole directory rather than one per tag.
    r.bytes(start, n * entry + word)?;
    let mut tags = Vec::with_capacity(n as usize);
    for i in 0..n {
        let e = start + i * entry;
        let mut tag = Tag { kind: r.uint(e + 2, 2)?, count: r.uint(e + 4, word)?, at: 0 };
        let value = e + 4 + word;
        let Ok(width) = tag.width() else { continue };
        let fits = tag.count.checked_mul(width).is_some_and(|size| size <= inline);
        tag.at = if fits { value } else { r.uint(value, word)? };
        tags.push((r.uint(e, 2)?, tag));
    }
    let next = r.uint(start + n * entry, word)?;
    Ok((Ifd { r, tags }, next))
}

fn read_level(ifd: &Ifd<'_>, base: Option<&Level>) -> Result<Option<Level>, Miss> {
    // Bit 2 of NewSubfileType marks a transparency mask.
    if ifd.number(254)?.unwrap_or(0) & 4 != 0 {
        return Ok(None);
    }
    let width = ifd.required(256, "width")?;
    let height = ifd.required(257, "height")?;
    if ifd.number(258)? != Some(32) || ifd.number(339)? != Some(3) {
        return Err(PatchError::Unsupported("only 32-bit floats").into());
    }
    if ifd.number(277)?.unwrap_or(1) != 1 {
        return Err(PatchError::Unsupported("more than one band").into());
    }
    let compression = match ifd.number(259)?.unwrap_or(1) {
        1 => Compression::None,
        5 => Compression::Lzw,
        8 | 32946 => Compression::Deflate,
        _ => return Err(PatchError::Unsupported("compression").into()),
    };
    let predictor = match ifd.number(317)?.unwrap_or(1) {
        1 => Predictor::None,
        3 => Predictor::FloatingPoint,
        _ => return Err(PatchError::Unsupported("predictor").into()),
    };
    let (tiled, chunk_w, chunk_h, offsets, counts) = if let Some(offsets) = ifd.table(324)? {
        let w = ifd.required(322, "tile width")?;
        let h = ifd.required(323, "tile height")?;
        (true, w, h, offsets, ifd.table(325)?)
    } else {
        let offsets = ifd.table(273)?.ok_or(PatchError::BadTiff("no chunks"))?;
        let rows = ifd.number(278)?.unwrap_or(u64::from(height)).min(u64::from(height));
        (false, width, rows as u32, offsets, ifd.table(279)?)
    };
    let counts = counts.ok_or(PatchError::BadTiff("no byte counts"))?;
    if width == 0 || height == 0 || chunk_w == 0 || chunk_h == 0 {
        return Err(PatchError::BadTiff("empty image").into());
    }
    if u64::from(chunk_w) * u64::from(chunk_h) > MAX_CHUNK_CELLS {
        return Err(PatchError::TooLarge("chunk").into());
    }
    let (x0, y0, sx, sy) = match (ifd.doubles::<3>(33550)?, ifd.doubles::<6>(33922)?, base) {
        (Some([sx, sy, _]), Some([i, j, _, x, y, _]), _) => {
            let shift = if ifd.pixel_is_point()? { 0.5 } else { 0.0 };
            (x - (i + shift) * sx, y + (j + shift) * sy, sx, sy)
        }
        (_, _, Some(b)) => (
            b.x0,
            b.y0,
            b.sx * f64::from(b.width) / f64::from(width),
            b.sy * f64::from(b.height) / f64::from(height),
        ),
        _ => return Err(PatchError::BadTiff("no position").into()),
    };
    if !(sx > 0.0 && sy > 0.0 && x0.is_finite() && y0.is_finite()) {
        return Err(PatchError::BadTiff("pixel size").into());
    }
    let nodata = ifd.nodata()?.or(base.and_then(|b| b.nodata));
    Ok(Some(Level {
        width,
        height,
        chunk_w,
        chunk_h,
        tiled,
        compression,
        predictor,
        offsets,
        counts,
        x0,
        y0,
        sx,
        sy,
        nodata,
    }))
}
