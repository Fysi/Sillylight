//! The view people place their pin on: heights a phone can draw shade from, and a picture.

use super::{
    coords::{GridPoint, grid_convergence, to_latlon},
    files::{Files, unreadable},
    site::{Heights, PREVIEW_M, Site},
    stop::Stop,
    survey::{Model, sources},
};
use futures_util::try_join;
use sl_core::{Preview, Result};
use sl_patch::{
    hillshade,
    raster::{Bbox, Raster},
};

const WIDTH_M: f64 = 100.0;

pub async fn preview(files: &Files<'_>, site: &Site) -> Result<Preview, Stop> {
    let (Heights { raster: mut coarse, used, at_pin }, ground) = try_join!(
        site.heights(files, Model::Surface, PREVIEW_M),
        site.heights(files, Model::Ground, PREVIEW_M),
    )?;
    // Read before looking at the pin, or a pin on a gap would ask for less than its neighbours.
    let mut fine = site.fine_surface(files, &used, PREVIEW_M).await?;
    let (Some(under_pin), pin) = (at_pin, site.pin) else { return Err(Stop::NotCovered) };
    coarse.drop_thin_objects();
    fine.drop_thin_objects();

    let cell_m = under_pin.survey.cell_m;
    let (west, south) = ((pin.e - WIDTH_M / 2.0).round(), (pin.n - WIDTH_M / 2.0).round());
    let view = Bbox { west, south, east: west + WIDTH_M, north: south + WIDTH_M };
    let mut surface = Raster::covering(view, cell_m).map_err(unreadable)?;
    surface.fill_from(&fine);
    surface.fill_from(&coarse);
    let mut bare = Raster::covering(view, cell_m).map_err(unreadable)?;
    bare.fill_from(&ground.raster);

    let base_m = surface.lowest().min(bare.lowest()).floor();
    let mut credits = vec![&under_pin];
    credits.extend(used.iter().chain(&ground.used).map(|(tile, _)| tile));
    Ok(Preview {
        survey: under_pin.describe(),
        sources: sources(&credits),
        width: surface.w as u16,
        height: surface.h as u16,
        cell_m: cell_m as f32,
        heights_cm: above(&surface, base_m),
        ground_cm: above(&bare, base_m),
        base_m,
        pin_col: ((pin.e - west) / cell_m) as f32,
        pin_row: ((view.north - pin.n) / cell_m) as f32,
        to_lat_lon: to_lat_lon(view, cell_m)?,
        // The convergence is the grid bearing of true north, so this is the same angle seen from the other side.
        grid_north_deg: -grid_convergence(site.lat_lon()?)? as f32,
        relief_png: hillshade::png(&surface).map_err(unreadable)?,
    })
}

/// Centimetres above `base_m`, row by row from the north-west corner.
fn above(heights: &Raster, base_m: f32) -> Vec<u16> {
    let cm = |height: &f32| {
        let cm = ((height - base_m) * 100.0).round();
        // Also catches a gap, which is not a number.
        if (0.0..f32::from(Preview::NO_DATA)).contains(&cm) { cm as u16 } else { Preview::NO_DATA }
    };
    (0..heights.h).flat_map(|row| heights.row(row)).map(cm).collect()
}

/// Fitted to three corners. Over 100 m the fourth is within a few millimetres.
fn to_lat_lon(view: Bbox, cell_m: f64) -> Result<[f64; 6]> {
    let corner = |e, n| to_latlon(GridPoint { e, n });
    let (nw, ne, sw) =
        (corner(view.west, view.north)?, corner(view.east, view.north)?, corner(view.west, view.south)?);
    let cells = WIDTH_M / cell_m;
    Ok([
        nw.lat,
        (ne.lat - nw.lat) / cells,
        (sw.lat - nw.lat) / cells,
        nw.lon,
        (ne.lon - nw.lon) / cells,
        (sw.lon - nw.lon) / cells,
    ])
}
