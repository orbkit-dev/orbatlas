// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The machine-readable report: one JSON object per function. The schema is an interface; sigprobe's doc-2
//! describes it, and it is built here by hand so that renaming a Rust type cannot change it.

use serde_json::{json, Value};

use crate::probe::ImportReturn;
use crate::sandbox::Access;
use crate::signature::{
    Arg, ArgClass, Arity, CallSeen, End, Evidence, Field, FieldEvidence, ImportUse, Receiver,
    Signature, StaticSize, SyscallSeen,
};

/// Bumped on any change a consumer could notice. A key missing from a report of this version means
/// nothing was observed; a key missing because an older tool wrote the file shows as an older
/// version here.
pub const SCHEMA: &str = "orbatlas-probe/1";

/// The x86jit revision this crate is built against; a test checks it against Cargo.lock.
pub const X86JIT_REVISION: &str = "b752e922da8438336931fe128015aac76601179d";

const INT_REGS: [&str; 6] = ["rdi", "rsi", "rdx", "rcx", "r8", "r9"];
const SYSCALL_REGS: [&str; 6] = ["rdi", "rsi", "rdx", "r10", "r8", "r9"];

/// What the caller knows about the inputs, carried through to the report.
#[derive(Debug, Clone, Default)]
pub struct Inputs {
    /// The module as the caller named it.
    pub module_path: Option<String>,
    /// SHA-256 of the module file, hex.
    pub module_sha256: Option<String>,
    /// The module's build or firmware, if the caller knows it.
    pub module_build: Option<String>,
    /// The name the caller gave the function. sigprobe resolves no names.
    pub function_name: Option<String>,
    /// The revision of the tool that wrote the report, if known at build time.
    pub tool_revision: Option<String>,
}

pub fn to_json(sig: &Signature, inputs: &Inputs) -> Value {
    let arity = match sig.arity {
        Arity::AtLeast(n) => json!({ "kind": "at_least", "value": n }),
        Arity::Unknown => json!({ "kind": "unknown" }),
    };
    let seen = match sig.arity {
        Arity::AtLeast(n) => n,
        Arity::Unknown => 0,
    };
    let pointers: Vec<usize> = sig
        .ints
        .iter()
        .filter(|a| a.class == ArgClass::Pointer)
        .map(|a| a.index)
        .collect();
    json!({
        "schema": SCHEMA,
        "tool": {
            "name": "sigprobe",
            "version": env!("CARGO_PKG_VERSION"),
            "revision": inputs.tool_revision,
            "x86jit_revision": X86JIT_REVISION,
        },
        "module": {
            "path": inputs.module_path,
            "sha256": inputs.module_sha256,
            "build": inputs.module_build,
        },
        "function": {
            "address": hex(sig.address),
            "name": inputs.function_name,
        },
        "arity": arity,
        "ints": sig.ints.iter().map(|a| arg(a, INT_REGS[a.index])).collect::<Vec<_>>(),
        "floats": sig.floats.iter().map(|a| arg(a, &format!("xmm{}", a.index))).collect::<Vec<_>>(),
        "stack_args": sig.stack_reads.iter().map(|(k, bits)| json!({"slot": k, "offset": 8 + 8 * k, "bits": bits})).collect::<Vec<_>>(),
        "floats_forwarded": sig.floats_forwarded.iter().map(|j| format!("xmm{j}")).collect::<Vec<_>>(),
        "fields": sig.fields.iter().map(field).collect::<Vec<_>>(),
        "static_sizes": sig.static_sizes.iter().map(static_size).collect::<Vec<_>>(),
        "written_extents": pointers
            .iter()
            .filter_map(|&i| sig.written_extent(i).map(|e| json!({ "arg": i, "bytes": e })))
            .collect::<Vec<_>>(),
        "not_established": {
            "int_registers_unseen": INT_REGS[seen..].to_vec(),
            "note_registers": "a register listed here was not seen in use on the path the run \
                               took; that is not evidence that it is not a parameter",
            "fields_complete": false,
            "pointer_args_with_fields_unknown_beyond_those_listed": pointers,
            "note_fields": "an offset absent from `fields` was not accessed; it may still exist",
            "note_returns": "a return's `bits` is the width of the instruction that last wrote rax \
                             on the path the run took: never a signedness, never pointer or \
                             integer. A run that left by a tail call, or did not return, adds none",
        },
        "syscalls": sig.syscalls.iter().map(syscall).collect::<Vec<_>>(),
        "calls": sig.calls.iter().map(call).collect::<Vec<_>>(),
        "imports": sig.imports.iter().map(import).collect::<Vec<_>>(),
        "returns": sig.returns.iter().map(returned).collect::<Vec<_>>(),
        "call_results": sig.call_results.iter().map(call_result).collect::<Vec<_>>(),
        "assumptions": {
            "probe_read_value": sig.assumptions.probe_read_value,
            "import_call_returns": match sig.assumptions.import_return {
                ImportReturn::Placeholder => "placeholder",
                ImportReturn::Zero => "zero",
                ImportReturn::Negative => "negative",
            },
            "call_clobbers_argument_registers": sig.assumptions.clobber_argument_registers,
            "thread_block": sig.assumptions.thread_block,
        },
        "relocations": {
            "relative": sig.relocations.relative,
            "imports": sig.relocations.imports,
            "unapplied": sig.relocations.unapplied,
            "unapplied_read": sig.unapplied_reads.iter().map(|a| hex(*a)).collect::<Vec<_>>(),
        },
        "end": end(&sig.end),
        "ended_in_call": sig.ended_in_call.map(|c| json!({
            "at": hex(c.at), "target": c.target.map(hex),
        })),
        "runs": sig.runs,
        "instructions": sig.executed,
    })
}

