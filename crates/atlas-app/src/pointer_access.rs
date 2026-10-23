// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Accesses through a global's loaded value (ATL-93). The caller supplies the global loads
//! its cross-references measured and one function's bounds. This reads instructions, never C,
//! and writes no measurement or cache. The walk returns all offsets so an access list and
//! field proposals can share it.
//!
//! Register copies and conditional moves keep possible pointer origins; an unconditional
//! write to any part of the register loses it. Direct branches are followed both ways,
//! including loops, without claiming either path executes.
//! Indexed and computed addresses, pointers spilled to the stack, and indirect jumps are not
//! followed. Calls keep only the SysV callee-saved registers. These are listing facts, not runs.

use std::collections::{BTreeMap, BTreeSet};

use iced_x86::{
    Decoder, DecoderOptions, FlowControl, InstructionInfoFactory, Mnemonic, OpAccess, OpKind,
    Register,
};

/// What an instruction does through the pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub enum Direction {
    Read,
    Write,
    ReadWrite,
}

/// One access, with the global load it follows. Two different loads reaching the same
/// instruction remain separate evidence; callers may group them for display.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub struct Access {
    pub global: u64,
    pub loaded_at: u64,
    pub function: u64,
    pub at: u64,
    pub offset: i64,
    pub width: u64,
    pub direction: Direction,
}

fn clobbers(access: OpAccess) -> bool {
    matches!(access, OpAccess::Write | OpAccess::ReadWrite)
}

/// Read accesses to constant offsets of pointers loaded at `loads` (`instruction, global`)
/// in `[start, end)`, with `bytes` beginning at `start`. Seeds must be cross-references to loads
/// of the named global, rather than addresses taken with `lea`: the instruction is checked to
/// be a 64-bit memory-to-register
/// `mov`. A missing or undecodable part of the function is an error, never an empty answer.
/// No particular field or offset is selected here, so ATL-92 can use the same walk.
pub fn walk(
    bytes: &[u8],
    start: u64,
    end: u64,
    loads: &[(u64, u64)],
) -> Result<Vec<Access>, String> {
    let length = end
        .checked_sub(start)
        .and_then(|n| usize::try_from(n).ok())
        .filter(|n| *n > 0)
        .ok_or_else(|| format!("invalid function range [{start:#x}, {end:#x})"))?;
    let bytes = bytes
        .get(..length)
        .ok_or_else(|| format!("function [{start:#x}, {end:#x}) extends past its image bytes"))?;
    let mut decoder = Decoder::with_ip(64, bytes, start, DecoderOptions::NONE);
    let mut listing = BTreeMap::new();
    while decoder.can_decode() {
        let insn = decoder.decode();
        if insn.is_invalid() {
            return Err(format!("undecoded instruction at {:#x}", insn.ip()));
        }
        listing.insert(insn.ip(), insn);
    }
    let mut info = InstructionInfoFactory::new();
    let mut found = BTreeSet::new();
    for &(loaded_at, global) in loads {
        let Some(load) = listing.get(&loaded_at) else {
            return Err(format!(
                "global load at {loaded_at:#x} is not an instruction of {start:#x}"
            ));
        };
        if load.mnemonic() != Mnemonic::Mov
            || load.op0_kind() != OpKind::Register
            || load.op0_register().size() != 8
            || load.op1_kind() != OpKind::Memory
        {
            continue;
        }
        let address = if load.is_ip_rel_memory_operand() {
            Some(load.ip_rel_memory_address())
        } else if load.memory_base() == Register::None && load.memory_index() == Register::None {
            Some(load.memory_displacement64())
        } else {
            None
        };
        if address != Some(global) {
            continue;
        }
        let mut pending = vec![(load.next_ip(), load.op0_register())];
        let mut visited = BTreeSet::new();
        while let Some((at, register)) = pending.pop() {
            if !visited.insert((at, register)) {
                continue;
            }
            let Some(insn) = listing.get(&at) else {
                continue;
            };
            let facts = info.info(insn);
            for mem in facts.used_memory() {
                if mem.base() != register || mem.index() != Register::None {
                    continue;
                }
                let direction = match mem.access() {
                    OpAccess::Read | OpAccess::CondRead => Direction::Read,
                    OpAccess::Write | OpAccess::CondWrite => Direction::Write,
                    OpAccess::ReadWrite | OpAccess::ReadCondWrite => Direction::ReadWrite,
                    _ => continue,
                };
                let width = mem.memory_size().size() as u64;
                if width > 0 {
                    found.insert(Access {
                        global,
                        loaded_at,
                        function: start,
                        at,
                        offset: mem.displacement() as i64,
                        width,
                        direction,
                    });
                }
            }
            let copy = ((insn.mnemonic() == Mnemonic::Mov
                || matches!(
                    insn.mnemonic(),
                    Mnemonic::Cmova
                        | Mnemonic::Cmovae
                        | Mnemonic::Cmovb
                        | Mnemonic::Cmovbe
                        | Mnemonic::Cmove
                        | Mnemonic::Cmovg
                        | Mnemonic::Cmovge
                        | Mnemonic::Cmovl
                        | Mnemonic::Cmovle
                        | Mnemonic::Cmovne
                        | Mnemonic::Cmovno
                        | Mnemonic::Cmovnp
                        | Mnemonic::Cmovns
                        | Mnemonic::Cmovo
                        | Mnemonic::Cmovp
                        | Mnemonic::Cmovs
                ))
                && insn.op0_kind() == OpKind::Register
                && insn.op0_register().size() == 8
                && insn.op1_kind() == OpKind::Register
                && insn.op1_register() == register)
                .then(|| insn.op0_register());
            let killed = facts
                .used_registers()
                .iter()
                .any(|r| r.register().full_register() == register && clobbers(r.access()));
            let next = insn.next_ip();
            let successors = match insn.flow_control() {
                FlowControl::Next => vec![next],
                FlowControl::ConditionalBranch => vec![next, insn.near_branch_target()],
                FlowControl::UnconditionalBranch => vec![insn.near_branch_target()],
                FlowControl::Call | FlowControl::IndirectCall
                    if matches!(
                        register,
                        Register::RBX
                            | Register::RBP
                            | Register::R12
                            | Register::R13
                            | Register::R14
                            | Register::R15
                    ) =>
                {
                    vec![next]
                }
                _ => Vec::new(),
            };
            for successor in successors {
                if !killed {
                    pending.push((successor, register));
                }
                if let Some(copy) = copy {
                    pending.push((successor, copy));
                }
            }
        }
    }
    Ok(found.into_iter().collect())
}
