// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What an image holds at an address, read from its bytes (ATL-88.19, the kernel interface scan's
//! K3d): a C string ([`Strings::c_string`]) and a run of little-endian words ([`Strings::words`]), each only from a
//! segment that is not writable and only within its file bytes, so what is read cannot change at
//! run time. The one reader of an image's strings for the measurement (ATL-88 stage 3, ATL-83).
//!
//! The segment's bytes are borrowed, never copied: a scan reads one string per call site, and an
//! image's read-only segment is megabytes.

use std::borrow::Cow;

use atlas_probe::{Module, Segment};

/// The longest string read, in bytes before its NUL.
pub const STRING_MAX: usize = 256;

/// Why nothing is read at an address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NoString {
    /// The address lies in no segment, or past its file bytes (where a loader zero-fills), or what
    /// is asked runs past them.
    OutsideImage,
    /// The segment is writable: the bytes may change at run time. Or one of the words asked for is
    /// the loader's to write ([`crate::sce::loader_words`]).
    Writable,
    /// The bytes are no string: no NUL within `STRING_MAX + 1` bytes, an empty text, or a byte
    /// outside printable ASCII (0x20..=0x7e); or a word width other than 32 or 64.
    NotAString,
}

/// The reader of one image's strings and words: its module, and the words only the loader knows
/// ([`crate::sce::loader_words`]), found once.
#[derive(Debug, Clone)]
pub struct Strings<'a> {
    module: &'a Module,
    loader_words: Cow<'a, [u64]>,
}

impl<'a> Strings<'a> {
    pub fn new(module: &'a Module) -> Strings<'a> {
        Strings {
            module,
            loader_words: Cow::Owned(crate::sce::loader_words(module)),
        }
    }

    /// The reader of `image`, which keeps the words.
    pub fn of(image: &'a crate::image::Image) -> Strings<'a> {
        Strings {
            module: image.module(),
            loader_words: Cow::Borrowed(image.loader_words()),
        }
    }

    /// The file bytes of the segment `address` lies in, from `address` on, where it is not writable.
    fn bytes_from(&self, address: u64) -> Result<&'a [u8], NoString> {
        let seg: &Segment = self
            .module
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

    /// Whether one of the `len` bytes at `address` is of a word only the loader knows (atl-107.79).
    fn loader_word_in(&self, address: u64, len: usize) -> bool {
        atlas_probe::module::word_in(&self.loader_words, address, len as u64)
    }

    /// The bytes at `address` up to the first NUL, not empty: in the file bytes of one segment that
    /// is not writable, none of them, the NUL included, the loader's to write.
    pub fn nul_terminated(&self, address: u64) -> Result<&'a [u8], NoString> {
        self.ended(address, usize::MAX)
    }

    /// [`Self::nul_terminated`], of at most `most` bytes before the NUL.
    fn ended(&self, address: u64, most: usize) -> Result<&'a [u8], NoString> {
        let bytes = self.bytes_from(address)?;
        let window = &bytes[..bytes.len().min(most.saturating_add(1))];
        let end = window
            .iter()
            .position(|b| *b == 0)
            .filter(|end| *end > 0)
            .ok_or(NoString::NotAString)?;
        // The NUL counts: a text that only a loader's word ends has no end the file says.
        if self.loader_word_in(address, end + 1) {
            return Err(NoString::Writable);
        }
        Ok(&window[..end])
    }

    /// The text at `address`: 1 to [`STRING_MAX`] bytes of printable ASCII (0x20..=0x7e) and then a
    /// NUL, all in the file bytes of one segment that is not writable, none of them the loader's to
    /// write.
    pub fn c_string(&self, address: u64) -> Result<String, NoString> {
        let text = self.ended(address, STRING_MAX)?;
        if !text.iter().all(|b| (0x20..=0x7e).contains(b)) {
            return Err(NoString::NotAString);
        }
        Ok(text.iter().map(|b| char::from(*b)).collect())
    }

    /// `count` little-endian words of `width` bits (32 or 64) at `address`, all in the file bytes of
    /// one segment that is not writable, none of them a word only the loader knows.
    pub fn words(&self, address: u64, count: usize, width: u8) -> Result<Vec<u64>, NoString> {
        let size = match width {
            32 => 4,
            64 => 8,
            _ => return Err(NoString::NotAString),
        };
        let bytes = self.bytes_from(address)?;
        let len = count.checked_mul(size).ok_or(NoString::OutsideImage)?;
        let run = bytes.get(..len).ok_or(NoString::OutsideImage)?;
        if self.loader_word_in(address, len) {
            return Err(NoString::Writable);
        }
        Ok(run
            .chunks_exact(size)
            .map(|w| w.iter().rev().fold(0u64, |v, b| (v << 8) | u64::from(*b)))
            .collect())
    }

    /// Every C string of the segments that are not writable, read by [`Self::c_string`], at each
    /// address where one starts (a segment's first byte, or a byte after a NUL), in address order. A
    /// text inside another (after its first byte) is not listed here.
    pub fn all(&self) -> Vec<(u64, String)> {
        let mut out = Vec::new();
        let mut segments: Vec<&Segment> = self
            .module
            .segments
            .iter()
            .filter(|s| !s.writable)
            .collect();
        segments.sort_by_key(|s| s.vaddr);
        for seg in segments {
            let mut start = 0usize;
            for chunk in seg.data.split_inclusive(|b| *b == 0) {
                let at = seg.vaddr + start as u64;
                start += chunk.len();
                // Most chunks are single NULs: not worth the reader's search of the segments.
                if chunk.len() < 2 {
                    continue;
                }
                if let Ok(text) = self.c_string(at) {
                    out.push((at, text));
                }
            }
        }
        out
    }
}
