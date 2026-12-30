// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-132, decision-32: where the store lies never reaches a measurement. The firmware and the
//! console path are read from the part of an image's path below `<platform>/firmware/`, and the
//! sweep cache is keyed by what lies below the corpus's root, so tiny.c's module ingested from two
//! stores at different places gives the same bytes and the second reads the first's cache entries.
//! The store itself (its manifest, its listing) is atlas-project's.
//!
//! And the measurement on the console's own modules in the owner's store (ATL-5.11; ps4-abi's
//! abi-core/tests/probe_sce.rs and formats.rs at f6c51e4): plan.md §2's regression table on
//! libkernel with FreeBSD's kernel arities, every image ps4-abi measured at b2e04c4 relocated as the
//! ingest relocates it, the ingest's refusal of an image with a relocation it does not apply, and
//! the retail eboots of the caller corpora read through `unwrap_self` against ps4libdoc's names, and
//! (from tests/parity.rs, whose regeneration is atlas-cli's `measure --all` since ATL-11) the
//! reference's klogs held to the raw captures in the store under the user-id rule.
//! ⚠ Those are ignored by `cargo test`: they read the store, `$ORBATLAS_STORE` (read only).
//! `cargo xtask store-tests` runs them; without it they fail, never skip.

use std::path::{Path, PathBuf};

use atlas_external::ps4libdoc::{ExportIndex, ImportFault};
use atlas_image::callsites;
use atlas_image::sce::{check_relocations, load_spec, loader_words, unwrap_self, SceImage};
use atlas_measure::ingest::{ingest, placement, Options};
use atlas_probe::{
    probe, Arity, Evidence, Module, ProbeConfig, RelocKind, Sandbox, Stop, TableBase,
};
use serde_json::Value;

mod support;

struct Scratch(atlas_testkit::temp::TempDir);

impl Scratch {
    fn new(_name: &str) -> Self {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        Scratch(dir)
    }
}

#[test]
fn an_image_in_a_store_is_placed_by_what_lies_below_its_platform() {
    let placed = |p: &str| placement(Path::new(p));
    let want = (
        Some("11.00".to_string()),
        Some("/system/common/lib/libkernel.sprx".to_string()),
    );
    assert_eq!(
        want,
        placed("/a/store/ps4/firmware/11.00/system/common/lib/libkernel.sprx")
    );
    assert_eq!(
        want,
        placed("/elsewhere/deeper/ps4/firmware/11.00/system/common/lib/libkernel.sprx")
    );
    assert_eq!(
        (
            Some("7.00".to_string()),
            Some("/system/common/lib/libkernel.sprx".to_string())
        ),
        placed("/s/ps5/firmware/7.00/system/common/lib/libkernel.sprx")
    );
    // Controls: the old module cache, a firmware that is not a version, and a path with no
    // platform are no placement.
    assert_eq!(
        (None, None),
        placed("/h/.cache/ps4-abi-modules/11.00/system/common/lib/libkernel.sprx")
    );
    assert_eq!(
        (None, None),
        placed("/s/ps4/firmware/latest/system/common/lib/libkernel.sprx")
    );
    assert_eq!(
        (None, None),
        placed("/s/firmware/11.00/system/common/lib/libkernel.sprx")
    );
}

/// tiny's module and its caller at `<root>/ps4/firmware/1.00/<dir>`, ingested with the caller corpus
/// swept through `cache`; the rendered file, and how many entries the cache then holds.
fn ingest_at(root: &Path, dir: &str, cache: &Path, built: &(PathBuf, PathBuf)) -> (String, usize) {
    let lib = root.join("ps4/firmware/1.00").join(dir);
    std::fs::create_dir_all(&lib).expect("mkdir");
    std::fs::copy(&built.0, lib.join("libSceTiny.sprx")).expect("placed");
    std::fs::copy(&built.1, lib.join("libSceTinyCaller.sprx")).expect("placed");
    let corpus = atlas_measure::ceilings::Corpus {
        cache: Some(cache.to_path_buf()),
        ..atlas_measure::ceilings::Corpus::scan(&lib, "test system").expect("scans")
    };
    let options = atlas_measure::ingest::Options {
        library: "libSceTiny".into(),
        callers: Some(corpus),
        ..Default::default()
    };
    let doc =
        atlas_measure::ingest::ingest(&lib.join("libSceTiny.sprx"), &options).expect("ingests");
    let entries = walk(cache);
    (atlas_measure::ingest::render(&doc), entries)
}

fn walk(dir: &Path) -> usize {
    std::fs::read_dir(dir).map_or(0, |d| {
        d.flatten()
            .map(|e| {
                if e.path().is_dir() {
                    walk(&e.path())
                } else {
                    1
                }
            })
            .sum()
    })
}

#[test]
fn two_stores_at_different_places_give_the_same_file_and_share_the_sweep_cache() {
    let s = Scratch::new("places");
    let built = (
        atlas_testkit::sce::build(&s.0.join("build"), &[]).expect("tiny.c builds"),
        atlas_testkit::sce::build_caller(&s.0.join("build")).expect("the caller builds"),
    );
    let cache = s.0.join("sweep");
    let (first, entries) = ingest_at(&s.0.join("one"), "system/common/lib", &cache, &built);
    assert!(
        entries > 0,
        "the sweep kept nothing, so the cache is not tested"
    );
    let (second, again) = ingest_at(
        &s.0.join("two/far/away"),
        "system/common/lib",
        &cache,
        &built,
    );
    assert_eq!(first, second, "the store's place reached the file");
    assert_eq!(
        entries, again,
        "the store's place reached the sweep cache key"
    );
    assert!(first.contains("\"revision\": \"1.00/system/common/lib/libSceTiny.sprx\""));
    // Control: the same bytes at another console path are another file, so the comparison above
    // sees a difference where there is one.
    let (other, _) = ingest_at(&s.0.join("three"), "system/priv/lib", &cache, &built);
    assert_ne!(first, other);
}

// --- On the owner's store ------------------------------------------------------------------------

/// `$ORBATLAS_STORE`.
fn store() -> PathBuf {
    std::env::var_os("ORBATLAS_STORE")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .expect("this test reads the store: set ORBATLAS_STORE (cargo xtask store-tests)")
}

