// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! atlas-image and atlas-probe on the console's own modules of firmware 11.00, in the owner's store
//! (ATL-5.11; ps4-abi's abi-core/tests/probe_sce.rs, callsites.rs and ghidra_image.rs at f6c51e4):
//! a shared prober on libSceIme, libkernel's listing against the pinned llvm-objdump, sceKernelStat
//! run to its syscall, libSceSaveData's call sites, and libkernel written as Ghidra's XML and loaded
//! by the pinned decomp in under 2 s; and every lib* module of the first PS5 dump, 7.00, read by the
//! PS5 variant (ATL-66.1). No console binary enters this repository: every image is read
//! from the store, `$ORBATLAS_STORE`, read only.
//!
//! ⚠ Ignored by `cargo test`: they read the store. `cargo xtask store-tests` runs them with
//! `$ORBATLAS_STORE` set; without it they fail, never skip.

mod support;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use atlas_elftest::objdump;
use atlas_image::callsites::Class;
use atlas_image::ghidra_image::binary_image;
use atlas_image::image::{Image, Naming};
use atlas_image::sce::{load_spec, nid, unwrap_self, SceImage};
use atlas_probe::{disassemble, probe, Module, ProbeConfig, Prober, RelocKind};
use support::ghidra::{chunks, decomp, decompile_all, exports, ghidra, scratch, word, write};

/// `$ORBATLAS_STORE`.
fn store() -> PathBuf {
    std::env::var_os("ORBATLAS_STORE")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .expect("this test reads the store: set ORBATLAS_STORE (cargo xtask store-tests)")
}

/// `<store>/ps4/firmware/11.00/system/common/lib`.
fn lib() -> PathBuf {
    store().join("ps4/firmware/11.00/system/common/lib")
}

/// A site as the test compares it: address, class, containing function.
type Seen = (u64, Class, Option<(u64, u64)>);

/// A module of 11.00 as the store holds it.
fn raw(name: &str) -> Vec<u8> {
    let path = lib().join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// A module of 11.00, its SELF unwrapped.
fn cached(name: &str) -> Vec<u8> {
    unwrap_self(raw(name)).expect("an ELF")
}

/// libkernel of 11.00, and the address of each export named, by its NID.
fn libkernel(names: &[&str]) -> (Vec<u8>, Module, Vec<u64>) {
    let elf = cached("libkernel.sprx");
    let image = SceImage::parse(&elf).expect("an SCE image");
    let module = Module::parse_with(&elf, &load_spec()).expect("a module");
    let at = names
        .iter()
        .map(|n| {
            let id = nid(n);
            image
                .exports
                .iter()
                .find(|e| e.nid == id && e.is_function)
                .unwrap_or_else(|| panic!("{n} is exported"))
                .address
        })
        .collect();
    (elf, module, at)
}

/// ps4-abi ABI-21 over eleven of libSceIme's exports, which write through their arguments and into the
/// module's own data: a reset that forgot a page would make the shared prober differ. The control
/// is atlas-probe's own `a_write_one_run_leaves_in_the_module_does_not_reach_the_next`.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn a_shared_prober_measures_what_a_fresh_sandbox_measures_on_libsceime() {
    let module = Module::parse_with(&cached("libSceIme.sprx"), &load_spec()).expect("parses");
    // The first eleven of libSceIme's function exports, by address.
    let exports = [
        0x430, 0x510, 0x590, 0x5b0, 0xfb0, 0x1090, 0x1370, 0x1740, 0x18a0, 0x1aa0, 0x1b30,
    ];
    let config = ProbeConfig::default();
    let mut shared = Prober::new(&module);
    for &address in exports.iter().chain(exports.iter().rev()) {
        let fresh = probe(&module, address, &config).expect("probes");
        assert_eq!(
            fresh,
            shared.probe(address, &config).expect("probes"),
            "{address:#x}"
        );
    }
}

