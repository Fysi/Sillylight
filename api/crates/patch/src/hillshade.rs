//! The relief picture people drop their pin on. North is up, one byte of grey per cell.

use crate::PatchError;
use crate::raster::Raster;

/// Light from the north-west, half way up: the convention that makes hills look like hills.
const LIGHT_BEARING: f64 = 315.0;
const LIGHT_ALTITUDE: f64 = 45.0;
/// Slopes are softened by this, or every tree and wall burns out to black.
const RELIEF: f64 = 0.7;
/// Share of the brightness given to height above the ground nearby. This is what makes
/// roofs and tree crowns pale and gardens dark, so people can find their own.
const TINT: f64 = 0.4;
/// Height above ground at which the tint stops growing: a two-storey house and its roof.
const TINT_FULL_M: f64 = 12.0;
const BLOCK_M: f64 = 8.0;
/// Where the scan has no data.
const NO_DATA: u8 = 0;

/// A rough bare-earth surface: the lowest reading within about 20 m, smoothed.
/// Good enough to tint a picture without downloading the ground model.
struct RoughGround {
    side: f64,
    w: i64,
    h: i64,
    low: Vec<f64>,
}

impl RoughGround {
    fn new(r: &Raster) -> Self {
        let side = (BLOCK_M / r.sx).round().max(1.0);
        let step = side as usize;
        let (w, h) = (r.w.div_ceil(step), r.h.div_ceil(step));
        let mut low = vec![f64::INFINITY; w * h];
        for y in 0..r.h {
            let blocks = low.get_mut(y / step * w..).unwrap_or(&mut []);
            for (cells, block) in r.row(y).chunks(step).zip(blocks) {
                // `f32::min` ignores no-data cells.
                *block = block.min(f64::from(cells.iter().copied().fold(f32::INFINITY, f32::min)));
            }
        }
        let raw = Self { side, w: w as i64, h: h as i64, low };
        let lowest = raw.combine(2, |v| v.fold(f64::INFINITY, f64::min));
        lowest.combine(1, |v| {
            let (sum, n) = v.fold((0.0, 0.0), |(s, n), x| (s + x, n + 1.0));
            if n > 0.0 { sum / n } else { f64::INFINITY }
        })
    }

    fn block(&self, x: i64, y: i64) -> Option<f64> {
        let (x, y) = (x.clamp(0, self.w - 1), y.clamp(0, self.h - 1));
        self.low.get(usize::try_from(y * self.w + x).ok()?).copied().filter(|v| v.is_finite())
    }

    fn combine(&self, reach: i64, f: impl Fn(&mut dyn Iterator<Item = f64>) -> f64) -> Self {
        let low = (0..self.h)
            .flat_map(|y| (0..self.w).map(move |x| (x, y)))
            .map(|(x, y)| {
                let mut near = (-reach..=reach)
                    .flat_map(|dy| (-reach..=reach).map(move |dx| (dx, dy)))
                    .filter_map(|(dx, dy)| self.block(x + dx, y + dy));
                f(&mut near)
            })
            .collect();
        Self { side: self.side, w: self.w, h: self.h, low }
    }

    fn at(&self, x: i64, y: i64) -> Option<f64> {
        let (fx, fy) = ((x as f64 + 0.5) / self.side - 0.5, (y as f64 + 0.5) / self.side - 0.5);
        let (ix, iy) = (fx.floor(), fy.floor());
        let (tx, ty) = (fx - ix, fy - iy);
        let at = |dx: i64, dy: i64| self.block(ix as i64 + dx, iy as i64 + dy);
        let north = at(0, 0)? * (1.0 - tx) + at(1, 0)? * tx;
        let south = at(0, 1)? * (1.0 - tx) + at(1, 1)? * tx;
        Some(north * (1.0 - ty) + south * ty)
    }
}