fn hex(v: u64) -> String {
    format!("{v:#x}")
}

/// Lower-case hex, two digits a byte.
pub fn hex_bytes(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

fn access(a: Access) -> &'static str {
    match a {
        Access::Read => "read",
        Access::Write => "write",
        Access::Execute => "execute",
    }
}

fn arg(a: &Arg, register: &str) -> Value {
    let class = match a.class {
        ArgClass::Pointer => "pointer",
        ArgClass::Int => "int",
        ArgClass::Float => "float",
        ArgClass::Unknown => "unknown",
    };
    json!({
        "index": a.index,
        "register": register,
        "class": class,
        "bits": a.bits,
        "observed": a.evidence.iter().any(Evidence::is_observed_use),
        "evidence": a.evidence.iter().map(evidence).collect::<Vec<_>>(),
    })
}

fn evidence(e: &Evidence) -> Value {
    match *e {
        Evidence::Dereferenced {
            offset,
            width,
            access: a,
        } => {
            json!({ "kind": "dereferenced", "offset": offset, "width": width, "access": access(a) })
        }
        Evidence::Faulted {
            offset,
            access: a,
            bits,
        } => json!({ "kind": "faulted", "offset": offset, "access": access(a), "bits": bits }),
        Evidence::Called => json!({ "kind": "called" }),
        Evidence::Stored { bits } => json!({ "kind": "stored", "bits": bits }),
        Evidence::Returned { bits } => json!({ "kind": "returned", "bits": bits }),
        Evidence::MovedBeforeCall { at, position, bits } => json!({
            "kind": "moved_before_call", "at": hex(at), "position": position, "bits": bits,
        }),
        Evidence::PassedToSyscall { nr, position } => {
            json!({ "kind": "passed_to_syscall", "nr": nr, "position": position,
                    "source": "caller_kernel_arity" })
        }
        Evidence::ReadBeforeWrite { at, in_callee } => {
            json!({ "kind": "read_before_write", "at": hex(at), "in_callee": in_callee })
        }
        Evidence::ReadAsOperand {
            at,
            bits,
            copied_at,
        } => json!({ "kind": "read_as_operand", "at": hex(at), "bits": bits,
                     "copied_at": copied_at.map(hex) }),
        Evidence::StoredAndPassed {
            store_at,
            offset,
            position,
            bits,
            to,
        } => {
            let to = match to {
                Receiver::Call { at, target } => {
                    json!({ "call": hex(at), "target": target.map(hex) })
                }
                Receiver::Syscall { at, nr } => json!({ "syscall": nr, "at": hex(at) }),
            };
            json!({ "kind": "stored_and_passed", "store_at": hex(store_at), "offset": offset,
                    "position": position, "bits": bits, "to": to })
        }
        Evidence::ImpliedByPosition => json!({ "kind": "implied_by_position" }),
    }
}

