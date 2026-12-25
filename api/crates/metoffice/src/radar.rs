//! The 1 km UK rain-rate composite: an estimate of how hard it is raining at one moment, every 15 minutes.

use crate::grid::{Cell, LatLon, national_grid};
use crate::hdf5::{File, Rect};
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

/// Rain rates around one pixel.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    /// Nominal time of the frame.
    pub time: UnixTime,
    /// Pixels covered, clipped at the edge.
    pub rect: Rect,
    centre: usize,
    rates: Vec<Option<f32>>,
}

impl Frame {
    /// Rain rate at the place in mm/h. `None` where no radar can see, which is not the same as dry.
    pub fn rate(&self) -> Option<f32> {
        self.rates.get(self.centre).copied().flatten()
    }

    /// All rates in the window, north-west first.
    pub fn rates(&self) -> &[Option<f32>] {
        &self.rates
    }
}

/// Reads the pixel at a place and its neighbours from a whole file.
pub fn read(bytes: &[u8], place: LatLon, radius: usize) -> Result<Frame> {
    const CHANGED: Error = Error::Unsupported { what: "radar file with a different grid or quantity" };
    let file = File::open(bytes)?;
    let grid = file.object("where")?;
    let proj = grid.text("projdef")?;
    let wanted = "+proj=tmerc +lat_0=49 +lon_0=-2 +k=0.999601 +x_0=400000 +y_0=-100000 +ellps=airy +units=m";
    if proj != wanted || grid.number("xscale")? != 1000.0 || grid.number("yscale")? != 1000.0 {
        return Err(CHANGED);
    }
    let coding = file.object("dataset1/data1/what")?;
    let (gain, offset, nodata) = (coding.number("gain")?, coding.number("offset")?, coding.number("nodata")?);
    let undetect = coding.number("undetect")?;
    let data = file.object("dataset1/data1/data")?;
    if coding.text("quantity")? != "RATE" || data.dims() != [ROWS as u64, COLS as u64] {
        return Err(CHANGED);
    }
    let what = file.object("what")?;
    let time = UnixTime::parse(&format!("{}{}", what.text("date")?, what.text("time")?))?;

    let at = pixel(place).ok_or(Error::OutsideGrid)?;
    let rect = Rect::around(at.row, at.col, radius, (ROWS, COLS))?;
    let raw = data.window(&[], &rect, &mut Vec::new())?;
    let decode = |v: Option<f32>| {
        let v = f64::from(v?);
        if v == nodata {
            None
        } else if v == undetect {
            Some(0.0)
        } else {
            Some((v * gain + offset) as f32)
        }
    };
    let centre = (at.row - rect.rows.start) * rect.cols.len() + (at.col - rect.cols.start);
    Ok(Frame { time, rect, centre, rates: raw.into_iter().map(decode).collect() })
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
