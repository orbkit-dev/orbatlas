// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! An argument reaching a call after arithmetic (ps4-abi ABI-144).

use super::*;

pub(super) const TASK_DERIVED: &str = "ABI-144";
pub(super) const M_DERIVED: &str =
    "sigprobe run of the callee: data-flow taint from each integer argument \
register, propagated through every instruction the run executed by the general registers and the \
memory bytes it read and wrote; at each call and syscall the run reached, each argument register \
whose value an instruction other than a move computed from one or more arguments (args), with the \
first instructions that transformed it (via, at most 4; more says there were others); the call's \
target named as for flows (ABI-53)";
pub(super) const A_DERIVED: &str = "data flow only, on the one path the run took: a value a branch on an \
argument chose carries nothing, and the flags carry nothing (a compare passes no taint). An address \
a load is computed from does not taint what the load reads; a lea computes a value from it and does. \
Implicit register operands (a mul's accumulator, a div's dividend) count like explicit ones; a write \
narrower than 32 bits keeps what the register held. The string instructions and the vector registers \
carry nothing, and a call the probe answered (an import) or a syscall returns a value that carries \
nothing. A derived value is computed from the argument: what it is to the callee (an address, a size, \
a descriptor) is the callee's, and never a name for the argument. ⚠ Weaker than an unmoved flow";

/// Where each argument reached a call or a syscall after arithmetic (ps4-abi ABI-144): one edge per argument
/// a derived value came from. Facts that give an argument class context; never a name.
pub(super) fn derived_facts(record: &mut Value, report: &Value, callees: &Callees) {
    let mut edges: Vec<Value> = Vec::new();
    let mut add = |taint: &Value, base: Value| {
        if taint["derived"] != true {
            return;
        }
        for arg in taint["args"].as_array().into_iter().flatten() {
            let mut edge = base.clone();
            edge["position"] = arg.clone();
            edge["args"] = taint["args"].clone();
            edge["via"] = taint["via"].clone();
            edge["more"] = taint["more"].clone();
            edges.push(edge);
        }
    };
    for s in report["syscalls"].as_array().into_iter().flatten() {
        for (p, c) in s["carried"].as_array().into_iter().flatten().enumerate() {
            add(
                &c["taint"],
                json!({"to": "syscall", "nr": s["nr"], "callee_position": p, "at": s["at"]}),
            );
        }
    }
    for c in report["calls"].as_array().into_iter().flatten() {
        let Some(target) = c["target"].as_str().and_then(address) else {
            continue;
        };
        for (p, pos) in c["positions"].as_array().into_iter().flatten().enumerate() {
            let mut base = json!({"callee_position": p, "at": c["at"], "target": c["target"]});
            callees.name(&mut base, target);
            add(&pos["taint"], base);
        }
    }
    if edges.is_empty() {
        return;
    }
    let key = |e: &Value| {
        (
            e["position"].as_u64(),
            e["at"].as_str().map(str::to_string),
            e["callee_position"].as_u64(),
        )
    };
    edges.sort_by_key(key);
    edges.dedup();
    record["derived_flows"] =
        json!({"edges": edges, "method": M_DERIVED, "assumes": A_DERIVED, "task": TASK_DERIVED});
}
