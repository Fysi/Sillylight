//! Decompression and predictors for one TIFF chunk. Output is little-endian `f32` samples.

use crate::PatchError;
use miniz_oxide::inflate::TINFLStatus;
use miniz_oxide::inflate::core::{DecompressorOxide, decompress, inflate_flags};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compression {
    None,
    Lzw,
    Deflate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Predictor {
    None,
    /// TIFF predictor 3: byte planes, then byte-wise differences.
    FloatingPoint,
}

/// Expands one chunk into `width * height` heights.
///
/// `width` is the stored chunk width, which for tiles includes padding.
pub fn decode_chunk(
    raw: &[u8],
    compression: Compression,
    predictor: Predictor,
    little_endian: bool,
    width: usize,
    height: usize,
) -> Result<Vec<f32>, PatchError> {
    let samples = width.checked_mul(height).ok_or(PatchError::TooLarge("chunk"))?;
    let want = samples.checked_mul(4).ok_or(PatchError::TooLarge("chunk"))?;
    let expanded;
    let bytes: &[u8] = match compression {
        Compression::None => raw.get(..want).ok_or(PatchError::Truncated)?,
        Compression::Lzw => {
            expanded = lzw(raw, want)?;
            &expanded
        }
        Compression::Deflate => {
            expanded = inflate_zlib(raw, want)?;
            &expanded
        }
    };
    match predictor {
        Predictor::None => Ok(bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| if little_endian { f32::from_le_bytes(*b) } else { f32::from_be_bytes(*b) })
            .collect()),
        Predictor::FloatingPoint => floating_point_predictor(bytes, width),
    }
}

fn lzw(raw: &[u8], want: usize) -> Result<Vec<u8>, PatchError> {
    let mut out = vec![0u8; want];
    let mut decoder = weezl::decode::Configuration::with_tiff_size_switch(weezl::BitOrder::Msb, 8)
        .with_yield_on_full_buffer(true)
        .build();
    let (mut consumed, mut written) = (0usize, 0usize);
    while written < want {
        let input = raw.get(consumed..).unwrap_or(&[]);
        let space = out.get_mut(written..).unwrap_or(&mut []);
        let step = decoder.decode_bytes(input, space);
        consumed += step.consumed_in;
        written += step.consumed_out;
        match step.status {
            Ok(weezl::LzwStatus::Ok) => {}
            Ok(weezl::LzwStatus::Done | weezl::LzwStatus::NoProgress) => break,
            Err(_) => return Err(PatchError::BadCompression("lzw")),
        }
    }
    if written < want { Err(PatchError::Truncated) } else { Ok(out) }
}

fn inflate_zlib(raw: &[u8], want: usize) -> Result<Vec<u8>, PatchError> {
    let mut out = vec![0u8; want];
    let mut state = Box::<DecompressorOxide>::default();
    let flags = inflate_flags::TINFL_FLAG_PARSE_ZLIB_HEADER
        | inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF
        | inflate_flags::TINFL_FLAG_IGNORE_ADLER32;
    let (status, _, written) = decompress(&mut state, raw, &mut out, 0, flags);
    match status {
        TINFLStatus::Done | TINFLStatus::HasMoreOutput if written == want => Ok(out),
        TINFLStatus::Done | TINFLStatus::NeedsMoreInput | TINFLStatus::FailedCannotMakeProgress => {
            Err(PatchError::Truncated)
        }
        _ => Err(PatchError::BadCompression("deflate")),
    }
}

fn floating_point_predictor(bytes: &[u8], width: usize) -> Result<Vec<f32>, PatchError> {
    let row_bytes = width.checked_mul(4).filter(|n| *n > 0).ok_or(PatchError::BadTiff("width"))?;
    let mut out = Vec::with_capacity(bytes.len() / 4);
    let mut row = vec![0u8; row_bytes];
    for encoded in bytes.chunks_exact(row_bytes) {
        let mut previous = 0u8;
        for (dst, delta) in row.iter_mut().zip(encoded) {
            previous = previous.wrapping_add(*delta);
            *dst = previous;
        }
        // Planes run most significant byte first, whatever the file's byte order.
        let (hi, lo) = row.split_at(width * 2);
        let (b3, b2) = hi.split_at(width);
        let (b1, b0) = lo.split_at(width);
        out.extend(
            b3.iter()
                .zip(b2)
                .zip(b1.iter().zip(b0))
                .map(|((a, b), (c, d))| f32::from_be_bytes([*a, *b, *c, *d])),
        );
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heights() -> Vec<f32> {
        (0..64 * 16).map(|i| 50.0 + (i % 64) as f32 * 0.37 - (i / 64) as f32 * 1.13).collect()
    }

    fn le(v: &[f32]) -> Vec<u8> {
        v.iter().flat_map(|f| f.to_le_bytes()).collect()
    }

    #[test]
    fn plain_both_byte_orders() {
        let v = heights();
        let got = decode_chunk(&le(&v), Compression::None, Predictor::None, true, 64, 16);
        assert_eq!(got.unwrap(), v);
        let be: Vec<u8> = v.iter().flat_map(|f| f.to_be_bytes()).collect();
        let got = decode_chunk(&be, Compression::None, Predictor::None, false, 64, 16);
        assert_eq!(got.unwrap(), v);
    }

    #[test]
    fn lzw_round_trip_across_code_width_changes() {
        // 16 KB of noisy data pushes the code table through 9, 10, 11 and 12 bits and a reset.
        let mut x = 1u32;
        let v: Vec<f32> = (0..64 * 64)
            .map(|_| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (x >> 20) as f32 * 0.1
            })
            .collect();
        let packed =
            weezl::encode::Encoder::with_tiff_size_switch(weezl::BitOrder::Msb, 8).encode(&le(&v)).unwrap();
        let got = decode_chunk(&packed, Compression::Lzw, Predictor::None, true, 64, 64);
        assert_eq!(got.unwrap(), v);
    }

    #[test]
    fn floating_point_predictor_round_trip() {
        let v = heights();
        let mut encoded = Vec::new();
        for row in v.chunks(64) {
            let mut planes = vec![0u8; 256];
            for (x, f) in row.iter().enumerate() {
                for (k, b) in f.to_be_bytes().iter().enumerate() {
                    planes[k * 64 + x] = *b;
                }
            }
            for i in (1..256).rev() {
                planes[i] = planes[i].wrapping_sub(planes[i - 1]);
            }
            encoded.extend(planes);
        }
        let packed = miniz_oxide::deflate::compress_to_vec_zlib(&encoded, 6);
        let got = decode_chunk(&packed, Compression::Deflate, Predictor::FloatingPoint, true, 64, 16);
        assert_eq!(got.unwrap(), v);
    }

    #[test]
    fn short_or_damaged_input_is_an_error_not_a_panic() {
        let packed = miniz_oxide::deflate::compress_to_vec_zlib(&le(&heights()), 6);
        for (c, raw) in [
            (Compression::None, &packed[..10]),
            (Compression::Deflate, &packed[..packed.len() / 2]),
            (Compression::Deflate, &[1u8, 2, 3][..]),
            (Compression::Lzw, &packed[..]),
            (Compression::Lzw, &[][..]),
        ] {
            assert!(decode_chunk(raw, c, Predictor::None, true, 64, 16).is_err(), "{c:?}");
        }
    }
}
