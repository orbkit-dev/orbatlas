// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The accesses of a function to the image's data at `base + index * step` (atl-107.48), which
//! measured/ leaves out: it lists the operands whose address is known without the index. Read from
//! the instructions alone; nothing is run and nothing is written.
//!
//! A register holds here a sum: at most one address of the image, a constant, and unknown values
//! each times a constant. What a path joins, a call returns or memory gives is an unknown value of
//! its own. In a loop a register that goes on by a constant once or more a turn is its value at
//! the entry plus a number of steps. An access counts where its address is an address of the image
//! plus unknown values, each times more than one byte.
//!
//! A bound of an index is a comparison with a constant in the instruction that every path to the
//! access has passed (a guard), or the one that ends the loop whose turns the index counts. Sums
//! are taken not to wrap.
//!
//! An element's address in a parameter register at a call of a function of the image is followed
//! into it (atl-107.84): what that function reaches through the argument, itself or in the functions
//! it calls, is an access to the element, with the calls that lead there. The reading of the callee
//! is the `reach` kind's ([`atlas_measure::reach`]).
//!
//! Not followed: an address read from memory, one handed to a function by a pointer to it, to an
//! import or on the stack, and a function [`crate::global_scan`] cannot follow either (a switch, a
//! loop entered in two places), or one that takes too long.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use atlas_choices::annotations::{self, accesses_touching, Annotations, Report};
use atlas_choices::names::parse_address;
use atlas_choices::reach::is_piece;
use atlas_choices::stepped::{Access, Bound, Step, Stepped};
use atlas_format::reach::{Argument, Direction};
use atlas_image::image::Image;
use atlas_measure::reach::{self, copy};
use iced_x86::{
    ConditionCode, FlowControl, Instruction, InstructionInfoFactory, Mnemonic, OpAccess, OpKind,
    Register, UsedMemory,
};
use serde_json::{Map, Value};

use crate::global_scan::{calls, immediate, index, mask, written, Function, Loop, Work, LOST};

/// An unknown value: the instruction it comes from, and a place there (a register it is in, or
/// [`TURNS`], or [`TIMES`]); `usize::MAX` where the function begins.
type Unknown = (usize, usize);

/// The place of the turns made of the loop an instruction begins.
const TURNS: usize = 16;

/// The registers a call passes its first parameters in, in order.
const PARAMETERS: [Register; 6] = [
    Register::RDI,
    Register::RSI,
    Register::RDX,
    Register::RCX,
    Register::R8,
    Register::R9,
];

/// How many unknown values a sum keeps apart; one of more is an unknown value itself.
const TERMS: usize = 3;

/// The place, with a register's number added, of how often a loop wrote it that does not write it
/// once in every turn: not the value the register had as the loop began, which is there too.
const TIMES: usize = TURNS + 1;

/// The steps a function is read in at most ([`Work`]).
const WORK: u64 = 4_000_000;

/// `address? + constant + Σ unknown * times`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Sum {
    address: bool,
    constant: i64,
    terms: BTreeMap<Unknown, i64>,
}

impl Sum {
    fn constant(constant: i64) -> Sum {
        Sum {
            address: false,
            constant,
            terms: BTreeMap::new(),
        }
    }

    fn unknown(what: Unknown) -> Sum {
        Sum {
            terms: BTreeMap::from([(what, 1)]),
            ..Sum::constant(0)
        }
    }

    fn address(at: u64) -> Sum {
        Sum {
            address: true,
            ..Sum::constant(at as i64)
        }
    }

    fn plus(&self, other: &Sum) -> Option<Sum> {
        let mut out = self.clone();
        if self.address && other.address {
            return None;
        }
        out.address |= other.address;
        out.constant = out.constant.wrapping_add(other.constant);
        for (what, times) in &other.terms {
            let all = out.terms.entry(*what).or_default();
            *all = all.wrapping_add(*times);
        }
        out.terms.retain(|_, times| *times != 0);
        (out.terms.len() <= TERMS).then_some(out)
    }

    fn times(&self, by: i64) -> Option<Sum> {
        if self.address && by != 1 {
            return None;
        }
        let mut out = self.clone();
        out.constant = out.constant.wrapping_mul(by);
        for times in out.terms.values_mut() {
            *times = times.wrapping_mul(by);
        }
        out.terms.retain(|_, times| *times != 0);
        Some(out)
    }

    /// An address of the image and unknown values, each times more than one byte.
    fn is_stepped(&self) -> bool {
        self.address && !self.terms.is_empty() && self.terms.values().all(|t| t.unsigned_abs() > 1)
    }

    fn known(&self) -> Option<i64> {
        (!self.address && self.terms.is_empty()).then_some(self.constant)
    }
}

/// The highest each unknown value is let through with, and the comparison that says so.
type Bounds = BTreeMap<Unknown, (u64, u64)>;

/// The last comparison: a value with a constant.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Compared {
    value: Sum,
    with: i64,
    /// The instruction.
    at: u64,
    /// The flags are not a comparison of numbers without a sign: those an addition leaves.
    signed: bool,
}

impl Compared {
    /// The most the value is where the branch on `condition` is taken, or is not.
    fn at_most(&self, condition: ConditionCode, taken: bool) -> Option<i64> {
        use ConditionCode as C;
        // Below a constant that is negative is below a large number.
        let unsigned = matches!(condition, C::b | C::ae | C::be | C::a);
        if unsigned && (self.signed || self.with < 0) {
            return None;
        }
        match (condition, taken) {
            (C::b | C::l, true) | (C::ae | C::ge, false) => self.with.checked_sub(1),
            (C::be | C::le | C::e, true) | (C::a | C::g | C::ne, false) => Some(self.with),
            _ => None,
        }
    }
}

/// The constant operand `k` of `insn`, with its sign: one of 32 bits is kept without it.
fn constant(insn: &Instruction, k: u32) -> Option<i64> {
    match insn.op_kind(k) {
        OpKind::Immediate32 => Some(i64::from(insn.immediate32() as i32)),
        kind => immediate(kind).then(|| insn.immediate(k) as i64),
    }
}

#[derive(Debug, Clone)]
struct State {
    registers: [Sum; 16],
    compared: Option<Compared>,
    /// How many low bytes of each vector register are known to be one byte, and which.
    filled: [(u8, u8); 32],
    /// What holds on every path to here.
    bounds: Bounds,
}

impl State {
    /// What holds on both ways to the instruction `at`.
    fn join(&mut self, other: &State, at: usize) {
        for (r, (a, b)) in self.registers.iter_mut().zip(&other.registers).enumerate() {
            if a != b {
                *a = Sum::unknown((at, r));
                self.bounds.remove(&(at, r));
            }
        }
        for (a, b) in self.filled.iter_mut().zip(&other.filled) {
            *a = if a.1 == b.1 { (*a).min(*b) } else { (0, 0) };
        }
        if self.compared != other.compared {
            self.compared = None;
        }
        self.bounds.retain(|what, bound| {
            let Some(b) = other.bounds.get(what) else {
                return false;
            };
            *bound = (*bound).max(*b);
            true
        });
    }

    fn forget(&mut self, at: usize, r: usize) {
        self.registers[r] = Sum::unknown((at, r));
        self.bounds.remove(&(at, r));
    }
}

/// The highest value of the one unknown of `value` for which `value` is at most `most`.
fn highest(value: &Sum, most: i64) -> Option<(Unknown, u64)> {
    let mut terms = value.terms.iter();
    let (Some((what, times)), None, false) = (terms.next(), terms.next(), value.address) else {
        return None;
    };
    let left = most.checked_sub(value.constant)?;
    (*times > 0 && left >= 0).then(|| (*what, (left / times) as u64))
}

/// The number of a vector register, whichever part of it `r` names.
fn vector(r: Register) -> Option<usize> {
    r.is_vector_register().then(|| r.number())
}

/// The vector registers `insn` writes any part of.
fn vectors_written(info: &mut InstructionInfoFactory, insn: &Instruction) -> Vec<usize> {
    let used = info.info(insn).used_registers().iter();
    used.filter(|r| !matches!(r.access(), OpAccess::Read | OpAccess::CondRead))
        .filter_map(|r| vector(r.register()))
        .collect()
}

