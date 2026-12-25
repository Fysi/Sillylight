use crate::PatchError;

/// Upper bound on cells in one raster: 2048 x 2048 (16 MB). Several requests share a 128 MB isolate.
pub const MAX_CELLS: usize = 2048 * 2048;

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

/// Narrow things less tall than this above their surroundings stay: posts and garden walls do little harm.
const THIN_M: f32 = 4.0;
/// Hedges one metre wide do not grow taller than this. In samples of three English squares, the only straight and
/// level lines that stood free were 20 m up.
const TALLEST_HEDGE_M: f32 = 10.0;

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

    /// Pushed out by `metres` on every side.
    #[must_use]
    pub fn grown(&self, metres: f64) -> Self {
        Self {
            west: self.west - metres,
            south: self.south - metres,
            east: self.east + metres,
            north: self.north + metres,
        }
    }

    #[must_use]
    pub fn intersects(&self, o: &Self) -> bool {
        self.west < o.east && o.west < self.east && self.south < o.north && o.south < self.north
    }

    /// The part inside both.
    #[must_use]
    pub fn overlap(&self, o: &Self) -> Option<Self> {
        self.intersects(o).then(|| Self {
            west: self.west.max(o.west),
            south: self.south.max(o.south),
            east: self.east.min(o.east),
            north: self.north.min(o.north),
        })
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

    /// The outline of the cell containing a point.
    #[must_use]
    pub fn cell_around(&self, x: f64, y: f64) -> Bbox {
        let (ix, iy) = self.cell_of(x, y);
        let (west, north) = (self.x0 + ix as f64 * self.sx, self.y0 - iy as f64 * self.sy);
        Bbox { west, south: north - self.sy, east: west + self.sx, north }
    }

    /// Height at a point, or where there is none, the closest one within `reach`.
    #[must_use]
    pub fn nearest(&self, x: f64, y: f64, reach: f64) -> Option<f32> {
        let (cx, cy) = self.cell_of(x, y);
        let cells = (reach / self.sx).ceil().clamp(0.0, 64.0) as i64;
        let around = (-cells..=cells).flat_map(|dy| (-cells..=cells).map(move |dx| (dx, dy)));
        let near = around.filter(|(dx, dy)| ((dx * dx + dy * dy) as f64).sqrt() * self.sx <= reach);
        near.filter_map(|(dx, dy)| Some((dx * dx + dy * dy, self.get(cx + dx, cy + dy)?)))
            .min_by_key(|(distance, _)| *distance)
            .map(|(_, height)| height)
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

    /// Infinity when there is no data at all.
    #[must_use]
    pub fn lowest(&self) -> f32 {
        self.data.iter().copied().fold(f32::INFINITY, f32::min)
    }

    /// Fills this raster's empty cells from another, nearest cell centre, and says whether any were filled.
    /// Cells that already hold data are kept, so call newest survey first.
    pub fn fill_from(&mut self, src: &Self) -> bool {
        let columns: Vec<i64> = (0..self.w)
            .map(|ix| ((self.x0 + (ix as f64 + 0.5) * self.sx - src.x0) / src.sx).floor() as i64)
            .collect();
        let mut filled = false;
        for iy in 0..self.h {
            let y = self.y0 - (iy as f64 + 0.5) * self.sy;
            let jy = ((src.y0 - y) / src.sy).floor() as i64;
            for (cell, jx) in self.row_mut(iy).iter_mut().zip(&columns) {
                if cell.is_nan()
                    && let Some(v) = src.get(*jx, jy)
                {
                    *cell = v;
                    filled = true;
                }
            }
        }
        filled
    }

    /// Lowers cables, lamp posts and masts to whatever stands beside them.
    ///
    /// The scan gives each cell one height, so a 2 cm cable 15 m up looks like a 15 m wall. A cell is narrow when
    /// no solid block about 1.5 m across reaches its height. Narrow and well above that block, it goes. In a scan
    /// with 1 m cells a cable and a hedge are both one cell wide, so there only the very tall ones go, and those
    /// that stand alone.
    pub fn drop_thin_objects(&mut self) {
        let k = (1.5 / self.sx).ceil().clamp(1.0, 8.0) as usize;
        let one_cell_is_a_hedge = k < 3;
        let solid = self.windowed(0, k, f32::min).windowed(k - 1, k, f32::max);
        let mut thin = Vec::new();
        for y in 0..self.h {
            for (x, (cell, solid)) in self.row(y).iter().zip(solid.row(y)).enumerate() {
                let above = cell - solid;
                let may_be_a_hedge = one_cell_is_a_hedge && above <= TALLEST_HEDGE_M;
                if above > THIN_M && !(may_be_a_hedge && self.is_joined(x as i64, y as i64)) {
                    thin.push((x, y, *solid));
                }
            }
        }
        for (x, y, solid) in thin {
            self.set(x, y, solid);
        }
    }

    /// Whether a cell has a neighbour of about its own height, as in a hedge or a wall.
    fn is_joined(&self, x: i64, y: i64) -> bool {
        let Some(height) = self.get(x, y) else { return false };
        let around = (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (dx, dy)));
        around
            .filter(|at| *at != (0, 0))
            .any(|(dx, dy)| self.get(x + dx, y + dy).is_some_and(|other| height - other <= THIN_M))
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

    /// The smallest box around every cell inside `b` that has no data.
    #[must_use]
    pub fn gaps(&self, b: Bbox) -> Option<Bbox> {
        let (x0, y0) = self.cell_of(b.west + self.sx / 2.0, b.north - self.sy / 2.0);
        let (x1, y1) = self.cell_of(b.east - self.sx / 2.0, b.south + self.sy / 2.0);
        let (mut cols, mut rows) = ((i64::MAX, i64::MIN), (i64::MAX, i64::MIN));
        for y in y0.max(0)..=y1.min(self.h as i64 - 1) {
            for x in x0.max(0)..=x1.min(self.w as i64 - 1) {
                if self.get(x, y).is_none() {
                    cols = (cols.0.min(x), cols.1.max(x));
                    rows = (rows.0.min(y), rows.1.max(y));
                }
            }
        }
        (cols.0 <= cols.1).then(|| Bbox {
            west: self.x0 + cols.0 as f64 * self.sx,
            north: self.y0 - rows.0 as f64 * self.sy,
            east: self.x0 + (cols.1 + 1) as f64 * self.sx,
            south: self.y0 - (rows.1 + 1) as f64 * self.sy,
        })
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
        newest.set(1, 0, 10.0);
        // Everything but the two cells in the north-west: the box around that is the whole of it.
        assert!(newest.gaps(b) == Some(b));
        let north = Bbox { south: 1.0, ..b };
        assert!(newest.gaps(north) == Some(Bbox { west: 2.0, ..north }));
        assert!(newest.fill_from(&older));
        assert!(!newest.fill_from(&older), "nothing left to fill");
        assert!(newest.gaps(b).is_none());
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
        r.drop_thin_objects();
        assert_eq!(r.get(48, 52), Some(11.0), "cable over open ground");
        assert_eq!(r.get(70, 31), Some(11.0));
        assert_eq!(r.get(20, 20), Some(19.0), "house");
        assert_eq!(r.get(10, 10), Some(19.0), "corner of the house");
        assert_eq!(r.get(61, 80), Some(16.0), "two-metre-wide hedge");
        assert_eq!(r.get(5, 40), Some(13.0), "garden wall");
        assert_eq!(r.get(80, 80), None, "gaps stay gaps");
        assert_eq!(r.get(81, 80), Some(11.0), "and do not spread");
    }

    /// A line one cell wide through open ground at 11 m, on 1 m cells, and what is left of it.
    fn after_thinning(height: f32, on_line: impl Fn(usize, usize) -> bool) -> Raster {
        let b = Bbox { west: 0.0, south: 0.0, east: 40.0, north: 40.0 };
        let mut r = Raster::covering(b, 1.0).unwrap();
        for y in 0..40 {
            for x in 0..40 {
                r.set(x, y, if on_line(x, y) { 11.0 + height } else { 11.0 });
            }
        }
        r.drop_thin_objects();
        r
    }

    #[test]
    fn on_metre_cells_a_hedge_one_cell_wide_stays_however_tall() {
        for height in [3.9, 4.1, 5.0, 8.0] {
            let straight = after_thinning(height, |_, y| y == 20);
            let diagonal = after_thinning(height, |x, y| x == y);
            let short = after_thinning(height, |x, y| y == 20 && (10..12).contains(&x));
            for (hedge, what) in [(straight, "straight"), (diagonal, "diagonal"), (short, "two cells long")] {
                let (x, y) = if what == "diagonal" { (20, 20) } else { (11, 20) };
                assert_eq!(hedge.get(x, y), Some(11.0 + height), "{what}, {height} m");
            }
        }
    }

    #[test]
    fn on_metre_cells_a_lamp_post_and_a_high_cable_go() {
        assert_eq!(after_thinning(6.0, |x, y| (x, y) == (20, 20)).get(20, 20), Some(11.0), "post");
        assert_eq!(after_thinning(20.0, |_, y| y == 20).get(20, 20), Some(11.0), "cable");
        assert_eq!(after_thinning(20.0, |x, y| x == y).get(20, 20), Some(11.0), "diagonal cable");
    }

    #[test]
    fn refuses_a_raster_that_would_exhaust_the_isolate() {
        assert!(matches!(Raster::empty(0.0, 0.0, 1.0, 1.0, 100_000, 100_000), Err(PatchError::TooLarge(_))));
        assert!(matches!(Raster::empty(0.0, 0.0, 1.0, 1.0, usize::MAX, 2), Err(PatchError::TooLarge(_))));
    }
}