/// SIG-1's check on the real module: our listing agrees with the pinned llvm-objdump's, instruction
/// by instruction. The control: ours of one function against theirs of the next disagrees.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn libkernels_listing_agrees_with_llvm_objdump() {
    let (elf, module, at) =
        libkernel(&["sceKernelStat", "sceKernelFstat", "sceKernelDebugOutText"]);
    let agree = |ours: &[atlas_probe::Insn], theirs: &[objdump::Line]| {
        ours.len() == theirs.len()
            && ours.iter().zip(theirs).all(|(o, t)| {
                (o.address, &o.bytes, o.mnemonic()) == (t.address, &t.bytes, t.mnemonic.as_str())
            })
    };
    let mut listings = Vec::new();
    for &addr in &at {
        let ours = disassemble(&module, addr, 1000).expect("lists");
        let stop = ours
            .last()
            .map(|i| i.address + i.bytes.len() as u64)
            .expect("a listing");
        let theirs = objdump::disassemble(&elf, addr, stop);
        assert!(
            agree(&ours, &theirs),
            "at {addr:#x}\nours: {ours:#?}\ntheirs: {theirs:#?}"
        );
        listings.push((ours, theirs));
    }
    assert!(!agree(&listings[0].0, &listings[1].1));
}

/// ps4-abi ABI-19's answer on libSceSaveData, which orbsdk's orbis-callsites.py gave on the same module:
/// sceKernelStat is imported through one GOT slot and called twice in one function; the PLT stub's
/// own jump is not a site. The control: asking for nothing finds nothing.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn sce_kernel_stat_is_called_twice_in_one_function_of_libscesavedata() {
    let bytes = raw("libSceSaveData.sprx");
    let img = atlas_image::callsites::Image::parse(&bytes).expect("parses");
    let stat: BTreeSet<usize> = img
        .imports
        .iter()
        .enumerate()
        .filter(|(_, e)| e.nid == "eV9wAD2riIA")
        .map(|(i, _)| i)
        .collect();
    assert_eq!(1, stat.len());
    let e = &img.imports[*stat.iter().next().expect("one")];
    assert_eq!(Some("libkernel"), e.library.as_deref());
    assert_eq!(vec![0x49880], e.slots);
    let sites: Vec<Seen> = img
        .sites(&stat)
        .into_iter()
        .map(|s| (s.at, s.class, s.function))
        .collect();
    assert_eq!(
        vec![
            (0xf22b, Class::Call, Some((0xf1c0, 0xf2ed))),
            (0xf298, Class::Call, Some((0xf1c0, 0xf2ed))),
        ],
        sites,
        "the PLT stub's own jump is not a site"
    );
    assert!(img.sites(&BTreeSet::new()).is_empty());
}