/// The vector register `insn` makes one byte repeated, zero by taking it from itself or 0xff by
/// comparing it with itself, how many bytes of it, and the byte: the older encoding leaves what is
/// above the first 16.
fn filled(insn: &Instruction) -> Option<(usize, (u8, u8))> {
    use Mnemonic as M;
    let whole = u8::try_from(insn.op0_register().size()).ok()?;
    let (first, bytes, byte) = match insn.mnemonic() {
        M::Xorps | M::Xorpd | M::Pxor => (0, 16, 0),
        M::Vxorps | M::Vxorpd | M::Vpxor => (1, 64, 0),
        M::Pcmpeqb | M::Pcmpeqw | M::Pcmpeqd | M::Pcmpeqq => (0, 16, 0xff),
        M::Vpcmpeqb | M::Vpcmpeqw | M::Vpcmpeqd | M::Vpcmpeqq => (1, whole, 0xff),
        // A compare whose predicate is true of any two.
        M::Vcmpps | M::Vcmppd if insn.immediate8() & 0xf == 0xf => (1, whole, 0xff),
        _ => return None,
    };
    let from = |k| (insn.op_kind(k) == OpKind::Register).then(|| insn.op_register(k));
    let same = from(first).is_some() && from(first) == from(first + 1);
    let r = vector(insn.op0_register()).filter(|_| same)?;
    Some((r, (bytes, byte)))
}

/// The byte the low `width` bytes of `value` repeat, more than one of them.
fn repeated(value: i64, width: u64) -> Option<u8> {
    let bytes = value.to_le_bytes();
    let held = bytes.get(..usize::try_from(width).ok()?)?;
    (held.len() > 1 && held.iter().all(|b| *b == held[0])).then(|| held[0])
}

struct Reader<'a> {
    function: &'a Function,
    start: u64,
    /// How far a register of a loop goes on each time it is written there, by the loop's first
    /// instruction and the register; and whether that is once in every turn.
    goes_on: BTreeMap<(usize, usize), (i64, bool)>,
    found: Vec<(Sum, Access, Bounds)>,
    /// The addresses given to a function, each with it and the parameter.
    given: Vec<(Sum, Access, Bounds, (u64, u8))>,
    /// What was compared last at each way round a loop, by the loop's first instruction.
    rounds: BTreeMap<usize, Vec<(usize, bool, Option<Compared>)>>,
    work: Work,
}

