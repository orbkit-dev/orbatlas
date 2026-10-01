// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The floor over every path the run can be steered down (ps4-abi ABI-30).

use super::*;

pub(super) const A_FLOOR_PATH: &str = "the run that established it planted the values named in `planted`, so \
    it followed the path the function takes for them; a register it never reached is silence and \
    not absence, and the overridden register itself is seen only where an instruction read it as an \
    operand (ABI-130), and is otherwise implied by position";
pub(super) const TASK_PATHS: &str = "ABI-30";
/// How many calls in a row a run that ended inside a callee answers instead (ps4-abi ABI-144).
pub(super) const ANSWERED_CALLS: usize = 4;
pub(super) const A_FLOOR_ANSWERED: &str =
    "⚠ and the run that established it answered calls the function's \
    own code made instead of running them (`answered_calls`), each because the run before ended \
    inside that callee (a trap, a fault, the budget): each returned 0 and did nothing, so what it \
    would have written or returned is not the run's. It assumes each answered callee preserves the \
    callee-saved registers (rbx, rbp, r12 to r15, System V), and that the path after a 0 return is \
    one the function can take (ABI-144)";

/// The runs besides the ordinary one (ps4-abi ABI-30): imports returning success, and each argument in turn
/// set to 0 and to 1 with imports returning success. A function that validates an argument, or
/// takes its failure arm when an import returns non-zero, returns early in the ordinary run and never
/// reaches its later arguments.
pub(super) fn paths(base: &ProbeConfig) -> Vec<(String, ProbeConfig)> {
    let zero = ProbeConfig {
        import_return: ImportReturn::Zero,
        ..base.clone()
    };
    let mut out = vec![("imports return 0".to_string(), zero.clone())];
    for position in 0..6 {
        for value in [0u64, 1] {
            let mut config = zero.clone();
            config.plant[position] = Some(value);
            out.push((format!("arg{position}={value}, imports return 0"), config));
        }
    }
    out
}

