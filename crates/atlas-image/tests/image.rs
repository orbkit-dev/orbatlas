// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! An image's imports, GOT slots, PLT entries, function starts and code references
//! (`callsites`, ps4-abi ABI-19), and the image read once for naming its code (`image`, ps4-abi ABI-74, ABI-79), on
//! tiny.c and tiny_caller.c, whose calls the sources say (ATL-5.5). ps4-abi checked these on the
//! console's libSceSaveData; here the answers are known by construction. ⚠ The pinned LLVM is
//! required, never skipped.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::OnceLock;

use atlas_image::callsites::{self, Class};
use atlas_image::image::{Image, Naming};
use atlas_image::sce::{nid, SceImage};
use iced_x86::{Decoder, DecoderOptions, FlowControl};

fn scratch(what: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("atlas-image-image-{what}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

const UNWIND: [&str; 2] = ["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"];

fn built(what: &str, build: impl FnOnce(&std::path::Path) -> Result<PathBuf, String>) -> Vec<u8> {
    let dir = scratch(what);
    let path = build(&dir).unwrap_or_else(|e| panic!("{e}"));
    let raw = std::fs::read(path).expect("the module");
    std::fs::remove_dir_all(&dir).ok();
    raw
}

/// tiny.c with `.eh_frame_hdr`, which lists its hidden functions' starts.
fn tiny() -> &'static Vec<u8> {
    static RAW: OnceLock<Vec<u8>> = OnceLock::new();
    RAW.get_or_init(|| built("tiny", |d| atlas_testkit::sce::build(d, &UNWIND)))
}

/// tiny.c without it: the control.
fn bare() -> &'static Vec<u8> {
    static RAW: OnceLock<Vec<u8>> = OnceLock::new();
    RAW.get_or_init(|| built("bare", |d| atlas_testkit::sce::build(d, &[])))
}

fn caller() -> &'static Vec<u8> {
    static RAW: OnceLock<Vec<u8>> = OnceLock::new();
    RAW.get_or_init(|| built("caller", atlas_testkit::sce::build_caller))
}

fn export(raw: &[u8], name: &str) -> u64 {
    SceImage::parse(raw)
        .expect("an SCE image")
        .exports
        .iter()
        .find(|e| e.nid == nid(name) && e.is_function)
        .unwrap_or_else(|| panic!("{name} is exported"))
        .address
}

/// The direct call targets of the function at `address`, in order.
fn calls(image: &Image, address: u64) -> Vec<u64> {
    atlas_probe::disassemble(image.module(), address, 1000)
        .expect("lists")
        .iter()
        .filter_map(|i| {
            let insn = Decoder::with_ip(64, &i.bytes, i.address, DecoderOptions::NONE).decode();
            (insn.flow_control() == FlowControl::Call && insn.near_branch_target() != 0)
                .then(|| insn.near_branch_target())
        })
        .collect()
}

/// tiny_caller.c: sceTinyTakesPath is called once by sceTinyCallerOne and once by sceTinyCallerTwo,
/// sceTinyPassesSecond once by sceTinyCallerTwo, each through its PLT entry; the GOT slot of each
/// is filled by one JUMP_SLOT. The control: asking for nothing finds nothing.
#[test]
fn the_callers_sites_are_the_calls_its_source_makes() {
    let raw = caller();
    let img = callsites::Image::parse(raw).expect("parses");
    let index = |name: &str| {
        let found: Vec<usize> = img
            .imports
            .iter()
            .enumerate()
            .filter(|(_, e)| e.nid == nid(name))
            .map(|(i, _)| i)
            .collect();
        assert_eq!(1, found.len(), "{name}: {:?}", img.imports);
        found[0]
    };
    let takes = index("sceTinyTakesPath");
    let e = &img.imports[takes];
    assert_eq!(Some("libSceTiny"), e.library.as_deref());
    assert_eq!(Some("libSceTiny"), e.module.as_deref());
    assert_eq!(1, e.slots.len(), "{e:?}");
    assert!(e.raw.starts_with(&format!("{}#", nid("sceTinyTakesPath"))));
    let plt = img.plt_entries();
    assert_eq!(1, plt[&e.slots[0]].len(), "{plt:?}");

    let functions = img.functions();
    let bounds = |name: &str| {
        let at = export(raw, name);
        *functions
            .iter()
            .find(|f| f.0 == at)
            .unwrap_or_else(|| panic!("{name} at {at:#x} in {functions:x?}"))
    };
    let one = bounds("sceTinyCallerOne");
    let two = bounds("sceTinyCallerTwo");
    let sites = img.sites(&BTreeSet::from([takes]));
    assert_eq!(
        vec![(Class::Call, Some(one)), (Class::Call, Some(two))],
        sites
            .iter()
            .map(|s| (s.class, s.function))
            .collect::<Vec<_>>(),
        "the PLT stub's own jump is not a site"
    );
    assert!(sites.iter().all(|s| s.import == takes));
    let second = img.sites(&BTreeSet::from([index("sceTinyPassesSecond")]));
    assert_eq!(1, second.len(), "{second:?}");
    assert_eq!(Some(two), second[0].function);

    // gTinyExternal is data: read through its GOT word, which a GLOB_DAT fills, never called.
    let external = &img.imports[img
        .imports
        .iter()
        .position(|e| e.nid == nid("gTinyExternal"))
        .expect("gTinyExternal is imported")];
    assert!(
        external.slots.is_empty() && external.data.len() == 1,
        "{external:?}"
    );

    // The control.
    assert!(img.sites(&BTreeSet::new()).is_empty());
}