/// A module of 11.00's /system/common/lib as the store holds it.
fn module(name: &str) -> Vec<u8> {
    let path = store()
        .join("ps4/firmware/11.00/system/common/lib")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn external() -> PathBuf {
    atlas_testkit::reference::root().join("external/ps4libdoc")
}

/// Every PS4 library the reference measures, its files assembled (decision-26).
fn measured() -> Vec<(String, Value)> {
    let root = atlas_testkit::reference::root().join("measured/ps4");
    let mut out = Vec::new();
    for library in atlas_format::layout::libraries(&root) {
        let doc = atlas_format::layout::read(&root, &library).expect("reads");
        out.push((root.join(&library).display().to_string(), doc));
    }
    assert!(out.len() >= 9, "{} measured libraries", out.len());
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// The image a measured file names, from the store, held to the sha256 the file records.
fn image_of(doc: &Value) -> Vec<u8> {
    let firmware = doc["image"]["firmware"].as_str().expect("a firmware");
    let source = doc["image"]["source_path"].as_str().expect("a source path");
    let path = store()
        .join("ps4/firmware")
        .join(firmware)
        .join(source.trim_start_matches('/'));
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(
        doc["image"]["sha256"],
        atlas_shared::sha256(&bytes),
        "{}",
        path.display()
    );
    bytes
}

/// libkernel of 11.00 and the address of each export named, by its NID.
fn libkernel(names: &[&str]) -> (Module, Vec<u64>) {
    let elf = unwrap_self(module("libkernel.sprx")).expect("an ELF");
    let image = SceImage::parse(&elf).expect("an SCE image");
    let module = Module::parse_with(&elf, &load_spec()).expect("a module");
    let at = names
        .iter()
        .map(|n| {
            let id = atlas_shared::nid(n);
            image
                .exports
                .iter()
                .find(|e| e.nid == id && e.is_function)
                .unwrap_or_else(|| panic!("{n} is exported"))
                .address
        })
        .collect();
    (module, at)
}

/// plan.md §2's table on the real module, with the kernel arities of the pinned FreeBSD 11 tree.
/// sceKernelStat: syscall 188 reads two, so a floor of two. sceKernelDebugOutText: truth 2, but only
/// the first is observable (moved to rdx before the vendor syscall 601, in no table), so a floor of
/// one. The control: without the table, sceKernelStat's floor falls, as ps4-abi decision-4 (sigprobe's decision-1) says it must.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn the_regression_table_on_libkernel() {
    let tree = atlas_testkit::pins::freebsd("11").unwrap_or_else(|e| panic!("{e}"));
    let master = tree.join("sys/kern/syscalls.master");
    let text = std::fs::read_to_string(&master)
        .unwrap_or_else(|e| panic!("{}: {e}: run `cargo xtask bootstrap`", master.display()));
    let kernel_arity =
        atlas_external::freebsd::kernel_arity(&atlas_external::freebsd::parse(&text));
    let (module, at) = libkernel(&["sceKernelStat", "sceKernelDebugOutText"]);
    let config = ProbeConfig {
        kernel_arity,
        ..ProbeConfig::default()
    };
    let stat = probe(&module, at[0], &config).expect("probes");
    assert_eq!(stat.arity, Arity::AtLeast(2), "{stat:#?}");
    assert!(stat.ints[1]
        .evidence
        .iter()
        .any(|e| matches!(e, Evidence::PassedToSyscall { nr: 188, .. })));
    let out = probe(&module, at[1], &config).expect("probes");
    assert_eq!(out.arity, Arity::AtLeast(1), "{out:#?}");

    let bare = probe(&module, at[0], &ProbeConfig::default()).expect("probes");
    assert_ne!(bare.arity, Arity::AtLeast(2), "{bare:#?}");
}

/// Every image ps4-abi measured, relocated as the ingest relocates it: of the four types
/// atlas-probe applies, every one applied, and some of each kind; what is left is the words only
/// the loader knows, which the file names (atl-107.79).
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn every_measured_image_has_every_relocation_applied() {
    for (file, doc) in measured() {
        let elf = unwrap_self(image_of(&doc)).expect("an image");
        let module = Module::parse_with(&elf, &load_spec()).expect("parses");
        let summary = check_relocations(&module).unwrap_or_else(|e| panic!("{file}: {e}"));
        assert_eq!(
            module.relocations.len(),
            summary.relative + summary.imports + summary.unapplied,
            "{file}"
        );
        let words: Vec<String> = loader_words(&module)
            .iter()
            .map(|w| format!("{w:#x}"))
            .collect();
        assert_eq!(words.len(), summary.unapplied, "{file}");
        let named: Vec<&str> = doc["image"]["loader_words"]["addresses"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        assert_eq!(words, named, "{file}");
        assert!(
            summary.relative > 0 && summary.imports > 0,
            "{file}: {summary:?}"
        );
    }
}

/// The controls, on libSceIme's real image: a relocation of a type atlas-probe does not apply
/// (TPOFF64, which no module of the store carries), one aimed where nothing is mapped, and the
/// tables read from the wrong base.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn an_image_with_an_unapplied_or_unknown_relocation_is_refused() {
    let elf = unwrap_self(module("libSceIme.sprx")).expect("an image");
    let clean = Module::parse_with(&elf, &load_spec()).expect("parses");
    assert!(check_relocations(&clean).is_ok());

    for r_type in [18, 0x7777] {
        let mut planted = clean.clone();
        planted.relocations[0].kind = RelocKind::Other { r_type };
        let why = check_relocations(&planted).expect_err("refused");
        assert!(why.contains(&format!("1 of type {r_type}")), "{why}");
    }

    let mut unmapped = clean.clone();
    unmapped.relocations[0].offset = 0x7fff_0000_0000;
    let why = check_relocations(&unmapped).expect_err("refused");
    assert!(why.contains("1 of"), "{why}");

    // The convention under test: SCE relocation tables are offsets into PT_SCE_DYNLIBDATA. Read as
    // addresses, the same tags give either no table or relocations nobody applies.
    let mut spec = load_spec();
    for table in &mut spec.relocation_tables {
        table.base = TableBase::Vaddr;
    }
    let wrong = Module::parse_with(&elf, &spec)
        .map_err(|e| e.to_string())
        .and_then(|m| check_relocations(&m).map(|_| m.relocations.len()));
    assert!(wrong.is_err(), "{wrong:?}");
}

/// The ingest refuses the planted image before measuring anything. The planted entry is found by
/// its bytes, as the parse read them, and not through any tag constant. The control is the clean
/// image, which parses with that relocation applied.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn the_ingest_refuses_an_image_with_an_unknown_relocation() {
    let bytes = module("libSceIme.sprx");
    let elf = unwrap_self(bytes.clone()).expect("an image");
    assert_eq!(bytes, elf, "libSceIme.sprx is a plain ELF in the store");
    let clean = Module::parse_with(&elf, &load_spec()).expect("parses");
    let r = clean.relocations[0];
    let RelocKind::Relative { addend } = r.kind else {
        panic!("the first relocation is {:?}", r.kind);
    };
    let mut entry = Vec::new();
    for word in [r.offset, 8, addend as u64] {
        entry.extend_from_slice(&word.to_le_bytes());
    }
    let at: Vec<usize> = elf
        .windows(24)
        .enumerate()
        .filter(|(_, w)| *w == entry.as_slice())
        .map(|(i, _)| i)
        .collect();
    assert_eq!(1, at.len(), "the first relocation's entry, found once");
    let mut planted = elf.clone();
    planted[at[0] + 8..at[0] + 16].copy_from_slice(&0x7777u64.to_le_bytes());

    let s = Scratch::new("formats");
    let path = s.0.join("libSceIme.sprx");
    std::fs::write(&path, &planted).expect("written");
    let options = Options {
        library: "libSceIme".into(),
        firmware: Some("11.00".into()),
        source_path: Some("/system/common/lib/libSceIme.sprx".into()),
        ..Options::default()
    };
    let why = format!("{:?}", ingest(&path, &options).expect_err("refused"));
    assert!(why.contains("1 of type 30583"), "{why}");
}

