//! What to read for a pin, and from where, without giving the pin away.
//!
//! Everything asked of a bucket is chosen from the 500 m square the pin is in, so two pins in one square cause the
//! same requests in the same order. The part around the pin is cut out here, in memory.

use super::{
    coords::{GridPoint, to_grid, to_latlon},
    england::{self, EnglishFile},
    files::{COPERNICUS_BUCKET, Files, unreadable},
    stop::Stop,
    survey::{self, Model, Place, Tile},
};
use futures_util::future::try_join_all;
use sl_core::{Error, ExactPin, LatLon, Ports, Result};
use sl_patch::{
    far::{self, FarTerrain},
    raster::{Bbox, Raster},
};

const SQUARE_M: f64 = 500.0;
/// How far around the pin the scan is read. Hills take over from there.
pub const SCAN_M: f64 = far::NEAR_EDGE_M;
pub const SCAN_CELL_M: f64 = 1.0;
/// Where a survey has half-metre cells, how large they are.
pub const FINE_CELL_M: f64 = 0.5;
/// Half the width of the preview, and room to round it to whole metres.
pub const PREVIEW_M: f64 = 51.0;

/// A reading this close counts as being at the pin: single cells are often missing.
pub const AT_PIN_M: f64 = 4.0;

/// A pin with every scan file that could matter to it. No `Debug`: it holds the pin.
pub struct Site {
    pub pin: GridPoint,
    square: Bbox,
    /// Newest survey first.
    tiles: Vec<Tile>,
}

/// Heights cut out around the pin, and the files they came from.
pub struct Heights {
    pub raster: Raster,
    /// Every file that filled something in the whole square, newest first, and the part of it that was read.
    pub used: Vec<(Tile, Bbox)>,
    /// The newest file with data at the pin.
    pub at_pin: Option<Tile>,
}

impl Site {
    /// Finds the files, and asks for the ones that have to be copied first.
    pub async fn find(ports: &Ports, pin: &ExactPin) -> Result<Self, Stop> {
        let mut site = Self::on_the_grid(pin)?;
        england::ready(ports, &site.english_files(), &mut site.tiles).await?;
        Ok(site)
    }

    /// [`Error::NotCovered`] where no survey has a file.
    pub fn on_the_grid(pin: &ExactPin) -> Result<Self> {
        let pin = to_grid(pin.expose())?;
        let (west, south) = ((pin.e / SQUARE_M).floor() * SQUARE_M, (pin.n / SQUARE_M).floor() * SQUARE_M);
        let square = Bbox { west, south, east: west + SQUARE_M, north: south + SQUARE_M };
        let tiles = survey::tiles(square.grown(SCAN_M))?;
        let here = Bbox { west: pin.e, south: pin.n, east: pin.e, north: pin.n }.grown(0.01);
        let covered = tiles.iter().any(|tile| tile.bbox().intersects(&here));
        covered.then_some(Self { pin, square, tiles }).ok_or(Error::NotCovered)
    }

    /// The surface as far as shade reaches, and the ground as far as the preview does.
    pub fn english_files(&self) -> Vec<EnglishFile> {
        let of = |model, reach| {
            let area = self.square.grown(reach);
            let near = self.tiles.iter().filter(move |tile| tile.bbox().intersects(&area));
            near.filter_map(move |tile| match tile.place(model) {
                Some(Place::Copied(file)) => Some(file),
                _ => None,
            })
        };
        of(Model::Surface, SCAN_M).chain(of(Model::Ground, PREVIEW_M)).collect()
    }

