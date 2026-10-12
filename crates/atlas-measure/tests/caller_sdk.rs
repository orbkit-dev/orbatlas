// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-121: a caller image's SDK, read from its process param, and a call site at a gated function
//! counted only toward the arm that SDK selects (ps4-abi decision-29 §5).
//!
//! The executables are tiny_caller.c's module with its module param turned into a process param of
//! a chosen SDK: the program header retyped `PT_SCE_PROCPARAM` and the block rewritten, so each
//! answer is known by construction. The module left as built is the system-module case: no param.

use std::path::{Path, PathBuf};

use atlas_elftest::elf::{build, Seg};
use atlas_measure::ceilings::Corpus;
use atlas_measure::gates::process_param_sdk;
use serde_json::{json, Value};

use atlas_shared::sce::{PT_SCE_MODULEPARAM, PT_SCE_PROCPARAM};

const ORBI: u32 = 0x4942_524f;

/// tiny.c with sceTinySdkSame, a gate whose arms differ in nothing measured (decision-23).
const SAME: &[&str] = &["-DTINY_SDK_SAME"];

/// A process param block: size, magic, the word at +0xc, the SDK.
fn block(size: u64, magic: u32, word: u32, sdk: u32) -> Vec<u8> {
    let mut b = size.to_le_bytes().to_vec();
    b.extend(magic.to_le_bytes());
    b.extend(word.to_le_bytes());
    b.extend(sdk.to_le_bytes());
    b.extend([0u8; 12]);
    b
}

fn with_param(param: Vec<u8>, kind: u32) -> Vec<u8> {
    build(
        &[
            Seg::text(0x40_1000, vec![0xc3]),
            Seg::data(0x40_2000, param, kind),
        ],
        false,
    )
}

/// The reader, on images whose param the test wrote. Each control fails one of libkernel's checks.
#[test]
fn the_sdk_is_read_from_the_process_param_and_nothing_else_is() {
    assert_eq!(
        Some(0x0450_0001),
        process_param_sdk(&with_param(
            block(0x20, ORBI, 5, 0x0450_0001),
            PT_SCE_PROCPARAM
        ))
    );
    for (why, image) in [
        (
            "no process param: the block under another type",
            with_param(block(0x20, ORBI, 5, 0x0450_0001), PT_SCE_MODULEPARAM),
        ),
        (
            "a wrong magic",
            with_param(block(0x20, 0x3c13_f4bf, 5, 0x0450_0001), PT_SCE_PROCPARAM),
        ),
        (
            "the word at +0xc is 0",
            with_param(block(0x20, ORBI, 0, 0x0450_0001), PT_SCE_PROCPARAM),
        ),
        (
            "a size below 0x14",
            with_param(block(0x10, ORBI, 5, 0x0450_0001), PT_SCE_PROCPARAM),
        ),
        ("not an ELF", vec![0u8; 64]),
    ] {
        assert_eq!(None, process_param_sdk(&image), "{why}");
    }
}

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// tiny_caller's module with its module param rewritten as a process param of `sdk` and `magic`.
fn executable(module: &[u8], magic: u32, sdk: u32) -> Vec<u8> {
    let mut out = module.to_vec();
    let u16_at = |d: &[u8], at: usize| u16::from_le_bytes([d[at], d[at + 1]]) as usize;
    let u64_at = |d: &[u8], at: usize| {
        u64::from_le_bytes(d[at..at + 8].try_into().expect("8 bytes")) as usize
    };
    let (phoff, size, count) = (u64_at(&out, 0x20), u16_at(&out, 0x36), u16_at(&out, 0x38));
    let at = (0..count)
        .map(|i| phoff + i * size)
        .find(|&at| out[at..at + 4] == PT_SCE_MODULEPARAM.to_le_bytes())
        .expect("the module param's header");
    out[at..at + 4].copy_from_slice(&PT_SCE_PROCPARAM.to_le_bytes());
    let offset = u64_at(&out, at + 8);
    out[offset + 8..offset + 12].copy_from_slice(&magic.to_le_bytes());
    out[offset + 12..offset + 16].copy_from_slice(&1u32.to_le_bytes());
    out[offset + 16..offset + 20].copy_from_slice(&sdk.to_le_bytes());
    out
}

