// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The SCE reader, the SELF unwrapper, the SCE `LoadSpec` and the relocation check, on modules the
//! tests build (ps4-abi's tests/sce_module.rs, the first of tests/probe_sce.rs, and the relocation
//! controls of tests/formats.rs, ATL-5.5). ⚠ The pinned LLVM is required, never skipped.

use std::sync::OnceLock;

use atlas_elftest::imports::{self, Layout, IMPORT_SLOT, SYMBOL, TEXT};
use atlas_image::sce::{
    check_relocations, decode_id, load_spec, loader_words, nid, relocation_gaps, unwrap_self,
    SceError, SceImage, R_X86_64_DTPMOD64,
};
use atlas_probe::{probe, Access, Arity, End, Module, ProbeConfig, RelocKind, TableBase};

fn scratch(_what: &str) -> atlas_testkit::temp::TempDir {
    atlas_testkit::temp::TempDir::new().expect("fixture directory")
}

/// tiny.c's module, built once.
fn tiny() -> &'static Vec<u8> {
    static RAW: OnceLock<Vec<u8>> = OnceLock::new();
    RAW.get_or_init(|| {
        let dir = scratch("tiny");
        let path = atlas_testkit::sce::build(&dir, &[]).unwrap_or_else(|e| panic!("{e}"));
        let raw = std::fs::read(path).expect("tiny.oelf");
        std::fs::remove_dir_all(&dir).ok();
        raw
    })
}

#[test]
fn tiny_c_builds_into_a_module_the_sce_reader_reads() {
    let image = SceImage::parse(tiny()).expect("an SCE image");
    assert_eq!(image.module.as_deref(), Some("libSceTiny"));
    assert_eq!(image.libraries, vec!["libSceTiny".to_string()]);
    assert_eq!(
        atlas_testkit::sce::EXPORTS.len(),
        image.exports.len(),
        "{:?}",
        image.exports
    );
    for name in atlas_testkit::sce::EXPORTS {
        assert!(
            image.exports.iter().any(|e| e.nid == nid(name)),
            "{name} is exported"
        );
    }
    assert!(image
        .exports
        .iter()
        .any(|e| e.nid == nid("fnThreeArgs") && e.is_function && e.size > 0));
    // tiny imports from itself nothing it can name: every import it has is by plain name.
    assert!(image.imports.is_empty(), "{:?}", image.imports);
}

/// The caller imports tiny's exports from libSceTiny by NID, and the reader names the library.
#[test]
fn the_callers_imports_are_read_by_nid_and_library() {
    let dir = scratch("caller");
    let path = atlas_testkit::sce::build_caller(&dir).unwrap_or_else(|e| panic!("{e}"));
    let raw = std::fs::read(path).expect("tiny_caller.oelf");
    std::fs::remove_dir_all(&dir).ok();
    let image = SceImage::parse(&raw).expect("an SCE image");
    assert_eq!(image.module.as_deref(), Some("libSceTinyCaller"));
    for name in ["sceTinyTakesPath", "sceTinyPassesSecond", "sceTinySdkGate"] {
        assert!(
            image
                .imports
                .contains(&(nid(name), "libSceTiny".to_string())),
            "{name}: {:?}",
            image.imports
        );
    }
    // The control: what the caller exports is not among what it imports.
    assert!(!image
        .imports
        .iter()
        .any(|(n, _)| n == &nid("sceTinyCallerOne")));
}

/// The controls of the reader: a standard ELF is no SCE image, and garbage is no ELF; each is an
/// error, not a panic.
#[test]
fn an_image_that_is_not_sce_is_refused() {
    assert_eq!(SceImage::parse(&imports::standard()), Err(SceError::NotSce));
    assert_eq!(SceImage::parse(b"MZ"), Err(SceError::NotElf));
    let cut = &tiny()[..0x30];
    assert!(matches!(
        SceImage::parse(cut),
        Err(SceError::OutOfBounds(_))
    ));
}

