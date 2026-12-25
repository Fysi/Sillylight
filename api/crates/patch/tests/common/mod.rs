#![allow(dead_code)] // Each test binary uses part of this.

use sl_patch::PatchError;
use sl_patch::source::RangeSource;
use std::ops::Range;

/// Replays recorded byte ranges. Anything not recorded is an error, so a reader that starts
/// fetching more than it used to fails here.
pub struct Recorded(Vec<(Range<u64>, Vec<u8>)>);

impl Recorded {
    pub fn load(name: &str) -> Self {
        let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
        let packed = std::fs::read(path).unwrap();
        let raw = miniz_oxide::inflate::decompress_to_vec_zlib(&packed).unwrap();
        let word = |at: usize| u64::from_le_bytes(raw[at..at + 8].try_into().unwrap());
        let (mut at, mut parts) = (0, Vec::new());
        while at < raw.len() {
            let len = word(at + 16) as usize;
            parts.push((word(at)..word(at + 8), raw[at + 24..at + 24 + len].to_vec()));
            at += 24 + len;
        }
        Self(parts)
    }
}

impl RangeSource for Recorded {
    async fn read(&self, ranges: Vec<Range<u64>>) -> Result<Vec<Vec<u8>>, PatchError> {
        ranges
            .iter()
            .map(|want| {
                let holds = |r: &Range<u64>| r.start <= want.start && want.end <= r.end;
                let (r, bytes) = self
                    .0
                    .iter()
                    .find(|(r, _)| holds(r))
                    .ok_or_else(|| PatchError::Transport(format!("not recorded: {want:?}")))?;
                let clamp = |v: u64| ((v - r.start) as usize).min(bytes.len());
                Ok(bytes[clamp(want.start)..clamp(want.end)].to_vec())
            })
            .collect()
    }
}

/// Writes a plain tiled GeoTIFF: one level, 128 px tiles, no compression.
pub fn geotiff(
    west: f64,
    north: f64,
    cell: f64,
    w: usize,
    h: usize,
    at: impl Fn(f64, f64) -> f32,
) -> Vec<u8> {
    const T: usize = 128;
    let (across, down) = (w.div_ceil(T), h.div_ceil(T));
    let chunks = across * down;
    let tags = 13usize;
    let doubles_at = 8 + 2 + tags * 12 + 4;
    let table_at = doubles_at + 9 * 8;
    let data_at = table_at + chunks * 8;
    let mut out = b"II*\0".to_vec();
    out.extend(8u32.to_le_bytes());
    out.extend((tags as u16).to_le_bytes());
    let mut tag = |id: u16, kind: u16, count: usize, value: usize| {
        out.extend(id.to_le_bytes());
        out.extend(kind.to_le_bytes());
        out.extend((count as u32).to_le_bytes());
        out.extend((value as u32).to_le_bytes());
    };
    tag(256, 4, 1, w);
    tag(257, 4, 1, h);
    tag(258, 3, 1, 32);
    tag(259, 3, 1, 1);
    tag(277, 3, 1, 1);
    tag(317, 3, 1, 1);
    tag(322, 3, 1, T);
    tag(323, 3, 1, T);
    tag(324, 4, chunks, if chunks == 1 { data_at } else { table_at });
    tag(325, 4, chunks, if chunks == 1 { T * T * 4 } else { table_at + chunks * 4 });
    tag(339, 3, 1, 3);
    tag(33550, 12, 3, doubles_at);
    tag(33922, 12, 6, doubles_at + 24);
    out.extend(0u32.to_le_bytes());
    for v in [cell, cell, 0.0, 0.0, 0.0, 0.0, west, north, 0.0] {
        out.extend(f64::to_le_bytes(v));
    }
    for i in 0..chunks {
        out.extend(((data_at + i * T * T * 4) as u32).to_le_bytes());
    }
    for _ in 0..chunks {
        out.extend(((T * T * 4) as u32).to_le_bytes());
    }
    for cy in 0..down {
        for cx in 0..across {
            for y in 0..T {
                for x in 0..T {
                    let e = west + ((cx * T + x) as f64 + 0.5) * cell;
                    let n = north - ((cy * T + y) as f64 + 0.5) * cell;
                    out.extend(at(e, n).to_le_bytes());
                }
            }
        }
    }
    out
}
