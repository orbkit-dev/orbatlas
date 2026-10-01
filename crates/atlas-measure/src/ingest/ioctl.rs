// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! An argument stored into what an ioctl reads (ps4-abi ABI-144).

use super::*;

pub(super) const M_IOCTL: &str = "sigprobe run of the callee: a planted argument the function's own code \
stored, unchanged, into memory whose address a call it made then held in its third argument \
register (stored_and_passed, ABI-125), where that call is ioctl — its callee is an import or an \
export whose NID is ioctl's, or it reached FreeBSD's ioctl syscall (54) with the same address — and \
its second argument register held a constant the function's own code loaded (ABI-160): the command, \
decoded by sys/sys/ioccom.h (ABI-165). Each field is the argument's offset and width in the \
structure of the command's length, and the command's direction";
pub(super) const A_IOCTL: &str = "that the bytes the function stored at that address are the structure the \
command describes, as ioccom.h's length says, and nothing ran past the call to show the kernel read \
them. The run followed one path; a command computed, read from memory or passed on is not decoded \
and the store is not recorded here. ⚠ A flow through memory, apart from flows: it proposes a field \
of the structure, not a name for the argument";
pub(super) const TASK_IOCTL: &str = "ABI-144";
/// FreeBSD's `SYS_ioctl` in sys/kern/syscalls.master.
pub(super) const SYS_IOCTL: u64 = 54;

/// Where each argument was stored into the structure an ioctl call passed (ps4-abi ABI-144), from `report`,
/// the run named by `run` (`None` for the ordinary one). Nothing when no such store was seen.
pub(super) fn ioctl_facts(
    record: &mut Value,
    report: &Value,
    callees: &Callees,
    run: Option<&str>,
) {
    let ioctl = sce::nid("ioctl");
    let mut fields: Vec<Value> = Vec::new();
    for a in report["ints"].as_array().into_iter().flatten() {
        let Some(index) = a["index"].as_u64() else {
            continue;
        };
        let stores: Vec<&Value> = a["evidence"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|e| e["kind"] == "stored_and_passed" && e["position"] == 2)
            .collect();
        for e in &stores {
            let Some(call) = e["to"]["call"].as_str() else {
                continue;
            };
            let target = e["to"]["target"].as_str().and_then(address);
            let mut callee = json!({});
            if let Some(t) = target {
                callees.name(&mut callee, t);
            }
            let named = callee["nid"] == ioctl.as_str()
                || callee["nids"]
                    .as_array()
                    .is_some_and(|n| n.iter().any(|n| n == ioctl.as_str()));
            let reached = stores.iter().any(|s| {
                s["to"]["syscall"].as_u64() == Some(SYS_IOCTL)
                    && s["store_at"] == e["store_at"]
                    && s["offset"] == e["offset"]
            });
            if !named && !reached {
                continue;
            }
            let Some(command) = report["calls"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|c| c["at"].as_str() == Some(call))
                .and_then(|c| c["positions"][1]["constant"]["value"].as_str())
                .and_then(address)
            else {
                continue;
            };
            let Some(decoded) = atlas_shared::ioccom::decode(command) else {
                continue;
            };
            let (offset, bits) = (e["offset"].as_u64().unwrap_or(0), e["bits"].as_u64());
            let inside = bits.is_some_and(|b| offset + b / 8 <= u64::from(decoded.length));
            if decoded.direction == atlas_shared::ioccom::Direction::Void || !inside {
                continue;
            }
            let mut field = json!({
                "position": index,
                "offset": offset,
                "bits": bits,
                "store_at": e["store_at"],
                "call": call,
                "target": e["to"]["target"],
                "command": format!("{command:#x}"),
                "decoded": decoded.text(),
                "size": decoded.length,
                "direction": direction_name(decoded.direction),
            });
            for key in ["to", "nid", "nids", "library"] {
                if let Some(v) = callee.get(key) {
                    field[key] = v.clone();
                }
            }
            if !fields.contains(&field) {
                fields.push(field);
            }
        }
    }
    if fields.is_empty() {
        return;
    }
    fields.sort_by_key(|f| (f["position"].as_u64(), f["offset"].as_u64()));
    record["ioctl_fields"] = json!({
        "fields": fields,
        "run": run,
        "method": M_IOCTL,
        "assumes": A_IOCTL,
        "task": TASK_IOCTL,
    });
}