/// The NID is the one ps4libdoc publishes (atlas-shared's, decision-3), and an id decodes in Sony's
/// alphabet. The controls: another name, and a character outside the alphabet.
#[test]
fn nids_and_ids_are_the_platforms() {
    assert_eq!(nid("sceKernelLoadStartModule"), "wzvqT4UqKX8");
    assert_ne!(nid("fnThreeArgs"), nid("fnThreeArgs "));
    assert_eq!(decode_id("A"), Some(0));
    assert_eq!(decode_id("B"), Some(1));
    assert_eq!(decode_id("BA"), Some(64));
    assert_eq!(decode_id("-"), Some(63));
    assert_eq!(decode_id("/"), None);
}

/// Wraps an ELF the way a decrypted SELF carries it: a 0x20-byte header, one 0x20-byte entry per
/// program header with a file size, the ELF and program headers, then each segment at an offset of
/// the container's own choosing. `id_shift` misnumbers the entries, for the control.
fn wrap_in_self(elf: &[u8], compressed: bool, id_shift: usize) -> Vec<u8> {
    let u16_at = |at: usize| usize::from(u16::from_le_bytes([elf[at], elf[at + 1]]));
    let u64_at = |at: usize| u64::from_le_bytes(elf[at..at + 8].try_into().unwrap()) as usize;
    let (phoff, phentsize, phnum) = (u64_at(0x20), u16_at(0x36), u16_at(0x38));
    let segments: Vec<(usize, usize, usize)> = (0..phnum)
        .map(|i| {
            let at = phoff + i * phentsize;
            (i, u64_at(at + 0x08), u64_at(at + 0x20))
        })
        .filter(|s| s.2 > 0)
        .collect();
    let base = 0x20 + segments.len() * 0x20;
    let headers = phoff + phnum * phentsize;
    let mut out = vec![0u8; base];
    out[..4].copy_from_slice(&0x1d3d_154fu32.to_le_bytes());
    out[0x18..0x1a].copy_from_slice(&(segments.len() as u16).to_le_bytes());
    out.extend_from_slice(&elf[..headers]);
    for (n, &(id, offset, size)) in segments.iter().enumerate() {
        let at = out.len();
        out.extend_from_slice(&elf[offset..offset + size]);
        let entry = 0x20 + n * 0x20;
        let flags = (1u64 << 11) | ((((id + id_shift) % phnum) as u64) << 20);
        let packed = if compressed { size - 1 } else { size };
        for (k, v) in [flags, at as u64, packed as u64, size as u64]
            .iter()
            .enumerate()
        {
            out[entry + k * 8..entry + k * 8 + 8].copy_from_slice(&v.to_le_bytes());
        }
    }
    out
}

/// ps4-abi ABI-35: tiny's module, wrapped as a decrypted SELF, reads back through `unwrap_self` with every
/// segment byte where the ELF had it, and as the same image.
#[test]
fn a_decrypted_self_unwraps_to_the_elf_inside_it() {
    let elf = tiny().clone();
    let wrapped = wrap_in_self(&elf, false, 0);
    assert_ne!(wrapped, elf);
    let unwrapped = unwrap_self(wrapped).expect("unwraps");
    let plain = SceImage::parse(&elf).expect("the ELF reads");
    let rebuilt = SceImage::parse(&unwrapped).expect("the unwrapped SELF reads");
    assert_eq!(plain.exports, rebuilt.exports);
    assert_eq!(plain.module, rebuilt.module);
    assert!(Module::parse_with(&unwrapped, &load_spec()).is_ok());
    // Every byte a program header covers is where the ELF had it.
    let u64_at =
        |b: &[u8], at: usize| u64::from_le_bytes(b[at..at + 8].try_into().unwrap()) as usize;
    let (phoff, phnum) = (
        u64_at(&elf, 0x20),
        usize::from(u16::from_le_bytes([elf[0x38], elf[0x39]])),
    );
    for i in 0..phnum {
        let at = phoff + i * 0x38;
        let (offset, size) = (u64_at(&elf, at + 0x08), u64_at(&elf, at + 0x20));
        assert_eq!(
            elf[offset..offset + size],
            unwrapped[offset..offset + size],
            "segment {i}"
        );
    }
    // A plain ELF passes through untouched.
    assert_eq!(unwrap_self(elf.clone()).expect("an ELF"), elf);
}