/// Each retail eboot of the caller corpora in the store.
fn eboots() -> Vec<(String, Vec<u8>)> {
    let corpora = store().join("ps4/callers");
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&corpora).expect("the caller corpora") {
        let dir = entry.expect("an entry").path();
        let id = dir
            .file_name()
            .expect("a name")
            .to_string_lossy()
            .into_owned();
        if id.starts_with("cusa-") {
            let path = dir.join("eboot.bin");
            let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            out.push((id, bytes));
        }
    }
    assert!(!out.is_empty(), "no retail corpus in {}", corpora.display());
    out.sort();
    out
}

/// What is wrong with an image's imports, held to ps4libdoc: `(checked, faults)`. An import of a
/// library ps4libdoc has no table for (the title's own modules) is not checked.
fn import_faults(imports: &[(String, String)], index: &ExportIndex) -> (usize, Vec<String>) {
    let mut checked = 0;
    let mut faults = Vec::new();
    for (nid, library) in imports {
        if !index.knows_library(library) {
            continue;
        }
        checked += 1;
        if let Err(fault) = index.check_import(nid, library) {
            faults.push(format!("{nid} ({library}): {fault:?}"));
        }
    }
    (checked, faults)
}

#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn a_retail_eboot_read_through_unwrap_self_imports_what_ps4libdoc_names() {
    let index = ExportIndex::load(&external()).expect("the index");
    for (id, raw) in eboots() {
        let elf = unwrap_self(raw.clone()).expect("unwraps");
        assert_ne!(raw, elf, "{id}: its eboot is a SELF, not a plain ELF");
        assert!(
            SceImage::parse(&raw).is_err(),
            "{id}: the container itself is no ELF"
        );
        let image = SceImage::parse(&elf).expect("an SCE image");
        let (checked, faults) = import_faults(&image.imports, &index);
        assert!(faults.is_empty(), "{id}: {faults:?}");
        assert!(
            checked * 2 > image.imports.len() && checked > 500,
            "{id}: {checked} of {} imports checked",
            image.imports.len()
        );
        // The call-site reader resolves every import to the same library.
        let sites = callsites::Image::parse(&elf).expect("parses");
        let mut theirs: Vec<(String, String)> = sites
            .imports
            .iter()
            .filter_map(|i| Some((i.nid.clone(), i.library.clone()?)))
            .collect();
        let mut ours = image.imports.clone();
        ours.sort();
        theirs.sort();
        assert_eq!(ours, theirs, "{id}");
    }
}

/// The controls: an import with one character of its NID changed, one named under another library,
/// and the eboot with its payload shifted by 8 bytes, so that the rebuilt image is not the one the
/// container carries.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn a_wrong_nid_a_wrong_library_or_a_misread_container_is_seen() {
    let index = ExportIndex::load(&external()).expect("the index");
    let (id, raw) = eboots().remove(0);
    let image = SceImage::parse(&unwrap_self(raw.clone()).expect("unwraps")).expect("an image");
    let (nid, library) = image
        .imports
        .iter()
        .find(|(n, l)| index.check_import(n, l).is_ok())
        .cloned()
        .expect("an import ps4libdoc names");

    let mut changed = nid.clone().into_bytes();
    changed[0] = if changed[0] == b'A' { b'B' } else { b'A' };
    let changed = String::from_utf8(changed).expect("ASCII");
    let (_, faults) = import_faults(&[(changed, library.clone())], &index);
    assert_eq!(1, faults.len());
    let other = if library == "libkernel" {
        "libSceIme"
    } else {
        "libkernel"
    };
    assert!(matches!(
        index.check_import(&nid, other),
        Err(ImportFault::OtherLibrary(_))
    ));

    let mut shifted = raw.clone();
    shifted[0x1000..].rotate_right(8);
    let seen = unwrap_self(shifted)
        .map_err(|e| e.to_string())
        .and_then(|elf| SceImage::parse(&elf).map_err(|e| e.to_string()))
        .map(|image| import_faults(&image.imports, &index));
    match seen {
        Err(_) => {}
        Ok((checked, faults)) => assert!(
            checked == 0 || !faults.is_empty(),
            "{id}: a shifted container still gave {checked} named imports"
        ),
    }
}

