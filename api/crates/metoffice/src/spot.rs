//! One blended spot file: a parameter at one valid time for every site.

use crate::hdf5::{File, Object, Values};
use crate::site::{Site, SiteId, SiteTable};
use crate::time::UnixTime;
use crate::{Error, Result, grid::LatLon};
use serde::{Deserialize, Serialize};

/// Which side of the threshold a probability refers to. It differs between parameters: rain and wind
/// give the chance of being above, visibility and cloud base the chance of being below.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum Direction {
    Above,
    AtOrAbove,
    Below,
    AtOrBelow,
}

/// What the first dimension of the values means.
#[derive(Debug, Clone, PartialEq)]
pub enum Axis {
    /// One value per site: wind direction, weather symbol.
    Single,
    /// Percentiles, 5 to 95.
    Percentiles(Vec<f32>),
    /// Probability relative to thresholds, in the unit given.
    Thresholds {
        /// Threshold values.
        values: Vec<f32>,
        /// Unit of the thresholds.
        units: String,
        /// Side of the threshold.
        direction: Direction,
    },
}

impl Axis {
    /// Row that holds a percentile or threshold.
    pub fn row(&self, level: f32) -> Result<usize> {
        let (Self::Percentiles(values) | Self::Thresholds { values, .. }) = self else {
            return Err(Error::Missing(format!("level {level}")));
        };
        // Tight enough to tell 0.09 mm from 0.1 mm, loose enough for 32-bit rounding.
        let near = |v: &f32| (v - level).abs() <= level.abs() * 1e-4;
        values.iter().position(near).ok_or_else(|| Error::Missing(format!("level {level}")))
    }

    /// Unit to check against: of the thresholds if there are any, since probabilities have none.
    fn units(&self) -> Option<&str> {
        match self {
            Self::Thresholds { units, .. } => Some(units),
            _ => None,
        }
    }
}

/// A decoded file. Values stay in the caller's scratch buffer.
pub struct SpotFile<'a> {
    /// Valid time.
    pub valid: UnixTime,
    /// Blend (base) time.
    pub blend: UnixTime,
    /// Unit of the values, or of the thresholds for probabilities.
    pub units: String,
    /// Meaning of each row of values.
    pub axis: Axis,
    ids: Vec<[u8; 8]>,
    chunk: &'a [u8],
    values: Values,
    bytes: &'a [u8],
}

const SITE_ARRAYS: [&str; 6] =
    ["latitude", "longitude", "altitude", "spot_index", "met_office_site_id", "wmo_id"];