/// The controls: a SELF whose entries name the wrong program headers rebuilds a different image, and
/// the checks above see it; a compressed segment and a still-encrypted ELF header are refused.
#[test]
fn a_misread_self_is_seen_and_an_unreadable_one_refused() {
    let elf = tiny();
    let misnumbered = unwrap_self(wrap_in_self(elf, false, 1));
    let intact = unwrap_self(wrap_in_self(elf, false, 0)).expect("unwraps");
    assert_ne!(misnumbered.ok(), Some(intact));

    let why = unwrap_self(wrap_in_self(elf, true, 0)).expect_err("refused");
    assert!(why.contains("compressed"), "{why}");

    let mut encrypted = wrap_in_self(elf, false, 0);
    let base = 0x20 + usize::from(u16::from_le_bytes([encrypted[0x18], encrypted[0x19]])) * 0x20;
    encrypted[base] ^= 0xff;
    let why = unwrap_self(encrypted).expect_err("refused");
    assert!(why.contains("not plaintext"), "{why}");

    let why = unwrap_self(b"MZ\0\0 not an image".to_vec()).expect_err("refused");
    assert!(why.contains("neither an ELF nor a SELF"), "{why}");
}

/// PS5's right.sprx's program headers, (p_offset, p_filesz) only: segments 16 KiB apart, the
/// furthest ending at 66,704 (ATL-68). No byte of the file.
const RIGHT_SPRX: [(usize, usize); 13] = [
    (0x4000, 0x1008),
    (0x8000, 0x10f0),
    (0xc000, 0x60),
    (0xc000, 0x60),
    (0x10000, 0x4),
    (0xc040, 0x20),
    (0x10298, 0x1b0),
    (0, 0),
    (0x9094, 0x5c),
    (0x10020, 0x428),
    (0x10450, 0x40),
    (0, 0),
    (0x10270, 0x24),
];

/// An ELF of `phdrs`' shape: its header, the program header table at 0x40, and each range filled
/// with bytes of its own (a range's bytes overlapping another's are the later one's, as the SELF
/// lays them).
fn elf_of(phdrs: &[(usize, usize)]) -> Vec<u8> {
    let end = phdrs.iter().map(|(o, n)| o + n).max().unwrap_or(0);
    let mut elf = vec![0u8; end.max(0x40 + phdrs.len() * 0x38)];
    elf[..4].copy_from_slice(b"\x7fELF");
    elf[0x20..0x28].copy_from_slice(&0x40u64.to_le_bytes());
    elf[0x36..0x38].copy_from_slice(&0x38u16.to_le_bytes());
    elf[0x38..0x3a].copy_from_slice(&(phdrs.len() as u16).to_le_bytes());
    for (i, &(offset, size)) in phdrs.iter().enumerate() {
        let at = 0x40 + i * 0x38;
        elf[at + 0x08..at + 0x10].copy_from_slice(&(offset as u64).to_le_bytes());
        elf[at + 0x20..at + 0x28].copy_from_slice(&(size as u64).to_le_bytes());
    }
    for (i, &(offset, size)) in phdrs.iter().enumerate() {
        for (k, b) in elf[offset..offset + size].iter_mut().enumerate() {
            *b = (i * 31 + k) as u8 | 1;
        }
    }
    elf
}