/// ps4-abi ABI-79's criterion 2: the console's libkernel (11.00), written and loaded by decomp in under
/// 2 s. Every relocation's word holds what it resolves to, every export decompiles (outside the
/// 2 s), and the control: the same XML cut short is not loaded, so the check reads decomp's answer.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn libkernel_is_written_and_loaded_in_under_two_seconds() {
    let g = ghidra();
    let raw_image = raw("libkernel.sprx");
    let dir = scratch("libkernel");
    let started = Instant::now();
    let image = Image::read(raw_image.clone()).expect("libkernel's image");
    let written = binary_image(&image, &Naming::default());
    let xml = write(&dir, "libkernel.xml", &written);
    let wrote = started.elapsed();
    let loading = Instant::now();
    let out = decomp(&g, &xml, "");
    let loaded = loading.elapsed();
    let total = started.elapsed();
    eprintln!(
        "libkernel: {} bytes of XML written in {wrote:?}, loaded in {loaded:?}, {total:?} in all; \
         {} relocation(s) unapplied, {} data import(s)",
        written.xml.len(),
        written.unapplied.len(),
        written.data_imports.len()
    );
    assert!(out.contains("successfully loaded"), "{out}");
    assert!(total < Duration::from_secs(2), "{total:?}");

    // Every relocation's word holds what it resolves to: RELATIVE its addend, a symbol the image
    // defines its value plus the addend, an import its synthetic address. The control: some of
    // those words hold something else in the file.
    let module = image.module();
    let elf = unwrap_self(raw_image.clone()).expect("an ELF");
    let parsed = atlas_image::callsites::Image::parse(&elf).expect("its tables");
    let read = chunks(&written.xml);
    let mut changed = 0;
    for r in &module.relocations {
        let want = match r.kind {
            RelocKind::Relative { addend } => addend as u64,
            RelocKind::Symbol { symbol, addend } => {
                let symbol = symbol as usize;
                match parsed.imports.iter().position(|i| i.index == symbol) {
                    Some(i) => written.extern_base + 8 * i as u64,
                    None => parsed.defined[&symbol],
                }
                .wrapping_add(addend as u64)
            }
            RelocKind::Other { r_type } => panic!("type {r_type} at {:#x}", r.offset),
        };
        assert_eq!(Some(want), word(&read, r.offset), "{r:?}");
        let file = module.bytes_from(r.offset).expect("mapped");
        changed += usize::from(u64::from_le_bytes(file[..8].try_into().expect("8 bytes")) != want);
    }
    assert!(changed > 0);
    eprintln!(
        "{} relocations, {changed} changing the file's word",
        module.relocations.len()
    );

    // What was loaded is code: every export, named by its NID, decompiles. A NID exported at
    // several addresses names each of them; `lo fu` finds one.
    let mut names = exports(&raw_image, &Naming::default());
    names.sort();
    names.dedup();
    let c = decompile_all(&g, &xml, "", &names).unwrap_or_else(|e| panic!("{e}"));
    eprintln!("{} exports decompiled in {:?}", c.len(), loading.elapsed());

    let cut = &written.xml[..written.xml.len() / 2];
    std::fs::write(&xml, cut).expect("the cut XML");
    let out = decomp(&g, &xml, "");
    assert!(!out.contains("successfully loaded"), "{out}");
    let _ = std::fs::remove_dir_all(dir);
}

/// `<store>/ps5/firmware/7.00`, of `$ORBATLAS_STORE` (ATL-66.1).
fn ps5_dump() -> PathBuf {
    store().join("ps5/firmware/7.00")
}

/// Every file under `dir` whose name begins with `lib`, sorted.
fn lib_files(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
    let entries = std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    for entry in entries {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            lib_files(&path, out);
        } else if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("lib"))
        {
            out.push(path);
        }
    }
    out.sort();
}