impl<'a> SpotFile<'a> {
    /// Parses a whole file. `scratch` receives the expanded values and can be reused between files.
    pub fn parse(bytes: &'a [u8], scratch: &'a mut Vec<u8>) -> Result<Self> {
        let file = File::open(bytes)?;
        let children = file.root()?.children()?;
        let find = |name: &str| children.iter().find(|(n, _)| n == name).map(|(_, a)| *a);
        let get = |name: &str| file.at(find(name).ok_or_else(|| Error::Missing(name.to_owned()))?);

        let sites = site_ids(&get("met_office_site_id")?)?;

        // The data variable is the only chunked one with a value per site. Its name varies by parameter.
        let mut main = None;
        for (name, address) in &children {
            if SITE_ARRAYS.contains(&name.as_str()) {
                continue;
            }
            let object = file.at(*address)?;
            if object.chunk_dims().is_some()
                && object.dims().last() == Some(&(sites.len() as u64))
                && main.replace(object).is_some()
            {
                return Err(Error::Unsupported { what: "several data variables" });
            }
        }
        let main = main.ok_or_else(|| Error::Missing("data variable".to_owned()))?;
        if main.chunk_dims() != Some(main.dims()) {
            return Err(Error::Unsupported { what: "chunking of spot data" });
        }

        let axis = if find("percentile").is_some() {
            Axis::Percentiles(get("percentile")?.f32s()?)
        } else if find("threshold").is_some() {
            let t = get("threshold")?;
            Axis::Thresholds {
                values: t.f32s()?,
                units: t.text("units")?,
                direction: direction(&t.text("spp__relative_to_threshold")?)?,
            }
        } else {
            Axis::Single
        };
        let rows = match &axis {
            Axis::Percentiles(v) => v.len(),
            Axis::Thresholds { values, .. } => values.len(),
            Axis::Single => 1,
        };
        let shape_ok = match main.dims() {
            [_] => rows == 1,
            [r, _] => *r == rows as u64,
            _ => false,
        };
        if !shape_ok {
            return Err(Error::Corrupt { what: "spot data shape" });
        }

        let time = |name: &str| -> Result<UnixTime> {
            let t = get(name)?;
            if !t.text("units")?.starts_with("seconds since 1970-01-01 00:00:00") {
                return Err(Error::Unsupported { what: "time unit" });
            }
            t.i64s()?.first().copied().map(UnixTime).ok_or_else(|| Error::Missing(name.to_owned()))
        };
        let units = match axis.units() {
            Some(u) => u.to_owned(),
            None => main.text("units")?,
        };
        let (valid, blend) = (time("time")?, time("blend_time")?);
        let first = vec![0; main.dims().len()];
        let chunk = main.chunk(&first)?.ok_or_else(|| Error::Missing("spot values".to_owned()))?;
        let values = main.read_chunk(&chunk, scratch)?;
        Ok(Self { valid, blend, units, axis, ids: sites, chunk: scratch, values, bytes })
    }

    /// Site IDs in file order.
    pub fn ids(&self) -> &[[u8; 8]] {
        &self.ids
    }

    /// Full site details. Costs three more array reads, so take it from one file per batch.
    pub fn sites(&self) -> Result<SiteTable> {
        let file = File::open(self.bytes)?;
        let [lat, lon, alt] = ["latitude", "longitude", "altitude"].map(|n| file.object(n)?.f32s());
        let (lat, lon, alt) = (lat?, lon?, alt?);
        if [lat.len(), lon.len(), alt.len()] != [self.ids.len(); 3] {
            return Err(Error::Corrupt { what: "site arrays" });
        }
        let rows = self.ids.iter().zip(lat).zip(lon).zip(alt);
        SiteTable::new(
            rows.map(|(((id, lat), lon), altitude)| Site {
                id: SiteId(*id),
                place: LatLon { lat: lat.into(), lon: lon.into() },
                altitude,
            })
            .collect(),
        )
    }

    /// Visits one row (see [`Axis::row`]) for all sites.
    pub fn row(&self, row: usize, each: impl FnMut(usize, Option<f32>)) -> Result<()> {
        self.values.for_each(self.chunk, row * self.ids.len(), self.ids.len(), each)
    }

    /// One value.
    pub fn value(&self, row: usize, site: usize) -> Result<Option<f32>> {
        if site >= self.ids.len() {
            return Err(Error::Missing(format!("site row {site}")));
        }
        self.values.at(self.chunk, row * self.ids.len() + site)
    }
}

fn direction(text: &str) -> Result<Direction> {
    Ok(match text {
        "greater_than" => Direction::Above,
        "greater_than_or_equal_to" => Direction::AtOrAbove,
        "less_than" => Direction::Below,
        "less_than_or_equal_to" => Direction::AtOrBelow,
        _ => return Err(Error::parse("threshold direction", text)),
    })
}

fn site_ids(object: &Object<'_, [u8]>) -> Result<Vec<[u8; 8]>> {
    let (ids, rest) = object.raw()?.as_chunks::<8>();
    match object.dims() {
        [n, 8] if *n == ids.len() as u64 && rest.is_empty() => Ok(ids.to_vec()),
        _ => Err(Error::Unsupported { what: "site ID layout" }),
    }
}