/// ATL-68: a SELF of PS5's right.sprx's shape, in the layout the PS5 titles ship
/// (`atlas_testkit::sce::in_self`), rebuilds to its furthest segment, 66,704 bytes, every byte where
/// the ELF had it: more than four times the SELF, which the 4× guard refused. The controls: the
/// same SELF with one program header's bytes moved a page further (a gap of 16 KiB) is refused, and
/// so is one whose header claims more bytes than the file holds.
#[test]
fn a_self_whose_segments_lie_pages_apart_rebuilds_to_its_furthest_segment() {
    let elf = elf_of(&RIGHT_SPRX);
    assert_eq!(elf.len(), 66_704);
    let wrapped = atlas_testkit::sce::in_self(&elf, [0; 32]);
    assert!(elf.len() > 4 * wrapped.len(), "{} bytes", wrapped.len());
    assert_eq!(unwrap_self(wrapped.clone()).expect("unwraps"), elf);
    // The controls, on the SELF's own copy of the program headers.
    let base = 0x20 + 0x20 * usize::from(u16::from_le_bytes([wrapped[0x18], wrapped[0x19]]));
    let phdr = |i: usize| base + 0x40 + i * 0x38;
    let mut gap = wrapped.clone();
    let at = phdr(4) + 0x08;
    gap[at..at + 8].copy_from_slice(&(0x10000u64 + 0x4000 + 0x4000).to_le_bytes());
    let why = unwrap_self(gap).expect_err("a page of gap");
    assert!(why.contains("16 KiB page"), "{why}");
    let mut claims = wrapped.clone();
    let at = phdr(0) + 0x20;
    claims[at..at + 8].copy_from_slice(&(wrapped.len() as u64).to_le_bytes());
    let why = unwrap_self(claims).expect_err("more than the file");
    assert!(why.contains("claim"), "{why}");
}

/// The SCE layout, as the fixture builder takes it: `PT_SCE_RELRO`, `PT_SCE_DYNLIBDATA`,
/// `DT_SCE_RELA` and `DT_SCE_RELASZ`. Written out here so that the test checks `load_spec` against
/// them rather than against itself.
const SCE: Layout = Layout {
    slots: 0x6100_0010,
    table: 0x6100_0000,
    rela: 0x6100_002f,
    relasz: 0x6100_0031,
};

/// The fixture in the SCE layout: as a standard ELF its import slot is unmapped and the first read
/// faults; with the SCE `LoadSpec` it reaches its call with both relocations applied. The first
/// half is the control: the layout matters, and `load_spec` is what supplies it.
#[test]
fn the_sce_layout_needs_its_load_spec_and_reaches_its_call_with_it() {
    let elf = imports::vendor(&SCE);
    let plain = Module::parse(&elf).expect("parses");
    assert!(plain.relocations.is_empty());
    let sig = probe(&plain, TEXT, &ProbeConfig::default()).expect("probes");
    assert!(
        matches!(sig.end, End::Fault { addr, access: Access::Read, .. } if addr == IMPORT_SLOT),
        "{:?}",
        sig.end
    );
    let module = Module::parse_with(&elf, &load_spec()).expect("parses");
    assert_eq!(module.relocations.len(), 2);
    let sig = probe(&module, TEXT, &ProbeConfig::default()).expect("probes");
    assert_eq!(sig.end, End::Returned, "{sig:#?}");
    assert_eq!(sig.arity, Arity::AtLeast(1));
    assert_eq!(sig.imports.len(), 1, "{sig:#?}");
    assert_eq!(sig.imports[0].symbol, SYMBOL);
    assert_eq!((sig.relocations.relative, sig.relocations.imports), (1, 1));
    assert_eq!(sig.calls.len(), 1);
}

/// tiny's module, relocated as the ingest relocates it: every relocation of the types atlas-probe
/// applies, applied.
#[test]
fn every_relocation_of_tiny_is_applied() {
    let module = Module::parse_with(tiny(), &load_spec()).expect("parses");
    assert!(!module.relocations.is_empty());
    let summary = check_relocations(&module).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        module.relocations.len(),
        summary.relative + summary.imports,
        "{summary:?}"
    );
    assert!(relocation_gaps(&module).expect("maps").complete());
}

