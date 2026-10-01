// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-54: how a caller uses a function, from the imports its run called around each call site.
//! tiny.c built with `TINY_ORDER_CALLER` has `tiny_uses_in_order`, which calls three of tiny's own
//! exports through imports, A then B then C; `TINY_ORDER_REVERSED`, the control, calls them C, B, A.
//! The module is its own caller corpus, so the ingest measures the three and sweeps the call.

use std::path::{Path, PathBuf};

use atlas_shared::nid;
use serde_json::{json, Value};

const LIBRARY: &str = "libSceTiny";
const A: &str = "fnTwoArgs";
const B: &str = "fnThreeArgs";
const C: &str = "fnSixArgs";

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// tiny.c with the ordered caller, `reversed` or not, measured with itself as its callers.
fn measured(dir: &Path, reversed: bool) -> Value {
    let sym = |name: &str| {
        format!(
            "-DTINY_{name}_SYM=\"{}#A#A\"",
            nid(match name {
                "A" => A,
                "B" => B,
                _ => C,
            })
        )
    };
    let mut flags = vec![
        "-DTINY_ORDER_CALLER".to_string(),
        "-fasynchronous-unwind-tables".into(),
        "-Wl,--eh-frame-hdr".into(),
        sym("A"),
        sym("B"),
        sym("C"),
    ];
    if reversed {
        flags.push("-DTINY_ORDER_REVERSED".into());
    }
    let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
    let module =
        atlas_testkit::sce::build(&dir.join("build"), &flags).expect("tiny.c builds ordered");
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

/// The NIDs of one side of `name`'s usage, most common first.
fn side(doc: &Value, name: &str, key: &str) -> Vec<String> {
    doc["functions"][nid(name)]["usage"][key]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| e["nid"].as_str().map(str::to_string))
        .collect()
}

/// The call site of `name` in `tiny_uses_in_order`: the one of its callers whose window is not
/// empty, since nothing else in tiny calls these three.
fn site<'v>(doc: &'v Value, name: &str) -> &'v Value {
    let callers = doc["functions"][nid(name)]["callers"]
        .as_array()
        .expect("callers");
    assert_eq!(1, callers.len(), "{callers:#?}");
    &callers[0]
}

fn usage_faults(doc: &Value) -> Vec<String> {
    atlas_format::validate::check_value(doc, false)
        .into_iter()
        .filter(|f| f.at.contains("usage") || f.at.contains(".before") || f.at.contains(".after"))
        .map(|f| format!("{}: {}", f.at, f.code))
        .collect()
}

#[test]
fn a_caller_calling_a_b_c_shows_a_before_and_c_after_b_and_the_reversed_order_shows_it_changed() {
    let dir = std::env::temp_dir().join(format!("ps4-abi-usage-{}", std::process::id()));
    let _scratch = Scratch(dir.clone());
    let doc = measured(&dir.join("ordered"), false);
    let (a, b, c) = (nid(A), nid(B), nid(C));

    // AC1: each reached site records the imports its run called around it, by NID, in run order.
    let at_b = site(&doc, B);
    assert_eq!(json!([a]), at_b["before"], "{at_b:#}");
    assert_eq!(json!([c]), at_b["after"], "{at_b:#}");
    assert_eq!(json!([]), site(&doc, A)["before"]);
    assert_eq!(json!([b, c]), site(&doc, A)["after"]);
    assert_eq!(json!([a, b]), site(&doc, C)["before"]);
    assert_eq!(json!([]), site(&doc, C)["after"]);

    // AC2: per function, the predecessors and successors with their counts and a sample site.
    let usage = &doc["functions"][&b]["usage"];
    assert_eq!(json!(3), usage["window"]);
    assert_eq!(json!(1), usage["sites"]);
    assert_eq!(
        json!([{"nid": a, "count": 1, "sample": at_b["id"]}]),
        usage["before"]
    );
    assert_eq!(
        json!([{"nid": c, "count": 1, "sample": at_b["id"]}]),
        usage["after"]
    );
    assert_eq!("ABI-54", usage["task"]);
    assert_eq!(vec![b.clone(), c.clone()], side(&doc, A, "after"));
    assert_eq!(Vec::<String>::new(), side(&doc, A, "before"));
    // A function nothing calls here has no usage: the absence is the result.
    assert!(doc["functions"][nid("fnNoArgs")].get("usage").is_none());
    assert_eq!(Vec::<String>::new(), usage_faults(&doc));

    // The validator's controls: a sample that is none of the callers, and a list out of order.
    let mut wrong = doc.clone();
    wrong["functions"][&b]["usage"]["before"][0]["sample"] = json!("elsewhere:fn_1:0x2");
    wrong["functions"][&a]["usage"]["after"][1]["count"] = json!(2);
    wrong["functions"][&a]["callers"][0]["before"] = json!(["1", "2", "3", "4"]);
    let faults = usage_faults(&wrong);
    for expected in [
        format!("functions.{b}.usage.before[0].sample"),
        format!("functions.{a}.usage.after[1].count"),
        format!("functions.{a}.callers[0].before"),
    ] {
        assert!(
            faults.iter().any(|f| f.starts_with(&expected)),
            "{expected}: {faults:?}"
        );
    }

    // The control: the same caller calling C, B, A: B's neighbours change sides.
    let doc = measured(&dir.join("reversed"), true);
    let at_b = site(&doc, B);
    assert_eq!(json!([c]), at_b["before"]);
    assert_eq!(json!([a]), at_b["after"]);
    assert_eq!(vec![c.clone()], side(&doc, B, "before"));
    assert_eq!(vec![a.clone()], side(&doc, B, "after"));
    assert_eq!(vec![b, a], side(&doc, C, "after"));
}
