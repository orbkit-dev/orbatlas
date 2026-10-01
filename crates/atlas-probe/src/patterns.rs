// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The static companion to probing: sizes read out of the instruction stream. Weaker than anything
//! the probe observes, and kept apart from it — see SIG-5.

use iced_x86::{
    FlowControl, Instruction, InstructionInfoFactory, Mnemonic, OpAccess, OpKind, Register,
};

use crate::signature::{FieldEvidence, StaticSize};

const ARG_REGS: [Register; 6] = [
    Register::RDI,
    Register::RSI,
    Register::RDX,
    Register::RCX,
    Register::R8,
    Register::R9,
];

/// `cmp <width> ptr [argreg], imm` before `argreg` is written, in listing order: the callee checking
/// a leading `size` field against the `sizeof` it expects. Many vendors' structs begin with one.
///
/// Listing order is not execution order and a register written on one path may be intact on
/// another, which is exactly why this is `Static` and never an observation.
pub fn size_checks(listing: &[Instruction]) -> Vec<StaticSize> {
    let mut info = InstructionInfoFactory::new();
    let mut written = [false; 6];
    let mut out = Vec::new();
    for insn in listing {
        if let Some(size) = size_check(insn, &written) {
            out.push(size);
        }
        // A call clobbers every argument register.
        if matches!(
            insn.flow_control(),
            FlowControl::Call | FlowControl::IndirectCall
        ) {
            written = [true; 6];
            continue;
        }
        for used in info.info(insn).used_registers() {
            let writes = matches!(
                used.access(),
                OpAccess::Write
                    | OpAccess::CondWrite
                    | OpAccess::ReadWrite
                    | OpAccess::ReadCondWrite
            );
            if let Some(i) = ARG_REGS
                .iter()
                .position(|&r| r == used.register().full_register())
            {
                written[i] |= writes;
            }
        }
    }
    out
}

fn size_check(insn: &Instruction, written: &[bool; 6]) -> Option<StaticSize> {
    if insn.mnemonic() != Mnemonic::Cmp || insn.op0_kind() != OpKind::Memory {
        return None;
    }
    if !matches!(
        insn.op1_kind(),
        OpKind::Immediate8
            | OpKind::Immediate8to16
            | OpKind::Immediate8to32
            | OpKind::Immediate8to64
            | OpKind::Immediate16
            | OpKind::Immediate32
            | OpKind::Immediate32to64
    ) {
        return None;
    }
    // The value the comparison sees, at the operand's width: `cmp byte [rdi], 0x90` compares with
    // 0x90, never with the sign-extended 2^64 - 112 (ps4-abi ABI-101).
    let width = insn.memory_size().size();
    let bits = width * 8;
    let size = match bits {
        1..=63 => insn.immediate(1) & ((1u64 << bits) - 1),
        _ => insn.immediate(1),
    };
    if insn.memory_index() != Register::None || insn.memory_displacement64() != 0 {
        return None;
    }
    let arg = ARG_REGS.iter().position(|&r| r == insn.memory_base())?;
    if written[arg] {
        return None;
    }
    Some(StaticSize {
        arg,
        size,
        width: width as u8,
        at: insn.ip(),
        evidence: FieldEvidence::Static,
    })
}