/// callsites keeps what an image imports apart from what it exports: an import resolves through
/// DT_SCE_IMPORT_LIB and DT_SCE_NEEDED_MODULE only. The control rewrites, in libSceIme's real
/// image, the tag naming one import's library (then its module) to the export (then the
/// module-info) tag with the same id and name; the import then resolves to no library (module).
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn an_import_never_resolves_through_an_export_librarys_id() {
    use atlas_shared::sce::{
        DT_SCE_EXPORT_LIB, DT_SCE_IMPORT_LIB, DT_SCE_MODULE_INFO, DT_SCE_NEEDED_MODULE,
    };
    let elf = module("libSceIme.sprx");
    let clean = callsites::Image::parse(&elf).expect("parses");
    let import = clean
        .imports
        .iter()
        .find(|i| i.library.as_deref() == Some("libkernel"))
        .expect("libSceIme imports libkernel");
    let parts: Vec<&str> = import.raw.split('#').collect();
    let lib_id = atlas_image::sce::decode_id(parts[1]).expect("a library id");
    let mod_id = atlas_image::sce::decode_id(parts[2]).expect("a module id");

    let u64_at = |d: &[u8], at: usize| u64::from_le_bytes(d[at..at + 8].try_into().unwrap());
    let u16_at = |d: &[u8], at: usize| usize::from(u16::from_le_bytes([d[at], d[at + 1]]));
    let (phoff, phentsize, phnum) = (
        u64_at(&elf, 0x20) as usize,
        u16_at(&elf, 0x36),
        u16_at(&elf, 0x38),
    );
    let dynamic = (0..phnum)
        .map(|i| phoff + i * phentsize)
        .find(|&at| u32::from_le_bytes(elf[at..at + 4].try_into().unwrap()) == 2)
        .map(|at| {
            (
                u64_at(&elf, at + 8) as usize,
                u64_at(&elf, at + 32) as usize,
            )
        })
        .expect("PT_DYNAMIC");
    let retag = |from: u64, to: u64, id: u64| -> Vec<u8> {
        let mut out = elf.clone();
        let entry = (0..dynamic.1 / 16)
            .map(|i| dynamic.0 + i * 16)
            .find(|&at| u64_at(&elf, at) == from && u64_at(&elf, at + 8) >> 48 == id)
            .expect("the tag naming the import's id");
        out[entry..entry + 8].copy_from_slice(&to.to_le_bytes());
        out
    };
    let find = |image: &callsites::Image| {
        image
            .imports
            .iter()
            .find(|i| i.raw == import.raw)
            .map(|i| (i.library.clone(), i.module.clone()))
            .expect("still imported")
    };
    assert_eq!(
        (Some("libkernel".to_string()), import.module.clone()),
        find(&clean)
    );
    assert!(import.module.is_some());

    let lib = retag(DT_SCE_IMPORT_LIB, DT_SCE_EXPORT_LIB, lib_id);
    let seen = find(&callsites::Image::parse(&lib).expect("parses"));
    assert_eq!((None, import.module.clone()), seen);

    let module = retag(DT_SCE_NEEDED_MODULE, DT_SCE_MODULE_INFO, mod_id);
    let seen = find(&callsites::Image::parse(&module).expect("parses"));
    assert_eq!((Some("libkernel".to_string()), None), seen);
}

/// SIG-3's milestone: sceKernelStat runs, through the worker it calls, to syscall 188 with its first
/// argument still in rdi; sceKernelFstat to 189. Each is the other's control: the number read at the
/// stop is the function's own.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn sce_kernel_stat_runs_to_its_syscall() {
    let (module, at) = libkernel(&["sceKernelStat", "sceKernelFstat"]);
    for (entry, want) in [(at[0], 188), (at[1], 189)] {
        let mut s = Sandbox::new(&module, 100_000).expect("a sandbox");
        s.enter(entry);
        s.set_reg(x86jit_core::Reg::Rdi, 0x1234_5678);
        let stop = loop {
            match s.run() {
                Stop::Call { .. } => continue,
                other => break other,
            }
        };
        assert_eq!(stop, Stop::Syscall, "from {entry:#x}");
        assert_eq!(s.reg(x86jit_core::Reg::Rax), want, "from {entry:#x}");
        assert_eq!(s.reg(x86jit_core::Reg::Rdi), 0x1234_5678);
    }
}

/// The reference's klogs (orbdata's, masked by the user-id rule, decision-14) are what the cut
/// gives from the raw captures in the store, byte for byte
/// ([`atlas_measure::hardware::verify_raw`]). The control: a copy with one klog's user-id token
/// put back to a number is refused.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn the_references_klogs_are_their_raw_captures_masked() {
    let theirs = atlas_testkit::reference::root().join("hardware");
    let raw = store().join("hardware");
    let n = atlas_measure::hardware::verify_raw(&theirs, &raw)
        .unwrap_or_else(|e| panic!("the reference's klogs: {e}"));
    assert!(n > 0, "no klog checked");
    let s = Scratch::new("unmasked-hardware");
    let copy = s.0.join("hardware");
    let planted = copy_planted(&theirs, &copy);
    assert!(planted, "no klog holds a masked user id");
    let err = atlas_measure::hardware::verify_raw(&copy, &raw)
        .expect_err("a klog the cut did not write is refused");
    assert!(err.contains("filtered to"), "{err}");
}

/// Every value the reference knows from a module's file is what the store's file gives
/// ([`atlas_measure::hardware::verify_images`]). The control: a copy that says another sha256, and
/// one that says another value, are refused.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn the_references_values_from_a_module_file_are_the_files() {
    use atlas_measure::hardware::verify_images;
    let theirs = atlas_testkit::reference::root().join("hardware");
    let n = verify_images(&theirs, &store()).unwrap_or_else(|e| panic!("the reference: {e}"));
    assert!(n > 0, "no value checked");
    for (key, faulty) in [("sha256", "another sha256"), ("bytes", "does not give")] {
        let s = Scratch::new(&format!("module-file-{key}"));
        let copy = s.0.join("hardware");
        assert!(
            copy_with_one_value(&theirs, &copy, key),
            "no value to change"
        );
        let err = verify_images(&copy, &store()).expect_err("a changed value is refused");
        assert!(err.contains(faulty), "{err}");
    }
}

/// `from`'s records copied to `to`, `key` of the first value known from a module's segment changed:
/// whether one was.
fn copy_with_one_value(from: &Path, to: &Path, key: &str) -> bool {
    let mut changed = false;
    std::fs::create_dir_all(to).expect("mkdir");
    for entry in std::fs::read_dir(from).expect("hardware/") {
        let path = entry.expect("an entry").path();
        let dest = to.join(path.file_name().expect("a name"));
        if path.is_dir() {
            changed |= copy_with_one_value(&path, &dest, key);
            continue;
        }
        let mut bytes = std::fs::read(&path).expect("read");
        if !changed && path.extension().is_some_and(|e| e == "json") {
            let mut doc: Value = serde_json::from_slice(&bytes).expect("json");
            let mut all = doc["corroboration"].as_array_mut().into_iter().flatten();
            let of_a_segment = |c: &&mut Value| {
                let reads = c["source"]["reads"].as_str();
                reads.is_some_and(|r| r.starts_with("segment_size"))
            };
            if let Some(c) = all.find(of_a_segment) {
                let held = if key == "bytes" {
                    &mut c[key]
                } else {
                    &mut c["source"][key]
                };
                let was = held.as_str().expect("hex");
                let last = if was.ends_with('0') { "1" } else { "0" };
                *held = format!("{}{last}", &was[..was.len() - 1]).into();
                changed = true;
                bytes = serde_json::to_vec(&doc).expect("json");
            }
        }
        std::fs::write(&dest, &bytes).expect("write");
    }
    changed
}

