// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-143: an argument's flow followed through every hop. Every record is written here, so each
//! chain is known by construction: names and types reach a caller through every whole pass, a
//! narrowing hop ends the chain, a cycle and the depth limit stop it, and an argument that reaches
//! a proven wrapper's syscall unmoved is not applicable in progress, with the chain as the reason.

use atlas_app::{NamesPath, Session};
use atlas_shared::nid;
use serde_json::{json, Value};

mod support;

fn bound(value: u64) -> Value {
    json!({"value": value, "source": "a test", "assumes": "a test", "method": "a test",
           "task": "ABI-143"})
}

/// A function of two arguments whose run passed argument `from` to parameter `to` of `callee` at
/// `bits`, moved or not.
fn edge(from: u64, callee: &str, to: u64, bits: u64) -> Value {
    json!({"position": from, "to": "internal", "callee_position": to, "at": "0x20",
           "moved": from != to || bits < 64, "bits": bits, "nids": [nid(callee)],
           "target": "0x100"})
}

fn function(name: &str, edges: Vec<Value>) -> Value {
    json!({"nid": nid(name), "library": "libkernel", "address": "0x10",
           "arity": {"floor": bound(2), "ceiling": bound(2)},
           "flows": {"edges": edges, "method": "a test", "assumes": "a test", "task": "ABI-53"},
           "not_established": {}})
}

/// sceKernelMunmap, a proven wrapper over syscall 73 of two arguments.
fn munmap() -> Value {
    let mut r = function("sceKernelMunmap", Vec::new());
    r["flows"]["edges"] = json!((0..2)
        .map(|p| json!({"position": p, "to": "syscall", "nr": 73,
        "callee_position": p, "at": "0x14", "moved": false}))
        .collect::<Vec<_>>());
    r["syscalls"] = json!([{"nr": 73, "at": "0x14", "kernel_arity": 2, "method": "a test",
                            "task": "ABI-5"}]);
    r["wrapper"] = json!({"value": true, "syscall": 73, "one_syscall": true,
                          "passthrough": true, "floor_equals_arity": true, "task": "ABI-5"});
    r
}

fn session(dir: &std::path::Path) -> Session {
    let mut functions = serde_json::Map::new();
    let mut add = |name: &str, r: Value| {
        functions.insert(nid(name), r);
    };
    add("sceKernelMunmap", munmap());
    // Inner passes its first argument unmoved and whole, its second narrowed to 32 bits.
    add(
        "sceKernelInner",
        function(
            "sceKernelInner",
            vec![
                edge(0, "sceKernelMunmap", 0, 64),
                edge(1, "sceKernelMunmap", 1, 32),
            ],
        ),
    );
    // Outer passes its second argument, whole, as Inner's first: two hops to munmap.
    add(
        "sceKernelOuter",
        function("sceKernelOuter", vec![edge(1, "sceKernelInner", 0, 64)]),
    );
    // NarrowOuter passes its first argument to Inner narrowed: the chain ends at Inner.
    add(
        "sceKernelNarrowOuter",
        function(
            "sceKernelNarrowOuter",
            vec![edge(0, "sceKernelInner", 0, 32)],
        ),
    );
    // A cycle, with nothing named in it.
    add(
        "sceKernelLoopA",
        function("sceKernelLoopA", vec![edge(0, "sceKernelLoopB", 1, 64)]),
    );
    add(
        "sceKernelLoopB",
        function("sceKernelLoopB", vec![edge(1, "sceKernelLoopA", 0, 64)]),
    );
    // Deep0 -> Deep1 -> ... -> Deep9 -> munmap: Deep_k is 10 - k hops from munmap.
    for k in 0..10 {
        let next = if k == 9 {
            "sceKernelMunmap".to_string()
        } else {
            format!("sceKernelDeep{}", k + 1)
        };
        let name = format!("sceKernelDeep{k}");
        add(&name, function(&name, vec![edge(0, &next, 0, 64)]));
    }
    let measured = json!({"schema": "ps4-abi/4", "library": "libkernel", "functions": functions});
    let names = format!(
        "schema: \"{}\"\nlibrary: \"libkernel\"\n\nfunctions:\n- function: \"sceKernelMunmap\"\n  \
         params:\n  - {{\"name\": \"addr\", \"type\": \"void *\", \"sources\": [{{\"for\": \
         [\"name\", \"type\"], \"kind\": \"reading\", \"image\": \"libkernel.sprx\", \"at\": \
         \"0x100\"}}]}}\n  - {{\"name\": \"len\", \"type\": \"size_t\", \"sources\": [{{\"for\": \
         [\"name\", \"type\"], \"kind\": \"reading\", \"image\": \"libkernel.sprx\", \"at\": \
         \"0x104\"}}]}}\n",
        atlas_choices::names::SCHEMA
    );
    std::fs::create_dir_all(dir.join("names")).expect("mkdir");
    Session::from_parts(
        NamesPath::new(dir.join("names/libkernel.yaml")).expect("a names path"),
        measured,
        Some(&names),
    )
    .expect("opens")
    .with_tools(support::tools().clone())
}

