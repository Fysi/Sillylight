//! Pulls the GeoTIFF out of an Environment Agency download without holding the zip.
//!
//! The Agency's download has no range requests: a 5 km square is one zip of about 65 MB.
//! This reads it as it arrives, in constant memory, and checks size and CRC at the end.

use crate::PatchError;
use miniz_oxide::inflate::stream::{InflateState, inflate};
use miniz_oxide::{DataFormat, MZError, MZFlush, MZStatus};

const LOCAL_HEADER: [u8; 4] = *b"PK\x03\x04";
const DESCRIPTOR: [u8; 4] = *b"PK\x07\x08";
const OUT: usize = 64 * 1024;
/// No English tile comes near this. Stops a zip bomb.
const MAX_OUTPUT: u64 = 256 * 1024 * 1024;
const MAX_ENTRIES: usize = 16;

enum State {
    Header,
    Body { wanted: bool },
    Descriptor { wanted: bool },
    Done,
}

/// Feed it bytes with [`push`](Self::push); it hands the wanted file to your sink.
pub struct ZipStream {
    state: State,
    pending: Vec<u8>,
    inflater: Box<InflateState>,
    crc: crc32fast::Hasher,
    out: Vec<u8>,
    written: u64,
    entries: usize,
}

impl Default for ZipStream {
    fn default() -> Self {
        Self {
            state: State::Header,
            pending: Vec::new(),
            inflater: InflateState::new_boxed(DataFormat::Raw),
            crc: crc32fast::Hasher::new(),
            out: vec![0; OUT],
            written: 0,
            entries: 0,
        }
    }
}

impl ZipStream {
    /// True once the GeoTIFF has been read in full and its checksum matched.
    #[must_use]
    pub fn is_done(&self) -> bool {
        matches!(self.state, State::Done)
    }

    /// Bytes of GeoTIFF handed over so far.
    #[must_use]
    pub fn written(&self) -> u64 {
        self.written
    }

    pub fn push(&mut self, bytes: &[u8], mut sink: impl FnMut(&[u8])) -> Result<(), PatchError> {
        if self.is_done() {
            return Ok(());
        }
        self.pending.extend_from_slice(bytes);
        while self.step(&mut sink)? {}
        Ok(())
    }

    fn consume(&mut self, n: usize) {
        self.pending.drain(..n.min(self.pending.len()));
    }

    /// One state change. `false` when it needs more input or has finished.
    fn step(&mut self, sink: &mut impl FnMut(&[u8])) -> Result<bool, PatchError> {
        match self.state {
            State::Header => self.header(),
            State::Body { wanted } => self.body(wanted, sink),
            State::Descriptor { wanted } => self.descriptor(wanted),
            State::Done => Ok(false),
        }
    }

    fn header(&mut self) -> Result<bool, PatchError> {
        let Some(h) = self.pending.first_chunk::<30>() else { return Ok(false) };
        let [a, b, c, d, _, _, flags, _, method, 0, ..] = *h else {
            return Err(PatchError::BadZip("compression method"));
        };
        if [a, b, c, d] != LOCAL_HEADER {
            return Err(PatchError::BadZip("no GeoTIFF inside"));
        }
        // Only the shape the Agency sends: deflated, sizes after the data, not encrypted.
        if method != 8 || flags & 1 != 0 || flags & 8 == 0 {
            return Err(PatchError::BadZip("unexpected layout"));
        }
        let [.., n0, n1, x0, x1] = *h;
        let name_len = usize::from(u16::from_le_bytes([n0, n1]));
        let total = 30 + name_len + usize::from(u16::from_le_bytes([x0, x1]));
        if self.pending.len() < total {
            return Ok(false);
        }
        let name = self.pending.get(30..30 + name_len).unwrap_or(&[]);
        let wanted = name.len() > 4 && name.to_ascii_lowercase().ends_with(b".tif");
        self.entries += 1;
        if self.entries > MAX_ENTRIES {
            return Err(PatchError::BadZip("too many files"));
        }
        self.consume(total);
        self.inflater = InflateState::new_boxed(DataFormat::Raw);
        self.crc = crc32fast::Hasher::new();
        self.state = State::Body { wanted };
        Ok(true)
    }