    /// Heights at 1 m within `reach` metres of the pin. Where the newest survey has a gap anywhere in the square,
    /// the next one is read as well.
    pub async fn heights(&self, files: &Files<'_>, model: Model, reach: f64) -> Result<Heights> {
        let area = self.square.grown(reach);
        let mut whole = Raster::covering(area, SCAN_CELL_M).map_err(unreadable)?;
        let (mut used, mut at_pin) = (Vec::new(), None);
        for tile in &self.tiles {
            let Some(place) = tile.place(model) else { continue };
            // The sea is a gap in every survey, so only its corner of an older file is read.
            let Some(part) = tile.bbox().overlap(&area).and_then(|part| whole.gaps(part)) else { continue };
            let file = files.open(place).await?;
            let Some(level) = file.level_for(SCAN_CELL_M) else { continue };
            let Some(read) = file.read(level, part, part).await.map_err(unreadable)? else { continue };
            if whole.fill_from(&read) {
                used.push((tile.clone(), part));
            }
            if at_pin.is_none() && whole.nearest(self.pin.e, self.pin.n, AT_PIN_M).is_some() {
                at_pin = Some(tile.clone());
            }
        }
        let mut raster = self.around_pin(reach, SCAN_CELL_M)?;
        raster.fill_from(&whole);
        Ok(Heights { raster, used, at_pin })
    }

    /// The surface in half-metre cells within `reach` metres of the pin, from those of `used` that are that fine.
    pub async fn fine_surface(&self, files: &Files<'_>, used: &[(Tile, Bbox)], reach: f64) -> Result<Raster> {
        let area = self.square.grown(reach);
        let mut fine = self.around_pin(reach, FINE_CELL_M)?;
        for (tile, part) in used.iter().filter(|(tile, _)| tile.survey.cell_m < SCAN_CELL_M) {
            let Some(part) = part.overlap(&area) else { continue };
            let Some(place) = tile.place(Model::Surface) else { continue };
            let file = files.open(place).await?;
            let Some(level) = file.level_for(FINE_CELL_M) else { continue };
            if let Some(read) = file.read(level, part, fine.bbox()).await.map_err(unreadable)? {
                fine.fill_from(&read);
            }
        }
        Ok(fine)
    }

    /// Hills out to 30 km.
    pub async fn hills(&self, files: &Files<'_>) -> Result<FarTerrain> {
        let centre = GridPoint {
            e: (self.square.west + self.square.east) / 2.0,
            n: (self.square.south + self.square.north) / 2.0,
        };
        let centre = to_latlon(centre)?;
        // From the middle of the square to its corner.
        let near = far::degrees_around(centre, far::FINE_EDGE_M + SQUARE_M);
        let wide = far::degrees_around(centre, far::FAR_EDGE_M + SQUARE_M);
        let tiles = far::tiles(wide).into_iter().map(|corner| hill_tile(files, corner, near, wide));
        let mut terrain = FarTerrain::default();
        for (fine, coarse) in try_join_all(tiles).await? {
            terrain.fine.extend(fine);
            terrain.coarse.extend(coarse);
        }
        Ok(terrain)
    }

    pub fn lat_lon(&self) -> Result<LatLon> {
        to_latlon(self.pin)
    }

    fn around_pin(&self, reach: f64, cell_m: f64) -> Result<Raster> {
        Raster::covering(Bbox::around(self.pin.e, self.pin.n, reach), cell_m).map_err(unreadable)
    }
}

/// The parts of a one-degree tile inside `near`, at full size, and inside `wide`, in cells four times as large.
async fn hill_tile(
    files: &Files<'_>,
    (lat, lon): (i32, i32),
    near: Bbox,
    wide: Bbox,
) -> Result<(Option<Raster>, Option<Raster>)> {
    let url = format!("{COPERNICUS_BUCKET}/{}", far::tile_key(lat, lon));
    let file = match files.open(Place::Public(url)).await {
        // The publisher leaves out tiles that are all sea.
        Err(Error::NotFound) => return Ok((None, None)),
        file => file?,
    };
    let (Some(full), Some(quarter)) = (file.levels.first(), file.levels.get(2)) else {
        return Err(unreadable(sl_patch::PatchError::BadTiff("no overviews")));
    };
    let fine = file.read(full, near, near).await.map_err(unreadable)?;
    let coarse = file.read(quarter, wide, wide).await.map_err(unreadable)?;
    Ok((fine, coarse))
}
