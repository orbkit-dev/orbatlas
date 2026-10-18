// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What an image holds at an address, read from its bytes (ATL-88.19, the kernel interface scan's
//! K3d): a C string ([`c_string`]) and a run of little-endian words ([`words`]), each only from a
//! segment that is not writable and only within its file bytes, so what is read cannot change at
//! run time. The one reader of an image's strings for the measurement (ATL-88 stage 3, ATL-83).
//!
//! The segment's bytes are borrowed, never copied: a scan reads one string per call site, and an
//! image's read-only segment is megabytes.

use atlas_probe::{Module, Segment};

/// The longest string read, in bytes before its NUL.
pub const STRING_MAX: usize = 256;

/// Why nothing is read at an address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NoString {
    /// The address lies in no segment, or past its file bytes (where a loader zero-fills), or what
    /// is asked runs past them.
    OutsideImage,
    /// The segment is writable: the bytes may change at run time.
    Writable,
    /// The bytes are no string: no NUL within `STRING_MAX + 1` bytes, an empty text, or a byte
    /// outside printable ASCII (0x20..=0x7e); or a word width other than 32 or 64.
    NotAString,
}

/// The file bytes of the segment `address` lies in, from `address` on, where it is not writable.
fn bytes_from(module: &Module, address: u64) -> Result<&[u8], NoString> {
    let seg: &Segment = module
        .segments
        .iter()
        .find(|s| s.contains(address))
        .ok_or(NoString::OutsideImage)?;
    let offset = usize::try_from(address - seg.vaddr).map_err(|_| NoString::OutsideImage)?;
    if offset >= seg.data.len() {
        return Err(NoString::OutsideImage);
    }
    if seg.writable {
        return Err(NoString::Writable);
    }
    Ok(&seg.data[offset..])
}

/// The text at `address`: 1 to [`STRING_MAX`] bytes of printable ASCII (0x20..=0x7e) and then a
/// NUL, all in the file bytes of one segment that is not writable.
pub fn c_string(module: &Module, address: u64) -> Result<String, NoString> {
    let bytes = bytes_from(module, address)?;
    let window = &bytes[..bytes.len().min(STRING_MAX + 1)];
    let end = window
        .iter()
        .position(|b| *b == 0)
        .ok_or(NoString::NotAString)?;
    let text = &window[..end];
    if text.is_empty() || !text.iter().all(|b| (0x20..=0x7e).contains(b)) {
        return Err(NoString::NotAString);
    }
    Ok(text.iter().map(|b| char::from(*b)).collect())
}

/// `count` little-endian words of `width` bits (32 or 64) at `address`, all in the file bytes of
/// one segment that is not writable.
pub fn words(module: &Module, address: u64, count: usize, width: u8) -> Result<Vec<u64>, NoString> {
    let size = match width {
        32 => 4,
        64 => 8,
        _ => return Err(NoString::NotAString),
    };
    let bytes = bytes_from(module, address)?;
    let len = count.checked_mul(size).ok_or(NoString::OutsideImage)?;
    let run = bytes.get(..len).ok_or(NoString::OutsideImage)?;
    Ok(run
        .chunks_exact(size)
        .map(|w| w.iter().rev().fold(0u64, |v, b| (v << 8) | u64::from(*b)))
        .collect())
}

/// Every C string of the segments that are not writable, read as [`c_string`] reads one, at each
/// address where one starts (a segment's first byte, or a byte after a NUL), in address order. A
/// text inside another (after its first byte) is not listed here.
pub fn all(module: &Module) -> Vec<(u64, String)> {
    let mut out = Vec::new();
    let mut segments: Vec<&Segment> = module.segments.iter().filter(|s| !s.writable).collect();
    segments.sort_by_key(|s| s.vaddr);
    for seg in segments {
        let mut start = 0usize;
        for chunk in seg.data.split_inclusive(|b| *b == 0) {
            let at = start;
            start += chunk.len();
            // A chunk with no NUL is the segment's last: no NUL in its file bytes, no string.
            let Some((0, text)) = chunk.split_last().map(|(l, t)| (*l, t)) else {
                continue;
            };
            if !text.is_empty()
                && text.len() <= STRING_MAX
                && text.iter().all(|b| (0x20..=0x7e).contains(b))
            {
                out.push((
                    seg.vaddr + at as u64,
                    text.iter().map(|b| char::from(*b)).collect(),
                ));
            }
        }
    }
    out
}
