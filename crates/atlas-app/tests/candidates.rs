// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-48 AC3: at a pointer parameter, the structures already named that may be its type, each with
//! its evidence, and a key that binds the parameter's layout to one with that evidence as the
//! binding's source (ps4-abi decision-22, decision-18). ⚠ The pinned FreeBSD tree is required: a missing one
//! fails, never skips.

mod support;

use atlas_app::{Kinship, NamesPath, Session, Sourced};
use atlas_shared::nid;
use serde_json::{json, Value};

fn key(name: &str) -> String {
    format!("libkernel:{}:arg1", nid(name))
}

/// A layout of `extent` bytes with one 4-byte store at 0, the argument of `function`.
fn layout(function: &str, extent: u64) -> Value {
    json!({"from": {"function_nid": nid(function), "arg": 1},
           "write_extent": {"bytes": extent, "method": "a test", "assumes": "a test", "task": "ABI-1"},
           "accesses": [{"offset": 0, "width": 4, "access": "write", "zero": false,
                         "evidence": "a test", "at": "0x10", "method": "a test", "task": "ABI-1"}],
           "holes": [], "not_established": {}})
}

/// fstat, stat and lstat measured as thin wrappers over syscalls 189, 188 and 190, whose second
/// arguments FreeBSD types `struct stat *`. A caller passed one object to stat and to fstat. lstat's
/// layout is 32 bytes, which a 16-byte structure cannot be. sceKernelFoo is FreeBSD's nothing, and
/// no caller shares its object with anything.
fn session(dir: &std::path::Path) -> Session {
    let wrapper = |name: &str, syscall: u64| {
        json!({"nid": nid(name), "library": "libkernel", "address": "0x10",
            "arity": {"floor": {"value": 2, "source": "a test", "assumes": "a test",
                                "method": "a test", "task": "ABI-1"}},
            "wrapper": {"value": true, "syscall": syscall}, "not_established": {}})
    };
    let mut stat = layout("sceKernelStat", 8);
    stat["shared_objects"] = json!({"with": [{"key": key("sceKernelFstat"), "sites": 2,
        "call_sites": [{"caller": "app/eboot.bin:fn_100:0x120",
                        "other": "app/eboot.bin:fn_100:0x140", "region": "stack"}]}],
        "method": "a test", "assumes": "a test", "task": "ABI-48"});
    let measured = json!({"schema": "ps4-abi/4", "library": "libkernel",
        "functions": {nid("sceKernelFstat"): wrapper("sceKernelFstat", 189),
                      nid("sceKernelStat"): wrapper("sceKernelStat", 188),
                      nid("sceKernelLstat"): wrapper("sceKernelLstat", 190),
                      nid("sceKernelFoo"): {"nid": nid("sceKernelFoo"), "library": "libkernel",
                                            "address": "0x20", "not_established": {}}},
        "structures": {key("sceKernelFstat"): layout("sceKernelFstat", 16),
                       key("sceKernelStat"): stat,
                       key("sceKernelLstat"): layout("sceKernelLstat", 32),
                       key("sceKernelFoo"): layout("sceKernelFoo", 16)}});
    let names = format!(
        "schema: \"{}\"\nlibrary: \"libkernel\"\n\nfunctions:\n- function: \"sceKernelFstat\"\n\
         - function: \"sceKernelStat\"\n- function: \"sceKernelLstat\"\n",
        atlas_choices::names::SCHEMA
    );
    std::fs::create_dir_all(dir.join("names")).expect("mkdir");
    let trees = support::settings().trees;
    let master = trees[0]
        .checkout()
        .expect("HOME")
        .join("sys/kern/syscalls.master");
    let mut s = Session::from_parts(
        NamesPath::new(dir.join("names/libkernel.yaml")).expect("a names path"),
        measured,
        Some(&names),
    )
    .expect("opens")
    .with_tools(support::tools().clone())
    .with_syscalls(&master, trees[0].short())
    .expect("cargo xtask bootstrap fetched the tree");
    s.name_structure(&key("sceKernelFstat"), "SceKernelStat")
        .expect("named");
    s.type_source(
        &key("sceKernelFstat"),
        Sourced::Structure,
        &["structure"],
        "reading libkernel.sprx 0x10",
    )
    .expect("sourced");
    s
}

fn structure_faults(s: &Session) -> Vec<String> {
    s.faults()
        .into_iter()
        .filter(|f| f.at.starts_with("structures"))
        .map(|f| format!("{} {}: {}", f.at, f.code, f.message))
        .collect()
}

