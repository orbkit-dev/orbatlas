// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-79, decision-25: an image written as Ghidra's XML binary image, and read by the pinned
//! decompiler (ps4-abi's tests/ghidra_image.rs, ATL-5.5). Nothing here checks what Ghidra infers:
//! the tests prove that decomp reads every export of tiny.c without an error, and that the
//! relocations and names written are the ones it reads. ⚠ A missing decomp is a failure, never a
//! skip. The check on the console's libkernel (loaded in under 2 s) reads the store: tests/store.rs
//! (ATL-5.11).

mod support;

use std::sync::OnceLock;

use support::ghidra::{chunks, decompile_all, exports, ghidra, scratch, word, write};

use atlas_image::ghidra_image::{address_of, binary_image, destination, symbols};
use atlas_image::image::{Image, Jump, Naming};
use atlas_image::sce::{nid, SceImage};
use atlas_probe::RelocKind;

/// tiny.c's module, built with `.eh_frame_hdr` so that its hidden functions' starts are listed.
fn tiny() -> &'static Vec<u8> {
    static RAW: OnceLock<Vec<u8>> = OnceLock::new();
    RAW.get_or_init(|| {
        let dir = scratch("tiny");
        let flags = ["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"];
        let module = atlas_testkit::sce::build(&dir, &flags).unwrap_or_else(|e| panic!("{e}"));
        let raw = std::fs::read(module).expect("tiny.oelf");
        let _ = std::fs::remove_dir_all(&dir);
        raw
    })
}

/// tiny.c's export names by NID, as ps4libdoc's table would give them.
fn naming() -> Naming<'static> {
    Naming {
        names: atlas_testkit::sce::EXPORTS
            .iter()
            .map(|n| (nid(n), n.to_string()))
            .collect(),
        ..Default::default()
    }
}

/// The 24-byte `Elf64_Rela` entry of `raw` patching `offset` for symbol `symbol`, made
/// `R_X86_64_NONE`: the relocation is then one no loader applies.
fn strip_relocation(raw: &[u8], offset: u64, symbol: u32) -> Vec<u8> {
    let mut out = raw.to_vec();
    let hits: Vec<usize> = (0..raw.len().saturating_sub(24))
        .filter(|&i| {
            raw[i..i + 8] == offset.to_le_bytes()
                && raw[i + 12..i + 16] == symbol.to_le_bytes()
                && matches!(
                    u32::from_le_bytes(raw[i + 8..i + 12].try_into().expect("4 bytes")),
                    1 | 6 | 7
                )
        })
        .collect();
    assert_eq!(1, hits.len(), "one relocation entry for {offset:#x}");
    out[hits[0] + 8..hits[0] + 12].copy_from_slice(&0u32.to_le_bytes());
    out
}