/// `from` copied to `to`, the first klog's first `user id <user>` written as a number instead:
/// whether one was.
fn copy_planted(from: &Path, to: &Path) -> bool {
    let mut planted = false;
    std::fs::create_dir_all(to).expect("mkdir");
    for entry in std::fs::read_dir(from).expect("hardware/") {
        let path = entry.expect("an entry").path();
        let dest = to.join(path.file_name().expect("a name"));
        if path.is_dir() {
            planted |= copy_planted(&path, &dest);
            continue;
        }
        let bytes = std::fs::read(&path).expect("read");
        let text = String::from_utf8_lossy(&bytes);
        if !planted
            && path.extension().is_some_and(|e| e == "klog")
            && text.contains("user id <user>")
        {
            std::fs::write(&dest, text.replacen("user id <user>", "user id 1", 1)).expect("write");
            planted = true;
        } else {
            std::fs::write(&dest, &bytes).expect("write");
        }
    }
    planted
}

/// Every file under `dir`, at any depth, sorted.
fn files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            files_under(&path, out);
        } else {
            out.push(path);
        }
    }
    out.sort();
}

/// The tables of modules in libSceSysmodule's image, each as the names of its rows, in the order of
/// their addresses. A row is 0x40 bytes: at +0x10 a pointer to the module's name, which a relocation
/// gives, and at +0x18 the name's length with its NUL. Rows without a name lie between them, so a
/// table goes on over a gap of up to 0x500 bytes; the two tables are 0x4000 apart.
fn module_tables(elf: &[u8]) -> Vec<Vec<String>> {
    const ROW: u64 = 0x40;
    let sce = SceImage::parse(elf).expect("libSceSysmodule parses");
    let module = Module::parse_with(elf, &sce.load_spec()).expect("its module");
    let bytes = |at: u64, len: usize| {
        let segment = module.segment_at(at).ok()?;
        let from = usize::try_from(at - segment.vaddr).ok()?;
        segment.data.get(from..from.checked_add(len)?)
    };
    let mut rows: Vec<(u64, String)> = module
        .relocations
        .iter()
        .filter_map(|r| {
            let RelocKind::Relative { addend } = r.kind else {
                return None;
            };
            let length = u64::from_le_bytes(bytes(r.offset + 8, 8)?.try_into().ok()?);
            let length = usize::try_from(length)
                .ok()
                .filter(|n| (4..=64).contains(n))?;
            let (nul, name) = bytes(u64::try_from(addend).ok()?, length)?.split_last()?;
            let name = std::str::from_utf8(name).ok()?;
            (*nul == 0 && name.starts_with("lib")).then(|| (r.offset - 0x10, name.to_string()))
        })
        .collect();
    rows.sort();
    let mut tables: Vec<Vec<String>> = Vec::new();
    let mut last = None;
    for (at, name) in rows {
        let goes_on = last.is_some_and(|l| (at - l) % ROW == 0 && at - l <= 0x500);
        last = Some(at);
        match tables.last_mut() {
            Some(table) if goes_on => table.push(name),
            _ => tables.push(vec![name]),
        }
    }
    tables
}

/// atl-107.91: the image that `module_cache::own_image` gives a PS5 library is the one that PS5's
/// libSceSysmodule loads for a PS5 program. Its image has two tables of modules and imports
/// sceKernelIsPs4Process, by which it takes the first for a PS4 program and the second for a PS5
/// one (read in the code of 13.60; which table is taken is not read here). For each module with a
/// native file, on both PS5 firmwares of the store: the second table names the native file, the
/// first names none, and each library that the file exports is measured from it. The plain file of
/// such a module is in the second table for libSceNgs2 and libSceSaveData alone.
/// The controls: the rule over the same files without the native ones gives images that the second
/// table does not name, and libSceAudioOut, which has a plain file only, is measured from that.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn a_ps5_library_s_image_is_the_one_that_libscesysmodule_loads_for_a_ps5_program() {
    use atlas_measure::module_cache::{firmware_dir, own_image, LIBRARY_DIRS, NATIVE};
    use std::collections::{BTreeMap, BTreeSet};
    let store = store();
    for firmware in ["13.60", "7.00"] {
        let root = firmware_dir(&store, "ps5", firmware);
        let read = |path: PathBuf| {
            let raw = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            unwrap_self(raw).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        };
        let elf = read(root.join(LIBRARY_DIRS[0]).join("libSceSysmodule.sprx"));
        let parsed = SceImage::parse(&elf).expect("parses");
        let asks = atlas_shared::nid("sceKernelIsPs4Process");
        assert!(parsed.imports.iter().any(|(n, _)| *n == asks), "{firmware}");
        let tables = module_tables(&elf);
        let [ps4, ps5] = &tables[..] else {
            panic!("{firmware}: {} tables of modules", tables.len())
        };
        let (ps4, ps5): (BTreeSet<&String>, BTreeSet<&String>) =
            (ps4.iter().collect(), ps5.iter().collect());
        assert!(ps4.len() > 200 && ps5.len() > 200, "{firmware}");
        assert!(ps4.iter().all(|n| !n.ends_with(".native")), "{ps4:?}");

        let mut natives = 0;
        let mut plain_too = BTreeSet::new();
        let mut without = 0;
        for dir in LIBRARY_DIRS {
            let dir = root.join(dir);
            // The files that matter here: the native ones, each one's plain file, and the control's.
            let mut exports: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for entry in std::fs::read_dir(&dir).expect("the store").flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                let twin = name.strip_suffix(".sprx").map(|n| format!("{n}{NATIVE}"));
                let has_twin = twin.is_some_and(|t| dir.join(t).is_file());
                if name.ends_with(NATIVE) || has_twin || name == "libSceAudioOut.sprx" {
                    let image = SceImage::parse(&read(entry.path()));
                    exports.insert(name, image.expect("parses").libraries);
                }
            }
            let files: Vec<&str> = exports.keys().map(String::as_str).collect();
            let plain: Vec<&str> = files
                .iter()
                .copied()
                .filter(|f| !f.ends_with(NATIVE))
                .collect();
            let of = |library: &str, files: &[&str]| {
                own_image(library, files, |f| exports[f].iter().any(|l| l == library))
                    .map(str::to_string)
            };
            for file in files.iter().filter(|f| f.ends_with(NATIVE)) {
                natives += 1;
                let name = file.trim_end_matches(".sprx").to_string();
                assert!(ps5.contains(&name), "{firmware}: PS5's table has no {name}");
                let alone = file.trim_end_matches(NATIVE).to_string();
                if ps5.contains(&alone) {
                    plain_too.insert(alone.clone());
                }
                assert!(!exports[*file].is_empty(), "{file} exports no library");
                for library in &exports[*file] {
                    assert_eq!(Some(file.to_string()), of(library, &files), "{library}");
                    if let Some(image) = of(library, &plain) {
                        without += 1;
                        assert_eq!(image, format!("{alone}.sprx"));
                    }
                }
            }
            if files.contains(&"libSceAudioOut.sprx") {
                let image = of("libSceAudioOut", &files);
                assert_eq!(image.as_deref(), Some("libSceAudioOut.sprx"));
                assert!(ps5.contains(&"libSceAudioOut".to_string()));
            }
        }
        assert_eq!(natives, 17, "{firmware}");
        assert!(
            without > 5,
            "{firmware}: the control took {without} plain files"
        );
        assert_eq!(
            plain_too.iter().map(String::as_str).collect::<Vec<_>>(),
            ["libSceNgs2", "libSceSaveData"],
            "{firmware}"
        );
    }
}

