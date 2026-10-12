// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A declaration from measurement alone (ps4-abi decision-14, ABI-39), and the facts every declaration's
//! comment states of the measurement.

use super::*;

/// The record of `nid` in `measured`, typed (decision-8); `None` where it is not measured.
pub(super) fn record_of(measured: &Value, nid: &str) -> Option<Function> {
    measured["functions"]
        .get(nid)
        .map(|r| r.function().into_owned())
}

/// The value of `record`'s ceiling of `key` (`arity`, `float_arity`, `stack_arity`).
pub(super) fn ceiling_value(record: &Function, key: &str) -> Option<u64> {
    names::bounds_of(record, key)?
        .ceiling
        .as_ref()
        .map(|c| c.value)
}

/// Why a named, measured function gets no declaration from measurement alone: the first condition
/// of ps4-abi decision-14 it fails.
pub(super) fn not_declarable(record: &Function) -> Option<&'static str> {
    if let Err(why) = exact_integer_arity(record) {
        return Some(why);
    }
    let ceiling = ceiling_value(record, "arity");
    if ceiling.is_some_and(|c| c > 6) {
        return Some("more than six integer arguments");
    }
    let count = ceiling.unwrap_or(0);
    if (0..count).any(|i| classes_disagree(record, i as usize)) {
        return Some("a parameter whose class the callee and its callers disagree on");
    }
    if (0..count).any(|i| param_class(record, i as usize).is_none()) {
        return Some("a parameter whose class no use showed");
    }
    if record.variadic.as_ref().map(|v| v.value) != Some(false) {
        return Some("variadic, or not measured");
    }
    if ceiling_value(record, "float_arity") != Some(0) {
        return Some("float arguments not bounded at 0");
    }
    if ceiling_value(record, "stack_arity") != Some(0) {
        return Some("stack arguments not bounded at 0");
    }
    if return_type(record).is_none() {
        return Some("return width not established");
    }
    None
}

/// The integer arity ps4-abi decision-14 declares from, or the first reason there is none: a ceiling, and
/// a floor equal to it (or a ceiling of 0), the floor as FreeBSD's syscall table corroborates it
/// (ps4-abi ABI-89, decision-28).
pub fn exact_integer_arity(record: &impl FunctionRecord) -> Result<u64, &'static str> {
    let record = record.function();
    let arity = record.arity.as_ref();
    let floor = arity.and_then(|a| a.floor.as_ref()).map(|f| f.value);
    let ceiling = arity.and_then(|a| a.ceiling.as_ref()).map(|c| c.value);
    let count = match (floor, ceiling) {
        (_, None) => return Err("no arity ceiling"),
        (Some(f), Some(c)) if f > c => return Err("floor above ceiling, a contradiction"),
        (Some(f), Some(c)) if f != c => return Err("floor below ceiling"),
        (None, Some(c)) if c != 0 => return Err("no arity floor"),
        (_, Some(c)) => c,
    };
    // A floor FreeBSD's syscall table raised is exact only where an export corroborates the
    // syscall number it rests on.
    let rests = atlas_choices::measured::corroborated_floor(&record);
    if floor.is_some() && rests < floor {
        return Err("a floor only FreeBSD's syscall table gives, uncorroborated");
    }
    Ok(count)
}

/// The calls a floor's run answered instead of running (ps4-abi ABI-144), and what the floor then assumes,
/// for the provenance comment. `None` for a floor from a run that answered none.
pub(super) fn answered_calls_line(floor: &Floor) -> Option<String> {
    let calls = floor.answered_calls.as_ref()?;
    let each: Vec<String> = calls
        .iter()
        .map(|c| format!("the call at {} to {}", c.at, c.target))
        .collect();
    Some(format!(
        "⚠ floor from answered calls: the run that gave it answered {} with 0 instead of running \
         it. It assumes each answered callee preserves the callee-saved registers (rbx, rbp, r12 \
         to r15, System V) and that the path after a 0 return is one the function can take \
         (ABI-144).",
        each.join(", ")
    ))
}

/// What a floor owes FreeBSD's syscall table (ps4-abi ABI-89, decision-28), for the provenance comment.
pub(super) fn kernel_table_line(floor: &Floor) -> Option<String> {
    let t = floor.kernel_table.as_ref()?;
    let own = t.own_floor.flatten().unwrap_or(0);
    let each: Vec<String> = t
        .syscalls
        .iter()
        .map(|s| {
            let row = match &s.freebsd_name {
                Some(n) => format!(
                    "FreeBSD's {n}, arity {}",
                    s.kernel_arity
                        .map_or_else(|| "null".to_string(), |a| a.to_string())
                ),
                None => "in no row of FreeBSD's table".to_string(),
            };
            let by = match s.corroborated_by.as_ref().and_then(Option::as_deref) {
                Some(nid) => format!("corroborated by export {nid}, which issues it and no other"),
                None => "uncorroborated".to_string(),
            };
            format!("syscall {} ({row}), {by}", s.nr)
        })
        .collect();
    Some(format!(
        "of that floor the function's own code gives {own}, and FreeBSD's syscall table the rest: \
         {} (decision-28).",
        each.join("; ")
    ))
}