/// Criterion 1: every export of tiny.c decompiles, with its import calls named and the data import
/// read through its relocated GOT word. The controls: the same GOT word with its relocation left
/// unapplied reads something else, and a name the XML lacks fails the check.
#[test]
fn every_export_of_tiny_decompiles_and_an_unapplied_relocation_changes_the_output() {
    let g = ghidra();
    let dir = scratch("every");
    let naming = naming();
    let image = Image::read(tiny().clone()).expect("tiny's image");
    let written = binary_image(&image, &naming);
    assert!(
        written.unapplied.is_empty(),
        "every relocation of tiny is applied: {:?}",
        written.unapplied
    );
    // No byte lies at a synthetic address, nor in the zeros decomp pads a chunk with (ps4-abi ABI-73).
    for (start, bytes) in chunks(&written.xml) {
        assert!(start + bytes.len() as u64 + 512 <= written.extern_base);
    }
    let xml = write(&dir, "tiny.xml", &written);
    // gTinyExternal is only read, so it is left to the driver to name.
    let (&external, name) = written
        .data_imports
        .iter()
        .next()
        .expect("tiny imports gTinyExternal as data");
    assert_eq!("gTinyExternal", name);
    let prelude = format!("option readonly on\nmap addr r{external:#x} int4 gTinyExternal\n");
    let names = exports(tiny(), &naming);
    assert_eq!(atlas_testkit::sce::EXPORTS.len(), names.len(), "{names:?}");
    let c = decompile_all(&g, &xml, &prelude, &names).unwrap_or_else(|e| panic!("{e}"));
    let reads = &c["fnReadsExternal"];
    assert!(reads.contains("return gTinyExternal;"), "{reads}");
    // Imports by their names, through the PLT: tiny's keep their plain names.
    assert!(
        c["sceTinyLogs"].contains("sceTinyLog("),
        "{}",
        c["sceTinyLogs"]
    );
    assert!(
        c["fnThreeArgs"].contains("sceTinyHelper("),
        "{}",
        c["fnThreeArgs"]
    );
    // Exports calling exports, by name.
    assert!(
        c["sceTinyPassesSecond"].contains("sceTinyTakesPath("),
        "{}",
        c["sceTinyPassesSecond"]
    );
    let wrapper = &c["sceTinyErrnoWrapper"];
    assert!(wrapper.contains("fn_"), "{wrapper}");

    // The control: gTinyExternal's GOT word with its relocation unapplied.
    let got = image
        .module()
        .relocations
        .iter()
        .find_map(|r| match r.kind {
            RelocKind::Symbol { symbol, .. } => {
                let word = r.offset;
                let raw = strip_relocation(tiny(), word, symbol);
                let stripped = Image::read(raw).ok()?;
                let w = binary_image(&stripped, &naming);
                w.data_imports.is_empty().then_some((w, word))
            }
            _ => None,
        });
    let (stripped, word) = got.expect("a relocation whose loss drops gTinyExternal");
    assert_eq!(
        vec![word],
        stripped
            .unapplied
            .iter()
            .map(|r| r.offset)
            .collect::<Vec<_>>()
    );
    let xml = write(&dir, "stripped.xml", &stripped);
    let c = decompile_all(&g, &xml, &prelude, &names).unwrap_or_else(|e| panic!("{e}"));
    let unrelocated = &c["fnReadsExternal"];
    assert_ne!(reads, unrelocated);
    assert!(!unrelocated.contains("gTinyExternal"), "{unrelocated}");

    // The control on the check itself: a name the XML does not hold is an error.
    let mut missing = names.clone();
    missing.push("sceTinyNotThere".into());
    let why = decompile_all(&g, &write(&dir, "again.xml", &written), "", &missing)
        .expect_err("an unknown function fails the check");
    assert!(why.contains("sceTinyNotThere"), "{why}");
    let _ = std::fs::remove_dir_all(dir);
}

/// ps4-abi ABI-76's labels name the unexported starts; the control is the unlabelled image above, where the
/// same calls print `fn_<address>`.
#[test]
fn labels_name_the_unexported_starts() {
    let g = ghidra();
    let dir = scratch("labels");
    let image = Image::read(tiny().clone()).expect("tiny's image");
    let starts: Vec<u64> = (0..0x4000)
        .filter(|a| image.unexported(*a).is_some())
        .collect();
    assert!(!starts.is_empty(), "tiny lists unexported starts");
    let mut naming = naming();
    naming.labels = starts
        .iter()
        .map(|a| (*a, format!("tiny_label_{a:x}")))
        .collect();
    let written = binary_image(&image, &naming);
    for a in &starts {
        assert!(written.xml.contains(&format!("name=\"tiny_label_{a:x}\"")));
        assert!(!written.xml.contains(&format!("name=\"fn_{a:x}\"")));
    }
    let xml = write(&dir, "labelled.xml", &written);
    let names = vec!["sceTinyErrnoWrapper".to_string()];
    let c = decompile_all(&g, &xml, "", &names).unwrap_or_else(|e| panic!("{e}"));
    let wrapper = &c["sceTinyErrnoWrapper"];
    assert_eq!(2, wrapper.matches("tiny_label_").count(), "{wrapper}");
    assert!(!wrapper.contains("fn_"), "{wrapper}");

    let bare = binary_image(&image, &self::naming());
    let xml = write(&dir, "bare.xml", &bare);
    let c = decompile_all(&g, &xml, "", &names).unwrap_or_else(|e| panic!("{e}"));
    assert!(!c["sceTinyErrnoWrapper"].contains("tiny_label_"));
    let _ = std::fs::remove_dir_all(dir);
}

/// The first entry of `raw` that relocates `offset` for `symbol`, rewritten as `R_X86_64_RELATIVE`
/// with `addend`: a relocation planted where tiny has none of that type.
fn plant_relative(raw: &[u8], offset: u64, symbol: u32, addend: u64) -> Vec<u8> {
    let at = (0..raw.len().saturating_sub(24))
        .find(|&i| {
            raw[i..i + 8] == offset.to_le_bytes() && raw[i + 12..i + 16] == symbol.to_le_bytes()
        })
        .expect("the relocation entry");
    let mut out = raw.to_vec();
    out[at + 8..at + 16].copy_from_slice(&8u64.to_le_bytes());
    out[at + 16..at + 24].copy_from_slice(&addend.to_le_bytes());
    out
}

