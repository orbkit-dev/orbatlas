// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-100's order, held through `ingest()` (ps4-abi ABI-111): what reads a floor runs after the wrappers
//! and forwarders raised it. tiny.c built with `TINY_FORWARDER` has `sceTinyForwards`, a forwarder
//! whose own run a small budget stops before its callee reads the second argument, and a caller
//! passing it a 32-bit value there. Its caller class at position 1 exists only once the forwarder
//! took its callee's floor of 2. The control is the same function made no forwarder.

use std::path::{Path, PathBuf};

use atlas_shared::nid;
use serde_json::Value;

const LIBRARY: &str = "libSceTiny";
const FORWARDS: &str = "sceTinyForwards";
const CALLEE: &str = "sceTinyLateSecond";

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// tiny.c with the forwarder, `extra` flags beside, ingested with itself as its caller corpus.
fn measured(dir: &Path, extra: &[&str]) -> Value {
    let mut flags = vec![
        "-DTINY_FORWARDER".to_string(),
        "-fasynchronous-unwind-tables".into(),
        "-Wl,--eh-frame-hdr".into(),
        format!("-DTINY_FORWARDS_SYM=\"{}#A#A\"", nid(FORWARDS)),
    ];
    flags.extend(extra.iter().map(|s| s.to_string()));
    let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
    let module =
        atlas_testkit::sce::build_exporting(&dir.join("build"), &flags, &[FORWARDS, CALLEE])
            .expect("tiny.c builds");
    let lib = dir.join("callers");
    std::fs::create_dir_all(&lib).expect("mkdir");
    std::fs::copy(&module, lib.join("libSceTiny.sprx")).expect("placed");
    let options = atlas_measure::ingest::Options {
        library: LIBRARY.into(),
        firmware: Some("n/a: built from tests/synthetic/tiny.c".into()),
        source_path: Some("tests/synthetic/tiny.c".into()),
        // Enough for the callee's own run to read esi, and not for the forwarder's, which is three
        // instructions longer; enough for the caller to reach its call.
        budget: Some(BUDGET),
        callers: Some(
            atlas_measure::ceilings::Corpus::scan(&lib, "tiny, its own caller").expect("scans"),
        ),
        ..Default::default()
    };
    atlas_measure::ingest::ingest(&module, &options).expect("ingests")
}

const BUDGET: u64 = 14;

#[test]
fn a_caller_class_reads_the_floor_a_forwarder_took_from_its_callee() {
    let dir = std::env::temp_dir().join(format!("ps4-abi-wrapper-order-{}", std::process::id()));
    let _scratch = Scratch(dir.clone());

    let doc = measured(&dir.join("forwarder"), &[]);
    let callee = &doc["functions"][nid(CALLEE)];
    assert_eq!(
        Some(2),
        callee["arity"]["floor"]["value"].as_u64(),
        "{callee:#}"
    );
    let f = &doc["functions"][nid(FORWARDS)];
    assert_eq!("call-return", f["forwarder"]["shape"], "{f:#}");
    assert_eq!(Some(2), f["arity"]["floor"]["value"].as_u64(), "{f:#}");
    assert!(
        f["arity"]["floor"]["via"]
            .as_str()
            .is_some_and(|v| v.starts_with("forwarder:")),
        "the floor is the callee's: {f:#}"
    );
    let classes = f["caller_classes"].as_array().expect("caller classes");
    let at_1 = classes.iter().find(|c| c["position"] == 1);
    assert_eq!(
        Some("int"),
        at_1.and_then(|c| c["class"].as_str()),
        "{classes:#?}"
    );

    // The control: no forwarder, so its own floor of 1 stands, and nothing is read at position 1.
    let doc = measured(&dir.join("control"), &["-DTINY_FORWARDS_CHANGED"]);
    let f = &doc["functions"][nid(FORWARDS)];
    assert!(f.get("forwarder").is_none(), "{f:#}");
    assert_eq!(Some(1), f["arity"]["floor"]["value"].as_u64(), "{f:#}");
    let classes = f["caller_classes"].as_array().cloned().unwrap_or_default();
    assert!(classes.iter().all(|c| c["position"] != 1), "{classes:#?}");
}
