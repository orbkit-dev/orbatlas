// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Where each argument was used (ps4-abi ABI-46).

use super::*;

pub(super) const TASK_USES: &str = "ABI-46";
pub(super) const M_USES: &str = "sigprobe run of the callee: every instruction the run tied to an argument \
register's planted value. A read or a write through it as a pointer (the field's instruction), a \
move of it into another argument register before a call (the call), its arrival at a syscall (the \
syscall), the first instruction other than a move that read its value, in its own register or a copy \
a move made (ABI-130), and for a vector register the instruction that read it before anything wrote \
it";
pub(super) const A_USES: &str = "the run followed one path, so an instruction it never reached is silence, not \
absence. ⚠ The probe's report keeps no order between these, so which of them came first is not \
recorded here: the sites are sorted by address, which is not the order they ran in. A value arriving \
at a syscall unmoved is counted only where FreeBSD's table says the syscall reads that position, \
and even then the function itself may never have touched it";

/// The instructions where the run saw each argument used (ps4-abi ABI-46): the addresses the probe's
/// evidence already carries, gathered per register so a listing can mark them. Never a name.
pub(super) fn use_facts(record: &mut Value, report: &Value) {
    const INT: [&str; 6] = ["rdi", "rsi", "rdx", "rcx", "r8", "r9"];
    let int_reg = |i: u64| INT.get(i as usize).copied();
    // (file order, position, at, how): file order puts the integer registers before the vectors.
    let mut sites: BTreeSet<(u64, u64, u64, String, &'static str)> = BTreeSet::new();
    let parse = |v: &Value| v.as_str().and_then(address);
    for f in report["fields"].as_array().into_iter().flatten() {
        let (Some(arg), Some(at)) = (f["arg"].as_u64(), parse(&f["at"])) else {
            continue;
        };
        let how = if f["access"] == "write" {
            "written through"
        } else {
            "read through"
        };
        if let Some(reg) = int_reg(arg) {
            sites.insert((0, arg, at, reg.to_string(), how));
        }
    }
    for a in report["ints"].as_array().into_iter().flatten() {
        let Some(arg) = a["index"].as_u64() else {
            continue;
        };
        for e in a["evidence"].as_array().into_iter().flatten() {
            let how = match e["kind"].as_str() {
                Some("moved_before_call") => "moved to a call",
                Some("read_as_operand") => "read as an operand",
                _ => continue,
            };
            if let (Some(at), Some(reg)) = (parse(&e["at"]), int_reg(arg)) {
                sites.insert((0, arg, at, reg.to_string(), how));
            }
        }
    }
    for s in report["syscalls"].as_array().into_iter().flatten() {
        let Some(at) = parse(&s["at"]) else { continue };
        let read = s["kernel_arity"].as_u64().unwrap_or(0);
        for (p, c) in s["carried"].as_array().into_iter().flatten().enumerate() {
            // A value still in its own register counts only where the kernel's table says the
            // syscall reads that position, as the probe's own evidence does (ps4-abi decision-4).
            if c["moved"] != true && p as u64 >= read {
                continue;
            }
            if let Some(reg) = c["arg"].as_u64().and_then(|arg| Some((arg, int_reg(arg)?))) {
                sites.insert((0, reg.0, at, reg.1.to_string(), "reached a syscall"));
            }
        }
    }
    for a in report["floats"].as_array().into_iter().flatten() {
        let Some(index) = a["index"].as_u64() else {
            continue;
        };
        for e in a["evidence"].as_array().into_iter().flatten() {
            if e["kind"] != "read_before_write" || e["in_callee"] == true {
                continue;
            }
            if let Some(at) = parse(&e["at"]) {
                sites.insert((1, index, at, format!("xmm{index}"), "read before written"));
            }
        }
    }
    if sites.is_empty() {
        return;
    }
    let sites: Vec<Value> = sites
        .into_iter()
        .map(|(_, position, at, register, how)| {
            json!({"register": register, "position": position, "at": format!("{at:#x}"), "how": how})
        })
        .collect();
    record["uses"] =
        json!({"sites": sites, "method": M_USES, "assumes": A_USES, "task": TASK_USES});
}
