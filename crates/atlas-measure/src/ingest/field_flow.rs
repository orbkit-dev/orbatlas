// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Where a field's contents go (ps4-abi ABI-77).

use super::*;

pub(super) const TASK_FIELD_FLOW: &str = "ABI-77";
pub(super) const M_FIELD_FLOW: &str = "sigprobe run of the callee: at each call and syscall the run reached, \
which argument register held what a load through this pointer argument read, carried there by moves \
alone, and at what width; the call's target named as for flows (ABI-53)";
pub(super) const A_FIELD_FLOW: &str = "the run followed one path, and read every field as 0, so a path taken \
only for another value is not seen. A value that went through the stack, or through arithmetic, is \
not followed: an absent edge is silence. What the callee does with the value is its own measurement, \
not this one";
pub(super) const M_FIELD_LOG: &str =
    "sigprobe run of the callee: a call passing a printf-style format string \
from the module, and in the argument a conversion of it consumes, a field's contents as for \
field_flows; the word written before that conversion";
pub(super) const A_FIELD_LOG: &str =
    "as field_flows. The word is text in the string beside the conversion \
that prints the field, not a name anything checked: that a log names what it prints is how \
people write logs, not a measurement";

/// Where each field of the layout went on the run (ps4-abi ABI-77): to a syscall's, an import's or another
/// function's parameter, and under which word a log printed it. Facts a name proposal follows.
pub(super) fn field_facts(layout: &mut Value, report: &Value, callees: &Callees) {
    let Some(arg) = layout["from"]["arg"].as_u64() else {
        return;
    };
    if layout["kind"] == "below_pointer" {
        return;
    }
    let ours = |f: &Value| f["arg"].as_u64() == Some(arg) && f["offset"].as_i64() >= Some(0);
    let head = |f: &Value, at: &Value| {
        json!({"offset": f["offset"], "width": f["width"], "bits": f["bits"],
               "read_at": f["read_at"], "at": at})
    };
    let mut edges: Vec<Value> = Vec::new();
    let mut logs: Vec<Value> = Vec::new();
    for s in report["syscalls"].as_array().into_iter().flatten() {
        for (p, c) in s["carried"].as_array().into_iter().flatten().enumerate() {
            let f = &c["field"];
            if !ours(f) {
                continue;
            }
            let mut e = head(f, &s["at"]);
            e["to"] = json!("syscall");
            e["nr"] = s["nr"].clone();
            e["callee_position"] = json!(p);
            edges.push(e);
        }
    }
    for c in report["calls"].as_array().into_iter().flatten() {
        let positions: Vec<&Value> = c["positions"].as_array().into_iter().flatten().collect();
        let target = c["target"].as_str().and_then(address);
        for (p, pos) in positions.iter().enumerate() {
            let f = &pos["field"];
            if !ours(f) {
                continue;
            }
            let Some(target) = target else { continue };
            let mut e = head(f, &c["at"]);
            e["callee_position"] = json!(p);
            e["target"] = c["target"].clone();
            if let Some((nid, library)) = callees.plt.get(&target) {
                e["to"] = json!("import");
                e["nid"] = json!(nid);
                e["library"] = json!(library);
            } else {
                e["to"] = json!("internal");
                e["nids"] = json!(callees.exports.get(&target).cloned().unwrap_or_default());
            }
            edges.push(e);
        }
        for (fmt_pos, pos) in positions.iter().enumerate() {
            let Some(format) = pos["string"].as_str() else {
                continue;
            };
            for (k, word) in crate::hints::conversions(format).into_iter().enumerate() {
                let Some(value) = positions.get(fmt_pos + 1 + k) else {
                    break;
                };
                let f = &value["field"];
                if !ours(f) {
                    continue;
                }
                let mut l = head(f, &c["at"]);
                l["string"] = json!(format);
                l["string_position"] = json!(fmt_pos);
                l["value_position"] = json!(fmt_pos + 1 + k);
                l["word"] = json!(word);
                logs.push(l);
            }
        }
    }
    let key = |e: &Value| {
        (
            e["offset"].as_u64(),
            e["at"].as_str().map(str::to_string),
            e["callee_position"].as_u64(),
            e["value_position"].as_u64(),
        )
    };
    for (name, list, method, assumes, items) in [
        (
            "field_flows",
            &mut edges,
            M_FIELD_FLOW,
            A_FIELD_FLOW,
            "edges",
        ),
        ("field_logs", &mut logs, M_FIELD_LOG, A_FIELD_LOG, "logs"),
    ] {
        if list.is_empty() {
            continue;
        }
        list.sort_by_key(key);
        list.dedup();
        let mut record = Map::new();
        record.insert(items.into(), Value::Array(std::mem::take(list)));
        record.insert("method".into(), json!(method));
        record.insert("assumes".into(), json!(assumes));
        record.insert("task".into(), json!(TASK_FIELD_FLOW));
        layout[name] = Value::Object(record);
    }
}
