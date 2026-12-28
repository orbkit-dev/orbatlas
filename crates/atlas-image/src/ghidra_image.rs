// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! An image as the `<binaryimage>` XML Ghidra's console decompiler loads (ps4-abi ABI-79, decision-25), from
//! ps4-abi ABI-73's spike. Every loadable segment lies at its address (load base 0) with the relocations a
//! loader would apply applied; each import gets a synthetic address past the image, with no bytes
//! behind it, written into its GOT slots and data words; exports, PLT entries and unexported function
//! starts are named. Nothing of it is written anywhere by this module: the XML is built from the
//! user's image at run time, for a reading aid, and holds no fact. Carried from ps4-abi's
//! `abi-core/src/ghidra_image.rs` (ATL-5.5); running decomp over it is atlas-decomp's.

use std::collections::{BTreeMap, BTreeSet};

use atlas_probe::module::{Reloc, RelocKind};

use crate::image::{Image, Jump, Naming};

/// The widest read decomp makes a constant of, in bytes.
const FOLDED: usize = 8;

/// The XML, and what a driver needs beside it.
#[derive(Debug, Clone)]
pub struct BinaryImage {
    pub xml: String,
    /// The first import's synthetic address; import `i` of the image lies at `extern_base + 8·i`.
    pub extern_base: u64,
    /// Synthetic address → name of each import only data words refer to. `<symbol>` makes a
    /// function of whatever it names, so these are left to the driver (`map addr`).
    pub data_imports: BTreeMap<u64, String>,
    /// Relocations left unapplied, so the word keeps the file's bytes: a type other than RELATIVE,
    /// 64, GLOB_DAT and JUMP_SLOT, a symbol that is neither defined nor imported, or a word outside
    /// every segment.
    pub unapplied: Vec<Reloc>,
}