/// Shades a surface model. Rows run north to south, so the picture has north at the top.
#[must_use]
pub fn shade(r: &Raster) -> Vec<u8> {
    let (sin_alt, cos_alt) = LIGHT_ALTITUDE.to_radians().sin_cos();
    let (light_e, light_n) = LIGHT_BEARING.to_radians().sin_cos();
    let ground = RoughGround::new(r);
    let mut out = Vec::with_capacity(r.w * r.h);
    for y in 0..r.h as i64 {
        for x in 0..r.w as i64 {
            let Some(centre) = r.get(x, y) else {
                out.push(NO_DATA);
                continue;
            };
            let z = |dx: i64, dy: i64| f64::from(r.get(x + dx, y + dy).unwrap_or(centre));
            // Horn's gradient: metres of climb per metre east and per metre north.
            let east = (z(1, -1) + 2.0 * z(1, 0) + z(1, 1)) - (z(-1, -1) + 2.0 * z(-1, 0) + z(-1, 1));
            let north = (z(-1, -1) + 2.0 * z(0, -1) + z(1, -1)) - (z(-1, 1) + 2.0 * z(0, 1) + z(1, 1));
            let (gx, gy) = (RELIEF * east / (8.0 * r.sx), RELIEF * north / (8.0 * r.sy));
            // Surface normal (-gx, -gy, 1) against the direction of the light.
            let facing = sin_alt - cos_alt * (gx * light_e + gy * light_n);
            let lit = (facing / (1.0 + gx * gx + gy * gy).sqrt()).max(0.0);
            let above = ground.at(x, y).map_or(0.0, |g| f64::from(centre) - g);
            let raised = (above / TINT_FULL_M).clamp(0.0, 1.0).sqrt();
            let grey = lit * (1.0 - TINT) + raised * TINT;
            out.push((grey * 254.0).round() as u8 + 1);
        }
    }
    out
}

/// Shades a surface model and writes it as a PNG.
pub fn png(r: &Raster) -> Result<Vec<u8>, PatchError> {
    let (w, h) = (u32::try_from(r.w), u32::try_from(r.h));
    let (Ok(w), Ok(h)) = (w, h) else { return Err(PatchError::Image) };
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, w, h);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Balanced);
    encoder.set_filter(png::Filter::Up);
    let mut writer = encoder.write_header().map_err(|_| PatchError::Image)?;
    writer.write_image_data(&shade(r)).map_err(|_| PatchError::Image)?;
    writer.finish().map_err(|_| PatchError::Image)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster::Bbox;

    fn hill() -> Raster {
        let mut r = Raster::covering(Bbox { west: 0.0, south: 0.0, east: 40.0, north: 40.0 }, 1.0).unwrap();
        for y in 0..40 {
            for x in 0..40 {
                let d = (x as f32 - 20.0).hypot(y as f32 - 20.0);
                r.set(x, y, (20.0 - d).max(0.0));
            }
        }
        r
    }

    #[test]
    fn north_west_faces_are_bright_and_south_east_faces_are_dark() {
        let g = shade(&hill());
        let at = |x: usize, y: usize| g[y * 40 + x];
        // Same height on opposite sides, so only the light differs.
        assert!(at(14, 14) > at(26, 26) + 40, "nw {} se {}", at(14, 14), at(26, 26));
        // Small y is north: a flipped picture would swap these two.
        assert!(at(20, 12) > at(20, 28));
        assert!(at(12, 20) > at(28, 20));
    }

    #[test]
    fn a_flat_roof_is_paler_than_the_street() {
        let b = Bbox { west: 0.0, south: 0.0, east: 60.0, north: 60.0 };
        let mut r = Raster::covering(b, 0.5).unwrap();
        for y in 0..120 {
            for x in 0..120 {
                let roof = (40..80).contains(&x) && (40..80).contains(&y);
                r.set(x, y, if roof { 58.0 } else { 50.0 });
            }
        }
        let g = shade(&r);
        let (roof, street) = (g[60 * 120 + 60], g[10 * 120 + 10]);
        assert!(roof > street + 60, "roof {roof}, street {street}");
    }

    #[test]
    fn png_decodes_to_the_same_pixels() {
        let r = hill();
        let bytes = png(&r).unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(bytes)).read_info().unwrap();
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut buf).unwrap();
        assert_eq!((info.width, info.height), (40, 40));
        assert_eq!(buf, shade(&r));
    }

    #[test]
    fn gaps_are_black_and_nothing_else_is() {
        let mut r = hill();
        r.set(5, 5, f32::NAN);
        let g = shade(&r);
        assert_eq!(g[5 * 40 + 5], NO_DATA);
        assert_eq!(g.iter().filter(|v| **v == NO_DATA).count(), 1);
    }
}
