// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-59.5 (docs/ui/differences.md B5): the names an image's strings give its unnamed exports.
//! Every string of the image as it is loaded is tried ([`atlas_choices::name_strings`]), and one
//! whose NID is an export's is that export's name, at the address it lies. The symbol string tables
//! are left out: they name the exports by their symbols, which on a console's module are their NIDs,
//! not strings of the code (a module built for a test names them plainly there).
//!
//! ⚠ Read from the user's store and never written anywhere: only the names found are kept.

use std::collections::BTreeMap;

use atlas_choices::name_strings::names_from_strings;
use atlas_image::image::Image;

/// A name found for an export among its image's strings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub name: String,
    /// The address of the string's first byte, in the image as it is loaded.
    pub at: u64,
}

/// The names `elf`'s loaded segments hold, outside its symbol string tables, for the NIDs of
/// `unnamed`, by NID: each name at its lowest address.
pub fn names(elf: &[u8], unnamed: &[&str]) -> Result<BTreeMap<String, Found>, String> {
    let image = Image::read(elf.to_vec())?;
    let tables = string_tables(elf);
    let mut segments: Vec<_> = image.module().segments.iter().collect();
    segments.sort_by_key(|s| s.vaddr);
    let mut out: BTreeMap<String, Found> = BTreeMap::new();
    for s in segments {
        let mut bytes = s.data.clone();
        let end = s.vaddr + bytes.len() as u64;
        for &(from, to) in &tables {
            let (a, b) = (from.max(s.vaddr), to.min(end));
            if a < b {
                bytes[(a - s.vaddr) as usize..(b - s.vaddr) as usize].fill(0);
            }
        }
        for n in names_from_strings(&bytes, unnamed) {
            out.entry(n.nid).or_insert(Found {
                name: n.name,
                at: s.vaddr + n.offset as u64,
            });
        }
    }
    Ok(out)
}

const SHT_STRTAB: u32 = 3;
const SHF_ALLOC: u64 = 2;

/// The addresses `[from, to)` of every string table loaded with `elf` that its section headers
/// name; none where it has no section headers, as a console's module has none.
fn string_tables(elf: &[u8]) -> Vec<(u64, u64)> {
    let u16_at = |at: usize| {
        elf.get(at..at + 2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
    };
    let u32_at = |at: usize| {
        elf.get(at..at + 4)
            .map(|b| u32::from_le_bytes(b.try_into().expect("4 bytes")))
    };
    let u64_at = |at: usize| {
        elf.get(at..at + 8)
            .map(|b| u64::from_le_bytes(b.try_into().expect("8 bytes")))
    };
    let (Some(shoff), Some(entsize), Some(count)) = (u64_at(0x28), u16_at(0x3a), u16_at(0x3c))
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for i in 0..usize::from(count) {
        let at = shoff as usize + i * usize::from(entsize);
        if let (Some(SHT_STRTAB), Some(flags), Some(addr), Some(size)) = (
            u32_at(at + 4),
            u64_at(at + 8),
            u64_at(at + 0x10),
            u64_at(at + 0x20),
        ) {
            if flags & SHF_ALLOC != 0 {
                out.push((addr, addr + size));
            }
        }
    }
    out
}
