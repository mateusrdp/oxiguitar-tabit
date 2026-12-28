// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! The bytes of a TabIt file: little-endian numbers, texts with their
//! length first, zlib streams, and the run-length lists that hold its bars
//! and notes. Every read is checked against what is left, and nothing is
//! allocated on the file's word alone.

use std::io::{Read, Write};

use encoding_rs::WINDOWS_1252;
use flate2::{Compression, read::ZlibDecoder, write::ZlibEncoder};

/// The most a zlib stream may hold. TabIt's largest song (15 tracks of
/// 32000 spaces, no two bytes alike) is 19 MB; anything past this is a file
/// made to exhaust memory.
const MAX_INFLATED: u64 = 32 << 20;

/// Bytes being read.
#[derive(Debug)]
pub(crate) struct Input<'a> {
    left: &'a [u8],
    /// What is being read, for messages: "the notes of track 2".
    what: String,
}

impl<'a> Input<'a> {
    pub(crate) fn new(data: &'a [u8], what: &str) -> Input<'a> {
        Input {
            left: data,
            what: what.to_owned(),
        }
    }

    /// Names what the next reads are about.
    pub(crate) fn about(&mut self, what: impl Into<String>) {
        self.what = what.into();
    }

    pub(crate) fn rest(&self) -> &'a [u8] {
        self.left
    }

    pub(crate) fn bytes(&mut self, n: usize) -> Result<&'a [u8], String> {
        let (taken, left) = self
            .left
            .split_at_checked(n)
            .ok_or_else(|| format!("the file ends in the middle of {}", self.what))?;
        self.left = left;
        Ok(taken)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], String> {
        let mut out = [0; N];
        out.copy_from_slice(self.bytes(N)?);
        Ok(out)
    }

    pub(crate) fn u8(&mut self) -> Result<u8, String> {
        Ok(u8::from_le_bytes(self.array()?))
    }

    pub(crate) fn u16(&mut self) -> Result<u16, String> {
        Ok(u16::from_le_bytes(self.array()?))
    }

    pub(crate) fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    /// A text with its length in one byte (`wide`: in two).
    pub(crate) fn text(&mut self, wide: bool) -> Result<String, String> {
        let len = if wide {
            usize::from(self.u16()?)
        } else {
            usize::from(self.u8()?)
        };
        Ok(decode(self.bytes(len)?))
    }

    /// A list of exactly `len` values, stored as runs. It comes in chunks,
    /// each with its count of byte pairs first; a run is its length and its
    /// value, or a zero, its length in two bytes and its value.
    pub(crate) fn runs(&mut self, len: usize) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        while out.len() < len {
            let pairs = usize::from(self.u16()?);
            let mut chunk = Input::new(self.bytes(pairs * 2)?, &self.what);
            while !chunk.left.is_empty() {
                let n = match chunk.u8()? {
                    0 => usize::from(chunk.u16()?),
                    n => usize::from(n),
                };
                let value = chunk.u8()?;
                if n > len - out.len() {
                    return Err(format!("there is more in {} than fits the song", self.what));
                }
                out.resize(out.len() + n, value);
            }
        }
        Ok(out)
    }
}

/// Appends `values` as [`Input::runs`] reads them, in the form TabIt writes.
pub(crate) fn put_runs(out: &mut Vec<u8>, values: &[u8]) {
    /// Byte pairs in a chunk; the longest run takes two.
    const MAX_PAIRS: usize = u16::MAX as usize - 1;
    let mut chunk: Vec<u8> = Vec::new();
    let mut flush = |chunk: &mut Vec<u8>| {
        let pairs = u16::try_from(chunk.len() / 2).unwrap_or(u16::MAX);
        out.extend_from_slice(&pairs.to_le_bytes());
        out.append(chunk);
    };
    for equal in values.chunk_by(|a, b| a == b) {
        for run in equal.chunks(usize::from(u16::MAX)) {
            if chunk.len() / 2 >= MAX_PAIRS {
                flush(&mut chunk);
            }
            match u8::try_from(run.len()) {
                Ok(n) => chunk.push(n),
                Err(_) => {
                    let n = u16::try_from(run.len()).unwrap_or(u16::MAX);
                    chunk.push(0);
                    chunk.extend_from_slice(&n.to_le_bytes());
                }
            }
            chunk.push(run[0]);
        }
    }
    flush(&mut chunk);
}

