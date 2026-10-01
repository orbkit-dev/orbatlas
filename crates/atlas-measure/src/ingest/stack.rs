// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Stack arguments: the floor from the callee's reads, the ceiling from its callers (ps4-abi ABI-31).

use super::*;

pub(super) const M_STACK_FLOOR: &str =
    "sigprobe run of the callee, the sixteen eightbytes above the return \
    address planted: 1 + the highest one the function's own code read before writing it";
pub(super) const A_STACK_FLOOR: &str = "the run followed one path through the function, so a slot it never \
    reached is silence and not absence. ⚠ An eightbyte, not an integer argument: a seventh integer, \
    a ninth float and a structure passed by value all arrive there";
pub(super) const NE_STACK: &str =
    "no eightbyte above the return address was read before being written on the \
    path the run took; a floor of nothing is not a finding that nothing is passed on the stack";
pub(super) const NE_STACK_VARIADIC: &str =
    "variadic: its reads above the return address are the overflow \
    area va_arg walks, not a fixed stack argument, so they give no floor";
pub(super) const NE_STACK_CEILING: &str =
    "no caller was examined: nothing here bounds the stack arguments \
    from above. ABI-31 takes stack ceilings from callers";
pub(super) const M_STACK_CEILING: &str =
    "the caller run to each call site in both import-return modes, and \
    the eightbytes above rsp at the call that the caller's own code wrote since its previous call, \
    pushes included: 1 + the highest. A later call counts only when both modes reach it and agree; \
    the ceiling is the lowest such site's";
pub(super) const A_STACK_CEILING: &str = "each caller was compiled against Sony's prototype, and a callee may \
    overwrite its stack arguments, so a caller writes them again before every call: an eightbyte \
    it did not write since its previous call is no argument. ⚠ A local the caller wrote there counts \
    too, which only raises the bound";
pub(super) const TASK_STACK: &str = "ABI-31";

/// The stack floor of ps4-abi ABI-31, in eightbytes, from the slots the callee read before writing them.
pub(super) fn stack_floor(
    record: &mut Map<String, Value>,
    ne: &mut Map<String, Value>,
    report: &Value,
    address: u64,
) {
    ne.insert("stack_ceiling".into(), json!(NE_STACK_CEILING));
    let highest = report["stack_args"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s["slot"].as_u64())
        .max();
    if record.get("variadic").is_some_and(|v| v["value"] == true) {
        ne.insert("stack_arity".into(), json!(NE_STACK_VARIADIC));
        return;
    }
    let Some(h) = highest else {
        ne.insert("stack_arity".into(), json!(NE_STACK));
        return;
    };
    record.insert(
        "stack_arity".into(),
        json!({"floor": {
            "value": h + 1,
            "source": format!("the callee itself at {address:#x}"),
            "assumes": A_STACK_FLOOR,
            "method": M_STACK_FLOOR,
            "task": TASK_STACK,
        }}),
    );
}

/// The stack ceiling of ps4-abi ABI-31, by the rule of the other two: the lowest reading among the sites
/// that count, never below the floor.
pub(super) fn apply_stack_ceiling(
    record: &mut Value,
    reached: &[&crate::ceilings::Site],
    corpus: &crate::ceilings::Corpus,
) {
    // The errno-wrapper template already bounds it at 0, the lowest a ceiling can be (ps4-abi ABI-43).
    if record["stack_arity"]["ceiling"]["via"] == "errno_wrapper" {
        return;
    }
    let accepted: Vec<(usize, &crate::ceilings::Site)> = reached
        .iter()
        .filter_map(|s| Some((s.stack_accepted()?, *s)))
        .collect();
    let floor = record["stack_arity"]["floor"]["value"].as_u64();
    let lowest = accepted.iter().map(|(v, _)| *v).min();
    let why = match lowest {
        _ if reached.is_empty() => format!(
            "no call site in the caller corpus ({}) was reached: nothing bounds the stack \
             arguments from above",
            corpus.name
        ),
        None => format!(
            "{} call site(s) reached, and none counted: a later call must be reached in both \
             import-return modes and agree",
            reached.len()
        ),
        Some(v) if floor.is_some_and(|f| (v as u64) < f) => format!(
            "⚠ contradiction: call sites bound the stack arguments at {v} eightbyte(s), below the \
             measured stack floor of {}. Reported, not recorded as a ceiling",
            floor.unwrap_or(0)
        ),
        Some(_) => String::new(),
    };
    if !why.is_empty() {
        record["not_established"]["stack_ceiling"] = json!(why);
        return;
    }
    let value = lowest.unwrap_or(0);
    let agreeing: Vec<&crate::ceilings::Site> = accepted
        .iter()
        .filter(|(v, _)| *v == value)
        .map(|(_, s)| *s)
        .collect();
    let images: BTreeSet<&str> = agreeing.iter().map(|s| s.image.as_str()).collect();
    record["stack_arity"]["ceiling"] = json!({
        "value": value,
        "callers": agreeing.iter().map(|s| s.id()).collect::<Vec<_>>(),
        "source": format!(
            "{} call site(s) in {} caller image(s) of {}",
            agreeing.len(), images.len(), corpus.name
        ),
        "assumes": A_STACK_CEILING,
        "method": M_STACK_CEILING,
        "task": TASK_STACK,
    });
    if let Some(ne) = record["not_established"].as_object_mut() {
        ne.remove("stack_ceiling");
    }
}