/// ATL-66.1 over the first PS5 dump: every lib* module of 7.00 reads as a PS5 image, its module
/// named, its exports by NID under the libraries it names, each import's library and module named
/// through PS5's tags, and its image and relocation tables read; a module that does not is named
/// with why. The counts are the dump's, and its exported NIDs are the ones the owner's survey
/// counted (40,772); every relocation is applied but DTPMOD64. Of the 1,136 NIDs the reference
/// measured on PS4 libkernel (libkernel.sprx with libkernel_sys.sprx), PS5's libkernel.sprx exports
/// 1,018 and its libkernel_sys.sprx 1,133. The controls are tests/ps5.rs's.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn every_lib_module_of_the_ps5_dump_reads_as_a_ps5_image() {
    let mut files = Vec::new();
    lib_files(&ps5_dump(), &mut files);
    let mut unread = Vec::new();
    let (mut exports, mut imports, mut libraries, mut relocations) = (0, 0, 0, 0);
    let mut nids = BTreeSet::new();
    let mut kernel = std::collections::BTreeMap::new();
    let (mut gapped, mut tls) = (Vec::new(), 0);
    for path in &files {
        let why = |e: String| format!("{}: {e}", path.display());
        let read = (|| {
            let elf = unwrap_self(std::fs::read(path).map_err(|e| e.to_string())?)?;
            let image = SceImage::parse(&elf).map_err(|e| e.to_string())?;
            if image.platform != atlas_image::sce::Platform::Ps5 {
                return Err(format!("read as {}", image.platform.name()));
            }
            if image.module.is_none() {
                return Err("no module named".into());
            }
            let sites = atlas_image::callsites::Image::parse(&elf)?;
            if let Some(i) = sites
                .imports
                .iter()
                .find(|i| i.raw.contains('#') && (i.library.is_none() || i.module.is_none()))
            {
                return Err(format!("the import {} names no library or module", i.raw));
            }
            let module = Module::parse_with(&elf, &image.load_spec()).map_err(|e| e.to_string())?;
            let gaps = atlas_image::sce::relocation_gaps(&module)?;
            Image::read(elf)?;
            Ok((image, module.relocations.len(), gaps))
        })();
        match read {
            Ok((image, relocs, gaps)) => {
                if gaps.nowhere > 0 || gaps.unsupported.keys().any(|t| *t != 16) {
                    gapped.push(format!("{}: {gaps:?}", path.display()));
                }
                tls += usize::from(!gaps.complete());
                exports += image.exports.len();
                imports += image.imports.len();
                libraries += image.libraries.len();
                relocations += relocs;
                nids.extend(image.exports.iter().map(|e| e.nid.clone()));
                if let Some(name @ ("libkernel.sprx" | "libkernel_sys.sprx")) =
                    path.file_name().and_then(|n| n.to_str())
                {
                    kernel.insert(name.to_string(), image);
                }
            }
            Err(e) => unread.push(why(e)),
        }
    }
    eprintln!(
        "{} lib* modules: {exports} exports ({} distinct NIDs), {imports} imports, {libraries} \
         libraries, {relocations} relocations",
        files.len(),
        nids.len()
    );
    assert!(unread.is_empty(), "{unread:#?}");
    assert_eq!(files.len(), 340);
    assert_eq!(nids.len(), 40_772);
    assert_eq!(
        (exports, imports, libraries, relocations),
        (52_811, 29_700, 609, 779_080),
        "the dump's counts"
    );
    // Every relocation applied where atlas-probe maps it, but R_X86_64_DTPMOD64 (16), which it does
    // not apply, in eleven modules (as ten of 11.00's PS4 modules carry it).
    assert!(gapped.is_empty(), "{gapped:#?}");
    assert_eq!(tls, 11);

    assert_eq!(
        kernel["libkernel.sprx"].module.as_deref(),
        Some("libkernel")
    );
    let measured = atlas_testkit::reference::json("measured/ps4/libkernel/core.json");
    let ps4: BTreeSet<&str> = measured["functions"]
        .as_object()
        .expect("functions by NID")
        .keys()
        .map(String::as_str)
        .collect();
    let on_ps5 = |name: &str| -> usize {
        let nids: BTreeSet<&str> = kernel[name]
            .exports
            .iter()
            .map(|e| e.nid.as_str())
            .collect();
        ps4.intersection(&nids).count()
    };
    let seen = (
        on_ps5("libkernel.sprx"),
        on_ps5("libkernel_sys.sprx"),
        ps4.len(),
    );
    eprintln!("of PS4 libkernel's NIDs, libkernel and libkernel_sys export {seen:?}");
    assert_eq!(seen, (1018, 1133, 1136));
}

/// What an ELF states of the FreeBSD it was built for, read as FreeBSD's own loader and tools read
/// it: `EI_OSABI`, the `__FreeBSD_version` of a `FreeBSD` note of type 1 (`NT_FREEBSD_ABI_TAG`) in a
/// `PT_NOTE` segment, and whether `PT_DYNAMIC` carries symbol versions (`DT_VERSYM`, `DT_VERDEF`,
/// `DT_VERNEED`: libc's `FBSD_1.x`).
#[derive(Debug, PartialEq, Eq)]
struct Stated {
    os_abi: u8,
    abi_tag: Option<u32>,
    versions: bool,
}

