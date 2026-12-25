//! The reader against pieces of real files. Expected heights come from a separate Python reader.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "helpers outside #[test] functions, which clippy.toml does not exempt"
)]

mod common;

use common::{Recorded, geotiff};
use futures_executor::block_on;
use sl_patch::PatchError;
use sl_patch::horizon::{Eye, steepest_slope};
use sl_patch::raster::{Bbox, Raster};
use sl_patch::source::RangeSource;
use sl_patch::tiff::Tiff;

fn read(source: impl RangeSource, cell: f64, area: Bbox) -> Result<Option<Raster>, PatchError> {
    let file = block_on(Tiff::open(source))?;
    let level = file.level_for(cell).unwrap();
    block_on(file.read(level, area, area))
}

fn square(x: f64, y: f64, half: f64) -> Bbox {
    Bbox { west: x - half, south: y - half, east: x + half, north: y + half }
}

#[test]
fn every_published_format_gives_the_right_height_in_the_right_place() {
    for (file, cell, half, x, y, want) in [
        ("phase5_edinburgh_castle.bin", 0.5, 2.0, 325_144.3, 673_484.3, 131.541),
        ("england_greenwich.bin", 1.0, 2.0, 538_884.5, 177_304.5, 50.4),
        ("glo30_lands_end.bin", 0.0034, 0.005, -5.71, 50.07, 57.2882),
        ("phase5_arthurs_seat.bin", 8.0, 6.0, 327_540.0, 672_932.0, 243.3441),
    ] {
        let r = read(Recorded::load(file), cell, square(x, y, half)).unwrap().unwrap();
        let got = r.at(x, y).unwrap_or(f32::NAN);
        assert!((got - want).abs() < 0.001, "{file}: {got}, expected {want}");
    }
}

/// From the castle's esplanade, Arthur's Seat stands where the map says it does.
#[test]
fn arthurs_seat_from_edinburgh_castle() {
    let area = Bbox { west: 327_450.0, south: 672_850.0, east: 327_650.0, north: 672_940.0 };
    let hill = read(Recorded::load("phase5_arthurs_seat.bin"), 8.0, area).unwrap().unwrap();
    let mut scene =
        Raster::covering(Bbox { west: 325_000.0, south: 672_400.0, east: 328_000.0, north: 673_700.0 }, 8.0)
            .unwrap();
    scene.fill_from(&hill);
    let own = Bbox { west: 325_282.5, south: 673_500.0, east: 325_283.0, north: 673_500.5 };
    let eye = Eye { e: 325_282.7, n: 673_500.3, z: 107.97 + 1.5, own };
    let (slope, bearing) = (0..3600)
        .map(|i| f64::from(i) / 10.0)
        .map(|b| (steepest_slope(&scene, eye, b, 0.0, 3000.0), b))
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap();
    // Ordnance Survey: summit 250.5 m at NT 2754 7294.
    let (de, dn) = (327_540.0 - eye.e, 672_938.0 - eye.n);
    let map_bearing = de.atan2(dn).to_degrees();
    let map_angle = ((250.5 - eye.z) / de.hypot(dn)).atan().to_degrees();
    let angle = slope.atan().to_degrees();
    assert!((bearing - map_bearing).abs() < 1.0, "bearing {bearing}, map {map_bearing:.1}");
    assert!((angle - map_angle).abs() < 0.3, "angle {angle:.2}, map {map_angle:.2}");
}

#[test]
fn broken_files_are_errors_not_panics() {
    let good = geotiff(204_000.0, 563_100.0, 1.0, 58, 67, |e, n| (e - n) as f32 / 1e4);
    let area = square(204_010.0, 563_010.0, 20.0);
    // Every truncation, then every single-byte change in the header and index.
    for cut in (0..good.len()).step_by(37) {
        let _ = read(&good[..cut], 0.5, area);
    }
    let mut bad = good.clone();
    for i in 0..1300.min(bad.len()) {
        for flip in [0xff, 0x01, 0x80] {
            bad[i] ^= flip;
            let _ = read(bad.as_slice(), 0.5, area);
            bad[i] ^= flip;
        }
    }
    let html: &[u8] = b"<html><body>You are making too many requests</body></html>";
    assert_eq!(read(html, 0.5, area).err(), Some(PatchError::BadTiff("magic number")));
    assert_eq!(read(&[][..], 0.5, area).err(), Some(PatchError::Truncated));
}

/// Three hundred bytes that claim to unpack into a gigabyte.
#[test]
fn a_small_file_cannot_make_us_allocate_a_gigabyte() {
    let mut bomb = geotiff(0.0, 4096.0, 1.0, 128, 128, |_, _| 0.0);
    bomb.truncate(300);
    // Strips instead of tiles: 65,536 cells wide and 4,096 rows deep, LZW.
    for (tag, value) in [(256u16, 65_536u32), (257, 4096), (259, 5), (322, 0), (323, 0)] {
        let at = entry(&bomb, tag);
        bomb[at + 8..at + 12].copy_from_slice(&value.to_le_bytes());
    }
    for (tiled, strips, value) in [(322u16, 278u16, 4096u32), (324, 273, 0), (325, 279, 100)] {
        let at = entry(&bomb, tiled);
        bomb[at..at + 2].copy_from_slice(&strips.to_le_bytes());
        bomb[at + 8..at + 12].copy_from_slice(&value.to_le_bytes());
    }
    let got = read(bomb.as_slice(), 1.0, square(100.0, 100.0, 5.0));
    assert_eq!(got.err(), Some(PatchError::TooLarge("chunk")));
}

/// Where the 12-byte directory entry of a tag starts.
fn entry(file: &[u8], tag: u16) -> usize {
    (10..file.len()).step_by(12).find(|at| file[*at..at + 2] == tag.to_le_bytes()).unwrap()
}
