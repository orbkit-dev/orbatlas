// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Argument flow: where each argument went at the calls and syscalls the run reached (ps4-abi ABI-53).

use super::*;

pub(super) const TASK_FLOW: &str = "ABI-53";
pub(super) const M_FLOW: &str = "sigprobe run of the callee: at each call and syscall the run reached, which \
planted argument arrived in which of the callee's argument registers, and at what width; a call's \
target read from the instruction, and named by the PLT entry it is (an import) or the export at that \
address (an internal call)";
pub(super) const A_FLOW: &str = "the run followed one path, and another may pass an argument elsewhere. A value \
arriving whole is the caller's argument unchanged; what the callee does with it, and whether the role \
is the same at both ends, is not measured. ⚠ moved: false is a value still in its own register, which \
this function may never have touched: it shows the callee could read it, not that it was passed";

/// What a call's target is: an import by its PLT entry, or an export of this image by its address.
pub(super) struct Callees {
    pub(super) plt: BTreeMap<u64, (String, Option<String>)>,
    pub(super) exports: BTreeMap<u64, Vec<String>>,
}

impl Callees {
    /// Name what a call edge reaches at `target`: an import by its PLT entry, else the exports of
    /// this image there.
    pub(super) fn name(&self, edge: &mut Value, target: u64) {
        if let Some((nid, library)) = self.plt.get(&target) {
            edge["to"] = json!("import");
            edge["nid"] = json!(nid);
            edge["library"] = json!(library);
        } else {
            edge["to"] = json!("internal");
            edge["nids"] = json!(self.exports.get(&target).cloned().unwrap_or_default());
        }
    }

    pub(super) fn of(elf: &[u8], image: &SceImage, library: &str) -> Callees {
        let mut plt = BTreeMap::new();
        if let Ok(parsed) = atlas_image::callsites::Image::parse(elf) {
            let entries = parsed.plt_entries();
            for import in &parsed.imports {
                for slot in &import.slots {
                    for entry in entries.get(slot).into_iter().flatten() {
                        plt.insert(*entry, (import.nid.clone(), import.library.clone()));
                    }
                }
            }
        }
        let mut exports: BTreeMap<u64, Vec<String>> = BTreeMap::new();
        for e in image
            .exports
            .iter()
            .filter(|e| e.is_function && e.library == library)
        {
            exports.entry(e.address).or_default().push(e.nid.clone());
        }
        for nids in exports.values_mut() {
            nids.sort();
            nids.dedup();
        }
        Callees { plt, exports }
    }
}

/// Where each argument went on the run, whole or narrowed: to a syscall's argument, an import's or
/// another function's of this image (ps4-abi ABI-53). The facts a name proposal follows; never a name.
pub(super) fn flow_facts(record: &mut Value, report: &Value, callees: &Callees) {
    let mut edges: Vec<Value> = Vec::new();
    for s in report["syscalls"].as_array().into_iter().flatten() {
        for (p, c) in s["carried"].as_array().into_iter().flatten().enumerate() {
            let Some(arg) = c["arg"].as_u64() else {
                continue;
            };
            edges.push(json!({"position": arg, "to": "syscall", "nr": s["nr"],
                              "callee_position": p, "at": s["at"],
                              "moved": arg != p as u64}));
        }
    }
    for c in report["calls"].as_array().into_iter().flatten() {
        let Some(target) = c["target"].as_str().and_then(address) else {
            continue;
        };
        for (p, pos) in c["positions"].as_array().into_iter().flatten().enumerate() {
            let Some(arg) = pos["arg"].as_u64() else {
                continue;
            };
            // ⚠ Unmoved, a value in its own register may never have been touched: it shows the
            // callee could read it, not that this function passed it.
            let moved = arg != p as u64 || pos["bits"].as_u64().is_some_and(|b| b < 64);
            let mut edge = json!({"position": arg, "callee_position": p, "bits": pos["bits"],
                                  "at": c["at"], "target": c["target"], "moved": moved});
            callees.name(&mut edge, target);
            edges.push(edge);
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
    record["flows"] =
        json!({"edges": edges, "method": M_FLOW, "assumes": A_FLOW, "task": TASK_FLOW});
}