fn stated(d: &[u8]) -> Stated {
    let u16_at = |at: usize| u16::from_le_bytes(d[at..at + 2].try_into().expect("2 bytes"));
    let u32_at = |at: usize| u32::from_le_bytes(d[at..at + 4].try_into().expect("4 bytes"));
    let u64_at = |at: usize| u64::from_le_bytes(d[at..at + 8].try_into().expect("8 bytes"));
    let (phoff, phentsize, phnum) = (
        u64_at(0x20) as usize,
        usize::from(u16_at(0x36)),
        usize::from(u16_at(0x38)),
    );
    let mut out = Stated {
        os_abi: d[7],
        abi_tag: None,
        versions: false,
    };
    for at in (0..phnum).map(|i| phoff + i * phentsize) {
        let (kind, offset, filesz) = (
            u32_at(at),
            u64_at(at + 8) as usize,
            u64_at(at + 32) as usize,
        );
        let block = &d[offset..offset + filesz];
        if kind == 4 {
            let mut n = 0;
            while n + 12 <= block.len() {
                let word = |k: usize| u32::from_le_bytes(block[k..k + 4].try_into().expect("4"));
                let (namesz, descsz, ty) = (word(n) as usize, word(n + 4) as usize, word(n + 8));
                let desc = n + 12 + namesz.div_ceil(4) * 4;
                if &block[n + 12..n + 12 + namesz] == b"FreeBSD\0" && ty == 1 && descsz >= 4 {
                    out.abi_tag = Some(word(desc));
                }
                n = desc + descsz.div_ceil(4) * 4;
            }
        }
        if kind == 2 {
            out.versions |= block.chunks_exact(16).any(|e| {
                matches!(
                    u64::from_le_bytes(e[..8].try_into().expect("8")),
                    0x6fff_fff0 | 0x6fff_fffc | 0x6fff_fffe
                )
            });
        }
    }
    out
}

/// The control of [`stated`]: an ELF built here with a `FreeBSD` ABI tag note of 1100122 (11.1),
/// one with a GNU build-id note alone, and one with `DT_VERNEED` in its dynamic table.
#[test]
fn control_a_freebsd_abi_tag_or_a_symbol_version_is_read_where_an_elf_states_it() {
    use atlas_elftest::elf::{build, Seg};
    let note = |name: &[u8], ty: u32, desc: &[u8]| {
        let mut b = (name.len() as u32).to_le_bytes().to_vec();
        b.extend((desc.len() as u32).to_le_bytes());
        b.extend(ty.to_le_bytes());
        b.extend(name);
        b.resize(b.len().div_ceil(4) * 4, 0);
        b.extend(desc);
        b
    };
    let with = |p_type: u32, data: Vec<u8>| {
        let mut elf = build(
            &[
                Seg::text(0x40_1000, vec![0xc3]),
                Seg::data(0x40_2000, data, p_type),
            ],
            false,
        );
        elf[7] = 9;
        elf
    };
    let tagged = with(4, note(b"FreeBSD\0", 1, &1_100_122u32.to_le_bytes()));
    assert_eq!(Some(1_100_122), stated(&tagged).abi_tag);
    let gnu = with(4, note(b"GNU\0", 3, &[0xab; 20]));
    assert_eq!(
        Stated {
            os_abi: 9,
            abi_tag: None,
            versions: false
        },
        stated(&gnu)
    );
    let mut dynamic = 0x6fff_fffeu64.to_le_bytes().to_vec();
    dynamic.extend([0u8; 24]);
    assert!(stated(&with(2, dynamic)).versions);
}

