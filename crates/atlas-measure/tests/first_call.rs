// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-100: a first call is one nothing the probe emulated came before, as probe-core records it,
//! not one where no argument register holds the clobber marker. tiny.c built with
//! `TINY_REWRITE_CALLER` has `tiny_six_after_a_call`, which calls fnTwoArgs and then fnSixArgs with
//! all six registers written again, and `tiny_six_first`, which calls fnSixArgs first: the control.

use std::path::{Path, PathBuf};

use atlas_shared::nid;
use serde_json::Value;

const LIBRARY: &str = "libSceTiny";
const BEFORE: &str = "fnTwoArgs";
const SIX: &str = "fnSixArgs";

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

fn measured(dir: &Path) -> Value {
    let flags = [
        "-DTINY_REWRITE_CALLER".to_string(),
        "-fasynchronous-unwind-tables".into(),
        "-Wl,--eh-frame-hdr".into(),
        format!("-DTINY_BEFORE_SYM=\"{}#A#A\"", nid(BEFORE)),
        format!("-DTINY_SIX_SYM=\"{}#A#A\"", nid(SIX)),
    ];
    let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
    let module = atlas_testkit::sce::build(&dir.join("build"), &flags).expect("tiny.c builds");
    let lib = dir.join("callers");
    std::fs::create_dir_all(&lib).expect("mkdir");
    std::fs::copy(&module, lib.join("libSceTiny.sprx")).expect("placed");
    let options = atlas_measure::ingest::Options {
        library: LIBRARY.into(),
        firmware: Some("n/a: built from tests/synthetic/tiny.c".into()),
        source_path: Some("tests/synthetic/tiny.c".into()),
        callers: Some(
            atlas_measure::ceilings::Corpus::scan(&lib, "tiny, its own caller").expect("scans"),
        ),
        ..Default::default()
    };
    atlas_measure::ingest::ingest(&module, &options).expect("ingests")
}

/// The function part of a caller id, `<image>:fn_<hex>:0x<hex>`.
fn function(caller: &Value) -> Option<String> {
    caller["id"]
        .as_str()
        .and_then(|s| s.split(':').nth(1))
        .map(str::to_string)
}

#[test]
fn a_call_after_an_emulated_one_is_no_first_call_though_every_register_was_rewritten() {
    let dir = std::env::temp_dir().join(format!("ps4-abi-first-call-{}", std::process::id()));
    let _scratch = Scratch(dir.clone());
    let doc = measured(&dir);
    let callers = doc["functions"][nid(SIX)]["callers"]
        .as_array()
        .expect("fnSixArgs has callers");
    assert_eq!(2, callers.len(), "{callers:#?}");
    // Every register was written again, so nothing holds the marker at either call: the clobber set
    // cannot tell the two apart, which is what the rule before ps4-abi ABI-100 read.
    for c in callers {
        assert_eq!(Some(6), c["sound_ceiling"].as_u64(), "{c:#}");
    }
    let before = doc["functions"][nid(BEFORE)]["callers"]
        .as_array()
        .expect("fnTwoArgs has a caller");
    assert_eq!(1, before.len(), "{before:#?}");
    assert_eq!(Some(true), before[0]["first_call"].as_bool());
    // The call in the function that called fnTwoArgs first is no first call; the control, the one
    // in the other function, is.
    for c in callers {
        let after_a_call = function(c) == function(&before[0]);
        assert_eq!(Some(!after_a_call), c["first_call"].as_bool(), "{c:#}");
    }
    assert!(
        callers.iter().any(|c| function(c) == function(&before[0])),
        "{callers:#?}"
    );
}