fn field_evidence(e: FieldEvidence) -> &'static str {
    match e {
        FieldEvidence::Observed => "observed",
        FieldEvidence::Static => "static",
    }
}

fn field(f: &Field) -> Value {
    json!({
        "arg": f.arg,
        "offset": f.offset,
        "width": f.width,
        "access": access(f.access),
        "at": hex(f.at),
        "zero": f.zero,
        "evidence": field_evidence(f.evidence),
    })
}

fn static_size(s: &StaticSize) -> Value {
    json!({
        "arg": s.arg,
        "size": s.size,
        "width": s.width,
        "at": hex(s.at),
        "evidence": field_evidence(s.evidence),
    })
}

fn syscall(s: &SyscallSeen) -> Value {
    let carried: Vec<Value> = s
        .carried
        .iter()
        .zip(SYSCALL_REGS)
        .enumerate()
        .map(|(position, (c, reg))| {
            // Moved: the value arrived at a position other than its own. `rcx` at `r10` is
            // position 3 either way — the syscall convention, not a move. Recorded, never counted
            // toward arity (ps4-abi decision-4, sigprobe's decision-1).
            json!({ "register": reg, "arg": c, "moved": c.is_some_and(|i| i != position),
                    "field": s.fields[position].map(field_carried),
                    "taint": s.taint[position].map(taint) })
        })
        .collect();
    json!({
        "nr": s.nr,
        "at": hex(s.at),
        "carried": carried,
        "kernel_arity": s.kernel_arity,
    })
}

fn call(c: &CallSeen) -> Value {
    let positions: Vec<Value> = INT_REGS
        .iter()
        .enumerate()
        .map(|(p, reg)| {
            json!({
                "register": reg,
                "arg": c.carried[p].map(|(i, _)| i),
                "bits": c.carried[p].map(|(_, b)| b),
                "set": c.set[p],
                "clobbered": c.clobbered[p],
                "address": c.address[p],
                "zero": c.zero[p],
                "import": c.imports[p],
                "thread": c.thread[p],
                "string": c.strings[p],
                "field": c.fields[p].map(field_carried),
                "writer": c.writers[p].map(writer),
                "constant": c.constants[p].map(|k| json!({
                    "value": hex(c.values[p]), "bits": k.bits, "at": hex(k.at),
                })),
                "taint": c.taint[p].map(taint),
            })
        })
        .collect();
    json!({
        "at": hex(c.at),
        "target": c.target.map(hex),
        "positions": positions,
        "xmm_clobbered": c.xmm_clobbered,
        "stack_written": c.stack_written,
        "buffers": c.buffers.iter().map(buffer).collect::<Vec<_>>(),
    })
}

/// Which integer arguments a register's value derives from (ps4-abi ABI-144): whether it is one of them
/// unchanged, and the instructions that transformed it.
fn taint(t: crate::taint::Taint) -> Value {
    json!({"args": t.arguments(), "derived": t.derived,
           "via": t.via().iter().map(|a| hex(*a)).collect::<Vec<_>>(), "more": t.more})
}

/// A field's contents in an argument register (ps4-abi ABI-77): which pointer argument, where, the load.
fn field_carried(f: crate::signature::FieldCarried) -> Value {
    json!({"arg": f.arg, "offset": f.offset, "width": f.width, "bits": f.bits,
           "read_at": hex(f.read_at)})
}