struct Fixture {
    _scratch: Scratch,
    measured: Value,
    corpus: Corpus,
    modules: Corpus,
}

/// tiny.c measured, and two corpora of tiny_caller: four images, and the module alone.
fn fixture() -> Fixture {
    // One directory per fixture: the tests of this file run in parallel in one process, and one's
    // Scratch removed on drop must not take another's images with it.
    use std::sync::atomic::{AtomicUsize, Ordering};
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "ps4-abi-caller-sdk-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    let scratch = Scratch(dir.clone());
    let tiny = atlas_testkit::sce::build_exporting(&dir.join("tiny"), SAME, &["sceTinySdkSame"])
        .expect("tiny builds");
    let options = atlas_measure::ingest::Options {
        library: "libSceTiny".into(),
        firmware: Some("n/a: built from tests/synthetic/tiny.c".into()),
        source_path: Some("tests/synthetic/tiny.c".into()),
        ..Default::default()
    };
    let measured = atlas_measure::ingest::ingest(&tiny, &options).expect("tiny ingests");
    let caller = atlas_testkit::sce::build_caller(&dir.join("caller")).expect("the caller builds");
    let module = std::fs::read(&caller).expect("built");
    let place = |root: &Path, rel: &str, bytes: &[u8]| {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().expect("a parent")).expect("mkdir");
        std::fs::write(p, bytes).expect("written");
    };
    let apps = dir.join("apps");
    place(
        &apps,
        "LOW/eboot.bin",
        &executable(&module, ORBI, 0x0450_0000),
    );
    place(
        &apps,
        "HIGH/eboot.bin",
        &executable(&module, ORBI, 0x0550_0000),
    );
    place(
        &apps,
        "BAD/eboot.bin",
        &executable(&module, 0x3c13_f4bf, 0x0550_0000),
    );
    place(&apps, "lib/tiny_caller.sprx", &module);
    let system = dir.join("system");
    place(&system, "tiny_caller.sprx", &module);
    Fixture {
        _scratch: scratch,
        measured,
        corpus: Corpus::scan(&apps, "four test images").expect("scans"),
        modules: Corpus::scan(&system, "a test module").expect("scans"),
    }
}

fn site(record: &Value, image: &str) -> Value {
    record["callers"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|c| c["id"].as_str().is_some_and(|i| i.starts_with(image)))
        .cloned()
        .unwrap_or(Value::Null)
}

fn ids(v: &Value) -> Vec<String> {
    let mut out: Vec<String> = v
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| i.as_str())
        .map(|i| i.split(':').next().unwrap_or("").to_string())
        .collect();
    out.sort();
    out
}

