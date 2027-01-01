// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What the code reaches through a function's arguments (atl-107.87), read and never run: the
//! `reach` kind. [`value`] is what is known of a register, [`walk`] the reading of a function and
//! of those it calls, [`copy`] which of its moves copy one object,
//! [`ceiling`] how many registers an import takes, [`file`] a library's file. The
//! `reach` digest group (build.rs).

pub mod ceiling;
pub mod copy;
pub mod file;
pub mod value;
pub mod walk;

use std::collections::BTreeMap;

use atlas_image::image::{Image, Imported};

pub use ceiling::Ceilings;
pub use value::{Base, Steps, Value};
pub use walk::{GivenOut, Known, Reader, State, Summary, Target};

/// An image's code as the reading takes it: its functions' extents and bytes, and what its import
/// tables name.
#[derive(Debug, Clone, Default)]
pub struct Code {
    /// Each run of bytes from a function's start to its segment's end, by the start.
    bytes: BTreeMap<u64, Vec<u8>>,
    /// Each function's end by its start, none of them a PLT entry.
    ends: BTreeMap<u64, u64>,
    /// PLT entry, and GOT slot or data word, by the import it is.
    plt: BTreeMap<u64, Imported>,
    got: BTreeMap<u64, Imported>,
    /// How many registers the imports take.
    ceilings: Ceilings,
    /// The image's bytes that nothing writes, by the start of each run of them.
    constants: BTreeMap<u64, Vec<u8>>,
}

impl Code {
    /// The same code, its imports held to `ceilings`.
    pub fn held_to(self, ceilings: Ceilings) -> Code {
        Code { ceilings, ..self }
    }

    /// The code of `image`, whose `.eh_frame` lists the extents `functions`.
    pub fn of(image: &Image, functions: &[(u64, u64)]) -> Result<Code, String> {
        let mut code = Code {
            plt: image.plt().clone(),
            got: image.got().clone(),
            constants: constants(image),
            ..Code::default()
        };
        let mut functions = functions.to_vec();
        functions.sort_unstable();
        for (start, end) in functions {
            if end <= start || code.plt.contains_key(&start) {
                continue;
            }
            if code.held(start).is_none() {
                code.bytes.insert(start, image.bytes_from(start)?);
            }
            code.ends.insert(start, end);
        }
        Ok(code)
    }

    /// The code of functions given one by one, `(start, bytes)`, with what the import tables name.
    pub fn given(
        functions: impl IntoIterator<Item = (u64, Vec<u8>)>,
        plt: BTreeMap<u64, Imported>,
        got: BTreeMap<u64, Imported>,
    ) -> Code {
        let bytes: BTreeMap<u64, Vec<u8>> = functions.into_iter().collect();
        let ends = bytes.iter().map(|(s, b)| (*s, s + b.len() as u64));
        Code {
            ends: ends.collect(),
            bytes,
            plt,
            got,
            ceilings: Ceilings::default(),
            constants: BTreeMap::new(),
        }
    }

    /// The same code, with `bytes` that nothing writes at `at`.
    pub fn with_constant(mut self, at: u64, bytes: Vec<u8>) -> Code {
        self.constants.insert(at, bytes);
        self
    }

    /// The `length` bytes at `at`, where nothing writes them.
    fn constant(&self, at: u64, length: usize) -> Option<&[u8]> {
        let (from, bytes) = self.constants.range(..=at).next_back()?;
        let start = usize::try_from(at - from).ok()?;
        bytes.get(start..start.checked_add(length)?)
    }

    /// The bytes held from `at` on.
    fn held(&self, at: u64) -> Option<&[u8]> {
        let (from, bytes) = self.bytes.range(..=at).next_back()?;
        bytes
            .get(usize::try_from(at - from).ok()?..)
            .filter(|b| !b.is_empty())
    }

    /// The bytes of the function at `start`; none where there is none.
    fn bytes(&self, start: u64) -> &[u8] {
        let length = self.ends.get(&start).map_or(0, |end| end - start);
        let held = self.held(start).unwrap_or_default();
        &held[..held
            .len()
            .min(usize::try_from(length).unwrap_or(usize::MAX))]
    }

    pub fn is_function(&self, start: u64) -> bool {
        self.ends.contains_key(&start)
    }
}

/// The file bytes of the segments that are not writable, but for the words a relocation fills.
fn constants(image: &Image) -> BTreeMap<u64, Vec<u8>> {
    let filled = image.module().relocations.iter().map(|r| r.offset);
    let mut words: Vec<u64> = filled.collect();
    words.sort_unstable();
    let mut out = BTreeMap::new();
    for segment in image.module().segments.iter().filter(|s| !s.writable) {
        let end = segment.vaddr + segment.data.len() as u64;
        let mut from = segment.vaddr;
        let words = words.iter().copied();
        let inside = words.filter(|w| w.saturating_add(8) > segment.vaddr && *w < end);
        let at = |a: u64| usize::try_from(a - segment.vaddr).unwrap_or(usize::MAX);
        for word in inside.chain([end]) {
            if from < word {
                out.insert(from, segment.data[at(from)..at(word.min(end))].to_vec());
            }
            from = from.max(word.saturating_add(8).min(end));
        }
    }
    out
}
