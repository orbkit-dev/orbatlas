// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-166 (carried from ps4-abi's abi-core/tests/ghidra_facts.rs at f6c51e4,
//! `no_names_prototype_is_lost_by_keeping_typedef_names`): with the generator's declarations
//! (atlas-app's [`Generated`], which atlas-decomp may not hold), every names/ prototype decomp was
//! sent before C's typedefs kept their names is sent now. Over every names/ file of the reference at
//! its HEAD (a rule, decision-22) and tiny.c's module built by the test; nothing of the store.

mod support;

use std::collections::BTreeSet;

use atlas_app::generator::Generated;
use atlas_decomp::ghidra_facts::{names_prototype, Declarations, Library, KEPT};
use atlas_shared::nid;
use serde_json::Value;

/// ps4-abi ABI-166, never worse than today: over every committed names/ file, each function whose
/// declaration decomp was sent before C's typedefs kept their names is sent now, and a typedef
/// such as size_t reads by its name. The control: a planted spelling only a header could give
/// (`SceFooParam *`) still takes the old fallback, `void *`, listed as substituted.
#[test]
fn no_names_prototype_is_lost_by_keeping_typedef_names() {
    let root = support::root();
    let (mut sent, mut kept) = (0, 0);
    for library in atlas_generate::generate::measured_libraries(&root.join("measured")) {
        let Ok(text) = std::fs::read_to_string(root.join(format!("names/{library}.yaml"))) else {
            continue;
        };
        let doc = atlas_choices::names::read(&text).expect("a names file reads");
        let measured: Value = serde_json::from_str(
            &std::fs::read_to_string(root.join(format!("measured/{library}.json")))
                .expect("its measurement"),
        )
        .expect("JSON");
        let structs: BTreeSet<String> = doc
            .get("structures")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|s| s["structure"].as_str().map(str::to_string))
            .collect();
        let lib = Library {
            measured: &measured,
            names: &doc,
        };
        for f in doc
            .get("functions")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(name) = f["function"].as_str() else {
                continue;
            };
            let Ok((d, _)) = Generated.declaration(&lib, &nid(name), Some(name)) else {
                continue;
            };
            let old = names_prototype(&d, name, &structs, false);
            let new = names_prototype(&d, name, &structs, true);
            if old.is_ok() {
                sent += 1;
                assert!(new.is_ok(), "{library} {name}: {old:?} is lost: {new:?}");
            }
            if new
                .as_ref()
                .is_ok_and(|(l, _)| KEPT.iter().any(|k| l.contains(k)))
            {
                kept += 1;
            }
        }
    }
    assert!(sent > 0, "no names/ prototype was sent at all");
    eprintln!("{sent} names/ prototype(s) sent as before; {kept} now name a kept typedef");

    // A typedef reads by its name; the control, the mapping before, reads decomp's core type; and a
    // spelling only a header could give takes the old fallback either way.
    let dir = std::env::temp_dir().join(format!("atlas-app-kept-typedefs-{}", std::process::id()));
    let module = support::sce_module::build(&dir.join("build"), &[]).expect("tiny.c builds");
    let options = atlas_measure::ingest::Options {
        library: "libSceTiny".into(),
        firmware: Some("1.00".into()),
        source_path: Some("/system/common/lib/libSceTiny.sprx".into()),
        ..Default::default()
    };
    let tiny = atlas_measure::ingest::ingest(&module, &options).expect("ingests");
    std::fs::remove_dir_all(&dir).ok();
    let doc = atlas_choices::names::read(
        "schema: \"ps4-abi-names/1\"\nlibrary: \"libSceTiny\"\n\nfunctions:\n- function: \"fnTwoArgs\"\n  returns: \"int32_t\"\n  params:\n  - {\"name\": \"len\", \"type\": \"size_t\"}\n  - {\"name\": \"p\", \"type\": \"SceFooParam *\"}\n",
    )
    .expect("reads");
    let lib = Library {
        measured: &tiny,
        names: &doc,
    };
    let (d, _) = Generated
        .declaration(&lib, &nid("fnTwoArgs"), None)
        .expect("a declaration");
    let none = BTreeSet::new();
    let (now, subs) = names_prototype(&d, "fnTwoArgs", &none, true).expect("sent");
    assert!(
        now.contains("size_t len") && now.contains("void *p"),
        "{now}"
    );
    assert!(subs.iter().any(|s| s.contains("SceFooParam *")), "{subs:?}");
    let (before, _) = names_prototype(&d, "fnTwoArgs", &none, false).expect("sent");
    assert!(
        before.contains("uint8 len") && before.contains("void *p"),
        "{before}"
    );
}