/// How a run left the function, and who last wrote `rax` before it (ps4-abi ABI-18).
fn returned(r: &crate::trace::ReturnSeen) -> Value {
    use crate::trace::ReturnWriter;
    let writer = r.writer.map(|w| match w {
        ReturnWriter::Instruction {
            at,
            bits,
            source_bits,
        } => json!({"by": "instruction", "at": hex(at), "bits": bits, "source_bits": source_bits}),
        ReturnWriter::Callee { call_at } => json!({"by": "callee", "call_at": hex(call_at)}),
        ReturnWriter::Emulated { call_at } => {
            json!({"by": "emulated_call", "call_at": hex(call_at)})
        }
        ReturnWriter::Syscall { at } => json!({"by": "syscall", "at": hex(at)}),
    });
    json!({"at": hex(r.at), "writer": writer, "import": r.import, "thread": r.thread})
}

/// Who last wrote an argument register (ps4-abi ABI-24).
fn writer(w: crate::trace::RegWriter) -> Value {
    use crate::trace::RegWriter;
    match w {
        RegWriter::Instruction {
            at,
            bits,
            source_bits,
        } => json!({"by": "instruction", "at": hex(at), "bits": bits, "source_bits": source_bits}),
        RegWriter::Callee { call_at } => json!({"by": "callee", "call_at": hex(call_at)}),
        RegWriter::Emulated => json!({"by": "emulated_call"}),
    }
}

fn buffer(b: &crate::signature::CallBuffer) -> Value {
    json!({
        "position": b.position,
        "region": match b.region {
            crate::sandbox::Region::Stack => "stack",
            crate::sandbox::Region::Module => "module",
        },
        "incomplete": b.incomplete,
        "writes": b.writes.iter().map(|w| json!({
            "offset": w.offset,
            "bytes": hex_bytes(&w.bytes),
            "at": hex(w.at),
            "in_callee": w.in_callee,
            "import": w.import,
        })).collect::<Vec<_>>(),
    })
}

fn import(u: &ImportUse) -> Value {
    json!({
        "symbol": u.symbol,
        "offset": u.offset,
        "width": u.width,
        "access": access(u.access),
        "at": hex(u.at),
    })
}

fn end(e: &End) -> Value {
    match e {
        End::Returned => json!({ "kind": "returned" }),
        End::Budget => json!({ "kind": "budget_exhausted" }),
        End::UnknownInstruction { addr, bytes } => {
            let bytes = hex_bytes(bytes);
            json!({ "kind": "unknown_instruction", "at": hex(*addr), "bytes": bytes })
        }
        End::Exception { addr, vector } => {
            json!({ "kind": "exception", "at": hex(*addr), "vector": vector })
        }
        End::Fault {
            addr,
            access: a,
            at,
        } => {
            json!({ "kind": "fault", "addr": hex(*addr), "access": access(*a), "at": at.map(hex) })
        }
        End::Privileged { addr } => json!({ "kind": "privileged", "at": hex(*addr) }),
        End::ReadModifyWrite { addr } => json!({ "kind": "read_modify_write", "at": hex(*addr) }),
        End::UnappliedRead { addr, word } => {
            json!({ "kind": "unapplied_relocation_read", "at": hex(*addr), "word": word.map(hex) })
        }
    }
}

/// The first use of an emulated call's value (ps4-abi ABI-28).
pub fn result_use(u: &crate::trace::ResultUse) -> Value {
    use crate::trace::{Extend, ResultUse};
    match *u {
        ResultUse::Read {
            at,
            bits,
            extend,
            address,
        } => json!({
            "by": "read",
            "at": hex(at),
            "bits": bits,
            "extend": extend.map(|e| match e {
                Extend::Sign => "sign",
                Extend::Zero => "zero",
            }),
            "address": address,
        }),
        ResultUse::Overwritten { at } => json!({"by": "overwritten", "at": hex(at)}),
        ResultUse::Returned { at } => json!({"by": "returned", "at": hex(at)}),
        ResultUse::CallBefore { call_at } => json!({"by": "call_before", "call_at": hex(call_at)}),
    }
}

fn call_result(r: &crate::trace::CallResult) -> Value {
    json!({"call_at": hex(r.call_at), "used": result_use(&r.used)})
}
