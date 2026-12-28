// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! atl-107.80: a function that ends in a jump to an import, shown as a call of the import and a
//! return.
//!
//! Such a jump leads to an import's stub, `jmp [slot]`, or is one itself. decomp follows it: the slot
//! holds the import's synthetic address, past the image ([`atlas_image::ghidra_image`]), and the jump
//! has that one target. decomp takes a jump with one target for a call only where the target is more
//! than 0xffff bytes from the jump (`JumpTable::sanityCheck`, "Likely thunk"). In an image of less than
//! about 64 KiB it is nearer: decomp reads on there, finds no bytes, and refuses the function. So
//! whether a function had a C was a matter of the size of its image. Only where the slot is in a
//! segment the loader leaves read-only, as on PS4: on PS5 the slots are writable, decomp gives them no
//! value, and it reads the jump as a call through the slot, `(*pcRam…)(…)`, near or far.
//!
//! In the bytes decomp is given, and nowhere else, each `jmp [slot]` decomp would follow is `call
//! <stub>; ret`, the same six bytes long. The call is of the import's first stub, the one symbol of the
//! import's name that decomp gives its prototype to, so it reads as any other call of it. No reading
//! decomp gave before goes through a jump rewritten here: it was refused there.

use std::collections::BTreeMap;

use atlas_image::image::Image;

/// How far a jump's one target is from it for decomp to take it for a call, less one.
const NEAR: u64 = 0xffff;
/// The length of the call written over the jump, after which the return is.
const CALL: u64 = 5;

/// The jumps to imports of one image that decomp would follow, each with the stub it is a call of.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TailImports {
    calls: BTreeMap<u64, u64>,
}

impl TailImports {
    /// Those of `image`, its imports laid out from `extern_base`
    /// ([`atlas_image::ghidra_image::BinaryImage::extern_base`]).
    pub fn of(image: &Image, extern_base: u64) -> TailImports {
        let mut stubs: BTreeMap<_, u64> = BTreeMap::new();
        for (entry, import) in image.plt() {
            stubs.entry(import).or_insert(*entry);
        }
        let segments = &image.module().segments;
        // decomp gives a writable word no value: a jump through one it reads itself, as a call
        // through a variable.
        let constant = |word: &u64| {
            let mut holds = segments
                .iter()
                .filter(|s| word.wrapping_sub(s.vaddr) < s.memsz);
            holds.next().is_some_and(|s| !s.writable)
        };
        let mut words: BTreeMap<u64, u64> = BTreeMap::new();
        for (at, import) in (extern_base..).step_by(8).zip(image.imports()) {
            let held = import.slots.iter().chain(&import.data);
            words.extend(held.filter(|w| constant(w)).map(|w| (*w, at)));
        }
        let mut calls = BTreeMap::new();
        for s in segments.iter().filter(|s| !s.writable) {
            // No code before is as near to the first import.
            let from = extern_base.saturating_sub(NEAR).saturating_sub(s.vaddr);
            let code = usize::try_from(from)
                .ok()
                .and_then(|from| s.data.get(from..));
            for (i, code) in code.unwrap_or_default().windows(6).enumerate() {
                let &[0xff, 0x25, a, b, c, d] = code else {
                    continue;
                };
                let at = s.vaddr + from + i as u64;
                let word = (at + 6).wrapping_add_signed(i32::from_le_bytes([a, b, c, d]).into());
                let Some(import) = words.get(&word).filter(|to| to.abs_diff(at) <= NEAR) else {
                    continue;
                };
                let stub = image.got().get(&word).and_then(|import| stubs.get(import));
                calls.insert(at, *stub.unwrap_or(import));
            }
        }
        TailImports { calls }
    }

    /// Each jump by its address, and the address it is a call of.
    pub fn calls(&self) -> &BTreeMap<u64, u64> {
        &self.calls
    }

    /// Whether a function whose instructions decomp read at `ops` goes through one of them.
    pub(crate) fn read_in<'a>(&self, ops: impl IntoIterator<Item = &'a u64>) -> bool {
        ops.into_iter().any(|at| self.calls.contains_key(at))
    }

    /// `xml`, an image as [`atlas_image::ghidra_image`] writes it, with each jump as a call.
    pub(crate) fn written(&self, xml: &str) -> String {
        let mut bytes: BTreeMap<u64, u8> = BTreeMap::new();
        for (at, stub) in &self.calls {
            // Both are in the 64 KiB before the imports.
            let to = stub.wrapping_sub(at + CALL) as u32;
            let call = [0xe8].into_iter().chain(to.to_le_bytes()).chain([0xc3]);
            bytes.extend((*at..).zip(call));
        }
        if bytes.is_empty() {
            return xml.to_string();
        }
        let mut out = String::with_capacity(xml.len());
        let mut next = None;
        for line in xml.split_inclusive('\n') {
            let digits = line.trim_end();
            if let Some(chunk) = line.strip_prefix("<bytechunk ") {
                next = chunk
                    .split_once("offset=\"0x")
                    .and_then(|(_, rest)| u64::from_str_radix(rest.split_once('"')?.0, 16).ok());
            } else if line.starts_with('<') {
                next = None;
            } else if let Some(at) = next {
                let end = at + digits.len() as u64 / 2;
                next = Some(end);
                let mut line = line.to_string();
                for (a, byte) in bytes.range(at..end) {
                    let i = (a - at) as usize * 2;
                    line.replace_range(i..i + 2, &format!("{byte:02x}"));
                }
                out.push_str(&line);
                continue;
            }
            out.push_str(line);
        }
        out
    }

    /// The address in the image of the instruction decomp read at `address`: the jump, for the return
    /// written after its call.
    pub(crate) fn instruction(&self, address: u64) -> u64 {
        match address.checked_sub(CALL) {
            Some(jump) if self.calls.contains_key(&jump) => jump,
            _ => address,
        }
    }
}
