//! Reading a rectangle out of a chunked two-dimensional field.

use super::{Chunk, Object, ReadAt};
use crate::{Error, Result};
use std::ops::Range;

/// Rows and columns, end exclusive.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(missing_docs)]
pub struct Rect {
    pub rows: Range<usize>,
    pub cols: Range<usize>,
}

impl Rect {
    /// A square of `radius` cells around a centre, cut off at the edges of the field.
    pub fn around(row: usize, col: usize, radius: usize, shape: (usize, usize)) -> Result<Self> {
        if row >= shape.0 || col >= shape.1 {
            return Err(Error::OutsideGrid);
        }
        let span = |at: usize, len: usize| at.saturating_sub(radius)..at.saturating_add(radius + 1).min(len);
        Ok(Self { rows: span(row, shape.0), cols: span(col, shape.1) })
    }

    /// Number of cells.
    pub fn area(&self) -> usize {
        self.rows.len() * self.cols.len()
    }
}

/// A stored tile that overlaps the rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tile {
    row: usize,
    col: usize,
    /// Where it is, or `None` if it was never written.
    pub chunk: Option<Chunk>,
}

const SHAPE: Error = Error::Unsupported { what: "chunk shape" };

impl<R: ReadAt + ?Sized> Object<'_, R> {
    /// Tile height and width of the last two dimensions, after checking the leading ones are 1 deep.
    fn tile_shape(&self, lead: &[u64]) -> Result<(usize, usize)> {
        let chunk = self.chunk_dims().ok_or(SHAPE)?;
        let (head, tail) = chunk.split_at_checked(lead.len()).ok_or(SHAPE)?;
        match tail {
            [h, w] if head.iter().all(|d| *d == 1) && *h > 0 && *w > 0 => {
                Ok((usize::try_from(*h).map_err(|_| SHAPE)?, usize::try_from(*w).map_err(|_| SHAPE)?))
            }
            _ => Err(SHAPE),
        }
    }

    /// Looks up the tiles under a rectangle without reading them. `lead` holds the leading indices.
    pub fn tiles(&self, lead: &[u64], rect: &Rect) -> Result<Vec<Tile>> {
        let (h, w) = self.tile_shape(lead)?;
        let mut out = Vec::new();
        if rect.area() == 0 {
            return Ok(out);
        }
        for tr in rect.rows.start / h..=(rect.rows.end - 1) / h {
            for tc in rect.cols.start / w..=(rect.cols.end - 1) / w {
                let mut first = lead.to_vec();
                first.extend([(tr * h) as u64, (tc * w) as u64]);
                out.push(Tile { row: tr * h, col: tc * w, chunk: self.chunk(&first)? });
            }
        }
        Ok(out)
    }

    /// Reads the rectangle row by row. Cells in tiles that were never written are `None`.
    pub fn window(&self, lead: &[u64], rect: &Rect, scratch: &mut Vec<u8>) -> Result<Vec<Option<f32>>> {
        let (h, w) = self.tile_shape(lead)?;
        let mut out = vec![None; rect.area()];
        for tile in self.tiles(lead, rect)? {
            let Some(chunk) = tile.chunk else { continue };
            let values = self.read_chunk(&chunk, scratch)?;
            let rows = rect.rows.start.max(tile.row)..rect.rows.end.min(tile.row + h);
            let cols = rect.cols.start.max(tile.col)..rect.cols.end.min(tile.col + w);
            for row in rows {
                let first = (row - tile.row) * w + (cols.start - tile.col);
                let to = (row - rect.rows.start) * rect.cols.len() + (cols.start - rect.cols.start);
                values.for_each(scratch, first, cols.len(), |i, v| {
                    if let Some(cell) = out.get_mut(to + i) {
                        *cell = v;
                    }
                })?;
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rectangles_stop_at_the_edge() {
        let r = Rect::around(1, 1041, 5, (970, 1042)).unwrap();
        assert_eq!(r, Rect { rows: 0..7, cols: 1036..1042 });
        assert_eq!(Rect::around(970, 0, 5, (970, 1042)), Err(Error::OutsideGrid));
    }
}