/// The first page past every segment and past the up to 512 zero bytes decomp pads a chunk with, so
/// that nothing is mapped at a synthetic address: bytes there would be read through a GOT slot as
/// the import's value (ps4-abi ABI-73).
fn extern_base(image: &Image) -> u64 {
    let end = image
        .module()
        .segments
        .iter()
        .map(|s| s.vaddr.saturating_add(s.memsz))
        .max()
        .unwrap_or(0);
    (end.saturating_add(0xfff) & !0xfff).saturating_add(0x1000)
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

fn push_hex(out: &mut String, bytes: &[u8]) {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    out.reserve(bytes.len() * 2 + bytes.len() / 32 + 2);
    out.push('\n');
    for line in bytes.chunks(32) {
        for b in line {
            out.push(DIGITS[(b >> 4) as usize] as char);
            out.push(DIGITS[(b & 0xf) as usize] as char);
        }
        out.push('\n');
    }
}

/// `image` as Ghidra's XML binary image, every name taken from `naming`: an export by the name of
/// one of its NIDs, an import by its name (else its NID), an unexported function start by its label
/// (else `fn_<address>`). A segment is marked read-only when it is not writable. A NID exported at
/// several addresses names each of them, so a driver loads a function by address.
pub fn binary_image(image: &Image, naming: &Naming) -> BinaryImage {
    let base = extern_base(image);
    let symbols = symbols(image, naming);
    let mut data_imports = BTreeMap::new();

    // Imports: a synthetic address each, the value of every relocation naming it.
    let mut by_symbol: BTreeMap<usize, u64> = BTreeMap::new();
    for (i, import) in image.imports().iter().enumerate() {
        let at = base + 8 * i as u64;
        by_symbol.insert(import.index, at);
        if import.slots.is_empty() && !import.data.is_empty() {
            data_imports.insert(at, naming.function(&import.nid));
        }
    }
    binary_image_with(image, symbols, base, data_imports, &by_symbol)
}

/// Every `<symbol>` [`binary_image`] writes for `image`, by address: the functions decomp knows by
/// name (ps4-abi ABI-80 addresses its commands to them).
pub fn symbols(image: &Image, naming: &Naming) -> BTreeMap<u64, String> {
    let base = extern_base(image);
    let mut symbols: BTreeMap<u64, String> = BTreeMap::new();
    for (i, import) in image.imports().iter().enumerate() {
        if !import.slots.is_empty() {
            symbols.insert(base + 8 * i as u64, naming.function(&import.nid));
        }
    }
    for (entry, (nid, _)) in image.plt() {
        symbols.insert(*entry, naming.function(nid));
    }
    for (at, nids) in image.exports() {
        let name = nids
            .iter()
            .find_map(|n| naming.name(n))
            .or_else(|| nids.first().cloned());
        if let Some(name) = name {
            symbols.insert(*at, name);
        }
    }
    for at in image.unexported_starts() {
        symbols.entry(at).or_insert_with(|| naming.unexported(at));
    }
    symbols
}

/// Where a call of `address` leads in `image`, its imports laid out from `extern_base` as
/// [`BinaryImage::extern_base`] says (ps4-abi ABI-82): an export, an import through its PLT entry or at its
/// synthetic address, or an unexported function start, as [`Jump`] says it. `None`
/// for any other address.
pub fn destination(image: &Image, extern_base: u64, address: u64) -> Option<Jump> {
    if let Some(nids) = image.exports().get(&address) {
        return Some(Jump::Export {
            address,
            nids: nids.clone(),
        });
    }
    if let Some((nid, library)) = image.plt().get(&address) {
        return Some(Jump::Import {
            nid: nid.clone(),
            library: library.clone(),
        });
    }
    if let Some((end, callers)) = image.unexported(address) {
        return Some(Jump::Function {
            address,
            end,
            callers,
        });
    }
    let offset = address.checked_sub(extern_base)?;
    if offset % 8 != 0 {
        return None;
    }
    let import = image.imports().get(usize::try_from(offset / 8).ok()?)?;
    Some(Jump::Import {
        nid: import.nid.clone(),
        library: import.library.clone(),
    })
}

/// The address decomp knows the function `jump` leads to by in `image` ([`destination`] turned
/// around, ps4-abi ABI-136.23): an export's or an unexported start's own, an import's PLT entry, else its
/// synthetic address from [`extern_base`]. `None` for a branch or a bare address.
pub fn address_of(image: &Image, jump: &Jump) -> Option<u64> {
    match jump {
        Jump::Export { address, .. } | Jump::Function { address, .. } => Some(*address),
        Jump::Import { nid, library } => image
            .plt()
            .iter()
            .find(|(_, (n, l))| n == nid && l == library)
            .map(|(at, _)| *at)
            .or_else(|| {
                let i = image
                    .imports()
                    .iter()
                    .position(|m| &m.nid == nid && &m.library == library)?;
                Some(extern_base(image) + 8 * i as u64)
            }),
        Jump::Local(_) | Jump::Address(_) => None,
    }
}

/// Every library `image` imports a function or a datum from, by name.
pub fn imported_libraries(image: &Image) -> BTreeSet<String> {
    image
        .imports()
        .iter()
        .filter_map(|i| i.library.clone())
        .collect()
}

fn binary_image_with(
    image: &Image,
    symbols: BTreeMap<u64, String>,
    base: u64,
    data_imports: BTreeMap<u64, String>,
    by_symbol: &BTreeMap<usize, u64>,
) -> BinaryImage {
    // The segments, zero-filled to their size in memory, relocated at load base 0.
    let mut segments: Vec<(u64, Vec<u8>, bool)> = image
        .module()
        .segments
        .iter()
        .map(|s| {
            let mut data = s.data.clone();
            data.resize(usize::try_from(s.memsz).unwrap_or(data.len()), 0);
            (s.vaddr, data, !s.writable)
        })
        .collect();
    let mut unapplied = Vec::new();
    for r in &image.module().relocations {
        let value = match r.kind {
            RelocKind::Relative { addend } => Some(addend as u64),
            RelocKind::Symbol { symbol, addend } => by_symbol
                .get(&(symbol as usize))
                .or_else(|| image.defined().get(&(symbol as usize)))
                .map(|v| v.wrapping_add(addend as u64)),
            RelocKind::Other { .. } => None,
        };
        let mut written = false;
        if let Some(value) = value {
            for (vaddr, data, _) in segments.iter_mut() {
                let Some(at) = r
                    .offset
                    .checked_sub(*vaddr)
                    .and_then(|a| usize::try_from(a).ok())
                else {
                    continue;
                };
                if let Some(word) = at.checked_add(8).and_then(|end| data.get_mut(at..end)) {
                    word.copy_from_slice(&value.to_le_bytes());
                    written = true;
                }
            }
        }
        if !written {
            unapplied.push(*r);
        }
    }

    let mut xml = String::from("<binaryimage arch=\"x86:LE:64:default:gcc\">\n");
    let mut chunk = |vaddr: u64, data: &[u8], readonly: bool| {
        xml.push_str(&format!(
            "<bytechunk space=\"ram\" offset=\"{vaddr:#x}\" readonly=\"{readonly}\">"
        ));
        push_hex(&mut xml, data);
        xml.push_str("</bytechunk>\n");
    };
    // atl-107.79: decomp takes what a read of a read-only chunk gives for a constant, so a word only
    // the loader knows is in a chunk that is not: the C reads the variable, never the file's bytes.
    // It asks only about the read's first byte, and makes no constant of more than 8 bytes, so the
    // chunk starts 7 bytes before the word: no read that reaches into the word starts earlier.
    for (vaddr, data, readonly) in &segments {
        let mut from = 0;
        for word in image.loader_words().iter().filter(|_| *readonly) {
            let Some(at) = word
                .checked_sub(*vaddr)
                .and_then(|a| usize::try_from(a).ok())
                .filter(|at| *at < data.len())
            else {
                continue;
            };
            let first = at.saturating_sub(FOLDED - 1).max(from);
            let end = at.saturating_add(8).min(data.len());
            if first > from {
                chunk(vaddr + from as u64, &data[from..first], true);
            }
            chunk(vaddr + first as u64, &data[first..end], false);
            from = end;
        }
        if from < data.len() || data.is_empty() {
            chunk(vaddr + from as u64, &data[from..], *readonly);
        }
    }
    for (at, name) in &symbols {
        xml.push_str(&format!(
            "<symbol space=\"ram\" offset=\"{at:#x}\" name=\"{}\"/>\n",
            escape(name)
        ));
    }
    xml.push_str("</binaryimage>\n");
    BinaryImage {
        xml,
        extern_base: base,
        data_imports,
        unapplied,
    }
}