/// AC1 and AC2 over one corpus: each caller entry names its image's SDK; at the gated function the
/// site below the threshold counts only toward the lower arm, the one above only as the record's
/// own, and the module and the image with a wrong magic toward neither, which not_established says.
/// The control for the division: an ungated function keeps every site, and so does a gated one
/// whose arms differ in nothing measured (decision-23).
#[test]
fn a_site_at_a_gated_function_counts_toward_the_arm_its_image_selects() {
    let f = fixture();
    let request = atlas_measure::corpus::Request {
        id: "test-sdk",
        corpus: &f.corpus,
        budget: None,
    };
    let doc = atlas_measure::corpus::ingest(&f.measured, &request).expect("ingests");
    assert_eq!(
        Vec::<atlas_format::validate::Fault>::new(),
        atlas_format::validate::check_corpus(&doc)
    );
    let functions = &doc["functions"];
    let takes = &functions[atlas_shared::nid("sceTinyTakesPath")];
    for (image, sdk) in [
        ("LOW/eboot.bin", json!("0x04500000")),
        ("HIGH/eboot.bin", json!("0x05500000")),
        ("BAD/eboot.bin", json!("unknown")),
        ("lib/tiny_caller.sprx", json!("unknown")),
    ] {
        assert_eq!(sdk, site(takes, image)["sdk"], "{image}: {takes:#}");
    }
    assert!(takes.get("sdk_arms").is_none(), "ungated: {takes:#}");

    let gated = &functions[atlas_shared::nid("sceTinySdkGate")];
    assert_eq!(
        vec!["HIGH/eboot.bin".to_string()],
        ids(&json!(gated["callers"]
            .as_array()
            .expect("callers")
            .iter()
            .map(|c| c["id"].clone())
            .collect::<Vec<_>>())),
        "{gated:#}"
    );
    let arms = &gated["sdk_arms"];
    assert_eq!("ABI-121", arms["task"]);
    assert_eq!(1, arms["arms"].as_array().expect("arms").len());
    assert_eq!(
        json!({"from": null, "below": "0x05000000"}),
        arms["arms"][0]["sdk"]
    );
    assert_eq!(
        vec!["LOW/eboot.bin".to_string()],
        ids(&arms["arms"][0]["callers"])
    );
    assert_eq!(
        vec![
            "BAD/eboot.bin".to_string(),
            "lib/tiny_caller.sprx".to_string()
        ],
        ids(&arms["no_arm"])
    );
    assert!(
        gated["not_established"]["sdk_arm"]
            .as_str()
            .is_some_and(|s| s.contains("2 call site(s)")),
        "{gated:#}"
    );
    // decision-23 (owner, 2026-10-12): a gate whose arms differ in nothing measured keeps every
    // site, whatever its image's SDK; sceTinySdkGate, whose arms differ, is the control above.
    let same = &functions[atlas_shared::nid("sceTinySdkSame")];
    assert_eq!(
        json!([]),
        f.measured["functions"][atlas_shared::nid("sceTinySdkSame")]["sdk_gates"]["differs"]
    );
    assert!(same.get("sdk_arms").is_none(), "{same:#}");
    assert_eq!(
        vec![
            "BAD/eboot.bin".to_string(),
            "HIGH/eboot.bin".to_string(),
            "LOW/eboot.bin".to_string(),
            "lib/tiny_caller.sprx".to_string()
        ],
        ids(&json!(same["callers"]
            .as_array()
            .expect("callers")
            .iter()
            .map(|c| c["id"].clone())
            .collect::<Vec<_>>())),
        "{same:#}"
    );
}

/// A system module's site at a gated function counts toward no arm, in the callee's own file; the
/// controls, the same module's sites at an ungated function and at a gate whose arms differ in
/// nothing measured (decision-23), still count.
#[test]
fn a_system_module_site_counts_toward_no_arm() {
    let f = fixture();
    let dir = f._scratch.0.join("again");
    let tiny =
        atlas_testkit::sce::build_exporting(&dir, SAME, &["sceTinySdkSame"]).expect("tiny builds");
    let options = atlas_measure::ingest::Options {
        library: "libSceTiny".into(),
        firmware: Some("n/a: built from tests/synthetic/tiny.c".into()),
        source_path: Some("tests/synthetic/tiny.c".into()),
        callers: Some(f.modules),
        ..Default::default()
    };
    let doc = atlas_measure::ingest::ingest(&tiny, &options).expect("ingests");
    assert_eq!(
        Vec::<atlas_format::validate::Fault>::new(),
        atlas_format::validate::check_value(&doc, true)
    );
    let gated = &doc["functions"][atlas_shared::nid("sceTinySdkGate")];
    assert!(gated.get("callers").is_none(), "{gated:#}");
    assert!(gated["arity"].get("ceiling").is_none(), "{gated:#}");
    assert_eq!(
        vec!["tiny_caller.sprx".to_string()],
        ids(&gated["sdk_arms"]["no_arm"])
    );
    assert!(
        gated["not_established"]["ceiling"]
            .as_str()
            .is_some_and(|s| s.contains("SDK-gated")),
        "{gated:#}"
    );
    assert!(gated["not_established"]["sdk_arm"].is_string(), "{gated:#}");
    // decision-23: the module's site at a gate whose arms differ in nothing measured still counts.
    let same = &doc["functions"][atlas_shared::nid("sceTinySdkSame")];
    assert!(same["sdk_gates"].is_object(), "{same:#}");
    assert!(same["callers"].is_array(), "{same:#}");
    assert!(same.get("sdk_arms").is_none(), "{same:#}");
    let takes = &doc["functions"][atlas_shared::nid("sceTinyTakesPath")];
    assert!(takes["callers"].is_array(), "{takes:#}");
    assert!(takes["callers"][0].get("sdk").is_none(), "{takes:#}");
}