/// A NID as [`atlas_shared::nid`] makes it, but of SHA-1 over the name alone, without the suffix
/// appended: the control's hash.
fn nid_without_suffix(name: &str) -> String {
    use sha1::{Digest, Sha1};
    let digest = Sha1::digest(name.as_bytes());
    let v = u64::from_le_bytes(digest[..8].try_into().expect("8 bytes"));
    let a = atlas_shared::SCE_ALPHABET;
    let mut out: String = (0..10)
        .map(|i| char::from(a[((v >> (58 - 6 * i)) & 63) as usize]))
        .collect();
    out.push(char::from(a[((v & 15) << 2) as usize]));
    out
}

/// ATL-66.4, decision-20 (one NID list): PS5 hashes a name into its NID as PS4 does. Over the first
/// PS5 dump (`<store>/ps5/firmware/7.00`), every name ps4libdoc gives an export of a library at the
/// same console path, hashed by atlas-shared's `nid`, is looked for among the NIDs the PS5 image
/// exports under that library: of the 19,935 names the module tables of 209 PS5 modules list,
/// 17,297 do (3,120 of libkernel, over libkernel.sprx, _sys and _web); the PS5 image does not
/// export the rest. The control: the same names hashed without the suffix give none.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn names_whose_hash_is_known_give_the_ps5_dumps_nids() {
    let dump = store().join("ps5/firmware/7.00");
    let external = external();
    let mut all = Vec::new();
    files_under(&dump, &mut all);
    let (mut named, mut found, mut bare, mut modules) = (0usize, 0usize, 0usize, 0usize);
    let mut kernel = 0usize;
    for path in &all {
        let rel = path.strip_prefix(&dump).expect("below the dump");
        let console = format!("/{}", rel.to_string_lossy());
        if !external
            .join(format!("{}.json", console.trim_start_matches('/')))
            .is_file()
        {
            continue;
        }
        let elf = unwrap_self(std::fs::read(path).expect("read")).expect("an ELF");
        let image = SceImage::parse(&elf).expect("an SCE image");
        if image.platform != atlas_image::sce::Platform::Ps5 {
            // store.prx, laid out for PS4 (ATL-66.2): not PS5's.
            continue;
        }
        modules += 1;
        for library in &image.libraries {
            let exported: std::collections::BTreeSet<&str> = image
                .exports
                .iter()
                .filter(|e| &e.library == library)
                .map(|e| e.nid.as_str())
                .collect();
            let known = atlas_external::known::known_names(library, &console, &external)
                .expect("ps4libdoc's names");
            // The names its module table lists for that library; ps4libdoc's list of known names,
            // which names no module, is left out.
            for (id, k) in known.iter().filter(|(_, k)| k.file != "known-names.json") {
                named += 1;
                assert_eq!(id, &atlas_shared::nid(&k.name), "{}", k.name);
                if exported.contains(id.as_str()) {
                    found += 1;
                    if library == "libkernel" {
                        kernel += 1;
                    }
                }
                bare += usize::from(exported.contains(nid_without_suffix(&k.name).as_str()));
            }
        }
    }
    eprintln!(
        "{modules} PS5 modules with a ps4libdoc table: {named} names, {found} give a NID the PS5 \
         image exports ({kernel} of libkernel); without the suffix {bare}"
    );
    assert_eq!(
        (modules, named, found, kernel),
        (209, 19_935, 17_297, 3_120),
        "the dump's counts"
    );
    assert_eq!(
        0, bare,
        "names hashed without the suffix gave the dump's NIDs"
    );
}

/// Decision-30 on the console's images: at every watched call site and every syscall instruction
/// of every image of PS4 11.00 and PS5 7.00 (each distinct image once) whose function decodes,
/// where the enumeration of at most 64 paths the scan once read gives its paths, the merged walk
/// the scan reads now gives the same states with the same path counts and the same readings of the
/// site's positions (tests/support/merged.rs). The control: the same walk with every state taken
/// as one differs at every site the paths give more than one state.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn the_merged_walk_reads_every_site_the_enumeration_read_alike() {
    for (platform, firmware, loader) in [
        ("ps4", "11.00", atlas_image::sce::Platform::Ps4),
        ("ps5", "7.00", atlas_image::sce::Platform::Ps5),
    ] {
        let mut files = Vec::new();
        files_under(
            &store().join(platform).join("firmware").join(firmware),
            &mut files,
        );
        let mut seen = std::collections::BTreeSet::new();
        let mut faults = Vec::new();
        let mut t = support::merged::Tally::default();
        for path in &files {
            let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let Ok(elf) = unwrap_self(bytes.clone()) else {
                continue;
            };
            let Ok(image) = SceImage::parse(&elf) else {
                continue;
            };
            if image.platform != loader || !seen.insert(atlas_shared::sha256(&bytes)) {
                continue;
            }
            let module = Module::parse_with(&elf, &image.load_spec())
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let before = faults.len();
            t += support::merged::image(&elf, &module, &image, &mut faults);
            for f in &mut faults[before..] {
                *f = format!("{}: {f}", path.display());
            }
        }
        assert_eq!(faults, Vec::<String>::new(), "{platform}");
        assert!(seen.len() > 300, "{platform}: {} images", seen.len());
        assert!(t.read > 2000, "{platform}: {t:?}");
        assert_eq!(t.agree, t.read, "{platform}: {t:?}");
        assert!(t.several > 100, "{platform}: {t:?}");
        assert_eq!(t.control_differs, t.several, "{platform}: {t:?}");
        eprintln!("{platform}: {} images, {t:?}", seen.len());
    }
}

