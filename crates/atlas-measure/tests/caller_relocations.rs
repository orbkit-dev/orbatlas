// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-95: a caller image whose relocations are incomplete. tiny.c built with `TINY_RELOC_CALLER`
//! has `tiny_calls_a` and `tiny_calls_b`, each calling one import through its own slot. The test
//! plants, in a copy of the image, the relocation of `a`'s slot: of a type probe-core does not apply
//! (16, `R_X86_64_DTPMOD64`), or naming a symbol past the sandbox's import region, which is applied
//! nowhere. The clean image is the callee and the control.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use atlas_image::callsites;
use atlas_image::sce::load_spec;
use atlas_measure::ceilings::{sweep, Corpus};
use atlas_probe::{Module, ProbeConfig, RelocKind};
use atlas_shared::nid;
use serde_json::{json, Value};

const LIBRARY: &str = "libSceTiny";
const A: &str = "fnTwoArgs";
const B: &str = "fnThreeArgs";

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

fn build(dir: &Path) -> Vec<u8> {
    let sym = |name: &str, fun: &str| format!("-DTINY_RELOC_{name}_SYM=\"{}#A#A\"", nid(fun));
    let flags = [
        "-DTINY_RELOC_CALLER".to_string(),
        "-fasynchronous-unwind-tables".into(),
        "-Wl,--eh-frame-hdr".into(),
        sym("A", A),
        sym("B", B),
    ];
    let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
    let module = atlas_testkit::sce::build(&dir.join("build"), &flags).expect("tiny.c builds");
    std::fs::read(module).expect("read")
}

/// The word `tiny_calls_a` reads before its call, read out of its first rip-relative load, and the
/// file offset and `r_info` of the relocation entry that fills it, found by its bytes as the parse
/// read them.
fn slot_entry(elf: &[u8]) -> (u64, usize, u64) {
    let image = callsites::Image::parse(elf).expect("parses");
    let a = image
        .imports
        .iter()
        .position(|i| i.nid == nid(A))
        .expect("imports a");
    let sites = image.sites(&BTreeSet::from([a]));
    let [site] = &sites[..] else {
        panic!("{sites:?}");
    };
    let (start, end) = site.function.expect("a containing function");
    let module = Module::parse_with(elf, &load_spec()).expect("parses");
    let code = module.bytes_from(start).expect("mapped");
    let mut decoder = iced_x86::Decoder::with_ip(
        64,
        &code[..(end - start) as usize],
        start,
        iced_x86::DecoderOptions::NONE,
    );
    let slot = decoder
        .iter()
        .find(|i| i.is_ip_rel_memory_operand() && i.mnemonic() == iced_x86::Mnemonic::Mov)
        .map(|i| i.ip_rel_memory_address())
        .expect("a rip-relative load");
    let r = module
        .relocations
        .iter()
        .find(|r| r.offset == slot)
        .expect("a relocation fills the word");
    let RelocKind::Relative { addend } = r.kind else {
        panic!("{:?}", r.kind);
    };
    // Every entry with this offset, type and addend; the linker's own table holds one too, and the
    // one the parse reads is the one whose retyping it sees.
    let word = |e: &[u8], i: usize| u64::from_le_bytes(e[i * 8..i * 8 + 8].try_into().unwrap());
    let found: Vec<(usize, u64)> = elf
        .windows(24)
        .enumerate()
        .filter(|(_, e)| {
            word(e, 0) == slot && word(e, 1) & 0xffff_ffff == 8 && word(e, 2) == addend as u64
        })
        .map(|(i, e)| (i, word(e, 1)))
        .filter(|&(i, _)| {
            Module::parse_with(&planted(elf, i, DTPMOD64), &load_spec())
                .expect("parses")
                .relocations
                .iter()
                .any(|r| r.offset == slot && r.kind == RelocKind::Other { r_type: 16 })
        })
        .collect();
    let [(at, info)] = found[..] else {
        panic!("{found:?}: not one entry for the word at {slot:#x}");
    };
    (slot, at, info)
}

/// `elf` with the entry at `at` given `r_info`.
fn planted(elf: &[u8], at: usize, info: u64) -> Vec<u8> {
    let mut out = elf.to_vec();
    out[at + 8..at + 16].copy_from_slice(&info.to_le_bytes());
    out
}

/// `R_X86_64_DTPMOD64`, a type probe-core does not apply.
const DTPMOD64: u64 = 16;
/// `R_X86_64_64` naming a symbol past the sandbox's import region: applied nowhere.
const NOWHERE: u64 = (0x00ff_ffff << 32) | 1;

fn corpus_of(dir: &Path, image: &[u8]) -> Corpus {
    let lib = dir.join("callers");
    std::fs::create_dir_all(&lib).expect("mkdir");
    std::fs::write(lib.join("libSceTinyCaller.sprx"), image).expect("written");
    Corpus::scan(&lib, "tiny's caller").expect("scans")
}

/// The NIDs whose call sites a sweep of `image` counted.
fn swept(dir: &Path, image: &[u8]) -> (BTreeSet<String>, atlas_measure::ceilings::Swept) {
    let targets: BTreeSet<String> = [nid(A), nid(B)].into();
    let swept = sweep(
        LIBRARY,
        &targets,
        &corpus_of(dir, image),
        &ProbeConfig::default(),
    );
    assert!(swept.problems.is_empty(), "{:?}", swept.problems);
    (swept.sites.iter().map(|s| s.nid.clone()).collect(), swept)
}