/// The floor over every path: the ordinary run's, unless another run established a higher one, in
/// which case the record says which run and what it planted. Nothing else in the record changes:
/// widths, classes and accesses stay the ordinary run's.
pub(super) fn floor_over_paths(
    record: &mut Value,
    prober: &mut Prober,
    address: u64,
    base: &ProbeConfig,
    callees: &Callees,
) -> Result<(), String> {
    let ordinary = record["arity"]["floor"]["value"].as_u64().unwrap_or(0);
    // What the function's own code gave on the ordinary run: all of its floor, unless FreeBSD's
    // table raised part of it.
    let ordinary_own = match record["arity"]["floor"].get("kernel_table") {
        Some(t) if t.is_object() => t["own_floor"].as_u64().unwrap_or(0),
        _ => ordinary,
    };
    // And what its uses in registers gave, below any use through memory (ps4-abi ABI-125).
    let ordinary_register = match record["arity"]["floor"].get("through_memory") {
        Some(t) if t.is_object() => t["register_floor"].as_u64().unwrap_or(0),
        _ => ordinary_own,
    };
    // And what its uses other than reads as an operand gave (ps4-abi ABI-130).
    let ordinary_other = match record["arity"]["floor"].get("through_operands") {
        Some(t) if t.is_object() => t["other_floor"].as_u64().unwrap_or(0),
        _ => ordinary_register,
    };
    // The floor, the run that gave it, via a syscall, the calls it answered, the report.
    type Best = (u64, String, bool, Vec<(u64, u64)>, Value);
    let mut best: Option<Best> = None;
    let mut consider = |sig: &atlas_probe::Signature, name: String, answered: &[(u64, u64)]| {
        let atlas_probe::Arity::AtLeast(n) = sig.arity else {
            return;
        };
        let n = n as u64;
        if n > ordinary && best.as_ref().is_none_or(|b| n > b.0) {
            let report = to_json(sig, &Inputs::default());
            let via_syscall = report["ints"].as_array().into_iter().flatten().any(|a| {
                a["evidence"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|e| e["kind"] == "passed_to_syscall")
            });
            best = Some((n, name, via_syscall, answered.to_vec(), report));
        }
    };
    let mut ended = None;
    for (k, (name, config)) in paths(base).into_iter().enumerate() {
        let sig = prober.probe(address, &config).map_err(|e| e.to_string())?;
        if k == 0 {
            ended = sig.ended_in_call.map(|c| (c, config.clone()));
        }
        consider(&sig, name, &[]);
    }
    // ps4-abi ABI-144: the imports-return-0 run ended inside a callee of the function's own code: that call
    // answered instead of run, and the next such, so the code after it is reached.
    let mut answered_calls: Vec<(u64, u64)> = Vec::new();
    while let Some((
        atlas_probe::EndedInCall {
            at,
            target: Some(target),
        },
        mut config,
    )) = ended.take()
    {
        if target == address
            || config.answers.contains_key(&target)
            || answered_calls.len() >= ANSWERED_CALLS
        {
            break;
        }
        config.answers.insert(
            target,
            atlas_probe::Answer {
                store: None,
                rax: 0,
            },
        );
        answered_calls.push((at, target));
        let each: Vec<String> = answered_calls
            .iter()
            .map(|(at, target)| {
                format!("the call at {at:#x} to {target:#x} answered, returning 0 without running")
            })
            .collect();
        let sig = prober.probe(address, &config).map_err(|e| e.to_string())?;
        consider(
            &sig,
            format!("{}, imports return 0", each.join("; ")),
            &answered_calls,
        );
        ended = sig.ended_in_call.map(|c| (c, config));
    }
    let Some((value, planted, via_syscall, answered, report)) = best else {
        return Ok(());
    };
    // ps4-abi ABI-144: what an ioctl the ordinary run never reached passes, from the run that reached it.
    if record.get("ioctl_fields").is_none() {
        ioctl_facts(record, &report, callees, Some(&planted));
    }
    let table = kernel_table_fact(&report);
    let memory = through_memory_fact(&report, ordinary_register);
    let operands = through_operands_fact(&report, ordinary_other);
    let mut assumes = if via_syscall {
        format!("{A_FLOOR_PATH}. {A_FLOOR_KERNEL}")
    } else {
        A_FLOOR_PATH.to_string()
    };
    if !answered.is_empty() {
        assumes = format!("{assumes}. {A_FLOOR_ANSWERED}");
    }
    record["arity"]["floor"] = json!({
        "value": value,
        "source": format!("the callee itself at {address:#x}, on the path its planted values select"),
        "assumes": assumes,
        "method": M_FLOOR,
        "planted": planted,
        "ordinary_run": if ordinary == 0 { Value::Null } else { json!(ordinary) },
        "task": TASK_PATHS,
    });
    if let Some(table) = table.and_then(|t| keep_own_floor(t, ordinary_own)) {
        record["arity"]["floor"]["kernel_table"] = table;
    }
    if let Some(memory) = memory {
        record["arity"]["floor"]["through_memory"] = memory;
    }
    if let Some(operands) = operands {
        record["arity"]["floor"]["through_operands"] = operands;
    }
    if !answered.is_empty() {
        record["arity"]["floor"]["answered_calls"] = answered
            .iter()
            .map(|(at, target)| json!({"at": format!("{at:#x}"), "target": format!("{target:#x}")}))
            .collect();
    }
    if let Some(ne) = record["not_established"].as_object_mut() {
        ne.remove("arity");
    }
    Ok(())
}

/// A path's `kernel_table` with the function's own floor from the ordinary run kept (ps4-abi ABI-100): the
/// higher of the two runs' own floors, and only the arguments the table counted at or above it.
/// `None` when the function's own code gives the whole floor.
pub(super) fn keep_own_floor(mut table: Value, ordinary_own: u64) -> Option<Value> {
    let own = table["own_floor"].as_u64().unwrap_or(0).max(ordinary_own);
    if own == 0 {
        return Some(table);
    }
    table["own_floor"] = json!(own);
    let syscalls: Vec<Value> = table["syscalls"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| {
            let args: Vec<u64> = s["arguments"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_u64)
                .filter(|&a| a >= own)
                .collect();
            (!args.is_empty()).then(|| {
                let mut s = s.clone();
                s["arguments"] = json!(args);
                s
            })
        })
        .collect();
    if syscalls.is_empty() {
        return None;
    }
    table["syscalls"] = Value::Array(syscalls);
    Some(table)
}
