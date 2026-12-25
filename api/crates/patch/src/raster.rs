use crate::PatchError;

/// Upper bound on cells in one raster: 4096 x 4096 (64 MB). Protects a 128 MB isolate.
pub const MAX_CELLS: usize = 4096 * 4096;

/// A north-up grid of heights. `NaN` means no data.
///
/// `x0`/`y0` are the outer corner of the north-west cell. Units are metres for
/// national grid data and degrees for GLO-30.
#[derive(Clone)]
pub struct Raster {
    pub x0: f64,
    pub y0: f64,
    pub sx: f64,
    pub sy: f64,
    pub w: usize,
    pub h: usize,
    data: Vec<f32>,
}

/// Axis-aligned box in the raster's own units. No `Debug`: it is usually centred on a pin.
#[derive(Clone, Copy, PartialEq)]
pub struct Bbox {
    pub west: f64,
    pub south: f64,
    pub east: f64,
    pub north: f64,
}

impl Bbox {
    /// Square of half-width `r` whose edges are snapped outward to whole units.
    #[must_use]
    pub fn around(x: f64, y: f64, r: f64) -> Self {
        Self { west: (x - r).floor(), south: (y - r).floor(), east: (x + r).ceil(), north: (y + r).ceil() }
    }

    #[must_use]
    pub fn intersects(&self, o: &Self) -> bool {
        self.west < o.east && o.west < self.east && self.south < o.north && o.south < self.north
    }
}

impl Raster {
    /// An empty (all no-data) raster.
    pub fn empty(x0: f64, y0: f64, sx: f64, sy: f64, w: usize, h: usize) -> Result<Self, PatchError> {
        let cells = w.checked_mul(h).filter(|c| *c <= MAX_CELLS);
        let cells = cells.ok_or(PatchError::TooLarge("raster"))?;
        if !(sx > 0.0 && sy > 0.0 && x0.is_finite() && y0.is_finite()) {
            return Err(PatchError::BadTiff("pixel size"));
        }
        Ok(Self { x0, y0, sx, sy, w, h, data: vec![f32::NAN; cells] })
    }

    /// An empty raster covering `b` with square cells of size `res`.
    pub fn covering(b: Bbox, res: f64) -> Result<Self, PatchError> {
        let w = ((b.east - b.west) / res).round().max(0.0) as usize;
        let h = ((b.north - b.south) / res).round().max(0.0) as usize;
        Self::empty(b.west, b.north, res, res, w, h)
    }

    #[must_use]
    pub fn bbox(&self) -> Bbox {
        Bbox {
            west: self.x0,
            north: self.y0,
            east: self.x0 + self.sx * self.w as f64,
            south: self.y0 - self.sy * self.h as f64,
        }
    }

    /// Height of a cell, or `None` outside the grid or where there is no data.
    #[must_use]
    pub fn get(&self, ix: i64, iy: i64) -> Option<f32> {
        let (ix, iy) = (usize::try_from(ix).ok()?, usize::try_from(iy).ok()?);
        if ix >= self.w {
            return None;
        }
        self.data.get(iy * self.w + ix).copied().filter(|v| !v.is_nan())
    }

    /// Height of the cell containing a point.
    #[must_use]
    pub fn at(&self, x: f64, y: f64) -> Option<f32> {
        let (ix, iy) = self.cell_of(x, y);
        self.get(ix, iy)
    }

    #[must_use]
    pub fn cell_of(&self, x: f64, y: f64) -> (i64, i64) {
        (((x - self.x0) / self.sx).floor() as i64, ((self.y0 - y) / self.sy).floor() as i64)
    }

    #[must_use]
    pub fn row(&self, iy: usize) -> &[f32] {
        self.data.get(iy * self.w..(iy + 1) * self.w).unwrap_or(&[])
    }

    pub fn row_mut(&mut self, iy: usize) -> &mut [f32] {
        let w = self.w;
        self.data.get_mut(iy * w..(iy + 1) * w).unwrap_or(&mut [])
    }

    pub fn set(&mut self, ix: usize, iy: usize, v: f32) {
        if let Some(c) = self.row_mut(iy).get_mut(ix) {
            *c = v;
        }
    }

    #[must_use]
    pub fn cells(&self) -> &[f32] {
        &self.data
    }

    /// Fills this raster's empty cells from another, nearest cell centre.
    /// Cells that already hold data are kept, so call newest survey first.
    pub fn fill_from(&mut self, src: &Self) {
        let columns: Vec<i64> = (0..self.w)
            .map(|ix| ((self.x0 + (ix as f64 + 0.5) * self.sx - src.x0) / src.sx).floor() as i64)
            .collect();
        for iy in 0..self.h {
            let y = self.y0 - (iy as f64 + 0.5) * self.sy;
            let jy = ((src.y0 - y) / src.sy).floor() as i64;
            for (cell, jx) in self.row_mut(iy).iter_mut().zip(&columns) {
                if cell.is_nan()
                    && let Some(v) = src.get(*jx, jy)
                {
                    *cell = v;
                }
            }
        }
    }