/// A RELATIVE word is written as its addend, at load base 0. tiny.c has none, so one is planted in
/// place of the GLOB_DAT of gTinyExternal, pointing at sceTinyTakesPath. The control: the file's
/// bytes at the word, which only applying it changes, differ.
#[test]
fn a_relative_relocation_is_written_as_its_addend() {
    let image = Image::read(tiny().clone()).expect("tiny's image");
    let written = binary_image(&image, &naming());
    let read = chunks(&written.xml);
    let (offset, symbol) = image
        .module()
        .relocations
        .iter()
        .find_map(|r| match r.kind {
            RelocKind::Symbol { symbol, .. } => word(&read, r.offset)
                .filter(|w| written.data_imports.contains_key(w))
                .map(|_| (r.offset, symbol)),
            _ => None,
        })
        .expect("gTinyExternal's GOT word");
    let target = SceImage::parse(tiny())
        .expect("an SCE image")
        .exports
        .iter()
        .find(|e| e.nid == nid("sceTinyTakesPath"))
        .expect("sceTinyTakesPath")
        .address;
    let planted = Image::read(plant_relative(tiny(), offset, symbol, target)).expect("the image");
    assert!(matches!(
        planted
            .module()
            .relocations
            .iter()
            .find(|r| r.offset == offset)
            .map(|r| r.kind),
        Some(RelocKind::Relative { .. })
    ));
    let written = binary_image(&planted, &naming());
    assert!(written.unapplied.is_empty(), "{:?}", written.unapplied);
    assert_eq!(Some(target), word(&chunks(&written.xml), offset));
    let file = planted.module().bytes_from(offset).expect("mapped");
    assert_ne!(
        target,
        u64::from_le_bytes(file[..8].try_into().expect("8 bytes"))
    );
}

/// ps4-abi ABI-80, ABI-82, ABI-136.23: every `<symbol>` the XML names is where [`destination`] leads to
/// something, and [`address_of`] turns the destination back into the address decomp knows it by.
/// The controls: an address between two synthetic imports, and one inside a function, lead
/// nowhere; a branch or a bare address has no function address.
#[test]
fn destination_and_address_of_turn_each_other_around() {
    let image = Image::read(tiny().clone()).expect("tiny's image");
    let naming = naming();
    let written = binary_image(&image, &naming);
    let base = written.extern_base;
    let named = symbols(&image, &naming);
    assert!(!named.is_empty());
    for (&at, name) in &named {
        assert!(written
            .xml
            .contains(&format!("offset=\"{at:#x}\" name=\"{name}\"")));
        let jump = destination(&image, base, at).unwrap_or_else(|| panic!("{name} at {at:#x}"));
        let back = address_of(&image, &jump).expect("an address");
        match &jump {
            Jump::Export { nids, .. } => {
                assert_eq!(back, at);
                assert!(nids.iter().any(|n| naming.function(n) == *name), "{name}");
            }
            Jump::Function { address, .. } => {
                assert_eq!((back, *address), (at, at));
                assert_eq!(*name, format!("fn_{at:x}"));
            }
            // An import is known by its PLT entry where it has one, else by its synthetic address.
            Jump::Import { nid, .. } => {
                assert_eq!(naming.function(nid), *name);
                match image.plt().iter().find(|(_, (n, _))| n == nid) {
                    Some((entry, _)) => assert_eq!(back, *entry),
                    None => assert_eq!(back, at),
                }
            }
            other => panic!("{other:?}"),
        }
    }
    // Each synthetic import address leads to that import.
    for (i, import) in image.imports().iter().enumerate() {
        assert_eq!(
            destination(&image, base, base + 8 * i as u64),
            Some(Jump::Import {
                nid: import.nid.clone(),
                library: import.library.clone()
            })
        );
    }
    assert_eq!(destination(&image, base, base + 4), None);
    let takes = image
        .export_address(&nid("sceTinyTakesPath"))
        .expect("exported");
    assert_eq!(destination(&image, base, takes + 1), None);
    assert_eq!(address_of(&image, &Jump::Local(takes)), None);
    assert_eq!(address_of(&image, &Jump::Address(takes)), None);
}

