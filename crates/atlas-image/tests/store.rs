// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! atlas-image and atlas-probe on the console's own modules of firmware 11.00, in the owner's store
//! (ATL-5.11; ps4-abi's abi-core/tests/probe_sce.rs, callsites.rs and ghidra_image.rs at f6c51e4):
//! a shared prober on libSceIme, libkernel's listing against the pinned llvm-objdump, sceKernelStat
//! run to its syscall, libSceSaveData's call sites, and libkernel written as Ghidra's XML and loaded
//! by the pinned decomp in under 2 s. No console binary enters this repository: every image is read
//! from the store, `$ORBATLAS_STORE`, read only.
//!
//! ⚠ Ignored by `cargo test`: they read the store. `cargo xtask store-tests` runs them with
//! `$ORBATLAS_STORE` set; without it they fail, never skip.

#[allow(dead_code)]
#[path = "../../atlas-probe/tests/support/objdump.rs"]
mod objdump;
mod support;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use atlas_image::callsites::Class;
use atlas_image::ghidra_image::binary_image;
use atlas_image::image::{Image, Naming};
use atlas_image::sce::{load_spec, nid, unwrap_self, SceImage};
use atlas_probe::{disassemble, probe, Module, ProbeConfig, Prober, RelocKind};
use support::ghidra::{chunks, decomp, decompile_all, exports, ghidra, scratch, word, write};

/// `<store>/ps4/firmware/11.00/system/common/lib`, of `$ORBATLAS_STORE`.
fn lib() -> PathBuf {
    let store = std::env::var_os("ORBATLAS_STORE")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .expect("this test reads the store: set ORBATLAS_STORE (cargo xtask store-tests)");
    store.join("ps4/firmware/11.00/system/common/lib")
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
