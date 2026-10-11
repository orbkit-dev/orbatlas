// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The PS5 variant of the image reader (ATL-66.1) on modules the tests build as the 7.00 dump's
//! modules are laid out (atlas-testkit's `build_ps5`, `build_caller_ps5`): the platform read from
//! what the image carries, exports by NID, imports by library and module, the relocations, and the
//! call-site reader over the same tables. Each with its control. ⚠ The pinned LLVM is required, never
//! skipped; no console's file is read here (tests/store.rs reads the dump).

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use atlas_image::callsites;
use atlas_image::image::Image;
use atlas_image::sce::{check_relocations, load_spec, nid, Platform, SceError, SceImage};
use atlas_probe::Module;
use atlas_shared::sce::{
    DT_PS5_IMPORT_LIB, DT_PS5_MODULE_INFO, DT_PS5_NEEDED_MODULE, DT_SCE_FINGERPRINT,
    DT_SCE_IMPORT_LIB, DT_SCE_NEEDED_MODULE, DT_SCE_SYMTABSZ, PT_SCE_DYNLIBDATA,
};

fn scratch(what: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("atlas-image-ps5-{what}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn built(what: &str, build: impl FnOnce(&Path) -> Result<PathBuf, String>) -> Vec<u8> {
    let dir = scratch(what);
    let path = build(&dir).unwrap_or_else(|e| panic!("{e}"));
    let raw = std::fs::read(path).expect("the module");
    std::fs::remove_dir_all(&dir).ok();
    raw
}

/// tiny.c as a PS5 module.
fn tiny() -> &'static Vec<u8> {
    static RAW: OnceLock<Vec<u8>> = OnceLock::new();
    RAW.get_or_init(|| built("tiny", |d| atlas_testkit::sce::build_ps5(d, &[])))
}

/// tiny.c as a PS4 module: the other layout of the same code.
fn tiny_ps4() -> &'static Vec<u8> {
    static RAW: OnceLock<Vec<u8>> = OnceLock::new();
    RAW.get_or_init(|| built("tiny-ps4", |d| atlas_testkit::sce::build(d, &[])))
}

/// tiny_caller.c as a PS5 module, importing from libSceTiny.
fn caller() -> &'static Vec<u8> {
    static RAW: OnceLock<Vec<u8>> = OnceLock::new();
    RAW.get_or_init(|| built("caller", atlas_testkit::sce::build_caller_ps5))
}

const CALLED: [&str; 3] = ["sceTinyTakesPath", "sceTinyPassesSecond", "sceTinySdkGate"];

fn u16_at(d: &[u8], at: usize) -> usize {
    usize::from(u16::from_le_bytes([d[at], d[at + 1]]))
}
fn u32_at(d: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(d[at..at + 4].try_into().expect("4 bytes"))
}
fn u64_at(d: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(d[at..at + 8].try_into().expect("8 bytes"))
}

/// The file offset of every dynamic entry whose tag is `tag`.
fn entries(d: &[u8], tag: u64) -> Vec<usize> {
    let (phoff, phentsize, phnum) = (u64_at(d, 0x20) as usize, u16_at(d, 0x36), u16_at(d, 0x38));
    let dynamic = (0..phnum)
        .map(|i| phoff + i * phentsize)
        .find(|&at| u32_at(d, at) == 2)
        .expect("PT_DYNAMIC");
    let (off, size) = (
        u64_at(d, dynamic + 8) as usize,
        u64_at(d, dynamic + 32) as usize,
    );
    (0..size / 16)
        .map(|i| off + i * 16)
        .take_while(|&at| u64_at(d, at) != 0)
        .filter(|&at| u64_at(d, at) == tag)
        .collect()
}

/// `d` with every dynamic entry tagged `from` retagged `to`.
fn retag(d: &[u8], from: u64, to: u64) -> Vec<u8> {
    let at = entries(d, from);
    assert!(!at.is_empty(), "{from:#x} is in the image");
    let mut out = d.to_vec();
    for at in at {
        out[at..at + 8].copy_from_slice(&to.to_le_bytes());
    }
    out
}

/// Whether `d` has a program header of type `kind`.
fn has_segment(d: &[u8], kind: u32) -> bool {
    let (phoff, phentsize, phnum) = (u64_at(d, 0x20) as usize, u16_at(d, 0x36), u16_at(d, 0x38));
    (0..phnum).any(|i| u32_at(d, phoff + i * phentsize) == kind)
}