/// The libraries an image imports from, by name: tiny's imports name none (they are plain names),
/// the caller's name libSceTiny.
#[test]
fn imported_libraries_are_the_ones_the_imports_name() {
    use atlas_image::ghidra_image::imported_libraries;
    let dir = scratch("caller");
    let path = atlas_testkit::sce::build_caller(&dir).unwrap_or_else(|e| panic!("{e}"));
    let caller = Image::read(std::fs::read(path).expect("the caller")).expect("its image");
    let _ = std::fs::remove_dir_all(dir);
    assert_eq!(
        imported_libraries(&caller),
        ["libSceTiny".to_string()].into()
    );
    let tiny = Image::read(tiny().clone()).expect("tiny's image");
    assert!(imported_libraries(&tiny).is_empty());
}

/// atl-107.79: the C of a function that reads a word only the loader knows (`R_X86_64_DTPMOD64`),
/// in a segment that is not writable, reads the variable at that address and returns no value the
/// file has there. The control: the same word whose relocation is `R_X86_64_NONE`, in a read-only
/// chunk, whose bytes decomp takes for the constant they are. Every other byte of the XML is the
/// same.
#[test]
fn the_c_does_not_take_a_word_only_the_loader_knows_for_a_constant() {
    let g = ghidra();
    let dir = scratch("loader-word");
    let naming = naming();
    let image = Image::read(tiny().clone()).expect("tiny's image");
    let read = chunks(&binary_image(&image, &naming).xml);
    let external = binary_image(&image, &naming).data_imports;
    let (offset, symbol) = image
        .module()
        .relocations
        .iter()
        .find_map(|r| match r.kind {
            RelocKind::Symbol { symbol, .. } => word(&read, r.offset)
                .filter(|w| external.contains_key(w))
                .map(|_| (r.offset, symbol)),
            _ => None,
        })
        .expect("gTinyExternal's GOT word");
    let none = strip_relocation(tiny(), offset, symbol);
    // The same entry, of type 16 in place of NONE.
    let at = (0..none.len() - 24)
        .find(|&i| {
            none[i..i + 8] == offset.to_le_bytes()
                && none[i + 8..i + 12] == [0; 4]
                && none[i + 12..i + 16] == symbol.to_le_bytes()
        })
        .expect("the entry");
    let mut planted = none.clone();
    planted[at + 8] = 16;

    let names = vec!["fnReadsExternal".to_string()];
    let c = |raw: &[u8], file: &str| {
        // The segment as a PS4 image's relocated words lie in, not writable.
        let image = Image::read(read_only(raw, offset)).expect("the image");
        let written = binary_image(&image, &naming);
        let xml = write(&dir, file, &written);
        let c = decompile_all(&g, &xml, "option readonly on\n", &names);
        (
            written.xml,
            c.unwrap_or_else(|e| panic!("{e}"))["fnReadsExternal"].clone(),
        )
    };
    let (loader, reads) = c(&planted, "loader.xml");
    let (constant, folded) = c(&none, "none.xml");
    let ram = format!("{offset:016x}");
    assert!(reads.contains(&ram), "{reads}");
    assert!(!folded.contains(&ram), "{folded}");
    let own = format!("offset=\"{:#x}\" readonly=\"false\"", offset - 7);
    assert!(loader.contains(&own) && !constant.contains(&own));
    let bytes = |xml: &str| -> Vec<u8> { chunks(xml).into_iter().flat_map(|(_, b)| b).collect() };
    assert_eq!(bytes(&loader), bytes(&constant));
    let _ = std::fs::remove_dir_all(dir);
}

/// `raw` with the segment holding `address` marked not writable.
fn read_only(raw: &[u8], address: u64) -> Vec<u8> {
    let mut out = raw.to_vec();
    let u64_at = |at: usize| u64::from_le_bytes(raw[at..at + 8].try_into().expect("8 bytes"));
    let (phoff, count) = (u64_at(0x20) as usize, usize::from(raw[0x38]));
    let mut held = 0;
    for i in 0..count {
        let at = phoff + i * 56;
        let kind = u32::from_le_bytes(raw[at..at + 4].try_into().expect("4 bytes"));
        let (vaddr, memsz) = (u64_at(at + 16), u64_at(at + 40));
        if [1, 0x6100_0010].contains(&kind) && (vaddr..vaddr + memsz).contains(&address) {
            out[at + 4] &= !2;
            held += 1;
        }
    }
    assert_eq!(1, held, "one segment holds {address:#x}");
    out
}