/// ATL-66.4: a PS5 title's executable with a process param of the 7.00 dump's executables' shape
/// (`ORBI`, 5 at +0xc, a PS4-numbered word at +0x10, a PS5-numbered one at +0x14) under a PPSA
/// title's directory of a PS5 corpus: its site at the gated function counts toward no arm and its
/// SDK is `unknown`, because which word of PS5's param the kernel answers is not in the dump
/// (decision-20); not_established says so. The control: the same block read by PS4's reader gives
/// +0x10's word, so the PS5 answer is the rule, not a block unread.
#[test]
fn a_ps5_titles_process_param_is_not_read_as_its_sdk() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "atlas-caller-sdk-ps5-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    let _scratch = Scratch(dir.clone());
    let tiny = atlas_testkit::sce::build_ps5(&dir.join("tiny"), &[]).expect("tiny builds, PS5");
    let options = atlas_measure::ingest::Options {
        library: "libSceTiny".into(),
        firmware: Some("n/a: built from tests/synthetic/tiny.c".into()),
        source_path: Some("tests/synthetic/tiny.c".into()),
        ..Default::default()
    };
    let measured = atlas_measure::ingest::ingest(&tiny, &options).expect("tiny ingests");
    assert_eq!("ps5", measured["image"]["platform"]);
    let caller = atlas_testkit::sce::build_caller_ps5(&dir.join("caller")).expect("caller, PS5");
    let mut eboot = executable(&std::fs::read(&caller).expect("built"), ORBI, 0x1059_0001);
    // The dump's shape: 5 at +0xc and the second word at +0x14.
    let u64_at = |d: &[u8], at: usize| {
        u64::from_le_bytes(d[at..at + 8].try_into().expect("8 bytes")) as usize
    };
    let (phoff, size) = (u64_at(&eboot, 0x20), usize::from(eboot[0x36]));
    let param = (0..usize::from(eboot[0x38]))
        .map(|i| phoff + i * size)
        .find(|&at| eboot[at..at + 4] == PT_SCE_PROCPARAM.to_le_bytes())
        .map(|at| u64_at(&eboot, at + 8))
        .expect("the process param");
    eboot[param + 12..param + 16].copy_from_slice(&5u32.to_le_bytes());
    eboot[param + 20..param + 24].copy_from_slice(&0x0700_0044u32.to_le_bytes());
    assert_eq!(Some(0x1059_0001), process_param_sdk(&eboot), "the control");

    let apps = dir.join("apps");
    let path = apps.join("PPSA00001-app0/eboot.bin");
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("mkdir");
    std::fs::write(&path, &eboot).expect("written");
    let mut corpus = Corpus::scan(&apps, "a PS5 test title").expect("scans");
    corpus.platform = atlas_image::sce::Platform::Ps5;
    let request = atlas_measure::corpus::Request {
        id: "test-ps5-sdk",
        corpus: &corpus,
        budget: None,
    };
    let doc = atlas_measure::corpus::ingest(&measured, &request).expect("ingests");
    assert_eq!(
        Vec::<atlas_format::validate::Fault>::new(),
        atlas_format::validate::check_corpus(&doc)
    );
    let takes = &doc["functions"][atlas_shared::nid("sceTinyTakesPath")];
    assert_eq!(
        json!("unknown"),
        site(takes, "PPSA00001-app0")["sdk"],
        "{takes:#}"
    );
    let gated = &doc["functions"][atlas_shared::nid("sceTinySdkGate")];
    assert!(
        gated["callers"].as_array().is_none_or(Vec::is_empty),
        "{gated:#}"
    );
    assert_eq!(
        vec!["PPSA00001-app0/eboot.bin".to_string()],
        ids(&gated["sdk_arms"]["no_arm"])
    );
    let why = gated["not_established"]["sdk_arm"].as_str().unwrap_or("");
    assert!(
        why.contains("which word of PS5's param is the SDK is not established"),
        "{gated:#}"
    );
}
