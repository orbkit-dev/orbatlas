// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A decrypted image read once, for everything that shows or names its code: its function exports
//! by address, the import behind each PLT entry and GOT slot, and every function start `.eh_frame`
//! lists that it does not export (ps4-abi ABI-74). Carried from ps4-abi's `abi-core/src/listing.rs`
//! (`Image`, `Jump`, and the part of `Naming` an image's symbols need; ATL-5.5). The listing itself,
//! which lays FreeBSD's syscall names and the measurement over the code, is not a fact of the image
//! and is not here.
//!
//! ⚠ Built at run time from the user's files and never written anywhere: nothing of Sony's code
//! enters a repository.

use std::collections::{BTreeMap, BTreeSet};

use atlas_probe::Module;

use crate::callsites::{self, Class};
use crate::sce::{self, Platform, SceImage};

/// An import as the image names it: its NID (or plain name) and library.
pub type Imported = (String, Option<String>);

/// Where following an address leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Jump {
    /// A branch target inside the function shown.
    Local(u64),
    /// An export of the same image, by address, with every NID exported there.
    Export { address: u64, nids: Vec<String> },
    /// An import, through its PLT entry or GOT slot.
    Import {
        nid: String,
        library: Option<String>,
    },
    /// A function start `.eh_frame` lists that the image does not export (ps4-abi ABI-74), labelled
    /// `fn_<address>`, which claims nothing: its end, and how many sites of the image call or jump
    /// to it.
    Function {
        address: u64,
        end: u64,
        callers: usize,
    },
    /// A direct target nothing names.
    Address(u64),
}

/// A decrypted image, read once.
pub struct Image {
    platform: Platform,
    module: Module,
    /// Function exports of every library the image exports, by address.
    exports: BTreeMap<u64, Vec<String>>,
    plt: BTreeMap<u64, Imported>,
    got: BTreeMap<u64, Imported>,
    /// Every function start `.eh_frame` lists that is no export: its end, and how many direct calls
    /// and jumps of the image reach it (ps4-abi ABI-74).
    unexported: BTreeMap<u64, (u64, usize)>,
    /// Every import with the GOT slots and data words its relocations fill (ps4-abi ABI-79).
    imports: Vec<callsites::Import>,
    /// Symbol index → value of every symbol the image defines (ps4-abi ABI-79).
    defined: BTreeMap<usize, u64>,
    /// The words only the loader knows ([`sce::loader_words`]), sorted.
    loader_words: Vec<u64>,
}

impl Image {
    /// The image in `raw`: a plain ELF, or a decrypted SELF read through [`sce::unwrap_self`].
    pub fn read(raw: Vec<u8>) -> Result<Image, String> {
        let elf = sce::unwrap_self(raw)?;
        let sce_image = SceImage::parse(&elf).map_err(|e| e.to_string())?;
        let module = Module::parse_with(&elf, &sce_image.load_spec()).map_err(|e| e.to_string())?;
        let mut exports: BTreeMap<u64, Vec<String>> = BTreeMap::new();
        for e in sce_image.exports.iter().filter(|e| e.is_function) {
            exports.entry(e.address).or_default().push(e.nid.clone());
        }
        for nids in exports.values_mut() {
            nids.sort();
            nids.dedup();
        }
        let (mut plt, mut got) = (BTreeMap::new(), BTreeMap::new());
        let mut unexported = BTreeMap::new();
        let (mut imports, mut defined) = (Vec::new(), BTreeMap::new());
        // An image whose import tables do not read still lists; its calls stay addresses.
        if let Ok(parsed) = callsites::Image::parse(&elf) {
            imports.clone_from(&parsed.imports);
            defined.clone_from(&parsed.defined);
            let entries = parsed.plt_entries();
            for import in &parsed.imports {
                let named = (import.nid.clone(), import.library.clone());
                for slot in import.slots.iter().chain(&import.data) {
                    got.insert(*slot, named.clone());
                    for entry in entries.get(slot).into_iter().flatten() {
                        plt.insert(*entry, named.clone());
                    }
                }
            }
            // An image without `.eh_frame_hdr` lists no function, and its calls stay addresses.
            for (start, end) in parsed.functions() {
                if !exports.contains_key(&start) && !plt.contains_key(&start) {
                    unexported.insert(start, (end, 0));
                }
            }
            let starts: BTreeSet<u64> = unexported.keys().copied().collect();
            if !starts.is_empty() {
                let (_, direct) = parsed.sites_and_direct(&BTreeSet::new(), &starts);
                for d in direct {
                    if matches!(d.class, Class::Call | Class::Tail) {
                        if let Some((_, n)) = unexported.get_mut(&d.target) {
                            *n += 1;
                        }
                    }
                }
            }
        }
        Ok(Image {
            platform: sce_image.platform,
            loader_words: sce::loader_words(&module),
            module,
            exports,
            plt,
            got,
            unexported,
            imports,
            defined,
        })
    }

