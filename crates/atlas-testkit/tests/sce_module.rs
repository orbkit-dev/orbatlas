//! tiny.c built into an SCE module by the pinned clang and this crate (ps4-abi's ABI-20). The module
//! is read back here by a reader of its own, written from the SCE layout rather than from the
//! builder: its type, its module and library names, and its exports by NID.

use std::collections::BTreeMap;
use std::path::PathBuf;

// The reader's own values, not atlas_shared::sce's, which the builder writes by: a wrong value there
// would otherwise be read back as right.
const ET_SCE_DYNAMIC: u16 = 0xFE18;
const PT_DYNAMIC: u32 = 2;
const PT_SCE_DYNLIBDATA: u32 = 0x6100_0000;
const DT_SCE_MODULE_INFO: u64 = 0x6100_000D;
const DT_SCE_EXPORT_LIB: u64 = 0x6100_0013;
const DT_SCE_STRTAB: u64 = 0x6100_0035;
const DT_SCE_SYMTAB: u64 = 0x6100_0039;
const DT_SCE_SYMTABSZ: u64 = 0x6100_003F;

fn u16_at(d: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(d[at..at + 2].try_into().unwrap())
}
fn u32_at(d: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(d[at..at + 4].try_into().unwrap())
}
fn u64_at(d: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(d[at..at + 8].try_into().unwrap())
}
fn cstr(d: &[u8], at: usize) -> String {
    let end = d[at..].iter().position(|&b| b == 0).unwrap() + at;
    String::from_utf8(d[at..end].to_vec()).unwrap()
}

/// What an SCE module says about itself.
#[derive(Debug)]
struct Read {
    elf_type: u16,
    module: String,
    library: String,
    /// NID → (is a function, size), of each symbol named `<nid>#A#A`.
    exports: BTreeMap<String, (bool, u64)>,
}

fn read(d: &[u8]) -> Read {
    assert_eq!(&d[..4], b"\x7fELF");
    let (phoff, phnum) = (u64_at(d, 0x20) as usize, u16_at(d, 0x38) as usize);
    let segment = |kind: u32| {
        (0..phnum)
            .map(|i| phoff + i * 56)
            .find(|&at| u32_at(d, at) == kind)
            .map(|at| (u64_at(d, at + 8) as usize, u64_at(d, at + 32) as usize))
            .unwrap_or_else(|| panic!("no program header of type {kind:#x}"))
    };
    let (dyn_off, dyn_size) = segment(PT_DYNAMIC);
    let (lib_off, _) = segment(PT_SCE_DYNLIBDATA);
    let tags: BTreeMap<u64, u64> = (0..dyn_size / 16)
        .map(|i| (u64_at(d, dyn_off + i * 16), u64_at(d, dyn_off + i * 16 + 8)))
        .collect();
    let strtab = lib_off + tags[&DT_SCE_STRTAB] as usize;
    let name = |tag: u64| cstr(d, strtab + (tags[&tag] & 0xFFFF_FFFF) as usize);
    let symtab = lib_off + tags[&DT_SCE_SYMTAB] as usize;
    let mut exports = BTreeMap::new();
    for i in 0..tags[&DT_SCE_SYMTABSZ] as usize / 24 {
        let at = symtab + i * 24;
        let sym = cstr(d, strtab + u32_at(d, at) as usize);
        if let Some(nid) = sym.strip_suffix("#A#A") {
            let is_function = d[at + 4] & 0xf == 2;
            exports.insert(nid.to_string(), (is_function, u64_at(d, at + 16)));
        }
    }
    Read {
        elf_type: u16_at(d, 0x10),
        module: name(DT_SCE_MODULE_INFO),
        library: name(DT_SCE_EXPORT_LIB),
        exports,
    }
}

fn scratch(what: &str) -> PathBuf {
    std::env::temp_dir().join(format!("atlas-testkit-{what}-{}", std::process::id()))
}

#[test]
fn tiny_c_builds_into_a_module_that_reads_back_as_it_claims() {
    let out = scratch("tiny");
    let path = atlas_testkit::sce::build(&out, &[]).expect("builds");
    let module = read(&std::fs::read(&path).expect("written"));
    std::fs::remove_dir_all(&out).ok();
    assert_eq!(module.elf_type, ET_SCE_DYNAMIC);
    assert_eq!(module.module, "libSceTiny");
    assert_eq!(module.library, "libSceTiny");
    assert_eq!(
        module.exports.len(),
        atlas_testkit::sce::EXPORTS.len(),
        "{module:?}"
    );
    for name in atlas_testkit::sce::EXPORTS {
        assert!(
            module.exports.contains_key(&atlas_testkit::nid(name)),
            "{name}"
        );
    }
    let (is_function, size) = module.exports[&atlas_testkit::nid("fnThreeArgs")];
    assert!(is_function && size > 0);
}

