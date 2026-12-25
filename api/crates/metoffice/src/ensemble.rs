//! Hourly rain from the MOGREPS-UK members, at chosen cells of the 2 km grid.
//!
//! Each hourly run carries three members, and consecutive runs carry different ones, so six runs give 18. A file is
//! about 1.6 MB. Reading ranges of it moves a tenth of that but takes eight requests, so we take whole files.

use crate::grid::{Cell, MODEL_COLS, MODEL_ROWS};
use crate::hdf5::{File, Object, Rect};
use crate::time::{HOUR, UnixTime};
use crate::{Error, Result, bucket};
use sl_core::ports::HttpClient;

pub const BUCKET: &str = "met-office-uk-ensemble-model-data";
/// The last hour that every run has a file for. There is none for hour 0.
pub const LAST_LEAD_H: i64 = 126;
const MAX_FILE: usize = 8 << 20;

/// Rain and melted snow in the hour ending at `valid`, from the run that started at `run`.
pub fn key(run: UnixTime, valid: UnixTime) -> Result<String> {
    let lead = valid.since(run);
    if lead % HOUR != 0 || !(1..=LAST_LEAD_H).contains(&(lead / HOUR)) {
        return Err(Error::Missing("ensemble file for that hour"));
    }
    let stamp = run.stamp();
    let time = stamp.split_once('T').map_or("", |(_, t)| t);
    Ok(format!(
        "uk-ensemble/{}/T{time}/{}-PT{:04}H00M-precipitation_accumulation-PT01H.nc",
        run.day_path(),
        valid.stamp(),
        lead / HOUR,
    ))
}

/// The rain in one file at some cells.
#[derive(Debug, Clone, PartialEq)]
pub struct Rain {
    pub run: UnixTime,
    /// End of the hour.
    pub valid: UnixTime,
    /// `[cell][member]`, in metres of water, cells in the order asked for and members by rising number.
    ///
    /// The files store steps of 2^-17 m: there is a value at 0.198 mm and one at 0.206 mm, none at exactly 0.2 mm.
    pub metres: Vec<Vec<Option<f32>>>,
}

/// Downloads one file and reads it at `cells`. `Ok(None)` means it does not exist (yet, or any more).
pub async fn rain(
    http: &dyn HttpClient,
    run: UnixTime,
    valid: UnixTime,
    cells: &[Cell],
) -> Result<Option<Rain>> {
    let Some(bytes) = bucket::get(http, BUCKET, &key(run, valid)?, MAX_FILE).await? else { return Ok(None) };
    let rain = read(&bytes, cells)?;
    if (rain.run, rain.valid) == (run, valid) {
        Ok(Some(rain))
    } else {
        Err(Error::Corrupt { what: "ensemble file times" })
    }
}

/// More than this in an hour is damage, not weather. The UK record is 92 mm.
const MAX_METRES: f32 = 0.3;

fn read(bytes: &[u8], cells: &[Cell]) -> Result<Rain> {
    let file = File::open(bytes)?;
    let data = file.object("lwe_thickness_of_precipitation_amount")?;
    let count = match data.dims() {
        [m @ 1..=64, rows, cols] if (*rows, *cols) == (MODEL_ROWS as u64, MODEL_COLS as u64) => *m,
        _ => return Err(Error::Unsupported { what: "ensemble grid shape" }),
    };
    if data.text("units")? != "m" {
        return Err(Error::Unsupported { what: "unit" });
    }
    let numbers = file.object("realization")?.i64s()?;
    if numbers.len() as u64 != count {
        return Err(Error::Corrupt { what: "member list" });
    }
    let mut order: Vec<(i64, u64)> = numbers.into_iter().zip(0..).collect();
    order.sort_unstable();

    let mut scratch = Vec::new();
    let mut at = |cell: &Cell, member: u64| -> Result<Option<f32>> {
        let rect = Rect::around(cell.row, cell.col, 0, (MODEL_ROWS, MODEL_COLS))?;
        let value = data.window(&[member], &rect, &mut scratch)?.into_iter().next().flatten();
        match value {
            Some(v) if !(0.0..=MAX_METRES).contains(&v) => Err(Error::Implausible("ensemble rain")),
            _ => Ok(value),
        }
    };
    let metres = cells
        .iter()
        .map(|cell| order.iter().map(|(_, member)| at(cell, *member)).collect())
        .collect::<Result<_>>()?;
    Ok(Rain { run: moment(&file, "forecast_reference_time")?, valid: moment(&file, "time")?, metres })
}

fn moment(file: &File<'_>, name: &'static str) -> Result<UnixTime> {
    let object: Object<'_> = file.object(name)?;
    object.i64s()?.first().copied().map(UnixTime).ok_or(Error::Missing(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_matches_the_bucket() {
        let run = UnixTime::parse("20261225T0600Z").unwrap();
        assert_eq!(
            key(run, run.plus(6 * HOUR)).unwrap(),
            "uk-ensemble/2026/12/25/T0600Z/20261225T1200Z-PT0006H00M-precipitation_accumulation-PT01H.nc"
        );
        for lead in [0, -1, 127] {
            assert!(key(run, run.plus(lead * HOUR)).is_err(), "{lead}");
        }
    }
}
