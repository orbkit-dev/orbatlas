// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-86: the values a result takes, as measured/ records them, over tiny.c's module measured with
//! tiny_caller.c's as its callers. fnFlagsGate returns -22 on one path and 0 on the other; its
//! caller sceTinyCallerRetries asks again while it returns -22. The controls: sceTinyStateGet
//! returns what it loads, which is no constant, and the callers of sceTinyTakesPath compare its
//! result with nothing.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use atlas_format::validate::check_value;
use atlas_shared::nid;
use serde_json::Value;

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

fn measure(dir: &Path) -> Value {
    let module = atlas_testkit::sce::build(&dir.join("tiny"), &[]).expect("tiny.c builds");
    let caller =
        atlas_testkit::sce::build_caller(&dir.join("caller")).expect("tiny_caller.c builds");
    let callers = dir.join("callers");
    std::fs::create_dir_all(&callers).expect("mkdir");
    std::fs::copy(&caller, callers.join("libSceTinyCaller.sprx")).expect("placed");
    let options = atlas_measure::ingest::Options {
        library: "libSceTiny".into(),
        firmware: Some("n/a: built from tests/synthetic/tiny.c".into()),
        source_path: Some("tests/synthetic/tiny.c".into()),
        callers: Some(
            atlas_measure::ceilings::Corpus::scan(&callers, "tiny_caller.c, its caller")
                .expect("scans"),
        ),
        ..Default::default()
    };
    atlas_measure::ingest::ingest(&module, &options).expect("ingests")
}

fn doc() -> &'static Value {
    static DOC: OnceLock<Value> = OnceLock::new();
    DOC.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("orbatlas-values-{}", std::process::id()));
        let _scratch = Scratch(dir.clone());
        measure(&dir)
    })
}

fn function(name: &str) -> &'static Value {
    &doc()["functions"][nid(name)]
}

/// The signed values a function's ways out leave, and the reasons of those that leave none.
fn returned(name: &str) -> (Vec<i64>, Vec<String>) {
    let exits = function(name)["returned_values"]["exits"]
        .as_array()
        .unwrap_or_else(|| panic!("{name} has returned_values: {:#}", function(name)));
    let values = exits.iter().filter_map(|e| e["signed"].as_i64()).collect();
    let none = exits
        .iter()
        .filter_map(|e| e["none"].as_str().map(str::to_string))
        .collect();
    (values, none)
}

#[test]
fn the_document_is_valid() {
    assert_eq!(
        Vec::<atlas_format::validate::Fault>::new(),
        check_value(doc(), false)
    );
}

#[test]
fn each_way_out_has_the_constant_it_returns() {
    let (mut values, none) = returned("fnFlagsGate");
    values.sort_unstable();
    assert_eq!(vec![-22, 0], values, "{:#}", function("fnFlagsGate"));
    assert!(none.is_empty(), "{none:?}");
    for e in function("fnFlagsGate")["returned_values"]["exits"]
        .as_array()
        .unwrap()
    {
        assert!(e["set_at"].is_string() && e["at"].is_string(), "{e:#}");
        assert_eq!(Some(32), e["bits"].as_u64(), "{e:#}");
    }
    // The control: a value loaded from memory is no constant, and is said, not dropped.
    let (values, none) = returned("sceTinyStateGet");
    assert!(values.is_empty(), "{values:?}");
    assert!(
        none.iter().any(|n| n == "load" || n == "computed"),
        "{none:?}"
    );
}

#[test]
fn a_caller_compares_the_result_with_the_constant_it_loops_on() {
    let callers = function("fnFlagsGate")["callers"]
        .as_array()
        .expect("fnFlagsGate has a caller");
    let site = callers
        .iter()
        .find(|c| {
            c["result_compared"]["compared"]
                .as_array()
                .is_some_and(|l| !l.is_empty())
        })
        .unwrap_or_else(|| panic!("a site compares the result: {callers:#?}"));
    let compared = &site["result_compared"]["compared"];
    let minus = compared
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["signed"] == -22)
        .unwrap_or_else(|| panic!("compared with -22: {compared:#}"));
    assert_eq!("0xffffffea", minus["value"]);
    assert_eq!(32, minus["bits"]);
    assert!(minus["jump"]["condition"].is_string(), "{minus:#}");
    let summary = &function("fnFlagsGate")["result_compares"];
    assert_eq!(Some(1), summary["compared"].as_u64(), "{summary:#}");
    assert!(
        summary["values"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["signed"] == -22 && v["sites"] == 1),
        "{summary:#}"
    );
    // The control: sceTinyTakesPath's callers add to its result and compare it with nothing.
    let takes = function("sceTinyTakesPath");
    for c in takes["callers"]
        .as_array()
        .expect("sceTinyTakesPath has callers")
    {
        assert_eq!(
            Some(&vec![]),
            c["result_compared"]["compared"].as_array(),
            "{c:#}"
        );
    }
    assert_eq!(Some(0), takes["result_compares"]["compared"].as_u64());
}