/// The caller is its own module, under its own library, exporting its five functions.
#[test]
fn the_caller_builds_as_its_own_module() {
    let out = scratch("caller");
    let path = atlas_testkit::sce::build_caller(&out).expect("builds");
    let module = read(&std::fs::read(&path).expect("written"));
    std::fs::remove_dir_all(&out).ok();
    assert_eq!(module.module, "libSceTinyCaller");
    assert_eq!(module.exports.len(), 5, "{module:?}");
    assert!(module
        .exports
        .contains_key(&atlas_testkit::nid("sceTinyCallerOne")));
}

/// The control: a link the loader could not take is refused, not written. With `-z now` the PLT's
/// GOT falls inside RELRO, which the SCE layout cannot express.
#[test]
fn control_a_link_the_layout_cannot_express_is_refused() {
    let out = scratch("now");
    let result = atlas_testkit::sce::build(&out, &["-Wl,-z,now"]);
    std::fs::remove_dir_all(&out).ok();
    let why = result.expect_err("refused");
    assert!(
        why.contains("DT_PLTGOT") || why.contains("GOT page"),
        "{why}"
    );
}

/// The control of the export check: a name tiny.c does not define is refused, not left out.
#[test]
fn control_an_export_tiny_c_does_not_define_is_refused() {
    let out = scratch("undefined");
    let result = atlas_testkit::sce::build_exporting(&out, &[], &["fnNobodyWrote"]);
    std::fs::remove_dir_all(&out).ok();
    let why = result.expect_err("refused");
    assert!(why.contains("defines no fnNobodyWrote"), "{why}");
}

/// A `-D` flag that adds an export, exported beside the rest.
#[test]
fn an_export_a_flag_adds_is_exported() {
    let out = scratch("fourth");
    let path = atlas_testkit::sce::build_exporting(
        &out,
        &["-DTINY_VERSIONS", "-DTINY_VERSIONS_NEWER"],
        &["sceTinyGrows", "sceTinyAddedLater"],
    );
    let built = path.map(|p| read(&std::fs::read(p).expect("written")));
    std::fs::remove_dir_all(&out).ok();
    let module = built.expect("builds");
    assert!(module
        .exports
        .contains_key(&atlas_testkit::nid("sceTinyGrows")));
}

/// The two identity images (ATL-100.1) build as their own modules, each exporting exactly what it
/// lists, in both layouts; what identity_a.c keeps internal (its helper, the alias of
/// identity_count) and what identity_b.c copies unexported is no export. The control: the helper's
/// NID, which a module would carry had it been exported, is in neither.
#[test]
fn the_identity_images_build_exporting_what_they_list() {
    use atlas_testkit::sce::{build_identity, IdentitySide, Opt};
    let out = scratch("identity");
    for (side, module_name, exports) in [
        (
            IdentitySide::A,
            atlas_testkit::sce::IDENTITY_A_MODULE,
            atlas_testkit::sce::IDENTITY_A_EXPORTS,
        ),
        (
            IdentitySide::B,
            atlas_testkit::sce::IDENTITY_B_MODULE,
            atlas_testkit::sce::IDENTITY_B_EXPORTS,
        ),
    ] {
        let path = build_identity(&out, side, false, Opt::O1).expect("builds");
        let bytes = std::fs::read(&path).expect("written");
        let module = read(&bytes);
        assert_eq!(module.module, module_name);
        assert_eq!(module.exports.len(), exports.len(), "{module:?}");
        for name in exports {
            assert!(
                module.exports.contains_key(&atlas_testkit::nid(name)),
                "{name}"
            );
        }
        for internal in ["identity_helper", "identity_count_alias", "identity_mix"]
            .iter()
            .filter(|n| !exports.contains(n))
        {
            assert!(
                !module.exports.contains_key(&atlas_testkit::nid(internal)),
                "{internal}"
            );
        }
        let ps5 = build_identity(&out, side, true, Opt::O1).expect("builds as PS5");
        let ps5 = std::fs::read(ps5).expect("written");
        let carries = |nid: &str| ps5.windows(nid.len()).any(|w| w == nid.as_bytes());
        for name in exports {
            assert!(carries(&atlas_testkit::nid(name)), "PS5 {name}");
        }
        assert!(!carries(&atlas_testkit::nid("identity_helper")));
    }
    std::fs::remove_dir_all(&out).ok();
}

/// The optimisation flag reaches the compiler: identity_a.c at -O2 is another image than at -O1,
/// and at -O1 twice the same bytes (the control: the difference is the flag's, not the build's).
#[test]
fn the_optimisation_level_reaches_the_compiler() {
    use atlas_testkit::sce::{build_identity, IdentitySide, Opt};
    let built = |what: &str, opt: Opt| {
        let out = scratch(what);
        let path = build_identity(&out, IdentitySide::A, false, opt).expect("builds");
        let bytes = std::fs::read(path).expect("written");
        std::fs::remove_dir_all(&out).ok();
        bytes
    };
    let o1 = built("identity-o1", Opt::O1);
    assert_eq!(o1, built("identity-o1-again", Opt::O1));
    assert_ne!(o1, built("identity-o2", Opt::O2));
    assert_ne!(o1, built("identity-os", Opt::Os));
}
