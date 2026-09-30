// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ABI-79, decision-25: an image written as Ghidra's XML binary image, and read by the pinned
//! decompiler (ps4-abi's tests/ghidra_image.rs, ATL-5.5). Nothing here checks what Ghidra infers:
//! the tests prove that decomp reads every export of tiny.c without an error, and that the
//! relocations and names written are the ones it reads. ⚠ A missing decomp is a failure, never a
//! skip. ps4-abi's check on the console's libkernel (loaded in under 2 s) reads the store and is
//! left to the parity run on the owner's store (ATL-5.11).

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use atlas_image::ghidra_image::{address_of, binary_image, destination, symbols, BinaryImage};
use atlas_image::image::{Image, Jump, Naming};
use atlas_image::sce::{nid, SceImage};
use atlas_probe::RelocKind;

/// The pinned Ghidra build: `bin/decomp` and `sleighhome/`.
fn ghidra() -> PathBuf {
    atlas_testkit::pins::ghidra().unwrap_or_else(|e| panic!("{e}"))
}

fn scratch(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("atlas-image-ghidra-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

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

/// The name of every function export of `raw`, one per address, as the XML names it: the name of
/// one of the NIDs exported there, else the first of them.
fn exports(raw: &[u8], naming: &Naming) -> Vec<String> {
    let sce = SceImage::parse(raw).expect("an SCE image");
    let mut at: BTreeMap<u64, Vec<&str>> = BTreeMap::new();
    for e in sce.exports.iter().filter(|e| e.is_function) {
        at.entry(e.address).or_default().push(&e.nid);
    }
    at.into_values()
        .map(|mut nids| {
            nids.sort();
            nids.iter()
                .find_map(|n| naming.names.get(*n).cloned())
                .unwrap_or(nids[0].to_string())
        })
        .collect()
}

/// decomp over `xml`, running `commands` after the load; its whole output.
fn decomp(g: &Path, xml: &Path, commands: &str) -> String {
    let mut child = Command::new(g.join("bin/decomp"))
        .env("SLEIGHHOME", g.join("sleighhome"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("decomp runs");
    let script = format!("load file {}\n{commands}quit\n", xml.display());
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(script.as_bytes())
        .expect("the script");
    let out = child.wait_with_output().expect("decomp exits");
    assert!(out.status.success(), "decomp: {out:?}");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn write(dir: &Path, name: &str, image: &BinaryImage) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, &image.xml).expect("the XML");
    path
}

/// Each function's C, by name, when every one decompiled without an error; else what went wrong.
fn decompile_all(
    g: &Path,
    xml: &Path,
    prelude: &str,
    names: &[String],
) -> Result<BTreeMap<String, String>, String> {
    let mut commands = String::from(prelude);
    for n in names {
        commands.push_str(&format!("lo fu {n}\ndecompile\nprint C\n"));
    }
    let out = decomp(g, xml, &commands);
    if !out.contains("successfully loaded") {
        return Err(format!("not loaded:\n{out}"));
    }
    if let Some(line) = out
        .lines()
        // tiny exports __error (ABI-130): its name is no error.
        .find(|l| {
            l.to_ascii_lowercase()
                .replace("__error", "")
                .contains("error")
                || l.contains("Unable")
        })
    {
        return Err(format!("{line}\n{out}"));
    }
    let mut c = BTreeMap::new();
    for part in out.split("[decomp]> lo fu ").skip(1) {
        let name = part.lines().next().unwrap_or("").trim().to_string();
        let Some(text) = part.split("[decomp]> print C").nth(1) else {
            return Err(format!("{name}: nothing printed\n{out}"));
        };
        if !part.contains("Decompilation complete") || !text.contains(&format!("{name}(")) {
            return Err(format!("{name}: not decompiled\n{part}"));
        }
        c.insert(name, text.trim().to_string());
    }
    if c.len() != names.len() {
        return Err(format!("{} of {} decompiled\n{out}", c.len(), names.len()));
    }
    Ok(c)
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
    // No byte lies at a synthetic address, nor in the zeros decomp pads a chunk with (ABI-73).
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

/// ABI-76's labels name the unexported starts; the control is the unlabelled image above, where the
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

/// The XML's chunks, read back: address and bytes.
fn chunks(xml: &str) -> Vec<(u64, Vec<u8>)> {
    xml.split("<bytechunk ")
        .skip(1)
        .map(|chunk| {
            let start = chunk
                .split("offset=\"0x")
                .nth(1)
                .and_then(|s| s.split('"').next())
                .expect("an offset");
            let hex: Vec<u8> = chunk
                .split_once('>')
                .expect("a chunk")
                .1
                .split('<')
                .next()
                .expect("its bytes")
                .bytes()
                .filter(u8::is_ascii_hexdigit)
                .collect();
            let bytes = hex
                .chunks(2)
                .map(|d| u8::from_str_radix(std::str::from_utf8(d).expect("hex"), 16).expect("hex"))
                .collect();
            (u64::from_str_radix(start, 16).expect("hex"), bytes)
        })
        .collect()
}

/// The little-endian word at `address` in the first chunk holding it.
fn word(chunks: &[(u64, Vec<u8>)], address: u64) -> Option<u64> {
    chunks.iter().find_map(|(start, bytes)| {
        let at = usize::try_from(address.checked_sub(*start)?).ok()?;
        Some(u64::from_le_bytes(bytes.get(at..at + 8)?.try_into().ok()?))
    })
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

/// ABI-80, ABI-82, ABI-136.23: every `<symbol>` the XML names is where [`destination`] leads to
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