/// Every file below `dir`, by its path there with `/`, sorted.
fn every_file(dir: &Path, root: &Path, out: &mut Vec<String>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            every_file(&p, root, out);
        } else if let Ok(rel) = p.strip_prefix(root) {
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

/// decision-31 (ATL-100.5, layout (e)) on the store's firmware of each platform: the identity
/// kind's files made from every image of it hold to their rules, a rule over whatever the images
/// hold, never a recording: every file reads back and is valid, the files held to one another
/// (every class a function names holds it at its level, every member listed by its image's file);
/// every image of the platform has its file and only the other platform's images and the files that
/// are no image are noted; there are classes; and the files are the same whatever the order of the
/// images. The control, a planted broken copy: a class member taken out of the class file is
/// refused.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn the_identity_files_of_the_stores_firmware_hold_to_their_rules() {
    use atlas_image::sce::Platform;
    use atlas_measure::identity::file;
    for (platform, firmware) in [(Platform::Ps4, "11.00"), (Platform::Ps5, "7.00")] {
        let dir = store()
            .join(platform.name())
            .join("firmware")
            .join(firmware);
        let mut paths = Vec::new();
        every_file(&dir, &dir, &mut paths);
        paths.sort();
        let started = std::time::Instant::now();
        let made = file::platform(
            &dir,
            &paths,
            platform,
            firmware,
            &std::collections::BTreeMap::new(),
        )
        .unwrap_or_else(|e| panic!("{}: {e}", platform.name()));
        let took = started.elapsed();
        let p = platform.name();
        assert!(made.images > 300, "{p}: {} images", made.images);
        assert_eq!(made.files.len(), made.images + 1, "{p}");
        assert_eq!(made.images + made.notes.len(), paths.len(), "{p}");
        assert!(
            made.notes
                .iter()
                .all(|n| n.contains(" is laid out for ") || n.contains(" is no Sony image")),
            "{p}: {:?}",
            made.notes
        );
        let mut classes = None;
        let mut files = Vec::new();
        for (rel, text) in &made.files {
            let doc = atlas_format::identity::assemble(&serde_json::from_str(text).expect("JSON"))
                .unwrap_or_else(|e| panic!("{p} {rel}: {e}"));
            if *rel == file::classes_rel() {
                classes = Some(doc);
            } else {
                files.push((rel.clone(), doc));
            }
        }
        let classes = classes.expect("a class file");
        assert_eq!(
            atlas_format::validate::check_identity_files(&classes, &files),
            Vec::new(),
            "{p}"
        );
        let count = classes["identity"]["counts"]["classes"].as_u64().unwrap();
        assert!(count > 1000, "{p}: {count} classes");
        let size: usize = made.files.values().map(String::len).sum();
        eprintln!(
            "{p}: {} images, {count} classes, {} file(s) of {size} bytes, the class file {} bytes, \
             in {took:?}",
            made.images,
            made.files.len(),
            made.files[&file::classes_rel()].len()
        );
        // The same whatever the order of the images.
        let mut backward = paths.clone();
        backward.reverse();
        let again = file::platform(
            &dir,
            &backward,
            platform,
            firmware,
            &std::collections::BTreeMap::new(),
        )
        .expect("made again");
        assert!(again.files == made.files, "{p}: another order, other files");
        // The control: a member of a class taken out of the class file.
        let mut broken = classes.clone();
        let class = broken["identity"]["classes"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|c| c.get("identical").is_some())
            .expect("a class with an identical member");
        class["identical"].as_array_mut().unwrap().remove(0);
        if class["identical"].as_array().unwrap().is_empty() {
            class.as_object_mut().unwrap().remove("identical");
        }
        assert!(
            !atlas_format::validate::check_identity_files(&broken, &files).is_empty(),
            "{p}"
        );
    }
}

/// What the runs of `structures` (a library's `structures.json`) and its reading say of the same
/// instruction: how many of the runs' accesses are at an instruction the reading reached through
/// the same argument, how many are not, and the first whose offset no reading of it has, or that is
/// at no instruction of an argument whose every use the reading says it followed.
fn runs_and_reading(
    structures: &serde_json::Map<String, Value>,
    reading: &atlas_format::reach::Reach,
) -> (usize, usize, Option<String>) {
    use atlas_format::reach::Direction;
    let (mut read, mut unread) = (0, 0);
    for (key, layout) in structures {
        // A layout of another image's function, or of what a function returns.
        if layout.get("only_in").is_some() {
            continue;
        }
        let (Some(nid), Some(arg)) = (
            layout["from"]["function_nid"].as_str(),
            layout["from"]["arg"].as_u64(),
        ) else {
            continue;
        };
        let arguments: Vec<_> = reading
            .functions
            .iter()
            .filter(|f| f.nids.iter().any(|n| n == nid))
            .flat_map(|f| &f.arguments)
            .filter(|a| u64::from(a.arg) == arg)
            .collect();
        // One the reading does not list of a function it read is not used at all.
        let read_it = reading
            .functions
            .iter()
            .any(|f| f.nids.iter().any(|n| n == nid));
        let whole = read_it && arguments.iter().all(|a| a.is_whole());
        let known: Vec<_> = arguments.iter().flat_map(|a| &a.accesses).collect();
        for run in layout["accesses"].as_array().into_iter().flatten() {
            let at = run["at"].as_str().expect("an instruction");
            let direction = match run["access"].as_str() {
                Some("read") => Direction::Read,
                Some("write") => Direction::Write,
                _ => continue,
            };
            let there: Vec<_> = known
                .iter()
                .filter(|a| format!("{:#x}", a.at) == at && a.access == direction)
                .collect();
            if there.is_empty() && whole {
                let what = format!("{key}: at {at} a run {}", run["access"]);
                let said = "and the reading followed every use and has none there";
                return (read, unread, Some(format!("{what}, {said}")));
            }
            if there.is_empty() {
                unread += 1;
                continue;
            }
            read += 1;
            let offset = run["offset"].as_i64().expect("an offset");
            // The bytes the run saw there: one turn of a string instruction, or all.
            let width = run["width"].as_u64().expect("a width");
            let same = there.iter().any(|a| {
                let apart = offset.wrapping_sub(a.offset).unsigned_abs();
                let offsets = apart == 0 || a.steps.iter().any(|s| apart % s == 0);
                offsets && a.width == width
            });
            if !same {
                return (
                    read,
                    unread,
                    Some(format!(
                        "{key}: at {at} a run {} {width} bytes at offset {offset}, and the reading \
                         at {:?}",
                        run["access"],
                        there
                            .iter()
                            .map(|a| (a.offset, a.width, &a.steps))
                            .collect::<Vec<_>>()
                    )),
                );
            }
        }
    }
    (read, unread, None)
}

