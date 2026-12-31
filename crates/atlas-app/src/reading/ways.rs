// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Which jumps that are not followed may stay in their function, as a switch through a jump table
//! does: the instructions behind them are the function's own, and the walk sees none of the ways
//! there. A jump is taken to leave, as a call through a pointer does that ends its function, only
//! where three things show it together, for none of them does alone:
//!
//! - The function opened a frame on every way to the jump and closed it again. Where it has opened
//!   none the stack says nothing, and a compiler may close the frame before a table, too.
//! - The target is a pointer loaded whole from a place that no index chose ([`pointers`]): a fixed
//!   address, or a constant distance into what an argument or another such pointer points to. A
//!   table is read at an index, and most hold distances that are added up.
//! - The ways that are seen lead to every instruction of the function. The label of a computed
//!   `goto` may be kept in an object, and what only such a jump leads to is not seen.
//!
//! What stays open is a computed `goto` to a label that an object keeps, in a function that has
//! closed its frame before it, where other ways lead to each of the labels too.

use std::collections::{BTreeMap, BTreeSet};

use atlas_measure::reach::{walk, Base, Known, Reader, Target, Value};
use iced_x86::{
    Code, FlowControl, Instruction, InstructionInfoFactory, Mnemonic, OpKind, Register,
};

/// The registers that pass arguments: what they point to is no table of the function's.
const ARGUMENTS: [Register; 6] = [
    Register::RDI,
    Register::RSI,
    Register::RDX,
    Register::RCX,
    Register::R8,
    Register::R9,
];

/// The jumps through a register or memory of the function at `start` that may lead to any
/// instruction of it, and the returns that find something else than the caller's address, which are
/// such jumps. A jump to an import by its name is none.
pub(super) fn staying(reader: &Reader, known: &Known, start: u64) -> BTreeSet<u64> {
    let at_entry = |state: &walk::State| {
        state.register(Register::RSP.number()) == Value::exact(Base::Frame, 0)
    };
    // What a way leads to that has opened no frame yet.
    let mut bare = BTreeSet::new();
    let mut open = vec![start];
    while let Some(at) = open.pop() {
        let (Some(i), Some(state)) = (known.body.get(&at), known.states.get(&at)) else {
            continue;
        };
        if at_entry(state) && bare.insert(at) {
            open.extend(walk::successors(i, state));
        }
    }
    // What fills the space between two parts of the code is no part of it.
    let unseen = known.body.iter().any(|(at, i)| {
        let fills = matches!(i.mnemonic(), Mnemonic::Nop | Mnemonic::Ud2 | Mnemonic::Int3);
        !fills && !known.states.contains_key(at)
    });
    let pointers = pointers(known, start);
    let stays = |at: &u64, state: &walk::State| {
        let Some(i) = known.body.get(at) else {
            return false;
        };
        let home = at_entry(state) && !state.returns_elsewhere();
        match i.flow_control() {
            FlowControl::Return => !home,
            FlowControl::IndirectBranch => {
                let named = matches!(reader.target(i), Some(Target::Import(..)));
                let held = pointers.get(at).copied().unwrap_or(0);
                let leaves = home && !bare.contains(at) && !unseen && is_pointer(i, 0, state, held);
                !named && !leaves
            }
            _ => false,
        }
    };
    let states = known.states.iter();
    states
        .filter_map(|(at, state)| stays(at, state).then_some(*at))
        .collect()
}

/// The registers, a bit each, that hold an argument or a pointer loaded whole from a place no index
/// chose, before each instruction of the function at `start` and on every way there.
fn pointers(known: &Known, start: u64) -> BTreeMap<u64, u16> {
    let given = ARGUMENTS.iter().fold(0, |all, r| all | 1 << r.number());
    let mut before = BTreeMap::from([(start, given)]);
    let mut open = BTreeSet::from([start]);
    let mut info = InstructionInfoFactory::new();
    while let Some(at) = open.pop_first() {
        let (Some(i), Some(state)) = (known.body.get(&at), known.states.get(&at)) else {
            continue;
        };
        let held = before[&at];
        let mut after = held;
        for r in info.info(i).used_registers() {
            if walk::writes(r.access()) && r.register().is_gpr() {
                after &= !(1 << r.register().full_register().number());
            }
        }
        if walk::is_call(i) || walk::is_system_call(i) {
            for r in walk::VOLATILE {
                after &= !(1 << r);
            }
        }
        if matches!(i.code(), Code::Mov_r64_rm64 | Code::Mov_rm64_r64)
            && i.op0_kind() == OpKind::Register
            && is_pointer(i, 1, state, held)
        {
            after |= 1 << i.op0_register().number();
        }
        for to in walk::successors(i, state) {
            let there = before.get(&to).copied();
            let both = there.unwrap_or(u16::MAX) & after;
            if there != Some(both) {
                before.insert(to, both);
                open.insert(to);
            }
        }
    }
    before
}

/// Whether operand `n` of `i`, 8 bytes wide, is such a pointer, where the registers `held` hold
/// some. What is loaded from the function's own frame is none: it may have been made in any way.
fn is_pointer(i: &Instruction, n: u32, state: &walk::State, held: u16) -> bool {
    let holds = |r: Register| r.is_gpr64() && held & 1 << r.number() != 0;
    match i.op_kind(n) {
        OpKind::Register => holds(i.op_register(n)),
        OpKind::Memory => {
            let fixed = match state.operand_address(i) {
                Some(Value::Known { base, steps, .. }) => base == Base::Image && steps.is_exact(),
                _ => false,
            };
            i.memory_index() == Register::None && (holds(i.memory_base()) || fixed)
        }
        _ => false,
    }
}
