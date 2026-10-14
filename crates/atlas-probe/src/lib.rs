// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause
#![forbid(unsafe_code)]

//! Recover a function's arity, argument classes and struct layouts by RUNNING it.
//!
//! The one rule, and the reason for every type below: a fact this crate reports is something it
//! observed. See plan.md §2 for the static prototype that inferred instead, and what it answered.
//!
//! Carried from ps4-abi's probe-core (ATL-5.3), which absorbed sigprobe: `decision-N`, `doc-N` and
//! `plan.md` in this crate are sigprobe's records, `ABI-N` ps4-abi's tasks. It holds no platform
//! knowledge (tests/platform_free.rs): what it needs about an image arrives as a [`LoadSpec`].

pub mod disasm;
pub mod globals;
pub mod module;
pub mod patterns;
pub mod poison;
pub mod probe;
pub mod report;
pub mod sandbox;
pub mod signature;
pub mod taint;
pub mod trace;
pub mod values;

pub use disasm::{disassemble, DisasmError, Insn};
pub use module::{LoadSpec, Module, ModuleError, Reloc, RelocKind, RelocTable, Segment, TableBase};
pub use probe::{probe, Answer, ImportReturn, ProbeConfig, ProbeError, Prober};
pub use report::{to_json, Inputs};
pub use sandbox::{Access, Region, Sandbox, SandboxError, Stop};
pub use signature::{
    Arg, ArgClass, Arity, Assumptions, BufferWrite, CallBuffer, CallSeen, End, EndedInCall,
    Evidence, Field, FieldCarried, FieldEvidence, ImportUse, Receiver, Signature, StaticSize,
    SyscallSeen,
};
pub use trace::{
    CallResult, Constant, Extend, Loaded, RegWriter, ResultUse, ReturnSeen, ReturnWriter,
};