/// What a floor owes reads as an operand (ps4-abi ABI-130), for the provenance comment.
pub(super) fn through_operands_line(floor: &Floor) -> Option<String> {
    let t = floor.through_operands.as_ref()?;
    let each: Vec<String> = t
        .arguments
        .iter()
        .map(|a| {
            let copy = match a.copied_at.as_ref().and_then(Option::as_deref) {
                Some(at) => format!(", in the copy the move at {at} made"),
                None => String::new(),
            };
            format!(
                "argument {} read at {}, {} bits{copy}",
                a.argument,
                a.at.as_deref().unwrap_or("an address"),
                a.bits
            )
        })
        .collect();
    Some(format!(
        "of that floor the other uses in registers give {}, and reads as an operand, a move alone \
         not counted, the rest: {} (ABI-130).",
        t.other_floor,
        each.join("; ")
    ))
}

/// What a floor owes uses through memory (ps4-abi ABI-125), for the provenance comment.
pub(super) fn through_memory_line(floor: &Floor) -> Option<String> {
    let t = floor.through_memory.as_ref()?;
    let each: Vec<String> = t
        .arguments
        .iter()
        .map(|a| {
            let uses: Vec<String> = a
                .uses
                .iter()
                .map(|u| {
                    let to = match u.to.syscall {
                        Some(nr) => format!("syscall {nr}"),
                        None => format!(
                            "the call at {}",
                            u.to.call.as_deref().unwrap_or("an address")
                        ),
                    };
                    format!(
                        "{} bits at offset {} of what argument {} of {to} points at",
                        u.bits, u.offset, u.position
                    )
                })
                .collect();
            format!("argument {}: {}", a.argument, uses.join(", "))
        })
        .collect();
    Some(format!(
        "of that floor the uses in registers give {}, and stores passed on by address the rest: {}.",
        t.register_floor,
        each.join("; ")
    ))
}

/// What argument `i` is, `pointer` or `int`: as a use in the callee showed it, or where the callee
/// showed nothing, as its callers passed it (ps4-abi ABI-41). Never `unknown`.
pub fn param_class(record: &Function, i: usize) -> Option<&str> {
    record.class_of(i as u64)
}

/// Whether a use in the callee and what its callers passed give argument `i` different classes
/// (ps4-abi ABI-100): then neither is its type.
pub fn classes_disagree(record: &Function, i: usize) -> bool {
    let i = i as u64;
    matches!((record.callee_class(i), record.callers_class(i)), (Some(a), Some(b)) if a != b)
}

/// Whether argument `i`'s class came from callers rather than the callee.
pub(super) fn class_from_callers(record: &Function, i: usize) -> bool {
    record.callee_class(i as u64).is_none() && param_class(record, i).is_some()
}

/// The return type, and what it rests on. The callers' side is the width most of them read `rax`
/// at (ps4-abi ABI-28): one caller that copies the whole register reads 64 bits of an `int`, so the widest
/// read overstates it. The callee's side is one width every instruction that last wrote `rax`
/// agrees on (ps4-abi ABI-18). Either alone decides; where both exist they must agree, and a tie among the
/// callers decides nothing. ⚠ Signedness is not measured; `int` types are a convention.
pub(super) fn return_type(record: &Function) -> Option<(String, String)> {
    let (measured, basis) = measured_return(record)?;
    let spelling = match measured {
        names::MeasuredReturn::Address => "void *".to_string(),
        names::MeasuredReturn::Bits(bits) => format!("int{bits}_t"),
    };
    Some((spelling, basis))
}

/// The fact [`measured_return`] establishes, as a manual page states it: the width or the address,
/// never what it rests on, which is the evidence (ps4-abi ABI-141).
pub fn return_fact(measured: &names::MeasuredReturn) -> String {
    match measured {
        names::MeasuredReturn::Address => "The return value is an address.".to_string(),
        names::MeasuredReturn::Bits(bits) => format!("The return value is {bits} bits wide."),
    }
}

/// The methods of the facts [`measured_return`] rests on, each once: the errno-wrapper template's,
/// or the callers' reads' and the function's own writes'.
pub(super) fn return_methods(record: &Function) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let methods: Vec<Option<&String>> = match &record.errno_wrapper {
        Some(w) => vec![w.method.as_ref()],
        None => std::iter::once(record.return_use.as_ref().and_then(|u| u.method.as_ref()))
            .chain(record.returns.iter().flatten().map(|r| r.method.as_ref()))
            .collect(),
    };
    for method in methods.into_iter().flatten() {
        if !out.iter().any(|m| m == method) {
            out.push(method.clone());
        }
    }
    out
}