#[test]
fn garbage_is_refused_rather_than_read() {
    assert!(callsites::Image::parse(b"").is_err());
    assert!(callsites::Image::parse(&[0x7f, b'E', b'L', b'F', 2, 1, 0, 0]).is_err());
    assert!(callsites::Image::parse(&[0x7f, b'E', b'L', b'F', 1, 1, 0, 0]).is_err());
}

/// `.eh_frame_hdr` is the only account of function boundaries: with it the start of each function
/// the compiler wrote is listed (sceTinyErrnoWrapper is assembly, with no CFI); without it nothing
/// is (the control).
#[test]
fn function_starts_come_from_eh_frame_and_only_from_it() {
    let listed = callsites::Image::parse(tiny()).expect("parses").functions();
    let starts: BTreeSet<u64> = listed.iter().map(|f| f.0).collect();
    for name in ["fnThreeArgs", "sceTinyPassesSecond", "sceTinyTakesPath"] {
        assert!(starts.contains(&export(tiny(), name)), "{name}");
    }
    assert!(listed.iter().all(|(s, e)| s < e));
    assert!(callsites::Image::parse(bare())
        .expect("parses")
        .functions()
        .is_empty());
}

/// ps4-abi ABI-74: sceTinyErrnoWrapper calls the hidden tiny_errno_callee and tiny_errno_location, and
/// nothing else in tiny calls either: each is an unexported start with one caller. The controls:
/// an address inside one is no start, an export is not unexported, and without `.eh_frame_hdr`
/// there are none.
#[test]
fn an_unexported_function_start_is_listed_with_its_callers() {
    let image = Image::read(tiny().clone()).expect("tiny's image");
    let wrapper = export(tiny(), "sceTinyErrnoWrapper");
    assert_eq!(
        image.export_address(&nid("sceTinyErrnoWrapper")),
        Some(wrapper)
    );
    let targets = calls(&image, wrapper);
    assert_eq!(2, targets.len(), "{targets:x?}");
    for &t in &targets {
        let (end, callers) = image
            .unexported(t)
            .unwrap_or_else(|| panic!("{t:#x} is an unexported start"));
        assert!(end > t);
        assert_eq!(1, callers, "{t:#x}");
        assert!(image.unexported_starts().any(|s| s == t));
        assert_eq!(None, image.unexported(t + 1));
    }
    assert_eq!(None, image.unexported(wrapper));
    assert_eq!(None, image.export_address(&nid("tiny_errno_callee")));

    let plain = Image::read(bare().clone()).expect("tiny's image");
    assert_eq!(0, plain.unexported_starts().count());
    assert_eq!(plain.exports(), image.exports());
}

/// fnThreeArgs calls sceTinyHelper through its PLT entry, which the image names by the import; the
/// GOT word of gTinyExternal is named too, and is no PLT entry. The control: fnBumps calls nothing
/// the PLT holds.
#[test]
fn a_call_through_the_plt_is_named_by_its_import() {
    let image = Image::read(tiny().clone()).expect("tiny's image");
    let helper = calls(&image, export(tiny(), "fnThreeArgs"));
    assert!(
        helper.iter().any(|t| image
            .plt()
            .get(t)
            .is_some_and(|(n, _)| n == "sceTinyHelper")),
        "{helper:x?} {:x?}",
        image.plt()
    );
    assert!(image.got().values().any(|(n, _)| n == "gTinyExternal"));
    assert!(!image.plt().values().any(|(n, _)| n == "gTinyExternal"));
    assert!(image
        .imports()
        .iter()
        .any(|i| i.nid == "sceTinyLog" && !i.slots.is_empty()));
    let bumps = calls(&image, export(tiny(), "fnBumps"));
    assert!(bumps.iter().all(|t| !image.plt().contains_key(t)));
}

/// A name comes from `names`, then `more_names`, else the NID; an unexported start from its label,
/// else `fn_<address>`.
#[test]
fn naming_prefers_names_then_more_names_then_the_nid() {
    let more = [("B".to_string(), "second".to_string())].into();
    let naming = Naming {
        names: [("A".to_string(), "first".to_string())].into(),
        more_names: Some(&more),
        labels: [(0x10, "label".to_string())].into(),
    };
    assert_eq!(naming.function("A"), "first");
    assert_eq!(naming.function("B"), "second");
    assert_eq!(naming.function("C"), "C");
    assert_eq!(naming.name("C"), None);
    assert_eq!(naming.unexported(0x10), "label");
    assert_eq!(naming.unexported(0x20), "fn_20");
}