impl Reader<'_> {
    fn held(&self, state: &State, r: Register) -> Option<Sum> {
        match r {
            Register::None => Some(Sum::constant(0)),
            r => index(r).map(|i| state.registers[i].clone()),
        }
    }

    fn place(&self, state: &State, m: &UsedMemory) -> Option<Sum> {
        if matches!(m.segment(), Register::FS | Register::GS) {
            return None;
        }
        self.sum(state, m.base(), (m.index(), m.scale()), m.displacement())
    }

    fn sum(
        &self,
        state: &State,
        base: Register,
        (index, scale): (Register, u32),
        displacement: u64,
    ) -> Option<Sum> {
        let index = self.held(state, index)?.times(i64::from(scale))?;
        self.held(state, base)?
            .plus(&index)?
            .plus(&Sum::constant(displacement as i64))
    }

    /// What the operand `k` gives a register of `size` bytes, where that is a sum.
    fn operand(&self, state: &State, insn: &Instruction, k: u32) -> Option<Sum> {
        match insn.op_kind(k) {
            OpKind::Register if insn.op_register(k).size() >= 4 => {
                let held = self.held(state, insn.op_register(k))?;
                (insn.op_register(k).size() == 8 || !held.address).then_some(held)
            }
            _ => constant(insn, k).map(Sum::constant),
        }
    }

    /// The byte a store of `width` bytes by `insn` writes to each.
    fn fill(&self, state: &State, insn: &Instruction, width: u64) -> Option<u8> {
        let from = insn.op_kind(1) == OpKind::Register;
        if let Some(r) = from.then(|| vector(insn.op_register(1))).flatten() {
            let (bytes, byte) = state.filled[r];
            return (width <= u64::from(bytes)).then_some(byte);
        }
        // A register of any size holds the low bytes of a number.
        let value = match from {
            true => state.registers[index(insn.op_register(1))?].known(),
            false => constant(insn, 1),
        };
        repeated(value?, width).filter(|_| insn.mnemonic() == Mnemonic::Mov)
    }

    /// What of `bounds` is of `sum`'s own indexes: a function has many.
    fn bounds(state: &State, sum: &Sum) -> Bounds {
        let of = |what: &Unknown| Some((*what, *state.bounds.get(what)?));
        sum.terms.keys().filter_map(of).collect()
    }

    /// Each element's address a parameter register holds as `insn` calls a function by its address.
    fn give(&mut self, state: &State, insn: &Instruction) {
        if insn.op_count() == 0 || insn.op0_kind() != OpKind::NearBranch64 {
            return;
        }
        for (parameter, r) in (0..).zip(PARAMETERS) {
            let Some(sum) = self.held(state, r).filter(Sum::is_stepped) else {
                continue;
            };
            let access = Access {
                address: sum.constant as u64,
                at: insn.ip(),
                function: self.start,
                access: "address",
                width: None,
                fill: None,
                piece: false,
                steps: Vec::new(),
                through: Vec::new(),
            };
            let bounds = Self::bounds(state, &sum);
            let to = (insn.near_branch_target(), parameter);
            self.given.push((sum, access, bounds, to));
        }
    }

    /// What `insn` leaves in the register it writes.
    fn made(&self, state: &State, insn: &Instruction) -> Option<Sum> {
        let of = |k| self.operand(state, insn, k);
        let same = insn.op_count() >= 2
            && insn.op0_kind() == OpKind::Register
            && insn.op1_kind() == OpKind::Register
            && insn.op0_register() == insn.op1_register();
        match insn.mnemonic() {
            Mnemonic::Xor | Mnemonic::Sub if same => Some(Sum::constant(0)),
            Mnemonic::Lea if insn.is_ip_rel_memory_operand() => {
                Some(Sum::address(insn.ip_rel_memory_address()))
            }
            // It uses no memory, and the decoder lists none for it.
            Mnemonic::Lea => {
                let index = (insn.memory_index(), insn.memory_index_scale());
                self.sum(
                    state,
                    insn.memory_base(),
                    index,
                    insn.memory_displacement64(),
                )
            }
            Mnemonic::Mov | Mnemonic::Movsxd => of(1),
            Mnemonic::Add => of(0)?.plus(&of(1)?),
            Mnemonic::Sub => of(0)?.plus(&of(1)?.times(-1)?),
            Mnemonic::Inc => of(0)?.plus(&Sum::constant(1)),
            Mnemonic::Dec => of(0)?.plus(&Sum::constant(-1)),
            Mnemonic::Shl => {
                let by = of(1)?.known().filter(|by| (0..32).contains(by))?;
                of(0)?.times(1 << by)
            }
            Mnemonic::Imul if insn.op_count() == 3 => of(1)?.times(of(2)?.known()?),
            Mnemonic::Imul if insn.op_count() == 2 => {
                let (a, b) = (of(0)?, of(1)?);
                match (a.known(), b.known()) {
                    (_, Some(by)) => a.times(by),
                    (Some(by), _) => b.times(by),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn step(&mut self, info: &mut InstructionInfoFactory, at: usize, state: &mut State) {
        let function = self.function;
        let insn = &function.nodes[at].insn;
        let facts = info.info(insn);
        let memory: Vec<UsedMemory> = facts.used_memory().to_vec();
        for m in &memory {
            let access = match m.access() {
                OpAccess::Read | OpAccess::CondRead => "read",
                OpAccess::Write | OpAccess::CondWrite => "write",
                OpAccess::ReadWrite | OpAccess::ReadCondWrite => "read-write",
                _ => continue,
            };
            let width = Some(m.memory_size().size() as u64).filter(|w| *w > 0);
            if width.is_none() {
                continue;
            }
            let Some(sum) = self.place(state, m) else {
                continue;
            };
            if sum.is_stepped() {
                let access = Access {
                    address: sum.constant as u64,
                    at: insn.ip(),
                    function: self.start,
                    access,
                    width,
                    fill: width
                        .filter(|_| access == "write" && insn.op_count() == 2)
                        .and_then(|w| self.fill(state, insn, w)),
                    piece: false,
                    steps: Vec::new(),
                    through: Vec::new(),
                };
                let bounds = Self::bounds(state, &sum);
                self.found.push((sum, access, bounds));
            }
        }
        // A jump out of the function gives what it holds as a call does.
        let out = insn.flow_control() == FlowControl::UnconditionalBranch
            && function.nodes[at].to.iter().all(Option::is_none);
        if calls(insn) || out {
            self.give(state, insn);
        }
        let made = self.made(state, insn);
        let destination = (insn.op_count() > 0 && insn.op0_kind() == OpKind::Register)
            .then(|| insn.op0_register());
        if insn.rflags_modified() != 0 {
            let value = |k| self.operand(state, insn, k);
            let two = insn.op_count() == 2;
            let same = two
                && insn.op1_kind() == OpKind::Register
                && insn.op0_kind() == OpKind::Register
                && insn.op0_register() == insn.op1_register();
            let held = |value, with, signed| Compared {
                value,
                with,
                at: insn.ip(),
                signed,
            };
            state.compared = match insn.mnemonic() {
                // Two addresses of the image are as far apart wherever it is loaded.
                Mnemonic::Cmp if two => value(0)
                    .zip(value(1))
                    .filter(|(v, with)| with.terms.is_empty() && with.address == v.address)
                    .map(|(v, with)| {
                        let v = Sum {
                            address: false,
                            ..v
                        };
                        held(v, with.constant, false)
                    }),
                Mnemonic::Test if same => value(0).map(|v| held(v, 0, false)),
                // The result is held to 0 by the flags it leaves.
                Mnemonic::Sub => made.clone().map(|v| held(v, 0, false)),
                Mnemonic::Add | Mnemonic::Inc | Mnemonic::Dec => {
                    made.clone().map(|v| held(v, 0, true))
                }
                _ => None,
            };
        }
        // A sign extension of the register itself keeps what it holds.
        if insn.mnemonic() != Mnemonic::Cdqe {
            for r in written(info, insn) {
                state.forget(at, r);
            }
        }
        if let (Some(made), Some(r)) = (made, destination) {
            if let Some(i) = index(r) {
                match r.size() {
                    8 => state.registers[i] = made,
                    4 if !made.address => {
                        state.registers[i] = match made.known() {
                            Some(v) => Sum::constant(mask(v as u64, 4) as i64),
                            None => made,
                        }
                    }
                    _ => {}
                }
            }
        }
        for r in vectors_written(info, insn) {
            state.filled[r] = (0, 0);
        }
        if let Some((r, held)) = filled(insn) {
            state.filled[r] = held;
        }
        if calls(insn) {
            state.filled = [(0, 0); 32];
            for r in LOST {
                state.forget(at, r.number());
            }
            state.compared = None;
        }
    }

    /// `state` as any turn of `l` begins.
    fn enter(&self, l: &Loop, state: &mut State) {
        let turns = (l.first, TURNS);
        state.bounds.remove(&turns);
        state.compared = None;
        let mut info = InstructionInfoFactory::new();
        for &i in &l.held {
            let insn = &self.function.nodes[i].insn;
            if calls(insn) {
                state.filled = [(0, 0); 32];
            }
            for r in vectors_written(&mut info, insn) {
                state.filled[r] = (0, 0);
            }
        }
        for &r in &l.writes {
            let entered = state.registers[r].clone();
            state.forget(l.first, r);
            if let Some((by, every_turn)) = self.goes_on.get(&(l.first, r)) {
                // One written in some turns only has a count of its own.
                let count = if *every_turn {
                    turns
                } else {
                    (l.first, TIMES + r)
                };
                let gone = Sum::unknown(count).times(*by);
                if let Some(sum) = gone.and_then(|gone| entered.plus(&gone)) {
                    state.registers[r] = sum;
                }
            }
        }
    }

    /// `None` where it takes more than the work there is.
    fn follow(&mut self) -> Option<()> {
        let mut info = InstructionInfoFactory::new();
        let function = self.function;
        let begin = State {
            registers: std::array::from_fn(|r| Sum::unknown((usize::MAX, r))),
            compared: None,
            filled: [(0, 0); 32],
            bounds: BTreeMap::new(),
        };
        let mut pending = BTreeMap::from([(0, begin)]);
        // Every way to an instruction is followed before it: they stand in that order.
        while let Some((i, mut state)) = pending.pop_first() {
            self.work.take(1 + state.bounds.len())?;
            // They stand by their first instruction.
            if let Ok(l) = function.loops.binary_search_by_key(&i, |l| l.first) {
                let l = &function.loops[l];
                self.work.take(l.held.len())?;
                self.enter(l, &mut state);
            }
            self.step(&mut info, i, &mut state);
            let node = &function.nodes[i];
            let branch = node.insn.flow_control() == FlowControl::ConditionalBranch;
            for (k, to) in node.to.iter().enumerate() {
                let Some(to) = *to else { continue };
                if to <= i {
                    let way = (i, k == 0, state.compared.clone());
                    self.rounds.entry(to).or_default().push(way);
                    continue;
                }
                self.work.take(1 + state.bounds.len())?;
                let mut state = state.clone();
                if branch {
                    if let Some(c) = &state.compared {
                        let bound = c
                            .at_most(node.insn.condition_code(), k == 0)
                            .and_then(|most| highest(&c.value, most));
                        if let Some((what, most)) = bound {
                            let new = (most, c.at);
                            let held = state.bounds.entry(what).or_insert(new);
                            *held = (*held).min(new);
                        }
                    }
                }
                match pending.get_mut(&to) {
                    Some(s) => s.join(&state, to),
                    None => {
                        pending.insert(to, state);
                    }
                }
            }
        }
        Some(())
    }

    /// The highest number of turns made before a turn of the loop at `first`, by the comparison
    /// that ends it: known where one branch alone leads round, on a value that counts the turns.
    fn turns(&self, first: usize) -> Option<(u64, u64)> {
        let [(i, taken, compared)] = self.rounds.get(&first)?.as_slice() else {
            return None;
        };
        let branch = &self.function.nodes[*i].insn;
        let compared = compared.as_ref()?;
        let value = &compared.value;
        let turns = (first, TURNS);
        let by = *value.terms.get(&turns).filter(|_| value.terms.len() == 1)?;
        if branch.flow_control() != FlowControl::ConditionalBranch || value.address {
            return None;
        }
        let ends_at_equal = matches!(
            (branch.condition_code(), taken),
            (ConditionCode::ne, true) | (ConditionCode::e, false)
        );
        // The value the comparison has in the turn numbered from 0 that ends the loop.
        let last = if ends_at_equal {
            let left = compared.with.checked_sub(value.constant)?;
            (left.checked_rem(by)? == 0).then_some(left / by)?
        } else {
            let most = compared.at_most(branch.condition_code(), *taken)?;
            match highest(value, most) {
                Some((_, again)) => i64::try_from(again).ok()?.checked_add(1)?,
                None if by > 0 => 0,
                None => return None,
            }
        };
        Some((u64::try_from(last).ok()?, compared.at))
    }
}

/// How each register a loop writes goes on: every write of it adds the same constant. `None` where
/// it takes more than `work`.
fn goes_on(function: &Function, work: &mut Work) -> Option<BTreeMap<(usize, usize), (i64, bool)>> {
    let mut info = InstructionInfoFactory::new();
    let mut out = BTreeMap::new();
    for l in &function.loops {
        work.take(l.held.len() + function.loops.len())?;
        let mut by: BTreeMap<usize, Vec<(usize, Option<i64>)>> = BTreeMap::new();
        for &i in &l.held {
            let insn = &function.nodes[i].insn;
            for r in written(&mut info, insn) {
                by.entry(r).or_default().push((i, added(insn, r)));
            }
            if calls(insn) {
                for r in LOST {
                    by.entry(r.number()).or_default().push((i, None));
                }
            }
        }
        let rounds: Vec<usize> = (l.held.iter().copied())
            .filter(|&i| function.nodes[i].to.contains(&Some(l.first)))
            .collect();
        for (r, writes) in by {
            let [(i, Some(by))] = writes[..] else {
                continue;
            };
            work.take(function.loops.len())?;
            let inner = |o: &&Loop| o.first != l.first && l.held.contains(&o.first);
            let once = !function
                .loops
                .iter()
                .filter(inner)
                .any(|o| o.held.contains(&i));
            let mut always = true;
            for &round in &rounds {
                let mut at = round;
                while at > i {
                    work.take(1)?;
                    at = function.through[at];
                }
                always &= at == i;
            }
            out.insert((l.first, r), (by, once && always));
        }
    }
    Some(out)
}

/// The constant `insn` adds to the register `r`, where that is all it does to it.
fn added(insn: &Instruction, r: usize) -> Option<i64> {
    let own = |of: Register| of.size() >= 4 && index(of) == Some(r);
    if insn.op_count() == 0 || insn.op0_kind() != OpKind::Register || !own(insn.op0_register()) {
        return None;
    }
    let by = || constant(insn, 1);
    match insn.mnemonic() {
        Mnemonic::Inc => Some(1),
        Mnemonic::Dec => Some(-1),
        Mnemonic::Add => by(),
        Mnemonic::Sub => by()?.checked_neg(),
        Mnemonic::Lea if own(insn.memory_base()) && insn.memory_index() == Register::None => {
            Some(insn.memory_displacement64() as i64)
        }
        _ => None,
    }
}

/// The address of an element given to the function `to`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Given {
    to: u64,
    /// Which parameter, counted from 0.
    parameter: u8,
    /// The address and its steps, at the call.
    element: Access,
}

/// Every indexed access of the function `[start, start + bytes)` to an address of the image, and
/// those of the functions `callee` reads that it gives such an address to; none where the function
/// cannot be followed, or not in [`WORK`] steps.
fn read(bytes: &[u8], start: u64, callee: impl Fn(u64) -> Arc<Vec<Argument>>) -> Vec<Access> {
    let Some((mut out, given)) = read_within(bytes, start, WORK) else {
        return Vec::new();
    };
    for g in &given {
        let arguments = callee(g.to);
        let through = arguments.iter().filter(|a| a.arg == g.parameter);
        let made = through.flat_map(|given| given.accesses.iter().map(move |a| (given, a)));
        out.extend(made.map(|(given, a)| {
            let step = |&bytes: &u64| Step { bytes, bound: None };
            let mut steps = g.element.steps.clone();
            steps.extend(a.steps.iter().map(step));
            steps.sort_by(|a, b| b.cmp(a));
            Access {
                address: g.element.address.wrapping_add_signed(a.offset),
                at: a.at,
                function: a.function,
                access: match a.access {
                    Direction::Read => "read",
                    Direction::Write => "write",
                },
                width: Some(a.width),
                fill: a.fill,
                piece: is_piece(given, a),
                steps,
                through: [&[g.element.at], a.through.as_slice()].concat(),
            }
        }));
    }
    out.sort();
    out.dedup();
    out
}

/// Mark each access of `found`, `function`'s own, that is a piece of a copy of one object and not
/// where a copy starts: the pieces at one index are those whose sums differ by a constant.
fn mark_pieces(
    function: &Function,
    found: &mut [(Sum, Access, Bounds)],
    work: &mut Work,
) -> Option<()> {
    if found.is_empty() {
        return Some(());
    }
    work.take(function.nodes.len())?;
    let nodes = function.nodes.iter();
    let body = nodes.map(|n| (n.insn.ip(), n.insn)).collect();
    // A plain move has one operand in memory.
    let sums: BTreeMap<u64, &Sum> = found.iter().map(|(sum, a, _)| (a.at, sum)).collect();
    let place = |end: &copy::End| {
        let sum = sums.get(&end.at)?;
        Some((sum.terms.clone(), sum.constant))
    };
    let copies = copy::made(&copy::moves(&body), place);
    let starts: BTreeSet<u64> = copies.iter().map(|c| c.at[0]).collect();
    let pieces: BTreeSet<u64> = copies.into_iter().flat_map(|c| c.at).collect();
    for (_, access, _) in found {
        access.piece = pieces.contains(&access.at) && !starts.contains(&access.at);
    }
    Some(())
}

fn read_within(bytes: &[u8], start: u64, work: u64) -> Option<(Vec<Access>, Vec<Given>)> {
    let mut work = Work(work);
    let function = Function::read_within(bytes, start, &mut work)?;
    let mut reader = Reader {
        goes_on: goes_on(&function, &mut work)?,
        function: &function,
        start,
        found: Vec::new(),
        given: Vec::new(),
        rounds: BTreeMap::new(),
        work,
    };
    reader.follow()?;
    let turns: BTreeMap<usize, (u64, u64)> = (function.loops.iter())
        .filter_map(|l| Some((l.first, reader.turns(l.first)?)))
        .collect();
    let stepping = |sum: &Sum, mut access: Access, bounds: &Bounds| {
        for (what, times) in &sum.terms {
            let guard = bounds.get(what).map(|&(highest, at)| Bound {
                highest,
                at,
                // Tested where a turn begins, on the turns made.
                ends_a_loop: what.1 == TURNS,
            });
            let end = turns
                .get(&what.0)
                .filter(|_| what.1 == TURNS)
                .map(|&(highest, at)| Bound {
                    highest,
                    at,
                    ends_a_loop: true,
                });
            access.steps.push(Step {
                bytes: times.unsigned_abs(),
                // An index that goes down bounds nothing from the address it starts at.
                bound: [guard, end]
                    .into_iter()
                    .flatten()
                    .filter(|_| *times > 0)
                    .min_by_key(|b| b.highest),
            });
        }
        access.steps.sort_by(|a, b| b.cmp(a));
        access
    };
    let mut found = std::mem::take(&mut reader.found);
    mark_pieces(&function, &mut found, &mut reader.work)?;
    let mut out: Vec<Access> = found
        .into_iter()
        .map(|(sum, a, bounds)| stepping(&sum, a, &bounds))
        .collect();
    out.sort();
    out.dedup();
    let given = std::mem::take(&mut reader.given).into_iter();
    let given = given.map(|(sum, a, bounds, (to, parameter))| Given {
        to,
        parameter,
        element: stepping(&sum, a, &bounds),
    });
    Some((out, given.collect()))
}

/// One image's indexed accesses, a function read when a range of data it takes the address of is
/// asked for, and kept.
pub struct Indexed {
    of: Value,
    /// The store, and the home directory its messages shorten.
    store: Option<(PathBuf, Option<PathBuf>)>,
    opened: OnceLock<Result<Opened, String>>,
    read: Mutex<BTreeMap<u64, Arc<Vec<Access>>>>,
}

struct Opened {
    image: Image,
    /// `[start, end)` of each, sorted.
    functions: Vec<(u64, u64)>,
    /// The same, as the reading of a callee takes it, made when one is first asked for.
    code: OnceLock<Option<reach::Code>>,
    /// What each function read reaches through its arguments.
    callees: Mutex<BTreeMap<u64, Arc<Vec<Argument>>>>,
}

impl Indexed {
    /// Of the image `measured` was measured from, read from `store`.
    pub fn of(measured: &Value, store: Option<&Path>, home: Option<&Path>) -> Indexed {
        Indexed {
            of: serde_json::json!({
                "library": measured["library"],
                "image": measured["image"],
            }),
            store: store.map(|s| (s.to_path_buf(), home.map(Path::to_path_buf))),
            opened: OnceLock::new(),
            read: Mutex::default(),
        }
    }

    fn opened(&self) -> Result<&Opened, String> {
        let open = || {
            let (store, home) = self.store.as_ref().ok_or("no store is read")?;
            let raw = atlas_measure::module_cache::find(store, home.as_deref(), &self.of)?;
            let elf = atlas_image::sce::unwrap_self(raw)?;
            let functions = atlas_image::callsites::Image::parse(&elf)?.functions();
            Ok(Opened {
                image: Image::read(elf)?,
                functions,
                code: OnceLock::new(),
                callees: Mutex::default(),
            })
        };
        self.opened.get_or_init(open).as_ref().map_err(Clone::clone)
    }

    /// Whether a store to read the image from was given.
    pub fn has_store(&self) -> bool {
        self.store.is_some()
    }

    /// The image, or why it cannot be read.
    pub fn readable(&self) -> Result<(), String> {
        self.opened().map(|_| ())
    }

    /// The indexed accesses that begin in `range` of the image's data, of every function that
    /// takes an address of it by `globals`, measured/'s; none where the image cannot be read.
    pub fn over(&self, globals: &Value, range: Range<u64>) -> Vec<Access> {
        let Ok(opened) = self.opened() else {
            return Vec::new();
        };
        // An index goes from an address the function takes, which measured/ lists.
        let taking: BTreeSet<u64> = accesses_touching(globals, range.start, range.end)
            .into_iter()
            .filter(|(_, a)| a["access"] == "address")
            .filter_map(|(_, a)| a["function"].as_str().and_then(parse_address))
            .collect();
        let mut out = Vec::new();
        for function in taking {
            let known = self
                .read
                .lock()
                .expect("the accesses read")
                .get(&function)
                .cloned();
            let all = known.unwrap_or_else(|| {
                let all = Arc::new(opened.accesses(function));
                let mut read = self.read.lock().expect("the accesses read");
                read.insert(function, Arc::clone(&all));
                all
            });
            out.extend(all.iter().filter(|a| range.contains(&a.address)).cloned());
        }
        out
    }
}

/// The report of an annotations file held to `measured` and, its arrays, to the image's indexed
/// accesses: the one rule of `check`, a review and a save. Without the image, what only those
/// accesses could support waits, as a source of an image does.
pub fn report(doc: &Map<String, Value>, measured: &Value, indexed: &Indexed) -> Report {
    let read = |range| indexed.over(&measured["globals"], range);
    let arrays = Annotations::of(doc).globals.iter().any(|g| g.count > 1);
    let why = arrays.then(|| indexed.readable().err()).flatten();
    let stepped = why.as_deref().map_or(Stepped::Read(&read), Stepped::Unread);
    annotations::check_with(doc, Some(measured), &stepped)
}

/// [`report`] over the image in `store`.
pub fn report_from(doc: &Map<String, Value>, measured: &Value, store: Option<&Path>) -> Report {
    report(doc, measured, &Indexed::of(measured, store, None))
}

/// What the function at `to` of `code` reaches through its arguments.
fn reached(code: &reach::Code, to: u64) -> Vec<Argument> {
    if !code.is_function(to) {
        return Vec::new();
    }
    reach::file::arguments(&reach::Reader::new(code).read(to))
}

impl Opened {
    fn accesses(&self, function: u64) -> Vec<Access> {
        let i = self
            .functions
            .partition_point(|&(start, _)| start <= function);
        let Some(&(start, end)) = i.checked_sub(1).and_then(|i| self.functions.get(i)) else {
            return Vec::new();
        };
        let Ok(body) = self.image.bytes_from(start) else {
            return Vec::new();
        };
        (usize::try_from(end - start).ok())
            .filter(|_| start == function)
            .and_then(|length| body.get(..length))
            .map(|body| read(body, start, |to| self.callee(to)))
            .unwrap_or_default()
    }

    /// What the function at `to` reaches through its arguments; nothing where it is none of the
    /// image's (an import).
    fn callee(&self, to: u64) -> Arc<Vec<Argument>> {
        let known = self
            .callees
            .lock()
            .expect("the callees read")
            .get(&to)
            .cloned();
        known.unwrap_or_else(|| {
            let code = self
                .code
                .get_or_init(|| reach::Code::of(&self.image, &self.functions).ok());
            let read = Arc::new(code.as_ref().map(|c| reached(c, to)).unwrap_or_default());
            let mut callees = self.callees.lock().expect("the callees read");
            callees.insert(to, Arc::clone(&read));
            read
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: u64 = 0x1000;
    /// Where the data is, and the elements are 0x18 bytes.
    const DATA: u64 = 0x2000;

    /// `code` at [`START`], the displacement of each `lea` of the data counted from [`DATA`].
    fn accesses(code: &[u8]) -> Vec<Access> {
        let mut code = code.to_vec();
        for i in 0..code.len().saturating_sub(6) {
            let lea = [[0x48, 0x8d, 0x0d], [0x48, 0x8d, 0x15], [0x4c, 0x8d, 0x05]];
            if lea.iter().any(|lea| code[i..].starts_with(lea)) {
                let held = i32::from_le_bytes(code[i + 3..i + 7].try_into().unwrap());
                let from = held + (DATA - START) as i32 - (i as i32 + 7);
                code[i + 3..i + 7].copy_from_slice(&from.to_le_bytes());
            }
        }
        read(&code, START, |_| Arc::default())
    }

    /// Each access's place in the data, its kind and width, and each step with its bound.
    type Seen = (
        u64,
        &'static str,
        Option<u64>,
        Vec<(u64, Option<(u64, bool)>)>,
    );

    fn seen(code: &[u8]) -> Vec<Seen> {
        accesses(code)
            .into_iter()
            .map(|a| {
                let steps = a.steps.iter();
                let steps = steps.map(|s| {
                    let bound = s.bound.as_ref().map(|b| (b.highest, b.ends_a_loop));
                    (s.bytes, bound)
                });
                (a.address - DATA, a.access, a.width, steps.collect())
            })
            .collect()
    }

    /// mov eax,edi; imul rax,rax,0x18; lea rcx,[data]; mov edx,[rcx+rax+8]; ret
    const ELEMENT: [u8; 18] = [
        0x89, 0xf8, 0x48, 0x6b, 0xc0, 0x18, 0x48, 0x8d, 0x0d, 0, 0, 0, 0, 0x8b, 0x54, 0x01, 0x08,
        0xc3,
    ];

    fn before(code: &[u8]) -> Vec<u8> {
        [code, &ELEMENT].concat()
    }

    #[test]
    fn an_index_is_read_with_its_step_and_the_guard_that_bounds_it() {
        let of = |bound| vec![(8, "read", Some(4), vec![(0x18, bound)])];
        // cmp edi,3; ja out
        let guarded = accesses(&before(&[0x83, 0xff, 0x03, 0x77, 0x11]));
        assert_eq!(
            seen(&before(&[0x83, 0xff, 0x03, 0x77, 0x11])),
            of(Some((3, false)))
        );
        assert_eq!(guarded[0].function, START);
        assert_eq!(guarded[0].steps[0].bound.as_ref().unwrap().at, START);
        // The controls: no guard; one that lets only the higher ones through (jb out); one a path
        // goes round (test esi,esi; je over it).
        assert_eq!(seen(&ELEMENT), of(None));
        assert_eq!(seen(&before(&[0x83, 0xff, 0x03, 0x72, 0x11])), of(None));
        let round = [0x85, 0xf6, 0x74, 0x05, 0x83, 0xff, 0x03, 0x77, 0x11];
        assert_eq!(seen(&before(&round)), of(None));
    }

    #[test]
    fn a_pointer_that_goes_on_in_a_loop_steps_and_the_loop_s_end_bounds_it() {
        // xor eax,eax; lea rcx,[data]; again: mov edx,[rcx+8]; add rcx,0x18; inc eax; cmp eax,4;
        // jne again; ret
        let counted = [
            0x31, 0xc0, 0x48, 0x8d, 0x0d, 0, 0, 0, 0, 0x8b, 0x51, 0x08, 0x48, 0x83, 0xc1, 0x18,
            0xff, 0xc0, 0x83, 0xf8, 0x04, 0x75, 0xf2, 0xc3,
        ];
        let of = |access, width, bound| vec![(8, access, Some(width), vec![(0x18, bound)])];
        assert_eq!(seen(&counted), of("read", 4, Some((3, true))));
        // lea rcx,[data]; lea rdx,[data+0x60]; again: mov qword [rcx+8],0; add rcx,0x18;
        // cmp rcx,rdx; jne again; ret
        let to_an_address = [
            0x48, 0x8d, 0x0d, 0, 0, 0, 0, 0x48, 0x8d, 0x15, 0x60, 0, 0, 0, 0x48, 0xc7, 0x41, 0x08,
            0, 0, 0, 0, 0x48, 0x83, 0xc1, 0x18, 0x48, 0x39, 0xd1, 0x75, 0xef, 0xc3,
        ];
        assert_eq!(seen(&to_an_address), of("write", 8, Some((3, true))));
        // The control: the loop ends on what it reads. lea rcx,[data]; again: mov eax,[rcx+8];
        // add rcx,0x18; test eax,eax; jne again; ret
        let no_end = [
            0x48, 0x8d, 0x0d, 0, 0, 0, 0, 0x8b, 0x41, 0x08, 0x48, 0x83, 0xc1, 0x18, 0x85, 0xc0,
            0x75, 0xf5, 0xc3,
        ];
        assert_eq!(seen(&no_end), of("read", 4, None));
    }

    #[test]
    fn an_index_inside_the_element_is_a_step_of_its_own() {
        // lea rcx,[data]; movsxd rax,edi; imul rax,rax,0x18; add rcx,rax; and esi,1;
        // mov rax,[rcx+rsi*8+8]; ret
        let inner = [
            0x48, 0x8d, 0x0d, 0, 0, 0, 0, 0x48, 0x63, 0xc7, 0x48, 0x6b, 0xc0, 0x18, 0x48, 0x01,
            0xc1, 0x83, 0xe6, 0x01, 0x48, 0x8b, 0x44, 0xf1, 0x08, 0xc3,
        ];
        let steps = vec![(0x18, None), (8, None)];
        assert_eq!(seen(&inner), [(8, "read", Some(8), steps)]);
    }

    #[test]
    fn a_store_of_one_repeated_byte_says_which() {
        // mov eax,edi; imul rax,rax,0x18; lea rcx,[data]; `made`; `store` [rcx+rax]; ret
        let fill = |made: &[u8], store: &[u8]| {
            let code = [&ELEMENT[..13], made, store, &[0x04, 0x01, 0xc3]].concat();
            let all = accesses(&code);
            assert_eq!(all.len(), 1, "{all:?}");
            all[0].fill
        };
        let (ymm, xmm): (&[u8], &[u8]) = (&[0xc5, 0xfc, 0x11], &[0x0f, 0x11]);
        // vxorps xmm0,xmm0,xmm0 clears the whole register; xorps xmm0,xmm0 its first 16 bytes.
        assert_eq!(fill(&[0xc5, 0xf8, 0x57, 0xc0], ymm), Some(0));
        assert_eq!(fill(&[0x0f, 0x57, 0xc0], xmm), Some(0));
        // vpcmpeqd ymm0,ymm0,ymm0 and its older form set every bit; so does mov rdx,-1, and a
        // number of 4 bytes is stored by mov [..],edx.
        assert_eq!(fill(&[0xc5, 0xfd, 0x76, 0xc0], ymm), Some(0xff));
        // vcmpps ymm0,ymm0,ymm0 by the predicate true of any two; the control, by "equal".
        assert_eq!(fill(&[0xc5, 0xfc, 0xc2, 0xc0, 15], ymm), Some(0xff));
        assert_eq!(fill(&[0xc5, 0xfc, 0xc2, 0xc0, 0], ymm), None);
        assert_eq!(fill(&[0x66, 0x0f, 0x76, 0xc0], xmm), Some(0xff));
        let ones = [0x48, 0xc7, 0xc2, 0xff, 0xff, 0xff, 0xff];
        assert_eq!(fill(&ones, &[0x48, 0x89, 0x14, 0x01, 0x90]), Some(0xff));
        assert_eq!(fill(&ones, &[0x89, 0x14, 0x01, 0x90]), Some(0xff));
        // The controls: more than was filled; another register taken from it (vxorps
        // xmm0,xmm0,xmm1) or compared with it; nothing filled; written again (movaps xmm0,xmm1);
        // a number of unequal bytes, and one byte.
        assert_eq!(fill(&[0x0f, 0x57, 0xc0], ymm), None);
        assert_eq!(fill(&[0x66, 0x0f, 0x76, 0xc0], ymm), None);
        assert_eq!(fill(&[0xc5, 0xf8, 0x57, 0xc1], ymm), None);
        assert_eq!(fill(&[0xc5, 0xfd, 0x76, 0xc1], ymm), None);
        assert_eq!(fill(&[], ymm), None);
        assert_eq!(fill(&[0xc5, 0xf8, 0x57, 0xc0, 0x0f, 0x28, 0xc1], xmm), None);
        let unequal = [0x48, 0xc7, 0xc2, 0xfe, 0xff, 0xff, 0xff];
        assert_eq!(fill(&unequal, &[0x48, 0x89, 0x14, 0x01, 0x90]), None);
        assert_eq!(fill(&ones, &[0x88, 0x14, 0x01, 0x90]), None);
    }

    #[test]
    fn a_register_filled_on_one_way_or_before_a_call_is_not_known_filled() {
        // mov eax,edi; imul rax,rax,0x18; lea rcx,[data]; lea rbx,[rcx+rax]; `made`;
        // movups [rbx],xmm0; ret
        let fill = |made: &[u8]| {
            let code = [
                &ELEMENT[..13],
                &[0x48, 0x8d, 0x1c, 0x01],
                made,
                &[0x0f, 0x11, 0x03, 0xc3],
            ]
            .concat();
            let all = accesses(&code);
            assert_eq!(all.len(), 1, "{all:?}");
            all[0].fill
        };
        // xorps xmm0,xmm0; test esi,esi; je over; xorps, or pcmpeqd xmm0,xmm0; over:
        let clear = [0x0f, 0x57, 0xc0];
        let ways = |other: &[u8]| {
            let over = [0x85, 0xf6, 0x74, other.len() as u8];
            fill(&[&clear, &over[..], other].concat())
        };
        assert_eq!(ways(&clear), Some(0));
        assert_eq!(ways(&[0x66, 0x0f, 0x76, 0xc0]), None);
        // A call, or as many bytes that do nothing, between the two.
        let then = |next: [u8; 5]| fill(&[&clear[..], &next].concat());
        assert_eq!(then([0x90; 5]), Some(0));
        assert_eq!(then([0xe8, 0, 1, 0, 0]), None);
    }

    #[test]
    fn a_store_of_another_part_of_a_filled_register_is_no_fill() {
        // xorps xmm0,xmm0 fills the lower half; vextractf128 [rcx+rax],ymm0,1 stores the upper.
        let of = |store: &[u8]| {
            let all = accesses(&[&ELEMENT[..13], &[0x0f, 0x57, 0xc0], store, &[0xc3]].concat());
            assert_eq!((all.len(), all[0].access), (1, "write"), "{all:?}");
            all[0].fill
        };
        assert_eq!(of(&[0xc4, 0xe3, 0x7d, 0x19, 0x04, 0x01, 0x01]), None);
        // The control: movups of the lower half.
        assert_eq!(of(&[0x0f, 0x11, 0x04, 0x01]), Some(0));
    }

    /// Where the callee of the tests below is.
    const CALLEE: u64 = 0x1800;

    /// `head`, then a call of [`CALLEE`] (`e8`, or `e9`, a jump) or `call` as it is; ret. What it
    /// reaches, `callee` read as the function called; none is there where it is empty.
    fn handing(head: &[u8], call: &[u8], callee: &[u8]) -> Vec<Access> {
        let mut code = head.to_vec();
        let from = code.len();
        code.extend_from_slice(call);
        if matches!(call, [0xe8 | 0xe9, ..]) {
            let gone = (CALLEE - START) as i32 - (from as i32 + 5);
            code[from + 1..from + 5].copy_from_slice(&gone.to_le_bytes());
        }
        code.push(0xc3);
        let given = (!callee.is_empty()).then(|| (CALLEE, callee.to_vec()));
        let of = reach::Code::given(given, BTreeMap::new(), BTreeMap::new());
        let at = code.windows(3).position(|w| w == [0x48, 0x8d, 0x0d]);
        let at = at.expect("the data's address");
        let gone = (DATA - START) as i32 - (at as i32 + 7);
        code[at + 3..at + 7].copy_from_slice(&gone.to_le_bytes());
        read(&code, START, |to| Arc::new(reached(&of, to)))
    }

    /// cmp edi,3; ja the end; mov eax,edi; imul rax,rax,0x18; lea rcx,[data]; lea rdi,[rcx+rax]
    const TAKEN: [u8; 22] = [
        0x83, 0xff, 0x03, 0x77, 0x16, 0x89, 0xf8, 0x48, 0x6b, 0xc0, 0x18, 0x48, 0x8d, 0x0d, 0, 0,
        0, 0, 0x48, 0x8d, 0x3c, 0x01,
    ];
    const CALL: [u8; 5] = [0xe8, 0, 0, 0, 0];
    /// mov eax,[rdi+0x10]; mov qword [rdi],-1; ret
    const REACHES: [u8; 11] = [
        0x8b, 0x47, 0x10, 0x48, 0xc7, 0x07, 0xff, 0xff, 0xff, 0xff, 0xc3,
    ];

    /// Where in the data, how, the byte it repeats, the function and the calls to it.
    type Reached = (u64, &'static str, Option<u8>, u64, Vec<u64>);

    #[test]
    fn an_element_s_address_is_followed_into_the_function_it_is_given_to() {
        let call = START + TAKEN.len() as u64;
        let seen = |all: Vec<Access>| -> Vec<Reached> {
            let of = |a: Access| (a.address - DATA, a.access, a.fill, a.function, a.through);
            all.into_iter().map(of).collect()
        };
        let both = [
            (0, "write", Some(0xff), CALLEE, vec![call]),
            (0x10, "read", None, CALLEE, vec![call]),
        ];
        let all = handing(&TAKEN, &CALL, &REACHES);
        let read = all.iter().find(|a| a.access == "read").expect("read");
        assert_eq!(
            read.place(),
            format!("0x1800 in fn_1800, through the call at {call:#x}")
        );
        let bound = Bound {
            highest: 3,
            at: START,
            ends_a_loop: false,
        };
        let step = Step {
            bytes: 0x18,
            bound: Some(bound),
        };
        assert_eq!(read.steps, [step], "the index is bounded as in the caller");
        assert_eq!(seen(all), both);
        // A jump to it as the last thing done gives it as a call does.
        let jump = [0xe9, 0, 0, 0, 0];
        assert_eq!(seen(handing(&TAKEN, &jump, &REACHES)), both);
        // The controls. The parameter changed before the access (mov rdi,rsi), and another one
        // read (mov eax,[rsi+0x10]).
        let changed = [&[0x48, 0x89, 0xf7][..], &REACHES].concat();
        assert_eq!(seen(handing(&TAKEN, &CALL, &changed)), []);
        assert_eq!(seen(handing(&TAKEN, &CALL, &[0x8b, 0x46, 0x10, 0xc3])), []);
        // An address of another object given (mov rdi,rdx).
        let other = [&TAKEN[..], &[0x48, 0x89, 0xd7]].concat();
        assert_eq!(seen(handing(&other, &CALL, &REACHES)), []);
        // A call through a register (call rsi), and one of no function of the image.
        assert_eq!(seen(handing(&TAKEN, &[0xff, 0xd6], &REACHES)), []);
        assert_eq!(seen(handing(&TAKEN, &CALL, &[])), []);
    }

    #[test]
    fn an_index_of_the_function_given_an_element_is_a_step_of_its_own() {
        let steps = |callee: &[u8]| {
            let all = handing(&TAKEN, &CALL, callee);
            assert_eq!(all.len(), 1, "{all:?}");
            let steps = all[0].steps.iter();
            let steps = steps.map(|s| (s.bytes, s.bound.as_ref().map(|b| b.highest)));
            (all[0].address - DATA, steps.collect::<Vec<_>>())
        };
        // mov esi,esi; mov eax,[rdi+rsi*4+8]; ret: an array inside the element.
        let inside = steps(&[0x89, 0xf6, 0x8b, 0x44, 0xb7, 0x08, 0xc3]);
        assert_eq!(inside, (8, vec![(0x18, Some(3)), (4, None)]));
        // The control, without the index.
        let exact = steps(&[0x8b, 0x47, 0x08, 0xc3]);
        assert_eq!(exact, (8, vec![(0x18, Some(3))]));
    }

    #[test]
    fn a_piece_of_a_copy_in_the_function_given_an_element_is_said_to_be_one() {
        let pieces = |callee: &[u8]| -> Vec<(u64, bool)> {
            let all = handing(&TAKEN, &CALL, callee).into_iter();
            all.map(|a| (a.address - DATA, a.piece)).collect()
        };
        // movups xmm0,[rdi]; movups xmm1,[rdi+4]; movups [rsi],xmm0; movups [rsi+4],xmm1; ret
        let copied = [
            0x0f, 0x10, 0x07, 0x0f, 0x10, 0x4f, 0x04, 0x0f, 0x11, 0x06, 0x0f, 0x11, 0x4e, 0x04,
            0xc3,
        ];
        assert_eq!(pieces(&copied), [(0, false), (4, true)]);
        // The control: loaded, and stored nowhere.
        let loaded = [&copied[..7], &[0xc3]].concat();
        assert_eq!(pieces(&loaded), [(0, false), (4, false)]);
    }

    #[test]
    fn a_piece_of_a_copy_of_an_element_is_said_to_be_one() {
        let pieces = |code: &[u8]| -> Vec<(u64, &str, bool)> {
            let all = accesses(code).into_iter();
            all.map(|a| (a.address - DATA, a.access, a.piece)).collect()
        };
        // mov eax,edi; imul rax,rax,0x18; lea rcx,[data]
        let element = &ELEMENT[..13];
        // movups xmm0,[rcx+rax]; `load`; movups [rsi],xmm0; movq [rsi+0x10],xmm1; ret
        let copied = |load: &[u8]| {
            let first = [0x0f, 0x10, 0x04, 0x01];
            let stores = [0x0f, 0x11, 0x06, 0x66, 0x0f, 0xd6, 0x4e, 0x10, 0xc3];
            [element, &first, load, &stores].concat()
        };
        // movq xmm1,[rcx+rax+0x10]
        let second = [0xf3, 0x0f, 0x7e, 0x4c, 0x01, 0x10];
        let (first, last) = ((0, "read", false), (0x10, "read", true));
        assert_eq!(pieces(&copied(&second)), [first, last]);
        // The controls: a load of the piece after the index went on (add rax,0x18), and after a
        // jump that may come from elsewhere (test esi,esi; je next); neither is of the one copy.
        let on = [&[0x48, 0x83, 0xc0, 0x18][..], &second].concat();
        assert!(pieces(&copied(&on)).iter().all(|(_, _, piece)| !piece));
        let entered = [&[0x85, 0xf6, 0x74, 0x00][..], &second].concat();
        assert!(pieces(&copied(&entered)).iter().all(|(_, _, piece)| !piece));
        // And a load of it at another index: mov edx,esi; imul rdx,rdx,0x18; movq xmm1,[rcx+rdx+0x10]
        let other = [
            0x89, 0xf2, 0x48, 0x6b, 0xd2, 0x18, 0xf3, 0x0f, 0x7e, 0x4c, 0x11, 0x10,
        ];
        let of_two = pieces(&copied(&other));
        assert_eq!(of_two, [first, (0x10, "read", false)]);
        // To an element, the stores: movups xmm0,[rsi]; movq xmm1,[rsi+0x10];
        // movups [rcx+rax],xmm0; movq [rcx+rax+0x10],xmm1; ret
        let onto = [
            0x0f, 0x10, 0x06, 0xf3, 0x0f, 0x7e, 0x4e, 0x10, 0x0f, 0x11, 0x04, 0x01, 0x66, 0x0f,
            0xd6, 0x4c, 0x01, 0x10, 0xc3,
        ];
        let stored = pieces(&[element, &onto].concat());
        assert_eq!(stored, [(0, "write", false), (0x10, "write", true)]);
    }

    #[test]
    fn a_jump_inside_the_function_hands_its_registers_to_none() {
        // `jump` after the element's address in rdi; nop; ret. Whom the reading asks for.
        let asked = |jump: &[u8]| {
            let mut code = [&TAKEN[..], jump, &[0x90, 0xc3]].concat();
            let gone = (DATA - START) as i32 - (11 + 7);
            code[14..18].copy_from_slice(&gone.to_le_bytes());
            let asked = std::cell::RefCell::new(Vec::new());
            read(&code, START, |to| {
                asked.borrow_mut().push(to);
                Arc::default()
            });
            asked.into_inner()
        };
        let next = START + TAKEN.len() as u64 + 5;
        assert_eq!(asked(&[0xe9, 0, 0, 0, 0]), Vec::<u64>::new());
        // The control: a jump out of it.
        assert_eq!(asked(&[0xe9, 0, 1, 0, 0]), [next + 0x100]);
    }

    #[test]
    fn a_step_of_a_byte_and_a_register_a_call_may_change_say_nothing() {
        // lea rcx,[data]; mov edi,edi; mov al,[rcx+rdi]; ret
        let bytes = [
            0x48, 0x8d, 0x0d, 0, 0, 0, 0, 0x89, 0xff, 0x8a, 0x04, 0x39, 0xc3,
        ];
        assert_eq!(seen(&bytes), []);
        // The element's address, over a call, in a register the callee may write; and the control,
        // the call taken away.
        let over = |call: [u8; 5]| {
            let head = [
                0x89, 0xf8, 0x48, 0x6b, 0xc0, 0x18, 0x48, 0x8d, 0x0d, 0, 0, 0, 0, 0x48, 0x01, 0xc1,
            ];
            [&head[..], &call, &[0x8b, 0x51, 0x08, 0xc3]].concat()
        };
        assert_eq!(seen(&over([0xe8, 0, 1, 0, 0])), []);
        assert_eq!(seen(&over([0x90; 5])).len(), 1);
    }

    /// What an access of [`ELEMENT`]'s makes, one step for each of `bounds`.
    fn element(bounds: &[Option<(u64, bool)>]) -> Vec<Seen> {
        let steps = bounds.iter().map(|b| (0x18, *b)).collect();
        vec![(8, "read", Some(4), steps)]
    }

    /// The address made first and used after, as compilers do for more than one field. The control
    /// makes it from a register nothing is known of.
    #[test]
    fn an_element_s_address_in_a_register_is_the_element() {
        // `lea` rdx,[..]; mov edx,[rdx+4]; ret, after the element's first three instructions
        let through = |lea: &[u8]| seen(&[&ELEMENT[..13], lea, &[0x8b, 0x52, 0x04, 0xc3]].concat());
        assert_eq!(through(&[0x48, 0x8d, 0x54, 0x01, 0x04]), element(&[None]));
        assert_eq!(through(&[0x48, 0x8d, 0x54, 0x06, 0x04]), []);
    }

    #[test]
    fn a_register_that_two_paths_leave_different_is_unknown_after_them() {
        // lea rcx,[data]; mov eax,edi; imul rax,rax,0x18; test esi,esi; je over; `other`;
        // over: mov edx,[rcx+rax+8]; ret
        let over = |other: [u8; 3]| {
            let head = [
                0x48, 0x8d, 0x0d, 0, 0, 0, 0, 0x89, 0xf8, 0x48, 0x6b, 0xc0, 0x18, 0x85, 0xf6, 0x74,
                0x03,
            ];
            seen(&[&head[..], &other, &[0x8b, 0x54, 0x01, 0x08, 0xc3]].concat())
        };
        // mov rax,rdx: the index, or anything. The control, mov r9,rdx, leaves it alone.
        assert_eq!(over([0x48, 0x89, 0xd0]), []);
        assert_eq!(over([0x49, 0x89, 0xd1]), element(&[None]));
    }

    #[test]
    fn two_paths_let_through_what_the_wider_one_does() {
        // test esi,esi; je second; cmp edi,first; ja out; jmp on; second: cmp edi,second; ja out
        for (first, second) in [(3, 7), (7, 3)] {
            let guards = [
                0x85, 0xf6, 0x74, 0x07, 0x83, 0xff, first, 0x77, 0x18, 0xeb, 0x05, 0x83, 0xff,
                second, 0x77, 0x11,
            ];
            assert_eq!(seen(&before(&guards)), element(&[Some((7, false))]));
        }
    }

    #[test]
    fn a_count_that_some_turns_make_is_apart_from_what_it_started_at() {
        // `start`; lea r8,[data]; again: movsxd rax,esi; imul rax,rax,0x18; mov r9d,[r8+rax+8];
        // test r9d,r9d; je over; inc esi; over: dec r10d; jne again; ret
        let body = [
            0x4c, 0x8d, 0x05, 0, 0, 0, 0, 0x48, 0x63, 0xc6, 0x48, 0x6b, 0xc0, 0x18, 0x45, 0x8b,
            0x4c, 0x00, 0x08, 0x45, 0x85, 0xc9, 0x74, 0x02, 0xff, 0xc6, 0x41, 0xff, 0xca, 0x75,
            0xe8, 0xc3,
        ];
        let from = |start: &[u8]| seen(&[start, &body].concat());
        assert_eq!(from(&[]), element(&[None, None]));
        // Entered at the loop's own first instruction by two paths, with two values: test edi,edi;
        // lea r8 comes first; je again; mov esi,edx.
        let two = [
            &body[..7],
            &[0x85, 0xff, 0x74, 0x02, 0x89, 0xd6],
            &body[7..],
        ]
        .concat();
        assert_eq!(seen(&two), element(&[None, None]));
    }

    #[test]
    fn an_addition_s_carry_bounds_nothing_and_its_sign_does() {
        // mov eax,edi; `held` edi,4 or -4; `out` over; the element
        let after = |held: [u8; 3], out: u8| {
            let head = [&[0x89, 0xf8][..], &held, &[out, 0x0f], &ELEMENT[2..]].concat();
            seen(&head)
        };
        let (add, sub) = ([0x83, 0xc7, 0xfc], [0x83, 0xef, 0x04]);
        let (jae, jge) = (0x73, 0x7d);
        // edi is no longer what eax was copied from, but the two hold one unknown value.
        assert_eq!(after(add, jae), element(&[None]));
        assert_eq!(after(add, jge), element(&[Some((3, false))]));
        assert_eq!(after(sub, jae), element(&[Some((3, false))]));
        // mov eax,edi; add edi,-0x100; cmp edi,-16; ja out: nearly every index is below it.
        let head = [
            0x89, 0xf8, 0x81, 0xc7, 0, 0xff, 0xff, 0xff, 0x83, 0xff, 0xf0, 0x77, 0x0f,
        ];
        assert_eq!(seen(&[&head, &ELEMENT[2..]].concat()), element(&[None]));
    }

    #[test]
    fn a_32_bit_constant_keeps_its_sign_and_no_step_overflows() {
        // mov eax,edi; imul rax,rax,0x18; add eax,-0x300; lea rcx,[data+0x300]; ...
        let back = [
            0x89, 0xf8, 0x48, 0x6b, 0xc0, 0x18, 0x05, 0, 0xfd, 0xff, 0xff, 0x48, 0x8d, 0x0d, 0, 3,
            0, 0, 0x8b, 0x54, 0x01, 0x08, 0xc3,
        ];
        assert_eq!(seen(&back), element(&[None]));
        // mov eax,edi; shl rax,31; shl rax,31; shl rax,1; lea rcx,[data]; ...: 63 in all.
        let far = [
            0x89, 0xf8, 0x48, 0xc1, 0xe0, 0x1f, 0x48, 0xc1, 0xe0, 0x1f, 0x48, 0xd1, 0xe0, 0x48,
            0x8d, 0x0d, 0, 0, 0, 0, 0x8b, 0x54, 0x01, 0x08, 0xc3,
        ];
        assert_eq!(seen(&far), [(8, "read", Some(4), vec![(1 << 63, None)])]);
    }

    #[test]
    fn a_function_made_to_take_long_is_not_read() {
        // mov eax,[rdi]; cmp eax,3; ja the end: a value and a guard of its own each time.
        let guards = |n: usize| {
            let mut code = Vec::new();
            for k in 0..n {
                code.extend_from_slice(&[0x8b, 0x07, 0x83, 0xf8, 3, 0x0f, 0x87]);
                let end = (n - k - 1) * 11 + ELEMENT.len() - 1;
                code.extend_from_slice(&(end as i32).to_le_bytes());
            }
            code.extend_from_slice(&ELEMENT);
            code
        };
        // test eax,eax; jne the first: every way round of one loop, then the element.
        let ways = |n: usize| {
            let mut code = Vec::new();
            for k in 0..n {
                code.extend_from_slice(&[0x85, 0xc0, 0x0f, 0x85]);
                code.extend_from_slice(&(-((k as i32 + 1) * 8)).to_le_bytes());
            }
            code.extend_from_slice(&ELEMENT);
            code
        };
        let within = |code: &[u8]| read_within(code, START, WORK).map(|(all, _)| all.len());
        for (few, many) in [(guards(200), guards(16_000)), (ways(200), ways(8_000))] {
            assert_eq!(within(&few), Some(1));
            assert_eq!(within(&many), None);
            assert_eq!(read(&many, START, |_| Arc::default()), []);
        }
        // Whatever the limit cuts, the answer is the whole one or none.
        let code = guards(20);
        let whole = read_within(&code, START, WORK).unwrap();
        for work in (0..30_000).step_by(7) {
            assert!(read_within(&code, START, work).is_none_or(|all| all == whole));
        }
        assert!(read_within(&code, START, 20).is_none());
        assert!(read_within(&code, START, 30_000).is_some());
    }
}