/// A prototype from the measurement alone, for a function no names entry declares (ps4-abi decision-14): no
/// parameter names, `void *` for a measured pointer and `int64_t` for every other integer argument,
/// since a 64-bit type passes the whole register whatever width the callee reads.
pub(super) fn measured_declaration(
    name: &str,
    nid: &str,
    record: &Function,
    measured: &Value,
) -> Result<Vec<String>, Refused> {
    measured_provenance(name, nid, record, measured).map(|p| {
        p.lines(
            crate::platform::Target::of(measured),
            &library_of(measured),
            name,
        )
    })
}

/// The library `measured` measures, as its `library` names it: the site's directory for its pages.
pub(super) fn library_of(measured: &Value) -> String {
    measured["library"].as_str().unwrap_or("").to_string()
}

/// What a comment says of the syscall a PS5 export's stub makes (ATL-68): its number, how it was
/// read and what that assumes, and no name and no arity (decision-20); nothing where it is no
/// stub. Its task goes into `tasks`.
pub(super) fn syscall_stub_lines(
    nid: &str,
    record: &Function,
    tasks: &mut BTreeSet<String>,
) -> Result<Vec<String>, Refused> {
    let Some(stub) = &record.syscall_stub else {
        return Ok(Vec::new());
    };
    let (method, task) = fact(
        &format!("{nid}.syscall_stub"),
        Some(&stub.basis),
        "the syscall stub",
    )?;
    tasks.insert(task);
    Ok(vec![
        format!(
            "syscall stub: makes syscall {}; its name and the kernel's arity are not measured.",
            stub.nr
        ),
        format!("syscall stub method: {method}"),
        format!("syscall stub assumes: {}", said(&stub.basis.assumes)),
    ])
}

pub(super) fn measured_provenance(
    name: &str,
    nid: &str,
    record: &Function,
    measured: &Value,
) -> Result<Provenance, Refused> {
    let w = |s: String| [s];
    let head = format!("/* {name} — NID {nid}. DECLARED FROM MEASUREMENT ALONE (decision-14).");
    let mut lines: Vec<String> = Vec::new();
    let ceiling_of = |key: &str| names::bounds_of(record, key).and_then(|b| b.ceiling.as_ref());
    let ceiling = ceiling_of("arity");
    let count = ceiling.map_or(0, |c| c.value) as usize;
    let mut tasks = BTreeSet::new();
    if let Some(floor) = record.arity.as_ref().and_then(|a| a.floor.as_ref()) {
        let (method, task) = fact(
            &format!("{nid}.arity.floor"),
            Some(&floor.basis),
            "the arity floor",
        )?;
        tasks.insert(task);
        lines.extend(w(format!(
            "arity floor {} — {}.",
            floor.value,
            said(&floor.basis.source)
        )));
        lines.extend(w(format!("floor method: {method}")));
        if let Some(line) = kernel_table_line(floor) {
            tasks.insert("ABI-89".to_string());
            lines.extend(w(line));
        }
        if let Some(line) = through_memory_line(floor) {
            tasks.insert("ABI-125".to_string());
            lines.extend(w(line));
        }
        if let Some(line) = through_operands_line(floor) {
            tasks.insert("ABI-130".to_string());
            lines.extend(w(line));
        }
        if let Some(line) = answered_calls_line(floor) {
            tasks.insert("ABI-144".to_string());
            lines.extend(w(line));
        }
    }
    let source = |c: Option<&model::Ceiling>| said(&c.and_then(|c| c.basis.source.clone()));
    let (method, task) = fact(
        &format!("{nid}.arity.ceiling"),
        ceiling.map(|c| &c.basis),
        "the arity ceiling",
    )?;
    tasks.insert(task);
    lines.extend(w(format!("arity ceiling {count} — {}.", source(ceiling))));
    lines.extend(w(format!("ceiling method: {method}")));
    lines.extend(w(format!(
        "ceiling assumes: {}",
        said(&ceiling.and_then(|c| c.basis.assumes.clone()))
    )));
    let floats = ceiling_of("float_arity");
    let (method, task) = fact(
        &format!("{nid}.float_arity.ceiling"),
        floats.map(|c| &c.basis),
        "the float ceiling",
    )?;
    tasks.insert(task);
    lines.extend(w(format!(
        "float arguments: none — ceiling 0, {}.",
        source(floats)
    )));
    lines.extend(w(format!("float ceiling method: {method}")));
    let variadic = record.variadic.as_ref();
    let (method, task) = attributed(
        &format!("{nid}.variadic"),
        variadic.and_then(|v| v.method.as_deref()),
        variadic.and_then(|v| v.task.as_deref()),
        "the variadic verdict",
    )?;
    tasks.insert(task);
    lines.extend(w("variadic: no.".into()));
    lines.extend(w(format!("variadic method: {method}")));
    let stack = ceiling_of("stack_arity");
    let (method, task) = fact(
        &format!("{nid}.stack_arity.ceiling"),
        stack.map(|c| &c.basis),
        "the stack ceiling",
    )?;
    tasks.insert(task);
    lines.extend(w(format!(
        "stack arguments: none — ceiling 0, {}.",
        source(stack)
    )));
    lines.extend(w(format!("stack ceiling method: {method}")));
    let (returns, basis) =
        return_type(record).ok_or_else(|| Refused(format!("{nid}: no return type")))?;
    lines.extend(w(format!("returns {returns}: {basis}.")));
    for method in return_methods(record) {
        lines.extend(w(format!("return method: {method}")));
    }
    let from_callers: Vec<String> = (0..count)
        .filter(|&i| class_from_callers(record, i))
        .map(|i| i.to_string())
        .collect();
    if !from_callers.is_empty() {
        let source = record
            .caller_classes
            .as_ref()
            .and_then(|c| c.first())
            .map(|c| said(&c.basis.source))
            .unwrap_or_default();
        tasks.insert("ABI-41".to_string());
        lines.extend(w(format!(
            "the class of parameter(s) {} is what callers passed, not a use in the function ({source}).",
            from_callers.join(", ")
        )));
    }
    lines.extend(syscall_stub_lines(nid, record, &mut tasks)?);
    if let Some(gate) = gate_lines(record) {
        tasks.insert("ABI-112".to_string());
        lines.extend(gate.into_iter().flat_map(w));
    }
    lines.extend(w(format!(
        "{}. {}.",
        image_line_of(measured, record.only_in.as_deref()),
        tasks.into_iter().collect::<Vec<_>>().join(", ")
    )));
    lines.extend(w(
        "⚠ No names entry: the parameters are unnamed, and their types are a convention over the \
         measurement, not Sony's. void * where a use showed a pointer, int64_t where a use showed an \
         integer, which passes the whole register whatever width the function reads. The return type's \
         signedness is not measured."
            .into(),
    ));
    Ok(Provenance {
        head,
        sentences: lines,
        after: vec![measured_only_declaration(name, nid, record)?.text()],
        note: None,
        measured: true,
    })
}

