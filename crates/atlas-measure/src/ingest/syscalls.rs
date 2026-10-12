// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Syscalls, the thin-wrapper verdict and the instruction-stream templates (ps4-abi ABI-5, ABI-43, ABI-71, ABI-85, ABI-130).

use super::*;

pub(super) const M_SYSCALL: &str =
    "sigprobe run of the callee: a syscall instruction reached, its number \
    from rax, and which planted argument arrived whole in each syscall argument register (see \
    reproduce[])";
pub(super) const M_WRAPPER: &str =
    "the syscalls above, the arity floor above, and that syscall number's \
    arity in FreeBSD's sys/kern/syscalls.master at the pinned commit (pins[]). Three conditions, \
    each recorded: exactly one syscall reached, every argument reaching it unmoved, and the floor \
    equal to the syscall's arity (ABI-5)";
pub(super) const A_WRAPPER: &str = "that this syscall number on the PS4 is FreeBSD's syscall of that \
    number at all: Sony reused numbers for its own calls (99, 113 and 532 upward among them), and \
    nothing here tells a reused number from FreeBSD's, so the verdict says a function has the SHAPE \
    of a thin wrapper, and only a name that matches the table's says which one. ⚠ The floor was \
    counted with the same table's arity, so floor-equals-arity catches a function that reads more \
    or fewer registers than the syscall, and is not independent evidence of the arity: a caller's \
    ceiling is (ABI-7). And an agreeing arity is evidence about shape, not behaviour: whether Sony \
    changed what the syscall does behind the same number is not measured";

/// What a run that reached a syscall leaves open on a platform with no syscall table (decision-20:
/// PS5 until its dump shows its FreeBSD base): how many arguments the kernel reads, whether the
/// function is a thin wrapper, and whether FreeBSD's name corroborates the number. Nothing is
/// borrowed from PS4's table. PS4 is left as it is, so its files keep their bytes.
pub(super) fn no_kernel_table(record: &mut Value, platform: sce::Platform) {
    if platform == sce::Platform::Ps4 || record.get("syscalls").is_none() {
        return;
    }
    record["not_established"]["kernel_arity"] = json!(format!(
        "{} has no syscall table here (decision-20: FreeBSD as its base is expected, not \
         assumed), so how many arguments the kernel reads for each syscall above is not \
         established, an argument that only reaches a syscall is not counted in the floor, and \
         no thin-wrapper verdict or FreeBSD name is given; FreeBSD's table is PS4's and is not \
         borrowed",
        platform.name().to_uppercase()
    ));
}

/// The syscalls a run reached, as facts, and — when the kernel's table was given — whether the
/// function is a thin wrapper over one of them. Every condition is recorded, passing or not.
pub(super) fn syscall_facts(record: &mut Value, report: &Value, with_table: bool) {
    let reached = report["syscalls"].as_array().cloned().unwrap_or_default();
    if reached.is_empty() {
        return;
    }
    // ⚠ No per-syscall `moved` (ps4-abi ABI-96): computed over the arguments that arrived, it said "unmoved"
    // of a syscall an argument never reached whole (ps4-abi ABI-88). flows[] has each arrival, and
    // wrapper.passthrough says it of every argument.
    record["syscalls"] = Value::Array(
        reached
            .iter()
            .map(|s| {
                json!({
                    "nr": s["nr"], "at": s["at"], "kernel_arity": s["kernel_arity"],
                    "method": M_SYSCALL, "task": TASK_WRAPPER,
                })
            })
            .collect(),
    );
    if !with_table {
        return;
    }
    let moved_any = |s: &Value| {
        s["carried"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|c| c["moved"] == true)
    };
    let moved_before_call = report["ints"].as_array().into_iter().flatten().any(|a| {
        a["evidence"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|e| e["kind"] == "moved_before_call")
    });
    let passthrough = !moved_before_call && !reached.iter().any(moved_any);
    // The rest of the verdict waits for the final floor (ps4-abi ABI-100): see wrapper_verdict.
    record["wrapper"] = json!({"passthrough": passthrough});
}