    fn body(&mut self, wanted: bool, sink: &mut impl FnMut(&[u8])) -> Result<bool, PatchError> {
        let mut used = 0;
        loop {
            let input = self.pending.get(used..).unwrap_or(&[]);
            let r = inflate(&mut self.inflater, input, &mut self.out, MZFlush::None);
            used += r.bytes_consumed;
            let made = self.out.get(..r.bytes_written).unwrap_or(&[]);
            self.crc.update(made);
            if wanted && !made.is_empty() {
                self.written += made.len() as u64;
                if self.written > MAX_OUTPUT {
                    return Err(PatchError::TooLarge("zip contents"));
                }
                sink(made);
            }
            match r.status {
                Ok(MZStatus::StreamEnd) => {
                    self.consume(used);
                    self.state = State::Descriptor { wanted };
                    return Ok(true);
                }
                Ok(_) if r.bytes_consumed == 0 && r.bytes_written == 0 => break,
                Ok(_) => {}
                Err(MZError::Buf) => break,
                Err(_) => return Err(PatchError::BadCompression("zip entry")),
            }
        }
        self.consume(used);
        Ok(false)
    }

    fn descriptor(&mut self, wanted: bool) -> Result<bool, PatchError> {
        let Some(d) = self.pending.first_chunk::<16>() else { return Ok(false) };
        let signed = d.starts_with(&DESCRIPTOR);
        let crc_bytes = if signed { d.get(4..8) } else { d.get(..4) };
        let stored = crc_bytes.and_then(|b| b.first_chunk::<4>()).map(|b| u32::from_le_bytes(*b));
        if stored != Some(self.crc.clone().finalize()) {
            return Err(PatchError::BadZip("checksum"));
        }
        self.consume(if signed { 16 } else { 12 });
        self.state = if wanted { State::Done } else { State::Header };
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A zip laid out the way the Agency's server writes them.
    fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        for (name, body) in files {
            let packed = miniz_oxide::deflate::compress_to_vec(body, 6);
            out.extend(LOCAL_HEADER);
            out.extend([20, 0, 8, 0, 8, 0, 0, 0, 0, 0]);
            out.extend([0; 12]);
            out.extend((name.len() as u16).to_le_bytes());
            out.extend([0, 0]);
            out.extend(name.as_bytes());
            out.extend(&packed);
            out.extend(DESCRIPTOR);
            out.extend(crc32fast::hash(body).to_le_bytes());
            out.extend((packed.len() as u32).to_le_bytes());
            out.extend((body.len() as u32).to_le_bytes());
        }
        out
    }

    fn body() -> Vec<u8> {
        (0..300_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 27) as u8).collect()
    }

    fn unpack(zip: &[u8], piece: usize) -> Result<(Vec<u8>, bool), PatchError> {
        let (mut s, mut got) = (ZipStream::default(), Vec::new());
        for c in zip.chunks(piece) {
            s.push(c, |b| got.extend_from_slice(b))?;
        }
        Ok((got, s.is_done()))
    }

    #[test]
    fn finds_the_tiff_whatever_the_network_does_to_the_pieces() {
        let body = body();
        let z = zip(&[("A.tfw", b"1.0"), ("A.tif", &body), ("A.tif.xml", b"<x/>")]);
        for piece in [1, 7, 4096, 65_536, usize::MAX] {
            let (got, done) = unpack(&z, piece).unwrap();
            assert!(done && got == body, "piece size {piece}");
        }
    }

    #[test]
    fn a_cut_download_is_not_done() {
        let z = zip(&[("A.tif", &body())]);
        let (_, done) = unpack(&z[..z.len() / 2], 4096).unwrap();
        assert!(!done);
    }

    #[test]
    fn damage_and_nonsense_are_errors() {
        let mut z = zip(&[("A.tif", &body())]);
        let n = z.len();
        z[n - 10] ^= 1;
        assert_eq!(unpack(&z, 4096).err(), Some(PatchError::BadZip("checksum")));
        assert!(unpack(b"<html>You are making too many requests</html>", 4096).is_err());
        let none = [zip(&[("A.tfw", b"1.0")]), b"PK\x01\x02".to_vec(), vec![0; 64]].concat();
        assert_eq!(unpack(&none, 4096).err(), Some(PatchError::BadZip("no GeoTIFF inside")));
    }
}