    /// Lowers cables, lamp posts and masts to whatever stands beside them.
    ///
    /// The scan gives each cell one height, so a 2 cm cable 15 m up looks like a 15 m wall.
    /// A cell goes when it stands more than `taller_than` metres above everything that
    /// contains a solid block about 1.5 m across. Walls, hedges and chimneys stay.
    pub fn drop_thin_objects(&mut self, taller_than: f32) {
        let k = (1.5 / self.sx).ceil().clamp(1.0, 8.0) as usize;
        let lowest = self.windowed(0, k, f32::min);
        let solid = lowest.windowed(k - 1, k, f32::max);
        for (cell, keep) in self.data.iter_mut().zip(solid.data) {
            if *cell - keep > taller_than {
                *cell = keep;
            }
        }
    }

    /// Applies `f` over `k` neighbours, starting `before` cells back, along rows and then
    /// columns. `min` and `max` skip NaN, so gaps neither spread nor count.
    fn windowed(&self, before: usize, k: usize, f: fn(f32, f32) -> f32) -> Self {
        let mut across = self.clone();
        let mut padded = vec![f32::NAN; self.w + k];
        for y in 0..self.h {
            if let Some(middle) = padded.get_mut(before..before + self.w) {
                middle.copy_from_slice(self.row(y));
            }
            for (cell, near) in across.row_mut(y).iter_mut().zip(padded.windows(k)) {
                *cell = near.iter().copied().fold(f32::NAN, f);
            }
        }
        let mut out = across.clone();
        for y in 0..self.h {
            out.row_mut(y).fill(f32::NAN);
            for row in (y + k).saturating_sub(before + k)..(y + k - before).min(self.h) {
                for (cell, v) in out.row_mut(y).iter_mut().zip(across.row(row)) {
                    *cell = f(*cell, *v);
                }
            }
        }
        out
    }

    /// Share of cells inside `b` that hold data, 0 to 1.
    #[must_use]
    pub fn coverage(&self, b: Bbox) -> f64 {
        let (x0, y0) = self.cell_of(b.west, b.north);
        let (x1, y1) =
            (((b.east - self.x0) / self.sx).ceil() as i64, ((self.y0 - b.south) / self.sy).ceil() as i64);
        let total = (x1 - x0).max(0) * (y1 - y0).max(0);
        if total == 0 {
            return 0.0;
        }
        let have = (y0..y1).map(|y| (x0..x1).filter(|x| self.get(*x, y).is_some()).count());
        have.sum::<usize>() as f64 / total as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_survey_wins_and_gaps_fall_through() {
        let b = Bbox { west: 0.0, south: 0.0, east: 4.0, north: 2.0 };
        let mut newest = Raster::covering(b, 1.0).unwrap();
        newest.set(0, 0, 10.0);
        let mut older = Raster::covering(b, 1.0).unwrap();
        for y in 0..2 {
            older.row_mut(y).fill(5.0);
        }
        newest.fill_from(&older);
        assert_eq!(newest.at(0.5, 1.5), Some(10.0));
        assert_eq!(newest.at(3.5, 0.5), Some(5.0));
        assert_eq!(newest.at(4.5, 0.5), None);
        assert_eq!(newest.at(-0.1, 0.5), None);
        assert!((newest.coverage(b) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn half_metre_source_fills_one_metre_grid() {
        let mut fine = Raster::empty(0.0, 1.0, 0.5, 0.5, 2, 2).unwrap();
        fine.set(1, 1, 7.0);
        let mut coarse = Raster::empty(0.0, 1.0, 1.0, 1.0, 1, 1).unwrap();
        coarse.fill_from(&fine);
        assert_eq!(coarse.get(0, 0), Some(7.0));
    }

    #[test]
    fn a_cable_goes_but_the_wall_the_house_and_the_hedge_stay() {
        let b = Bbox { west: 0.0, south: 0.0, east: 50.0, north: 50.0 };
        let mut r = Raster::covering(b, 0.5).unwrap();
        for y in 0..100usize {
            for x in 0..100usize {
                let cable = x + y == 100 || x + y == 101;
                let house = (10..30).contains(&x) && (10..30).contains(&y);
                let hedge = (60..64).contains(&x) && (70..95).contains(&y);
                let garden_wall = y == 40;
                let h = match () {
                    () if cable => 26.0,
                    () if house => 19.0,
                    () if hedge => 16.0,
                    () if garden_wall => 13.0,
                    () => 11.0,
                };
                r.set(x, y, h);
            }
        }
        r.set(80, 80, f32::NAN);
        r.drop_thin_objects(4.0);
        assert_eq!(r.get(48, 52), Some(11.0), "cable over open ground");
        assert_eq!(r.get(70, 31), Some(11.0));
        assert_eq!(r.get(20, 20), Some(19.0), "house");
        assert_eq!(r.get(10, 10), Some(19.0), "corner of the house");
        assert_eq!(r.get(61, 80), Some(16.0), "two-metre-wide hedge");
        assert_eq!(r.get(5, 40), Some(13.0), "garden wall");
        assert_eq!(r.get(80, 80), None, "gaps stay gaps");
        assert_eq!(r.get(81, 80), Some(11.0), "and do not spread");
    }

    #[test]
    fn refuses_a_raster_that_would_exhaust_the_isolate() {
        assert!(matches!(Raster::empty(0.0, 0.0, 1.0, 1.0, 100_000, 100_000), Err(PatchError::TooLarge(_))));
        assert!(matches!(Raster::empty(0.0, 0.0, 1.0, 1.0, usize::MAX, 2), Err(PatchError::TooLarge(_))));
    }
}