/// What a gated function's comment says of its SDK gates (ps4-abi ABI-112): each gate, that the facts above
/// are the declared (newest) arm's, and every fact another arm has differently, arm by arm. A fact
/// that differs between arms is never declared as one.
pub fn gate_lines(record: &impl FunctionRecord) -> Option<Vec<String>> {
    let record = record.function();
    let g = record.sdk_gates.as_ref()?;
    let arm = |a: Option<&model::Sdk>| {
        let bound = |b: Option<&model::Nullable<String>>| b.cloned().flatten().flatten();
        match (bound(a.map(|a| &a.from)), bound(a.map(|a| &a.below))) {
            (Some(f), Some(b)) => format!("SDK {f} to below {b}"),
            (Some(f), None) => format!("SDK {f} and above"),
            (None, Some(b)) => format!("SDK below {b}"),
            (None, None) => "every SDK".to_string(),
        }
    };
    let gates: Vec<String> = g
        .gates
        .iter()
        .map(|x| {
            format!(
                "{} {} at {} in {}",
                said(&x.condition),
                said(&x.constant),
                x.at,
                x.within
            )
        })
        .collect();
    let mut out = vec![format!(
        "SDK GATE: the code branches on the SDK the calling process was built with, read from \
         sceKernelGetCompiledSdkVersion ({}). The facts above are the declared arm's, {}, run with \
         that value planted.",
        gates.join("; "),
        arm(g.declared.as_ref())
    )];
    let differs = g.differs.clone().unwrap_or_default();
    if differs.is_empty() {
        out.push("Every arm's run has the same floor, syscalls, stub calls and end.".into());
    } else {
        for a in &g.arms {
            // Each fact as the file writes it: the arm's own facts, by name.
            let written = serde_json::to_value(a).unwrap_or_default();
            let facts: Vec<String> = differs
                .iter()
                .map(|k| format!("{k} {}", written[k.as_str()]))
                .collect();
            out.push(format!(
                "arm {}: {} (planted {}).",
                arm(Some(&a.sdk)),
                facts.join(", "),
                said(&a.planted)
            ));
        }
    }
    Some(out)
}