fn dir(tag: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("ps4-abi-chains-{tag}-{}", std::process::id()))
}

/// Outer's second argument reaches munmap's `addr` through Inner: the name and the type are
/// proposed, the chain names both hops. The controls: Inner's second argument reaches `len`
/// narrowed, so the name is proposed and no type; NarrowOuter's first argument reaches Inner
/// narrowed, and the chain stops there, where nothing is named.
#[test]
fn a_name_and_a_type_reach_a_caller_through_every_whole_hop_and_a_narrowing_hop_stops_the_chain() {
    let d = dir("names");
    let s = session(&d);
    let list = s.suggestions(&nid("sceKernelOuter"), 1);
    assert_eq!(1, list.len(), "{list:#?}");
    assert_eq!(
        ("addr", Some("void *")),
        (list[0].name.as_str(), list[0].ty.as_deref())
    );
    let source = &list[0].backing[0].source;
    assert_eq!(json!(["name", "type"]), source["for"]);
    let chain = source["chain"].as_str().expect("a chain");
    assert!(
        chain.contains(&format!(
            "argument 1 of {} reaches parameter 0 of {}, whole",
            nid("sceKernelOuter"),
            nid("sceKernelInner")
        )) && chain.contains(&format!(
            "argument 0 of {} reaches parameter 0 of sceKernelMunmap, whole",
            nid("sceKernelInner")
        )) && chain.contains("that parameter is addr from its names entry"),
        "{chain}"
    );

    let narrowed = s.suggestions(&nid("sceKernelInner"), 1);
    assert_eq!(1, narrowed.len(), "{narrowed:#?}");
    assert_eq!(
        ("len", None),
        (narrowed[0].name.as_str(), narrowed[0].ty.as_deref())
    );
    assert_eq!(json!(["name"]), narrowed[0].backing[0].source["for"]);

    assert!(s.suggestions(&nid("sceKernelNarrowOuter"), 0).is_empty());
    std::fs::remove_dir_all(&d).ok();
}

/// A cycle ends: LoopA and LoopB pass their argument to each other, and nothing is proposed. The
/// depth limit ends a chain: Deep2 is eight hops from munmap and is proposed `addr`; Deep1, nine
/// hops away, is proposed nothing.
#[test]
fn a_cycle_and_the_depth_limit_end_a_chain() {
    let d = dir("limits");
    let s = session(&d);
    assert!(s.suggestions(&nid("sceKernelLoopA"), 0).is_empty());
    assert!(s.suggestions(&nid("sceKernelLoopB"), 1).is_empty());
    assert_eq!(8, atlas_generate::flows::DEPTH);
    let deep2 = s.suggestions(&nid("sceKernelDeep2"), 0);
    assert_eq!(
        vec!["addr"],
        deep2.iter().map(|x| x.name.as_str()).collect::<Vec<_>>()
    );
    assert!(s.suggestions(&nid("sceKernelDeep1"), 0).is_empty());
    std::fs::remove_dir_all(&d).ok();
}

/// Outer's second argument reaches munmap's syscall unmoved through Inner, so its class and width
/// are not applicable, with the chain as the reason. The controls: Inner's second argument
/// reaches munmap narrowed and NarrowOuter's first reaches Inner narrowed: both stay open.
#[test]
fn an_argument_passed_whole_to_a_wrappers_syscall_argument_is_not_applicable_through_the_chain() {
    let d = dir("progress");
    let s = session(&d);
    let progress = s.progress(&[]);
    let entry = |name: &str| {
        progress
            .entries
            .iter()
            .find(|e| e.row.key == nid(name))
            .unwrap_or_else(|| panic!("{name}"))
    };
    let outer = entry("sceKernelOuter");
    let reason = outer
        .row
        .progress
        .not_applicable
        .iter()
        .find(|n| n.starts_with("arg 1 class: "))
        .expect("arg 1 class is not applicable");
    assert!(
        reason.contains(&format!("argument 1 of {}", nid("sceKernelOuter")))
            && reason.contains("reaches parameter 0 of sceKernelMunmap")
            && reason.ends_with("; there, passed unmoved to syscall 73"),
        "{reason}"
    );
    assert!(outer
        .row
        .progress
        .not_applicable
        .iter()
        .any(|n| n.starts_with("arg 1 width: ")));
    assert!(!outer
        .row
        .progress
        .not_applicable
        .iter()
        .any(|n| n.starts_with("arg 0 ")));
    let inner = entry("sceKernelInner");
    assert!(inner
        .row
        .progress
        .not_applicable
        .iter()
        .any(|n| n.starts_with("arg 0 class: ")));
    assert!(!inner
        .row
        .progress
        .not_applicable
        .iter()
        .any(|n| n.starts_with("arg 1 ")));
    assert!(entry("sceKernelNarrowOuter")
        .row
        .progress
        .not_applicable
        .is_empty());
    std::fs::remove_dir_all(&d).ok();
}