/// The controls (ps4-abi ABI-91, ABI-95): a relocation of a type atlas-probe does not apply
/// (`R_X86_64_NONE`, the thread-local storage's DTPOFF64 and TPOFF64 beside DTPMOD64, one of no
/// loader), one aimed where nothing is mapped, and the tables read from the wrong base.
#[test]
fn an_image_with_an_unapplied_or_unknown_relocation_is_refused() {
    let clean = Module::parse_with(tiny(), &load_spec()).expect("parses");
    assert!(check_relocations(&clean).is_ok());

    for r_type in [0, 17, 18, 0x7777] {
        let mut planted = clean.clone();
        planted.relocations[0].kind = RelocKind::Other { r_type };
        let why = check_relocations(&planted).expect_err("refused");
        assert!(why.contains(&format!("1 of type {r_type}")), "{why}");
        let gaps = relocation_gaps(&planted).expect("maps");
        assert!(!gaps.complete());
        assert_eq!(gaps.unsupported.get(&r_type), Some(&1));
    }

    let mut unmapped = clean.clone();
    unmapped.relocations[0].offset = 0x7fff_0000_0000;
    let why = check_relocations(&unmapped).expect_err("refused");
    assert!(why.contains("1 of"), "{why}");
    assert_eq!(relocation_gaps(&unmapped).expect("maps").nowhere, 1);

    // The convention under test: SCE relocation tables are offsets into PT_SCE_DYNLIBDATA. Read as
    // addresses, the same tags give either no table or relocations nobody applies.
    let mut spec = load_spec();
    for table in &mut spec.relocation_tables {
        table.base = TableBase::Vaddr;
    }
    let wrong = Module::parse_with(tiny(), &spec)
        .map_err(|e| e.to_string())
        .and_then(|m| check_relocations(&m).map(|_| m.relocations.len()));
    assert!(wrong.is_err(), "{wrong:?}");
}

/// atl-107.79: DTPMOD64 alone is let through, its word left as the file has it, listed, and counted
/// as not applied. The controls: the clean image lists none; the word aimed where nothing is mapped
/// is refused; so is a relocation of another type beside it, which the refusal names alone.
#[test]
fn an_image_with_a_word_only_the_loader_knows_is_let_through_and_the_word_listed() {
    let clean = Module::parse_with(tiny(), &load_spec()).expect("parses");
    assert!(loader_words(&clean).is_empty());
    let thread_module = RelocKind::Other {
        r_type: R_X86_64_DTPMOD64,
    };

    let mut planted = clean.clone();
    planted.relocations[0].kind = thread_module;
    let summary = check_relocations(&planted).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(summary.unapplied, 1);
    assert_eq!(loader_words(&planted), [planted.relocations[0].offset]);
    let gaps = relocation_gaps(&planted).expect("maps");
    assert!(!gaps.complete());
    assert_eq!((gaps.unsupported.get(&16), gaps.nowhere), (Some(&1), 0));

    let mut beside = planted.clone();
    beside.relocations[1].kind = RelocKind::Other { r_type: 18 };
    let why = check_relocations(&beside).expect_err("refused");
    assert!(
        why.contains("1 of type 18") && !why.contains("type 16"),
        "{why}"
    );

    planted.relocations[0].offset = 0x7fff_0000_0000;
    let why = check_relocations(&planted).expect_err("refused");
    assert!(why.contains("1 of"), "{why}");
}

/// atl-107.79: the loader writes 8 bytes, so a word that starts in a segment and ends past it is
/// refused, whichever byte crosses. The control: the segment's last 8 bytes, a whole word.
#[test]
fn a_word_only_the_loader_knows_that_crosses_its_segments_end_is_refused() {
    let segment = atlas_probe::Segment {
        vaddr: 0x8000,
        memsz: 0x20,
        data: vec![0; 0x10],
        executable: false,
        writable: false,
    };
    let at = |offset| Module {
        segments: vec![segment.clone()],
        relocations: vec![atlas_probe::Reloc {
            offset,
            kind: RelocKind::Other {
                r_type: R_X86_64_DTPMOD64,
            },
        }],
    };
    assert!(check_relocations(&at(0x8018)).is_ok());
    assert!(check_relocations(&at(0x8000)).is_ok());
    for offset in (0x8019..=0x8020).chain([0x7fff, u64::MAX - 3]) {
        let why = check_relocations(&at(offset)).expect_err("refused");
        assert!(why.contains("1 of 1 relocations"), "{offset:#x}: {why}");
    }
}