#[test]
fn a_site_whose_run_read_an_unapplied_word_is_left_out_and_an_image_with_a_word_applied_nowhere_is_not_run(
) {
    let dir = std::env::temp_dir().join(format!("ps4-abi-relocs-{}", std::process::id()));
    let _scratch = Scratch(dir.clone());
    let elf = build(&dir);
    let (slot, at, info) = slot_entry(&elf);
    let both: BTreeSet<String> = [nid(A), nid(B)].into();

    // The control: every relocation applied, both sites counted, nothing recorded.
    let (nids, clean) = swept(&dir.join("clean"), &elf);
    assert_eq!(both, nids);
    assert!(clean.incomplete.is_empty(), "{:?}", clean.incomplete);
    // The planted entry, restored, is the same image: the plant is what changes it.
    assert_eq!(elf, planted(&elf, at, info));

    // Of a type probe-core does not apply: `a`'s caller read the word before its call, so its site
    // is left out; `b`'s run never touched it, and its site counts.
    let (nids, dtpmod) = swept(&dir.join("dtpmod"), &planted(&elf, at, DTPMOD64));
    assert_eq!(BTreeSet::from([nid(B)]), nids, "{:?}", dtpmod.sites);
    let [record] = &dtpmod.incomplete[..] else {
        panic!("{:?}", dtpmod.incomplete);
    };
    assert_eq!(1, record.unsupported[&16]);
    assert_eq!((0, false), (record.nowhere, record.refused));
    let [excluded] = &record.excluded[..] else {
        panic!("{:?}", record.excluded);
    };
    assert_eq!(
        (nid(A), vec![slot]),
        (excluded.nid.clone(), excluded.read.clone())
    );
    assert!(
        excluded.site.starts_with("libSceTinyCaller.sprx:fn_"),
        "{excluded:?}"
    );

    // Applied nowhere: a symbol past the import region. The image is not run at all.
    let (nids, nowhere) = swept(&dir.join("nowhere"), &planted(&elf, at, NOWHERE));
    assert!(nids.is_empty(), "{nids:?}");
    let [record] = &nowhere.incomplete[..] else {
        panic!("{:?}", nowhere.incomplete);
    };
    assert_eq!((1, true), (record.nowhere, record.refused));
    assert!(record.unsupported.is_empty() && record.excluded.is_empty());
}

/// The record reaches `measured/`: the ingest of the clean image, with the planted copy as its
/// caller corpus, names the image, the type and the site left out, and the validator holds the record
/// to its schema.
#[test]
fn the_measured_file_records_which_callers_had_incomplete_relocations() {
    let dir = std::env::temp_dir().join(format!("ps4-abi-relocs-rec-{}", std::process::id()));
    let _scratch = Scratch(dir.clone());
    let elf = build(&dir);
    let (_, at, _) = slot_entry(&elf);
    let callee = dir.join("libSceTiny.sprx");
    std::fs::write(&callee, &elf).expect("written");
    let options = atlas_measure::ingest::Options {
        library: LIBRARY.into(),
        firmware: Some("n/a: built from tests/synthetic/tiny.c".into()),
        source_path: Some("tests/synthetic/tiny.c".into()),
        callers: Some(corpus_of(&dir, &planted(&elf, at, DTPMOD64))),
        ..Default::default()
    };
    let doc = atlas_measure::ingest::ingest(&callee, &options).expect("ingests");
    let record = &doc["caller_relocations"];
    assert_eq!("ABI-95", record["task"]);
    let images = record["images"].as_array().expect("images");
    assert_eq!(1, images.len(), "{record:#}");
    assert_eq!("libSceTinyCaller.sprx", images[0]["image"]);
    assert_eq!(json!({"16": 1}), images[0]["not_applied_by_type"]);
    assert_eq!(json!(false), images[0]["refused"]);
    assert_eq!(json!(nid(A)), images[0]["excluded_sites"][0]["nid"]);
    assert!(doc["functions"][nid(A)].get("callers").is_none());
    assert!(doc["functions"][nid(B)].get("callers").is_some());
    let faults = |d: &Value| -> Vec<String> {
        atlas_format::validate::check_value(d, false)
            .into_iter()
            .filter(|f| f.at.starts_with("caller_relocations"))
            .map(|f| format!("{}: {}", f.at, f.code))
            .collect()
    };
    assert_eq!(Vec::<String>::new(), faults(&doc));

    // The controls: a refusal with nothing applied nowhere, a site of another image, and a word
    // that is no address.
    let mut wrong = doc.clone();
    let image = &mut wrong["caller_relocations"]["images"][0];
    image["refused"] = json!(true);
    image["excluded_sites"][0]["site"] = json!("elsewhere.sprx:fn_1:0x2");
    image["excluded_sites"][0]["read"] = json!(["slot"]);
    let mut missing = doc.clone();
    missing
        .as_object_mut()
        .map(|m| m.remove("caller_relocations"));
    assert_eq!(
        vec!["caller_relocations: missing-caller-relocations".to_string()],
        faults(&missing)
    );
    let found = faults(&wrong);
    for expected in [
        "caller_relocations.images[0].refused: bad-value",
        "caller_relocations.images[0].excluded_sites[0].site: bad-value",
        "caller_relocations.images[0].excluded_sites[0].read[0]: bad-format",
    ] {
        assert!(found.iter().any(|f| f == expected), "{expected}: {found:?}");
    }
}