/// tiny.c laid out as a PS5 module reads as one: its module, its library, every export by NID at
/// the address the PS4 layout of the same code gives it. The control is the PS4 layout, read as PS4.
#[test]
fn tiny_c_built_as_a_ps5_module_reads_as_ps5() {
    assert!(!has_segment(tiny(), PT_SCE_DYNLIBDATA));
    let image = SceImage::parse(tiny()).expect("a PS5 image");
    assert_eq!(image.platform, Platform::Ps5);
    assert_eq!(image.platform.name(), "ps5");
    assert_eq!(image.module.as_deref(), Some("libSceTiny"));
    assert_eq!(image.libraries, vec!["libSceTiny".to_string()]);
    assert_eq!(atlas_testkit::sce::EXPORTS.len(), image.exports.len());
    for name in atlas_testkit::sce::EXPORTS {
        assert!(image.exports.iter().any(|e| e.nid == nid(name)), "{name}");
    }
    assert!(image
        .exports
        .iter()
        .any(|e| e.nid == nid("fnThreeArgs") && e.is_function && e.size > 0));
    assert!(image.imports.is_empty(), "{:?}", image.imports);

    let ps4 = SceImage::parse(tiny_ps4()).expect("a PS4 image");
    assert_eq!(ps4.platform, Platform::Ps4);
    let functions = |i: &SceImage| -> Vec<(String, u64)> {
        let mut f: Vec<(String, u64)> = i
            .exports
            .iter()
            .filter(|e| e.is_function)
            .map(|e| (e.nid.clone(), e.address))
            .collect();
        f.sort();
        f
    };
    assert_eq!(functions(&image), functions(&ps4));
}

/// The caller's imports are named by NID, library and module through PS5's import library and
/// needed module tags, by the reader and by the call-site reader alike; each import's GOT slot is
/// reached through a PLT entry. The control: the same tags read as PS4's numbers name nothing.
#[test]
fn a_ps5_callers_imports_are_named_by_ps5s_tags() {
    let image = SceImage::parse(caller()).expect("a PS5 image");
    assert_eq!(image.platform, Platform::Ps5);
    assert_eq!(image.module.as_deref(), Some("libSceTinyCaller"));
    assert_eq!(image.needed_modules, vec!["libSceTiny".to_string()]);
    for name in CALLED {
        assert!(
            image
                .imports
                .contains(&(nid(name), "libSceTiny".to_string())),
            "{name}: {:?}",
            image.imports
        );
    }
    assert!(!image
        .imports
        .iter()
        .any(|(n, _)| n == &nid("sceTinyCallerOne")));

    let sites = callsites::Image::parse(caller()).expect("its tables");
    let plt = sites.plt_entries();
    for name in CALLED {
        let import = sites
            .imports
            .iter()
            .find(|i| i.nid == nid(name))
            .unwrap_or_else(|| panic!("{name} is imported"));
        assert_eq!(import.library.as_deref(), Some("libSceTiny"));
        assert_eq!(import.module.as_deref(), Some("libSceTiny"));
        assert!(!import.slots.is_empty(), "{name}: {import:?}");
        assert!(import.slots.iter().any(|s| plt.contains_key(s)), "{name}");
    }
    let listed = Image::read(caller().clone()).expect("its image");
    assert_eq!(listed.platform(), Platform::Ps5);
    assert!(listed
        .plt()
        .values()
        .any(|(n, l)| n == &nid(CALLED[0]) && l.as_deref() == Some("libSceTiny")));

    let as_ps4 = retag(
        &retag(caller(), DT_PS5_IMPORT_LIB, DT_SCE_IMPORT_LIB),
        DT_PS5_NEEDED_MODULE,
        DT_SCE_NEEDED_MODULE,
    );
    let image = SceImage::parse(&as_ps4).expect("still a PS5 image");
    assert!(image.imports.is_empty(), "{:?}", image.imports);
    assert!(image.needed_modules.is_empty());
    let sites = callsites::Image::parse(&as_ps4).expect("its tables");
    assert!(sites.imports.iter().all(|i| i.library.is_none()));
}

/// The platform is what the image carries: PS4's PT_SCE_DYNLIBDATA, or PS5's module info tag.
/// Neither is no Sony image, both is neither loader's; a PS5 image without the symbol table's size
/// is refused, never read to a guessed end.
#[test]
fn the_platform_is_read_from_the_image_never_guessed() {
    let unmarked = retag(tiny(), DT_PS5_MODULE_INFO, DT_SCE_FINGERPRINT);
    assert_eq!(SceImage::parse(&unmarked), Err(SceError::NotSce));
    assert!(Image::read(unmarked).is_err());

    let both = retag(tiny_ps4(), DT_SCE_FINGERPRINT, DT_PS5_MODULE_INFO);
    assert_eq!(SceImage::parse(&both), Err(SceError::BothPlatforms));
    assert!(callsites::Image::parse(&both).is_err());

    let no_size = retag(tiny(), DT_SCE_SYMTABSZ, DT_SCE_FINGERPRINT);
    assert_eq!(
        SceImage::parse(&no_size),
        Err(SceError::MissingTag("DT_SCE_SYMTABSZ"))
    );
}

/// A PS5 module's relocations are the standard tables by address, every one applied; PS4's spec,
/// which reads them as offsets into PT_SCE_DYNLIBDATA, finds none (the control).
#[test]
fn a_ps5_modules_relocations_are_read_by_its_platforms_spec() {
    for raw in [tiny(), caller()] {
        let image = SceImage::parse(raw).expect("a PS5 image");
        let module = Module::parse_with(raw, &image.load_spec()).expect("parses");
        assert!(!module.relocations.is_empty());
        let summary = check_relocations(&module).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(module.relocations.len(), summary.relative + summary.imports);
        let ps4 = Module::parse_with(raw, &load_spec()).expect("parses");
        assert!(ps4.relocations.is_empty());
    }
}