/// Whether a function is a thin wrapper over one syscall (ps4-abi ABI-5), from the syscalls its run reached,
/// whether they carried its arguments unmoved, and its floor. Called once the floor is final — after
/// the paths of ps4-abi ABI-30 and the wrappers of ps4-abi ABI-43 raised it — because floor-equals-arity is one of
/// the three conditions (ps4-abi ABI-100).
pub(super) fn wrapper_verdict(record: &mut Value) {
    let Some(passthrough) = record["wrapper"]["passthrough"].as_bool() else {
        return;
    };
    let reached = record["syscalls"].as_array().cloned().unwrap_or_default();
    let numbers: std::collections::BTreeSet<u64> =
        reached.iter().filter_map(|s| s["nr"].as_u64()).collect();
    let one_syscall = numbers.len() == 1;
    let floor = record["arity"]["floor"]["value"].as_u64();
    let arity = one_syscall
        .then(|| reached[0]["kernel_arity"].as_u64())
        .flatten();
    let floor_equals_arity = matches!((floor, arity), (Some(f), Some(a)) if f == a);
    let mut failing = Vec::new();
    if !one_syscall {
        failing.push(format!(
            "reaches {} distinct syscalls ({}): the first a function reaches is not its purpose, \
             so it is not a thin wrapper over any one of them",
            numbers.len(),
            numbers
                .iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    if !passthrough {
        failing.push(
            "moves an argument before the syscall: a function that marshals is not a thin wrapper"
                .to_string(),
        );
    }
    if one_syscall && !floor_equals_arity {
        failing.push(match (floor, arity) {
            (_, None) => format!(
                "syscall {} is in no row of syscalls.master (a vendor number, or one without a \
                 prototype), so no table gives its arity",
                reached[0]["nr"]
            ),
            (None, Some(a)) => format!(
                "no arity floor was established, against the syscall's arity of {a}: silence is \
                 not agreement"
            ),
            (Some(f), Some(a)) => format!(
                "the floor is {f} and the syscall reads {a}: the function takes arguments the \
                 syscall does not, or the reverse"
            ),
        });
    }
    record["wrapper"] = json!({
        "value": failing.is_empty(),
        "syscall": if one_syscall { reached[0]["nr"].clone() } else { Value::Null },
        "one_syscall": one_syscall,
        "passthrough": passthrough,
        "floor_equals_arity": floor_equals_arity,
        "failing": failing,
        "assumes": A_WRAPPER,
        "method": M_WRAPPER,
        "task": TASK_WRAPPER,
    });
}

pub(super) const M_WRAPPER_TEMPLATE: &str =
    "the prologue and the failure path read from the instruction \
    stream: push rbp; mov rbp,rsp; a direct call with no argument register written first; test \
    eax,eax; js to a call of the errno function, mov ecx,[rax], lea eax,[rcx-0x7ffe0000], test \
    ecx,ecx, cmove eax,ecx. This exact shape and no looser one, and the errno function an export \
    whose NID is __error's (ABI-92)";
pub(super) const A_WRAPPER_TEMPLATE: &str =
    "that the code is this function's: the shape is read, not run, \
    and a function jumped into past its prologue would not be seen. The callee receives every \
    argument register as the wrapper received it, so the two take the same integer and vector \
    arguments";
pub(super) const A_WRAPPER_STACK: &str =
    "a caller writes a callee's stack arguments before every call, and \
    this wrapper writes nothing above rsp before its only call: whatever stack argument it was \
    given, its callee does not receive it, so its prototype has none";
pub(super) const TASK_WRAPPER_TEMPLATE: &str = "ABI-43";

pub(super) const M_ERRNO_CONVERSION: &str =
    "the function read from the instruction stream, within its \
    export's extent: from a direct call to the errno function, an export whose NID is __error's \
    (ABI-92), along every path to a ret (an unconditional jump taken, a conditional branch both \
    ways, any other call, jump or trap ending the path), each register followed: errno is a \
    32-bit load through the pointer the call returned, 0x80020000 | errno is lea r32,[errno - \
    0x7ffe0000] or or r32,0x80020000 of it, a 32-bit register move carries either, a cmov of errno \
    into the converted register keeps it converted, and any other write forgets what a register \
    held. Recorded where eax holds 0x80020000 | errno at the ret; call, read, convert and ret name \
    the four instructions, whatever the shape around them. Not looked for where the errno-wrapper \
    template (ABI-43) or an errno-return forwarder (ABI-71) already says so";
pub(super) const A_ERRNO_CONVERSION: &str = "that the code is this function's and the path read is one it \
    can take: the path is read, not run, and whether it is reached, on which failure, is not \
    measured. It shows how a failure that sets errno is returned, not which failures there are, nor \
    that every failure is returned this way: another path may return another value";
pub(super) const TASK_ERRNO_CONVERSION: &str = "ABI-130";

pub(super) const M_FORWARDER: &str =
    "the function read from the instruction stream to its only direct call \
    or jump: before it, nothing but a frame (push of rbp or a callee-saved register, mov rbp,rsp, \
    sub rsp) and its undoing; after a call, ud2, or the frame undone and ret, with at most SCE's \
    errno conversion right after the call (lea ecx,[rax-0x7ffe0000]; test eax,eax; cmovne eax,ecx, \
    shape errno-return). No other instruction of that set writes an argument register, integer or \
    vector, or rax. This exact set and no looser one";
pub(super) const A_FORWARDER: &str =
    "that the code is this function's: the shape is read, not run, and a \
    function jumped into past its entry would not be seen. The callee receives every argument \
    register as the forwarder received it, so the two take the same integer and vector register \
    arguments; stack arguments are not claimed";
pub(super) const TASK_FORWARDER: &str = "ABI-71";

pub(super) const M_STUB_CALLS: &str = "the function read from the instruction stream over its st_size bytes, \
    with no backward branch and no indirect jump in them: every direct call whose target is exactly \
    mov rax,imm32; mov r10,rcx; syscall, and the argument registers that reach it unchanged in one \
    of two exact forms: untouched (no instruction and no call before it writes the register), or \
    saved and restored (mov S,A with S callee-saved before the first branch or call and A not yet \
    written, S not written again before the call, and mov A,S in the run of register moves right \
    before it, which no branch enters past its start). This exact set and no looser one";
pub(super) const A_STUB_CALLS: &str =
    "that the code is this function's and is entered at its address: the \
    shape is read, not run, so a path is any path, and none is known to be taken. Every callee \
    keeps rbx and r12-r15 as the System V ABI requires. A register not listed as unchanged may \
    still arrive unchanged by a form not read here; what the kernel reads of it is not measured";
pub(super) const TASK_STUB_CALLS: &str = "ABI-85";

pub(super) const M_SYSCALL_STUB: &str =
    "the export's first twelve bytes read, not run: exactly 48 c7 c0 \
    <imm32> 49 89 ca 0f 05 (mov rax,imm32; mov r10,rcx; syscall) from its address on, the number \
    being the imm32 below 0x80000000 (crate::syscall_stub). No other encoding and no stub after \
    any other byte is read as one";
pub(super) const A_SYSCALL_STUB: &str =
    "that the export is entered at its address, so the syscall its \
    stub makes is the number it puts in rax. Only the number: which syscall it is, what it is \
    named and how many arguments the kernel reads for it are not measured here (decision-20)";
pub(super) const TASK_SYSCALL_STUB: &str = "ATL-68";

/// The syscall number an export of a PS5 image makes when its code is a stub (ATL-68,
/// decision-20), read from its bytes by the reading [`crate::wrappers::stub_number`] gives the stub
/// calls: a number only, at the export's NID. PS4 is left as it is, so its files keep their bytes:
/// its stubs' numbers are in `syscalls`, `stub_calls` and the thin-wrapper verdict.
pub(super) fn syscall_stub(
    record: &mut Value,
    module: &Module,
    address: u64,
    platform: sce::Platform,
) {
    if platform == sce::Platform::Ps4 {
        return;
    }
    if let Some(nr) = crate::wrappers::stub_number(module, address) {
        record["syscall_stub"] = json!({
            "nr": nr,
            "method": M_SYSCALL_STUB,
            "assumes": A_SYSCALL_STUB,
            "task": TASK_SYSCALL_STUB,
        });
    }
}

/// A wrapper (ps4-abi ABI-43) or a forwarder (ps4-abi ABI-71) and its callee take the same arguments: each takes
/// the other's floor where that is higher, the other's ceiling where that is lower, and the other's
/// class of a position it has none for, marked `via`, and keeps its own source. Where the
/// combination would put a floor above a ceiling, nothing moves and the contradiction is recorded
/// on the wrapper.
pub(super) fn apply_wrappers(functions: &mut Map<String, Value>) {
    let pairs: Vec<(String, String, &str, &str)> = functions
        .iter()
        .filter_map(|(nid, r)| {
            let (kind, task) = [
                ("errno_wrapper", TASK_WRAPPER_TEMPLATE),
                ("forwarder", TASK_FORWARDER),
            ]
            .into_iter()
            .find(|(k, _)| r[*k]["callee_nid"].is_string())?;
            let callee = r[kind]["callee_nid"].as_str()?;
            (functions.contains_key(callee) && callee != nid)
                .then(|| (nid.clone(), callee.to_string(), kind, task))
        })
        .collect();
    for (wrapper, callee, kind, task) in pairs {
        let fact = |nid: &str, key: &str| {
            functions[nid]["arity"]
                .get(key)
                .filter(|f| f.is_object())
                .cloned()
        };
        let value = |f: &Option<Value>| f.as_ref().and_then(|f| f["value"].as_u64());
        let floors = [fact(&wrapper, "floor"), fact(&callee, "floor")];
        let ceilings = [fact(&wrapper, "ceiling"), fact(&callee, "ceiling")];
        let floor = floors.iter().filter_map(value).max();
        let ceiling = ceilings.iter().filter_map(value).min();
        if let (Some(f), Some(c)) = (floor, ceiling) {
            if f > c {
                functions[&wrapper]["not_established"][kind] = json!(format!(
                    "⚠ contradiction: the {} and its callee {callee} together give a floor of \
                     {f} above a ceiling of {c}. Reported; neither's arity nor classes were taken \
                     by the other",
                    if kind == "forwarder" {
                        "forwarder"
                    } else {
                        "wrapper"
                    }
                ));
                continue;
            }
        }
        let classes = [&wrapper, &callee].map(|nid| {
            functions[nid.as_str()]["classes"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        });
        for (me, other, i) in [(&wrapper, &callee, 1usize), (&callee, &wrapper, 0usize)] {
            let has = |c: &Value| {
                classes[1 - i]
                    .iter()
                    .any(|m| m["position"] == c["position"])
            };
            let taken: Vec<Value> = classes[i]
                .iter()
                .filter(|c| !has(c))
                .map(|c| {
                    let mut c = c.clone();
                    c["via"] = json!(format!(
                        "{kind}: the class {other} measured, which takes the same arguments"
                    ));
                    c["task"] = json!(task);
                    c
                })
                .collect();
            if !taken.is_empty() {
                let mut all = classes[1 - i].clone();
                all.extend(taken);
                all.sort_by_key(|c| c["position"].as_u64());
                functions[me.as_str()]["classes"] = Value::Array(all);
            }
            // Of two equal floors, the one that rests less on FreeBSD's table (ps4-abi ABI-89).
            let rests = |f: &Option<Value>| {
                f.as_ref()
                    .and_then(atlas_format::measured::read)
                    .map(|f| corroborated_floor(&f))
            };
            if value(&floors[i]) > value(&floors[1 - i])
                || (value(&floors[i]) == value(&floors[1 - i])
                    && rests(&floors[i]) > rests(&floors[1 - i]))
            {
                let mut f = floors[i].clone().unwrap_or_default();
                f["via"] = json!(format!(
                    "{kind}: the floor of {other}, which takes the same arguments"
                ));
                f["task"] = json!(task);
                functions[me.as_str()]["arity"]["floor"] = f;
                if let Some(ne) = functions[me.as_str()]["not_established"].as_object_mut() {
                    ne.remove("arity");
                }
            }
            let lower = match (value(&ceilings[i]), value(&ceilings[1 - i])) {
                (Some(a), Some(b)) => a < b,
                (Some(_), None) => true,
                _ => false,
            };
            if lower {
                let mut c = ceilings[i].clone().unwrap_or_default();
                c["via"] = json!(format!(
                    "{kind}: the ceiling of {other}, which takes the same arguments"
                ));
                functions[me.as_str()]["arity"]["ceiling"] = c;
                if let Some(ne) = functions[me.as_str()]["not_established"].as_object_mut() {
                    ne.remove("ceiling");
                }
            }
        }
    }
}