#[test]
fn binding_a_legacy_candidate_adopts_before_layout_change_with_changed_seed_control() {
    let dir = atlas_testkit::temp::TempDir::new().unwrap();
    let source = session(&dir);
    let mut doc = source.names().clone();
    doc["structures"][0].as_object_mut().unwrap().remove("id");
    let original = doc["structures"].as_array().unwrap().clone();
    let text = atlas_choices::names::write(&doc, "");
    let trees = support::settings().trees;
    let master = trees[0]
        .checkout()
        .unwrap()
        .join("sys/kern/syscalls.master");
    let mut editing = Session::from_parts(
        NamesPath::new(dir.join("names/libkernel.yaml")).unwrap(),
        source.measured().clone(),
        Some(&text),
    )
    .unwrap()
    .with_tools(support::tools().clone())
    .with_syscalls(&master, trees[0].short())
    .unwrap();
    editing.bind_structure(&nid("sceKernelStat"), 1, 1).unwrap();
    let entry = &editing.names()["structures"][0];
    assert_eq!(
        entry["id"],
        atlas_choices::structure_id::allocate(&original, &original[0])
    );
    assert!(atlas_choices::structure_id::same_entry(
        &original[0],
        entry,
        false,
        &original
    ));
    // Control: adoption seeded after adding the second layout loses the association.
    let mut wrong = entry.clone();
    wrong.as_object_mut().unwrap().remove("id");
    atlas_choices::structure_id::assign(&original, &mut wrong);
    assert!(!atlas_choices::structure_id::same_entry(
        &original[0],
        &wrong,
        false,
        &original
    ));
}

#[test]
fn a_structure_named_for_another_function_is_offered_with_its_evidence_and_bound_on_a_key() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let mut s = session(&dir);
    let stat = nid("sceKernelStat");
    assert_eq!(Vec::<String>::new(), structure_faults(&s));

    let found = s.structure_candidates(&stat, 1);
    assert_eq!(1, found.len(), "{found:#?}");
    let c = &found[0];
    assert_eq!(
        (1, "SceKernelStat", vec![key("sceKernelFstat")]),
        (c.rank, c.structure.as_str(), c.keys.clone())
    );
    let kinds: Vec<Kinship> = c.evidence.iter().map(|e| e.kind).collect();
    assert_eq!(vec![Kinship::SharedObject, Kinship::SameFreeBsdType], kinds);
    assert!(c.contradictions.is_empty(), "{:?}", c.contradictions);
    assert_eq!(
        json!({"call-site": ["app/eboot.bin", "0x120"]}),
        json!({c.evidence[0].source["kind"].as_str().expect("kind"):
               [c.evidence[0].source["image"], c.evidence[0].source["at"]]})
    );
    assert!(
        c.evidence[1].what.contains("struct stat"),
        "{}",
        c.evidence[1].what
    );
    assert!(
        s.param_evidence(&stat, 1)
            .contains("may be 1 SceKernelStat"),
        "{}",
        s.param_evidence(&stat, 1)
    );

    let bound = s.bind_structure(&stat, 1, 1).expect("binds");
    assert_eq!("SceKernelStat", bound);
    let i = s
        .structure_entry(&key("sceKernelStat"))
        .expect("the layout is bound");
    let entry = &s.names()["structures"][i];
    assert_eq!(
        json!([key("sceKernelFstat"), key("sceKernelStat")]),
        entry["measured"]
    );
    let binding = entry["sources"]
        .as_array()
        .expect("sources")
        .iter()
        .find(|x| x["for"] == json!(["binding"]))
        .expect("the binding's source");
    assert_eq!(
        (json!(key("sceKernelStat")), json!("call-site")),
        (binding["key"].clone(), binding["kind"].clone())
    );
    assert_eq!(Vec::<String>::new(), structure_faults(&s));
    assert!(
        s.render()
            .contains(&format!("  measured: [\"{}\"", key("sceKernelFstat"))),
        "{}",
        s.render()
    );
    // Bound now, so nothing more is offered there.
    assert!(s.structure_candidates(&stat, 1).is_empty());

    // The controls. lstat's 32-byte layout is offered on FreeBSD's type name alone, marked as
    // contradicting the 16-byte fields, and binding it is refused and writes nothing.
    let lstat = nid("sceKernelLstat");
    let found = s.structure_candidates(&lstat, 1);
    assert_eq!(1, found.len(), "{found:#?}");
    assert_eq!(
        vec![Kinship::SameFreeBsdType],
        found[0].evidence.iter().map(|e| e.kind).collect::<Vec<_>>()
    );
    assert!(
        found[0]
            .contradictions
            .iter()
            .any(|c| c.contains("size-differs-from-the-measured-extent")),
        "{:?}",
        found[0].contradictions
    );
    let before = s.render();
    let refused = s.bind_structure(&lstat, 1, 1).expect_err("refused");
    assert!(refused.0.contains("is not this layout"), "{}", refused.0);
    assert_eq!(before, s.render());
    // With no evidence nothing is offered, whatever the layouts: sceKernelFoo's 16 bytes would fit.
    assert!(s.structure_candidates(&nid("sceKernelFoo"), 1).is_empty());
    // And nothing for an argument that is no pointer by any evidence.
    assert!(s.structure_candidates(&stat, 0).is_empty());
    std::fs::remove_dir_all(&dir).ok();
}