/// ATL-66.4 (decision-20: FreeBSD as PS5's base is expected, not assumed), over the first PS5
/// dump: every file says `ELFOSABI_FREEBSD` (9), and none states which FreeBSD: no `FreeBSD` ABI tag
/// note (its notes are GNU build ids) and no symbol versions. And its param blocks (ps4-abi
/// decision-29 §6b): the executables' process params are 0x60 bytes, `ORBI`, 5 at +0xc and a word at
/// +0x10 and +0x14; every other image, the system modules a PS5 sweep reads as callers among them,
/// carries a module param and no process param, as PS4's modules do. Which of the two words the
/// kernel answers `sceKernelGetCompiledSdkVersion` with is not in the dump (its libkernel asks the
/// kernel through a sysctl), so a PS5 caller's SDK stays unknown. The control is
/// [`control_a_freebsd_abi_tag_or_a_symbol_version_is_read_where_an_elf_states_it`]; the param
/// reader's are tests/param.rs's.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn the_ps5_dump_states_freebsd_but_not_which_and_its_callers_carry_no_process_param() {
    let dump = ps5_dump();
    let mut files = Vec::new();
    fn walk(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                walk(&path, out);
            } else {
                out.push(path);
            }
        }
    }
    walk(&dump, &mut files);
    files.sort();
    let mut process = std::collections::BTreeMap::new();
    let mut module = 0usize;
    let mut neither = Vec::new();
    for path in &files {
        let elf = unwrap_self(std::fs::read(path).expect("read")).expect("an ELF");
        let s = stated(&elf);
        assert_eq!(
            (9, None, false),
            (s.os_abi, s.abi_tag, s.versions),
            "{}",
            path.display()
        );
        match atlas_image::sce::param(&elf) {
            Some(p) if p.process => {
                assert_eq!(5, p.version, "{}", path.display());
                let words: Vec<u32> = p.words.iter().map(|w| w.0).collect();
                assert_eq!(vec![0x10, 0x14], words, "{}", path.display());
                *process
                    .entry(path.extension().map(|e| e.to_string_lossy().to_string()))
                    .or_insert(0) += 1;
            }
            Some(_) => module += 1,
            None => neither.push(path.display().to_string()),
        }
    }
    eprintln!(
        "{} files: process params {process:?}, module params {module}",
        files.len()
    );
    assert!(neither.is_empty(), "{neither:#?}");
    assert_eq!(537, files.len());
    // The executables: 12 .self and 3 .elf; every module (.sprx, store.prx) carries a module param.
    assert_eq!(
        process,
        [(Some("elf".to_string()), 3), (Some("self".to_string()), 12)]
            .into_iter()
            .collect()
    );
    assert_eq!(522, module);
}

/// Every SELF among the store's caller corpora (by its first four bytes, `4f 15 3d 1d`).
fn selfs(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            selfs(&path, out);
        } else if std::fs::File::open(&path)
            .and_then(|mut f| {
                let mut magic = [0u8; 4];
                std::io::Read::read_exact(&mut f, &mut magic).map(|_| magic)
            })
            .is_ok_and(|m| m == [0x4f, 0x15, 0x3d, 0x1d])
        {
            out.push(path);
        }
    }
}

/// ATL-68: every SELF of the store's caller corpora unwraps, its size from its own program
/// headers: the PS5 title's right.sprx to 66,704 bytes, more than four times its file, which the
/// 4x guard refused. The control: each cut short after its headers is refused, the bytes its
/// headers claim being more than the file holds.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn every_self_of_the_store_unwraps_by_its_own_headers() {
    let mut found = Vec::new();
    for platform in ["ps4", "ps5"] {
        selfs(&store().join(platform).join("callers"), &mut found);
    }
    assert!(found.len() >= 22, "{found:?}");
    for path in &found {
        let raw = std::fs::read(path).expect("read");
        let elf = unwrap_self(raw.clone()).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        if path.ends_with("ps5/callers/ppsa-01341/sce_sys/about/right.sprx") {
            assert_eq!(elf.len(), 66_704);
            assert!(elf.len() > 4 * raw.len());
        }
        let base = 0x20 + 0x20 * usize::from(u16::from_le_bytes([raw[0x18], raw[0x19]]));
        let why = unwrap_self(raw[..base + 0x1000].to_vec())
            .expect_err("cut short, it claims more than it holds");
        assert!(!why.is_empty(), "{}", path.display());
    }
    assert!(
        found
            .iter()
            .any(|p| p.ends_with("ps5/callers/ppsa-01341/sce_sys/about/right.sprx")),
        "the PS5 title's right.sprx is in the store"
    );
}