/// Where the file holds the byte at `address` of `raw`.
fn file_at(raw: &[u8], address: u64) -> usize {
    let u64_at = |at: usize| u64::from_le_bytes(raw[at..at + 8].try_into().expect("8 bytes"));
    (0..usize::from(raw[0x38]))
        .map(|i| u64_at(0x20) as usize + i * 56)
        .filter(|&p| matches!(raw[p..p + 4], [1, 0, 0, 0] | [0x10, 0, 0, 0x61]))
        .map(|p| (u64_at(p + 8), u64_at(p + 16), u64_at(p + 32)))
        .find(|(_, vaddr, size)| (*vaddr..vaddr + size).contains(&address))
        .map(|(offset, vaddr, _)| (offset + address - vaddr) as usize)
        .expect("in the file")
}

/// atl-107.79: the C makes no constant of a read that overlaps the word anywhere, one that starts
/// before it too: an 8-byte read of each of the 7 bytes before, and a 16-byte one that ends in or
/// past the word, give the same C whatever the file has at the word. The control: with the
/// relocation of type NONE each 8-byte read's C changes with those bytes.
#[test]
fn the_c_makes_no_constant_of_a_read_that_starts_before_the_word() {
    let g = ghidra();
    let dir = scratch("before-word");
    let naming = naming();
    let image = Image::read(tiny().clone()).expect("tiny's image");
    let written = binary_image(&image, &naming);
    let read = chunks(&written.xml);
    let (offset, symbol) = image
        .module()
        .relocations
        .iter()
        .find_map(|r| match r.kind {
            RelocKind::Symbol { symbol, .. } => word(&read, r.offset)
                .filter(|w| written.data_imports.contains_key(w))
                .map(|_| (r.offset, symbol)),
            _ => None,
        })
        .expect("gTinyExternal's GOT word");
    let start = image
        .export_address(&nid("fnReadsExternal"))
        .expect("exported");
    let none = strip_relocation(tiny(), offset, symbol);
    let entry = (0..none.len() - 24)
        .find(|&i| {
            none[i..i + 8] == offset.to_le_bytes()
                && none[i + 8..i + 12] == [0; 4]
                && none[i + 12..i + 16] == symbol.to_le_bytes()
        })
        .expect("the entry");
    let scalar = {
        // mov rax, [rip + word]; ret
        let mut code = vec![0x48, 0x8b, 0x05];
        code.extend(((offset as i64 - start as i64 - 7) as i32).to_le_bytes());
        code.push(0xc3);
        code
    };
    let vector = {
        // movups xmm0, [rip + word]; movups [rdi], xmm0; ret
        let mut code = vec![0x0f, 0x10, 0x05];
        code.extend(((offset as i64 - start as i64 - 7) as i32).to_le_bytes());
        code.extend([0x0f, 0x11, 0x07, 0xc3]);
        code
    };
    // The function reads at `offset`; the relocation, of `r_type`, is of the word at `at`, where the
    // file has `held`.
    let c = |code: &[u8], at: u64, r_type: u8, held: u8| {
        let mut raw = read_only(&none, offset);
        let f = file_at(&raw, start);
        raw[f..f + code.len()].copy_from_slice(code);
        raw[entry..entry + 8].copy_from_slice(&at.to_le_bytes());
        raw[entry + 8] = r_type;
        let w = file_at(&raw, at);
        raw[w..w + 8].fill(held);
        let image = Image::read(raw).expect("the image");
        let xml = write(&dir, "word.xml", &binary_image(&image, &naming));
        let names = vec!["fnReadsExternal".to_string()];
        decompile_all(&g, &xml, "option readonly on\n", &names).unwrap_or_else(|e| panic!("{e}"))
            ["fnReadsExternal"]
            .clone()
    };
    for k in 0..8 {
        let at = offset + k;
        assert_eq!(c(&scalar, at, 16, 0x11), c(&scalar, at, 16, 0x22), "{k}");
        assert_ne!(c(&scalar, at, 0, 0x11), c(&scalar, at, 0, 0x22), "{k}");
    }
    for k in 0..16 {
        let at = offset + k;
        assert_eq!(c(&vector, at, 16, 0x11), c(&vector, at, 16, 0x22), "{k}");
    }
    let _ = std::fs::remove_dir_all(dir);
}
