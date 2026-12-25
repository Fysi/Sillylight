//! The 1 km UK rain-rate composite: an estimate of how hard it is raining at one moment, every 15 minutes.

use crate::grid::{Cell, LatLon, national_grid};
use crate::hdf5::{File, Object, Rect};
use crate::time::UnixTime;
use crate::{Error, Result};

/// Bucket name.
pub const BUCKET: &str = "met-office-radar-obs-data";
/// Seconds between frames. The registry says 5 minutes; the bucket holds one every 15.
pub const STEP: i64 = 900;

const ROWS: usize = 2175;
const COLS: usize = 1725;
/// National Grid position of the top-left corner.
const WEST: f64 = -405_000.0;
const NORTH: f64 = 1_550_000.0;

/// Key of the frame at a quarter hour.
pub fn key(time: UnixTime) -> String {
    format!("radar/{}/{}_ODIM_ng_radar_rainrate_composite_1km_UK.h5", time.day_path(), time.compact())
}

/// Pixel that holds a place. Rows count from the north.
pub fn pixel(place: LatLon) -> Option<Cell> {
    let m = national_grid(place);
    let (col, row) = ((m.x - WEST) / 1000.0, (NORTH - m.y) / 1000.0);
    let inside = (0.0..COLS as f64).contains(&col) && (0.0..ROWS as f64).contains(&row);
    inside.then_some(Cell { col: col as usize, row: row as usize })
}

/// One whole file, checked and ready to be read at any place.
pub struct Frame<'a> {
    /// Nominal time of the frame.
    pub time: UnixTime,
    data: Object<'a>,
    coding: Coding,
}

/// How stored numbers become rain rates.
struct Coding {
    gain: f64,
    offset: f64,
    nodata: f64,
    undetect: f64,
}

impl Coding {
    /// Rain rate in mm/h. `None` where no radar can see, which is not the same as dry.
    fn rate(&self, stored: Option<f32>) -> Option<f32> {
        let v = f64::from(stored?);
        if v == self.nodata {
            None
        } else if v == self.undetect {
            Some(0.0)
        } else {
            Some((v * self.gain + self.offset) as f32)
        }
    }
}

/// One pixel as seen from a place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pixel {
    /// From the place to the middle of the pixel along the National Grid.
    pub east_km: f64,
    /// See [`Pixel::east_km`].
    pub north_km: f64,
    /// Rain rate in mm/h. `None` where no radar can see.
    pub rate: Option<f32>,
}

/// Rows of pixels unpacked at a time by [`Frame::at`]. The files are stored in strips of this height.
const STRIP: usize = 75;

impl<'a> Frame<'a> {
    /// Reads everything but the rain. Refuses a file on another grid.
    pub fn open(bytes: &'a [u8]) -> Result<Self> {
        const CHANGED: Error = Error::Unsupported { what: "radar file with a different grid or quantity" };
        let file = File::open(bytes)?;
        let grid = file.object("where")?;
        let proj = grid.text("projdef")?;
        let wanted =
            "+proj=tmerc +lat_0=49 +lon_0=-2 +k=0.999601 +x_0=400000 +y_0=-100000 +ellps=airy +units=m";
        if proj != wanted || grid.number("xscale")? != 1000.0 || grid.number("yscale")? != 1000.0 {
            return Err(CHANGED);
        }
        let what = file.object("dataset1/data1/what")?;
        let data = file.object("dataset1/data1/data")?;
        if what.text("quantity")? != "RATE" || data.dims() != [ROWS as u64, COLS as u64] {
            return Err(CHANGED);
        }
        let coding = Coding {
            gain: what.number("gain")?,
            offset: what.number("offset")?,
            nodata: what.number("nodata")?,
            undetect: what.number("undetect")?,
        };
        let when = file.object("what")?;
        let time = UnixTime::parse(&format!("{}{}", when.text("date")?, when.text("time")?))?;
        Ok(Self { time, data, coding })
    }

    /// The pixel that holds a place and those up to `radius` rows and columns away, north-west first.
    pub fn around(&self, place: LatLon, radius: usize) -> Result<Vec<Pixel>> {
        let at = pixel(place).ok_or(Error::OutsideGrid)?;
        let rect = Rect::around(at.row, at.col, radius, (ROWS, COLS))?;
        let stored = self.data.window(&[], &rect, &mut Vec::new())?;
        let from = national_grid(place);
        let cells = rect.rows.clone().flat_map(|row| rect.cols.clone().map(move |col| (row, col)));
        let pixel = |((row, col), stored): ((usize, usize), Option<f32>)| Pixel {
            east_km: (WEST + (col as f64 + 0.5) * 1000.0 - from.x) / 1000.0,
            north_km: (NORTH - (row as f64 + 0.5) * 1000.0 - from.y) / 1000.0,
            rate: self.coding.rate(stored),
        };
        Ok(cells.zip(stored).map(pixel).collect())
    }

    /// The rain rate at each of many places. `None` for a place that no radar can see or that is off the grid.
    pub fn at(&self, places: &[LatLon]) -> Result<Vec<Option<f32>>> {
        let pixels: Vec<Option<Cell>> = places.iter().map(|place| pixel(*place)).collect();
        let mut rates = vec![None; places.len()];
        let mut scratch = Vec::new();
        for top in (0..ROWS).step_by(STRIP) {
            let rect = Rect { rows: top..(top + STRIP).min(ROWS), cols: 0..COLS };
            let inside = |cell: &Cell| rect.rows.contains(&cell.row);
            if !pixels.iter().flatten().any(inside) {
                continue;
            }
            let strip = self.data.window(&[], &rect, &mut scratch)?;
            for (rate, cell) in rates.iter_mut().zip(&pixels) {
                if let Some(cell) = cell.as_ref().filter(|cell| inside(cell)) {
                    let stored = strip.get((cell.row - top) * COLS + cell.col).copied().flatten();
                    *rate = self.coding.rate(stored);
                }
            }
        }
        Ok(rates)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_matches_the_bucket() {
        let t = UnixTime::parse("202612250945").unwrap();
        assert_eq!(key(t), "radar/2026/12/25/202612250945_ODIM_ng_radar_rainrate_composite_1km_UK.h5");
    }

    #[test]
    fn pixels_match_pyproj() {
        // Greenwich and Edinburgh Castle, from pyproj eastings and northings.
        assert_eq!(pixel(LatLon { lat: 51.4779, lon: -0.0015 }), Some(Cell { col: 943, row: 1372 }));
        assert_eq!(pixel(LatLon { lat: 55.9486, lon: -3.1999 }), Some(Cell { col: 730, row: 876 }));
        assert_eq!(pixel(LatLon { lat: 10.0, lon: 0.0 }), None);
    }
}
