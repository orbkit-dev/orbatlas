// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-160: the constants callers pass in each argument, measured. tiny.c built with
//! `TINY_CONSTANT_CALLER` has sceTinyProcessTime, which calls sceTinyClockGet(15, ts) directly, and
//! tiny_passes_fifteen, which calls it through an import; the controls, sceTinyClockAfter and
//! tiny_passes_computed, pass a value they computed. The module is its own caller corpus.

use std::path::{Path, PathBuf};

use atlas_shared::nid;
use serde_json::{json, Value};

const LIBRARY: &str = "libSceTiny";
const ALSO: &[&str] = &["sceTinyClockGet", "sceTinyProcessTime", "sceTinyClockAfter"];

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

fn measured(dir: &Path) -> (Value, atlas_measure::ceilings::Corpus) {
    let flags = [
        "-DTINY_CONSTANT_CALLER".to_string(),
        "-fasynchronous-unwind-tables".into(),
        "-Wl,--eh-frame-hdr".into(),
        format!("-DTINY_CLOCK_SYM=\"{}#A#A\"", nid("sceTinyClockGet")),
    ];
    let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
    let module = atlas_testkit::sce::build_exporting(&dir.join("build"), &flags, ALSO)
        .expect("tiny.c builds with its constant callers");
    let lib = dir.join("callers");
    std::fs::create_dir_all(&lib).expect("mkdir");
    std::fs::copy(&module, lib.join("libSceTiny.sprx")).expect("placed");
    let corpus =
        || atlas_measure::ceilings::Corpus::scan(&lib, "tiny, its own caller").expect("scans");
    let options = atlas_measure::ingest::Options {
        library: LIBRARY.into(),
        firmware: Some("n/a: built from tests/synthetic/tiny.c".into()),
        source_path: Some("tests/synthetic/tiny.c".into()),
        callers: Some(corpus()),
        ..Default::default()
    };
    let doc = atlas_measure::ingest::ingest(&module, &options).expect("ingests");
    (doc, corpus())
}

/// `(position, value, [(internal, id prefix)])` per value of `name`'s call_constants.
/// `(position, value, [(internal, image:function)])`.
type Found = Vec<(u64, String, Vec<(bool, String)>)>;

fn constants(doc: &Value, name: &str) -> Found {
    let mut out = Vec::new();
    for a in doc["functions"][nid(name)]["call_constants"]["arguments"]
        .as_array()
        .into_iter()
        .flatten()
    {
        for v in a["values"].as_array().into_iter().flatten() {
            let sites = v["sites"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|s| {
                    let id = s["id"].as_str().unwrap_or("");
                    let (image, function) = id.split_once(':').unwrap_or((id, ""));
                    let function = function.split(':').next().unwrap_or("");
                    (
                        s["internal"].as_bool().unwrap_or(false),
                        format!("{image}:{function}"),
                    )
                })
                .collect();
            out.push((
                a["position"].as_u64().unwrap_or(99),
                v["value"].as_str().unwrap_or("").to_string(),
                sites,
            ));
        }
    }
    out
}

fn address(doc: &Value, name: &str) -> String {
    let a = doc["functions"][nid(name)]["address"]
        .as_str()
        .expect("an address");
    format!("fn_{}", a.trim_start_matches("0x"))
}

fn first_value(doc: &mut Value) -> &mut Value {
    &mut doc["functions"][nid("sceTinyClockGet")]["call_constants"]["arguments"][0]["values"][0]
}

fn faults(doc: &Value) -> Vec<String> {
    atlas_format::validate::check_value(doc, false)
        .into_iter()
        .map(|f| format!("{}: {}", f.at, f.code))
        .collect()
}

#[test]
fn the_constant_a_caller_passes_is_recorded_per_argument_and_a_computed_value_is_not() {
    let dir = std::env::temp_dir().join(format!("ps4-abi-call-constants-{}", std::process::id()));
    let _scratch = Scratch(dir.clone());
    let (doc, corpus) = measured(&dir);

    // AC2: 15 at argument 0, from the direct call in sceTinyProcessTime (this image's own, like
    // sceKernelGetProcessTime's call of clock_gettime) and from the import call the sweep reached.
    // The controls pass a computed value, and the pointer is forwarded: neither is a value here.
    let found = constants(&doc, "sceTinyClockGet");
    assert_eq!(1, found.len(), "{found:#?}");
    let (position, value, sites) = &found[0];
    assert_eq!((0, "0xf"), (*position, value.as_str()), "{found:#?}");
    let processes = address(&doc, "sceTinyProcessTime");
    assert!(
        sites.contains(&(true, format!("tiny.oelf:{processes}"))),
        "{sites:#?}"
    );
    assert_eq!(2, sites.len(), "{sites:#?}");
    let swept: Vec<&(bool, String)> = sites.iter().filter(|s| !s.0).collect();
    assert_eq!(1, swept.len(), "{sites:#?}");
    assert!(swept[0].1.starts_with("libSceTiny.sprx:fn_"), "{sites:#?}");
    let after = address(&doc, "sceTinyClockAfter");
    assert!(!sites.iter().any(|s| s.1.ends_with(&after)), "{sites:#?}");
    // Each site says which load it came from, at the width it wrote.
    let site = &doc["functions"][nid("sceTinyClockGet")]["call_constants"]["arguments"][0]
        ["values"][0]["sites"][0];
    assert_eq!(json!(32), site["bits"], "{site:#}");
    assert!(site["load"].as_str().is_some_and(|l| l.starts_with("0x")));
    // Nothing calls the callers themselves.
    assert!(doc["functions"][nid("sceTinyProcessTime")]["call_constants"].is_null());

    // AC1: the validator holds it, and fails on what it forbids.
    assert!(faults(&doc).is_empty(), "{:#?}", faults(&doc));
    let mut wide = doc.clone();
    first_value(&mut wide)["value"] = json!("0x100000000");
    assert!(
        faults(&wide).iter().any(|f| f.ends_with("wider-than-load")),
        "{:#?}",
        faults(&wide)
    );
    let mut stranger = doc.clone();
    for s in first_value(&mut stranger)["sites"]
        .as_array_mut()
        .expect("sites")
    {
        if s["internal"] == json!(false) {
            s["id"] = json!("nobody.sprx:fn_10:0x20");
        }
    }
    assert!(
        faults(&stranger)
            .iter()
            .any(|f| f.ends_with("unknown-caller")),
        "{:#?}",
        faults(&stranger)
    );

    // measured/callers/: the corpus file records what the corpus's callers pass, and nothing of
    // the callee's own calls.
    let request = atlas_measure::corpus::Request {
        id: "test-constants",
        corpus: &corpus,
        budget: None,
    };
    let file = atlas_measure::corpus::ingest(&doc, &request).expect("the corpus ingests");
    let found = constants(&file, "sceTinyClockGet");
    assert_eq!(1, found.len(), "{found:#?}");
    assert_eq!(1, found[0].2.len(), "{found:#?}");
    assert!(!found[0].2[0].0, "{found:#?}");
    let corpus_faults = atlas_format::validate::check_corpus(&file);
    assert!(corpus_faults.is_empty(), "{corpus_faults:#?}");
}