/// Appends `text` with its length in two bytes. True if every character
/// could be written and all of them fitted.
pub(crate) fn put_text(out: &mut Vec<u8>, text: &str) -> bool {
    let (mut bytes, mut whole) = encode(text);
    if bytes.len() > usize::from(u16::MAX) {
        bytes.truncate(usize::from(u16::MAX));
        whole = false;
    }
    let len = u16::try_from(bytes.len()).unwrap_or(u16::MAX);
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&bytes);
    whole
}

/// A text in Windows' Western code page, the one TabIt ran with.
pub(crate) fn decode(bytes: &[u8]) -> String {
    WINDOWS_1252
        .decode_without_bom_handling(bytes)
        .0
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\r' | '\n' | '\t'))
        .collect()
}

/// `text` in that code page, "?" for the characters it lacks, and whether
/// it had them all.
pub(crate) fn encode(text: &str) -> (Vec<u8>, bool) {
    let mut whole = true;
    let mut buffer = [0; 4];
    let bytes = text
        .chars()
        .map(|c| {
            let (bytes, _, missing) = WINDOWS_1252.encode(c.encode_utf8(&mut buffer));
            // One character is one byte here, or a longer "&#1234;" and
            // `missing`.
            whole &= !missing;
            if missing { b'?' } else { bytes[0] }
        })
        .collect();
    (bytes, whole)
}

pub(crate) fn inflate(data: &[u8], what: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    ZlibDecoder::new(data)
        .take(MAX_INFLATED + 1)
        .read_to_end(&mut out)
        .map_err(|e| format!("{what} can't be unpacked: {e}"))?;
    if out.len() as u64 > MAX_INFLATED {
        return Err(format!("{what} is larger than any TabIt song"));
    }
    Ok(out)
}

/// `data` as a zlib stream at the best compression, the one TabIt uses.
pub(crate) fn deflate(data: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
    // Writing into memory doesn't fail.
    let _ = encoder.write_all(data);
    encoder.finish().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(values: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        put_runs(&mut out, values);
        let mut input = Input::new(&out, "a list");
        assert_eq!(input.runs(values.len()).unwrap(), values);
        assert!(input.rest().is_empty());
        out
    }

    #[test]
    fn runs_are_written_as_tabit_writes_them() {
        // One pair a run up to 255, then a zero, two bytes and the value.
        assert_eq!(round_trip(&[7]), [1, 0, 1, 7]);
        assert_eq!(round_trip(&[0; 289]), [2, 0, 0, 0x21, 0x01, 0]);
        round_trip(&[1; 70_000]);
        // More runs than a chunk can count.
        let many: Vec<u8> = (0..140_000).map(|i| (i % 2) as u8).collect();
        round_trip(&many);
    }

    #[test]
    fn damaged_runs_are_errors() {
        let read = |data: &[u8], len| Input::new(data, "the notes").runs(len);
        assert_eq!(
            read(&[2, 0, 1, 7], 9).unwrap_err(),
            "the file ends in the middle of the notes"
        );
        assert_eq!(
            read(&[1, 0, 9, 7], 5).unwrap_err(),
            "there is more in the notes than fits the song"
        );
        assert!(read(&[1, 0, 0, 7], 5).is_err(), "a run cut by its chunk");
        assert!(read(&[0, 0], 1).is_err(), "an empty chunk, then the end");
    }

    #[test]
    fn texts_are_windows_1252() {
        let mut out = Vec::new();
        assert!(put_text(&mut out, "Tárrega – “Lágrima”"));
        assert_eq!(out[..4], [19, 0, b'T', 0xe1]);
        assert_eq!(
            Input::new(&out, "a text").text(true).unwrap(),
            "Tárrega – “Lágrima”"
        );
        assert_eq!(encode("Ω4"), (b"?4".to_vec(), false));
        assert_eq!(decode(b"A\0B"), "AB");
    }

    #[test]
    fn zlib_streams() {
        let packed = deflate(b"TabIt TabIt TabIt");
        assert_eq!(packed[..2], [0x78, 0xda], "the header TabIt's own have");
        assert_eq!(inflate(&packed, "it").unwrap(), b"TabIt TabIt TabIt");
        assert!(inflate(&packed[..9], "it").is_err());
        let bomb = deflate(&vec![0; MAX_INFLATED as usize + 1]);
        assert!(inflate(&bomb, "it").is_err());
    }
}
