// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The report is an interface: its keys, its version, and what travels with it.

mod support;

use std::collections::BTreeMap;

use atlas_probe::report::{SCHEMA, X86JIT_REVISION};
use atlas_probe::{probe, to_json, Inputs, Module, ProbeConfig};
use support::cases::{self, ADDR};

fn report(name: &str, inputs: &Inputs) -> serde_json::Value {
    let f = cases::all().into_iter().find(|f| f.name == name).unwrap();
    let config = ProbeConfig {
        kernel_arity: f.kernel.iter().copied().collect::<BTreeMap<_, _>>(),
        ..ProbeConfig::default()
    };
    let sig = probe(&Module::parse(&f.elf()).unwrap(), ADDR, &config).unwrap();
    to_json(&sig, inputs)
}

/// Every key of schema v1, present even when nothing was observed: in a v1 report, a missing key
/// is a bug, and an empty one means unobserved.
const V1_KEYS: &[&str] = &[
    "schema",
    "tool",
    "module",
    "function",
    "arity",
    "ints",
    "floats",
    "floats_forwarded",
    "stack_args",
    "fields",
    "static_sizes",
    "written_extents",
    "not_established",
    "syscalls",
    "calls",
    "imports",
    "returns",
    "call_results",
    "assumptions",
    "relocations",
    "end",
    "ended_in_call",
    "runs",
    "instructions",
];

#[test]
fn a_report_that_observed_nothing_still_carries_every_key() {
    let r = report("reveals_nothing", &Inputs::default());
    let keys: Vec<&str> = r.as_object().unwrap().keys().map(String::as_str).collect();
    let mut want = V1_KEYS.to_vec();
    want.sort();
    assert_eq!(keys, want);
    assert_eq!(r["schema"], SCHEMA);
    assert_eq!(r["arity"]["kind"], "unknown");
    assert_eq!(r["ints"], serde_json::json!([]));
    assert_eq!(
        r["not_established"]["int_registers_unseen"],
        serde_json::json!(["rdi", "rsi", "rdx", "rcx", "r8", "r9"])
    );
    assert_eq!(r["not_established"]["fields_complete"], false);
}

#[test]
fn a_syscall_and_its_number_travel_with_the_report() {
    let r = report("stat_thunk", &Inputs::default());
    assert_eq!(r["syscalls"][0]["nr"], 188);
    assert_eq!(r["syscalls"][0]["kernel_arity"], 2);
    assert_eq!(r["syscalls"][0]["carried"][3]["register"], "r10");
    assert_eq!(r["syscalls"][0]["carried"][3]["arg"], 3);
    // rcx reaching r10 is the syscall convention, not a move.
    assert_eq!(r["syscalls"][0]["carried"][3]["moved"], false);
    assert_eq!(r["end"]["kind"], "returned");
    let ev = &r["ints"][0]["evidence"][0];
    assert_eq!(ev["kind"], "passed_to_syscall");
    assert_eq!(ev["source"], "caller_kernel_arity");
    assert_eq!(r["ints"][0]["observed"], false);
}

#[test]
fn observation_and_pattern_are_distinguishable_per_fact() {
    let r = report("size_prefixed", &Inputs::default());
    assert_eq!(r["fields"][0]["evidence"], "observed");
    assert_eq!(r["static_sizes"][0]["evidence"], "static");
    assert_eq!(r["static_sizes"][0]["size"], 0x28);
    assert_eq!(r["ints"][0]["observed"], true);
    assert_eq!(r["ints"][0]["class"], "pointer");
}

#[test]
fn the_inputs_and_the_tools_identity_travel_with_the_report() {
    let inputs = Inputs {
        module_path: Some("libkernel.sprx".into()),
        module_sha256: Some("ab".repeat(32)),
        module_build: Some("9.00".into()),
        function_name: Some("sceKernelStat".into()),
        tool_revision: Some("deadbeef".into()),
    };
    let r = report("one_arg", &inputs);
    assert_eq!(r["module"]["sha256"], "ab".repeat(32));
    assert_eq!(r["module"]["build"], "9.00");
    assert_eq!(r["function"]["name"], "sceKernelStat");
    assert_eq!(r["function"]["address"], "0x401000");
    assert_eq!(r["tool"]["revision"], "deadbeef");
    assert_eq!(r["tool"]["x86jit_revision"], X86JIT_REVISION);
}

#[test]
fn the_x86jit_revision_in_reports_is_the_one_in_cargo_lock() {
    let lock =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.lock")).unwrap();
    let has_revision = |lock: &str| lock.contains(&format!("x86jit?rev={X86JIT_REVISION}#"));
    assert!(
        has_revision(&lock),
        "report::X86JIT_REVISION does not match Cargo.lock"
    );
    let without_revision = lock.replace(X86JIT_REVISION, &"0".repeat(40));
    assert!(!has_revision(&without_revision));
}

/// sceKernelDebugOutText's shape as reported from the real module: arguments permuted before a
/// vendor-range syscall. The permutation is visible; it establishes no arity.
#[test]
fn a_permutation_before_a_syscall_is_reported_as_moved_but_counts_for_nothing() {
    use iced_x86::code_asm::*;
    let mut a = CodeAssembler::new(64).unwrap();
    a.xchg(rdi, rsi).unwrap();
    a.mov(rdx, rsi).unwrap();
    a.mov(eax, 601).unwrap();
    a.mov(r10, rcx).unwrap();
    a.syscall().unwrap();
    a.ret().unwrap();
    let elf = atlas_elftest::elf::build(
        &[atlas_elftest::elf::Seg::text(
            ADDR,
            a.assemble(ADDR).unwrap(),
        )],
        false,
    );
    let sig = probe(&Module::parse(&elf).unwrap(), ADDR, &ProbeConfig::default()).unwrap();
    assert_eq!(sig.arity, atlas_probe::Arity::Unknown);
    let r = to_json(&sig, &Inputs::default());
    let c = &r["syscalls"][0]["carried"];
    assert_eq!(
        (c[0]["arg"].clone(), c[0]["moved"].clone()),
        (1.into(), true.into())
    );
    assert_eq!(
        (c[2]["arg"].clone(), c[2]["moved"].clone()),
        (0.into(), true.into())
    );
    assert_eq!(r["schema"], "orbatlas-probe/1");
}

/// The DebugOutText shape: the call snapshot shows arg0 moved to rdx, rdi overwritten, and arg1
/// in place and untouched — which is why only the floor of 1 is observed.
#[test]
fn a_call_made_by_the_function_is_reported_with_what_it_set_up() {
    let r = report("moved_before_call", &Inputs::default());
    assert_eq!(
        r["arity"],
        serde_json::json!({ "kind": "at_least", "value": 1 })
    );
    let call = &r["calls"][0];
    assert_eq!(call["positions"][0]["arg"], serde_json::Value::Null);
    assert_eq!(call["positions"][0]["set"], true);
    assert_eq!(call["positions"][1]["arg"], 1);
    assert_eq!(call["positions"][1]["set"], false);
    assert_eq!(call["positions"][2]["arg"], 0);
    assert_eq!(call["positions"][2]["set"], true);
    assert!(call["target"].is_string());
    assert_eq!(r["ints"][0]["evidence"][0]["kind"], "moved_before_call");
    assert_eq!(r["ints"][0]["observed"], true);
    // The stub's syscall is still recorded, and without a table counts for nothing.
    assert_eq!(r["syscalls"][0]["nr"], 601);
}