    /// The loader the image is laid out for.
    pub fn platform(&self) -> Platform {
        self.platform
    }

    pub fn module(&self) -> &Module {
        &self.module
    }

    /// The words only the loader knows ([`sce::loader_words`]), sorted: found once, on reading.
    pub fn loader_words(&self) -> &[u64] {
        &self.loader_words
    }

    /// Function exports by address, each with every NID exported there.
    pub fn exports(&self) -> &BTreeMap<u64, Vec<String>> {
        &self.exports
    }

    /// PLT entry → the import it jumps to.
    pub fn plt(&self) -> &BTreeMap<u64, Imported> {
        &self.plt
    }

    /// GOT slot or data word → the import its relocation fills it with.
    pub fn got(&self) -> &BTreeMap<u64, Imported> {
        &self.got
    }

    /// Every function start `.eh_frame` lists that is no export and no PLT entry.
    pub fn unexported_starts(&self) -> impl Iterator<Item = u64> + '_ {
        self.unexported.keys().copied()
    }

    /// Every import, with the GOT slots and data words its relocations fill.
    pub fn imports(&self) -> &[callsites::Import] {
        &self.imports
    }

    /// Symbol index → value of every symbol the image defines.
    pub fn defined(&self) -> &BTreeMap<usize, u64> {
        &self.defined
    }

    /// The function starting at `address` that the image does not export, as `.eh_frame` bounds it:
    /// its end, and how many direct calls and jumps of the image reach it (ps4-abi ABI-74). `None` for an
    /// export, or an address that is no function start.
    pub fn unexported(&self, address: u64) -> Option<(u64, usize)> {
        self.unexported.get(&address).copied()
    }

    /// The instructions from `address` as atlas-probe's disassembler follows a function, at most
    /// `limit` of them: for a reader above this crate, which may not hold atlas-probe (ATL-5.8).
    pub fn decode(&self, address: u64, limit: usize) -> Result<Vec<iced_x86::Instruction>, String> {
        atlas_probe::disasm::decode(&self.module, address, limit).map_err(|e| e.to_string())
    }

    /// The bytes of the image from `address` to the end of its segment.
    pub fn bytes_from(&self, address: u64) -> Result<Vec<u8>, String> {
        self.module.bytes_from(address).map_err(|e| e.to_string())
    }

    /// The address the image's own export table gives the function `nid`; `None` where it exports
    /// no function by that NID (ps4-abi ABI-136.22: the code of a library nothing measures).
    pub fn export_address(&self, nid: &str) -> Option<u64> {
        self.exports
            .iter()
            .find(|(_, nids)| nids.iter().any(|n| n == nid))
            .map(|(at, _)| *at)
    }
}

/// What the caller knows that names an image's functions: none of it is in the image. The listing
/// adds FreeBSD's syscall names and the arguments' names beside it.
#[derive(Debug, Clone, Default)]
pub struct Naming<'a> {
    /// NID → function name, each already checked against its NID by whoever supplied it.
    pub names: BTreeMap<String, String>,
    /// More of the same, looked in after `names`: a large table held elsewhere.
    pub more_names: Option<&'a BTreeMap<String, String>>,
    /// Address → a person's name for an unexported function start of this image (`labels` in
    /// `names/`, ps4-abi ABI-76), drawn in place of `fn_<address>`. Empty for another image.
    pub labels: BTreeMap<u64, String>,
}

impl Naming<'_> {
    /// An unexported function start, by its label or as `fn_<address>`, which claims nothing.
    pub fn unexported(&self, address: u64) -> String {
        self.labels
            .get(&address)
            .cloned()
            .unwrap_or_else(|| format!("fn_{address:x}"))
    }

    /// The name `nid` is known by, if any.
    pub fn name(&self, nid: &str) -> Option<String> {
        self.names
            .get(nid)
            .or_else(|| self.more_names.and_then(|m| m.get(nid)))
            .cloned()
    }

    /// The name `nid` is known by, else the NID itself.
    pub fn function(&self, nid: &str) -> String {
        self.name(nid).unwrap_or_else(|| nid.to_string())
    }
}