/// The first export of `library` the reading finds an access of through a register past the ceiling
/// `most` gives its NID, and how many have an access and a ceiling.
fn past_a_ceiling(
    reading: &atlas_format::reach::Reach,
    most: &dyn Fn(&str) -> Option<u8>,
) -> (usize, Option<String>) {
    let mut held = 0;
    for f in &reading.functions {
        let accessed = f.arguments.iter().filter(|a| !a.accesses.is_empty());
        let Some(last) = accessed.map(|a| a.arg).max() else {
            continue;
        };
        for nid in &f.nids {
            let Some(most) = most(nid) else { continue };
            held += 1;
            if last >= most {
                return (
                    held,
                    Some(format!("{nid}: argument {last}, and it takes {most}")),
                );
            }
        }
    }
    (held, None)
}

/// atl-107.87: every library's reading held to its runs, both platforms: at each instruction both
/// reached through the same argument, the offsets are the same (or a multiple of an index's step
/// apart) and so are the widths, no run has an access that an argument followed whole lacks, or one
/// not listed, and every file is valid. No function has an access through a register past the
/// ceiling its callers gave it, which bounds what an import takes. The controls: a reading whose accesses are moved, one whose
/// widths are others, one that lost them without a word and one that does not list the arguments
/// are named as different.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn the_reading_of_the_code_and_the_runs_give_the_same_offsets() {
    for platform in ["ps4", "ps5"] {
        let root = atlas_testkit::reference::root()
            .join("measured")
            .join(platform);
        let (mut read, mut unread, mut size, mut controlled) = (0, 0, 0, false);
        // Functions held to their ceilings, and libraries that would not hold to one less.
        let (mut bounded, mut lowered) = (0, 0);
        let started = std::time::Instant::now();
        let mut ceilings = atlas_measure::reach::Ceilings::default();
        for library in atlas_format::layout::libraries(&root) {
            let doc = atlas_format::layout::read(&root, &library).expect("reads");
            let firmware = doc["image"]["firmware"].as_str().expect("a firmware");
            ceilings.add(&library, &doc, firmware);
        }
        assert_ne!(ceilings, atlas_measure::reach::Ceilings::default());
        for library in atlas_format::layout::libraries(&root) {
            let doc = atlas_format::layout::read(&root, &library).expect("reads");
            let image = &doc["image"];
            let path = store()
                .join(platform)
                .join("firmware")
                .join(image["firmware"].as_str().expect("a firmware"))
                .join(
                    image["source_path"]
                        .as_str()
                        .expect("a source path")
                        .trim_start_matches('/'),
                );
            let text = atlas_measure::reach::file::library(&path, &library, &ceilings)
                .unwrap_or_else(|e| panic!("{platform} {library}: {e}"));
            size += text.len();
            let file: Value = serde_json::from_str(&text).expect("JSON");
            let back = atlas_format::reach::assemble(&file).expect("reads back");
            assert_eq!(
                atlas_format::validate::check_reach_file(&back),
                Vec::new(),
                "{platform} {library}"
            );
            // What is compared is the whole reading, the arguments the file does not list with it.
            let raw = std::fs::read(&path).expect("the image");
            let reading = atlas_measure::reach::file::reading(raw, "", &library, &ceilings)
                .unwrap_or_else(|e| panic!("{platform} {library}: {e}"));
            assert_eq!(image["sha256"], reading.sha256.as_str(), "{library}");
            let (n, past) =
                past_a_ceiling(&reading, &|nid| ceilings.of(Some(library.as_str()), nid));
            assert_eq!(past, None, "{platform} {library}");
            bounded += n;
            let one_less = |nid: &str| Some(ceilings.of(Some(library.as_str()), nid)?.max(1) - 1);
            lowered += usize::from(past_a_ceiling(&reading, &one_less).1.is_some());
            let Some(structures) = doc["structures"].as_object() else {
                continue;
            };
            let (r, u, differs) = runs_and_reading(structures, &reading);
            assert_eq!(differs, None, "{platform} {library}");
            read += r;
            unread += u;
            // The control, once a platform: every access moved.
            if r > 0 && !controlled {
                let mut moved = reading.clone();
                for a in moved
                    .functions
                    .iter_mut()
                    .flat_map(|f| &mut f.arguments)
                    .flat_map(|a| &mut a.accesses)
                {
                    a.offset += 1 << 40;
                    a.steps.clear();
                }
                let named = |r: &atlas_format::reach::Reach| {
                    let (_, _, differs) = runs_and_reading(structures, r);
                    differs.expect("a difference")
                };
                assert!(named(&moved).contains("the reading at"));
                let mut wider = reading.clone();
                for a in wider
                    .functions
                    .iter_mut()
                    .flat_map(|f| &mut f.arguments)
                    .flat_map(|a| &mut a.accesses)
                {
                    a.width += 1;
                }
                assert!(named(&wider).contains("the reading at"));
                for a in moved.functions.iter_mut().flat_map(|f| &mut f.arguments) {
                    a.accesses.clear();
                    a.lost.clear();
                    a.handed.clear();
                }
                assert!(named(&moved).contains("has none there"));
                for f in &mut moved.functions {
                    f.arguments.clear();
                }
                assert!(named(&moved).contains("has none there"));
                controlled = true;
            }
        }
        assert!(controlled, "{platform}: no run was compared");
        assert!(
            bounded > 0 && lowered > 0,
            "{platform}: {bounded}, {lowered}"
        );
        assert!(read > 1000, "{platform}: {read} accesses compared");
        eprintln!(
            "{platform}: {read} accesses of the runs at an instruction the reading reached, each at \
             its offset; {unread} at one it did not; {size} bytes, in {:?}",
            started.elapsed()
        );
    }
}
