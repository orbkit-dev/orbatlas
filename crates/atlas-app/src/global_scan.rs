// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! How far a function's own loop goes over a global (ATL-107.67): `lea rcx, [g]`, then
//! `[rcx+rax]` with `rax` going up by a constant until it equals a constant. The bytes such a loop
//! reads or writes are the global's, so they bound its size from below. Read from the instructions
//! alone, never from the C; nothing is run and nothing is written.
//!
//! A bound refuses a person's type, so only what is certain gives one. A register has a value here
//! only where every path to the instruction gives it the same one, made from constants and the
//! global's address. Each loop is then followed turn by turn from the values it is entered with,
//! and an access counts in a turn only if no path through the turn goes round it. Nothing is said
//! of a loop
//!
//! - that does not end at a comparison with a constant in the instruction, decided in every turn;
//! - that anything else can end, but a comparison of the global's own bytes with what the caller
//!   asks for, equal or in order (a search, taken to stay inside the table): a terminator in this table or another, a call's result, a count not known;
//! - that compares its own count with a value not known, whatever it does then;
//!
//! nor of a function with a jump through a register (a switch), with a loop entered in two places,
//! or too large to follow ([`STEPS`]). An access below the global, or a loop that does not begin
//! at its first byte, says the address is a neighbour's: no extent.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use iced_x86::{
    ConditionCode, Decoder, DecoderOptions, FlowControl, Instruction, InstructionInfoFactory,
    Mnemonic, OpAccess, OpKind, Register, UsedMemory,
};

/// A loop over a global.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scan {
    pub function: u64,
    /// The instruction that touches the global once a turn, its first byte first.
    pub at: u64,
    pub turns: u64,
    pub step: u64,
    /// One past the last byte the loop touches in its steps, from the global's first.
    pub reaches: u64,
}

/// How many instructions of one function are followed before nothing is said of it.
const STEPS: usize = 200_000;

/// What a register holds, on every path to the instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Held {
    Unknown,
    /// An argument of the function, or what a pointer of the caller's leads to: a value looked for.
    Asked,
    /// Read from the global, or made from what was.
    Data,
    Constant(u64),
    /// An address `from` the global's first byte; `own` where the global's own address was taken,
    /// not another's.
    Address {
        from: i64,
        own: bool,
    },
}

/// What the last instruction that set the flags compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Flags {
    Unknown,
    /// The two values, their width in bytes, one of them a constant in the instruction.
    Known(u64, u64, usize),
    /// A result, for a test of zero or of its sign.
    Result(u64, usize),
    /// The global's bytes against what is asked for.
    Asked,
    /// The loop's own count or address against what is not in the instruction.
    Count,
}

type Registers = [Held; 16];

/// An access: its instruction, its offset from the global's first byte, its width.
type Touch = (u64, i64, u64);

#[derive(Debug, Clone)]
struct State {
    registers: Registers,
    flags: Flags,
    /// The accesses to the global on every path to here, since the turn began.
    touched: Vec<Touch>,
}

impl State {
    /// What holds on both paths.
    fn join(&mut self, other: &State) {
        for (a, b) in self.registers.iter_mut().zip(&other.registers) {
            if a != b {
                *a = Held::Unknown;
            }
        }
        if self.flags != other.flags {
            self.flags = Flags::Unknown;
        }
        self.touched.retain(|t| other.touched.contains(t));
    }
}

fn joined(into: &mut Option<State>, state: State) {
    match into {
        Some(s) => s.join(&state),
        None => *into = Some(state),
    }
}

pub(crate) fn index(r: Register) -> Option<usize> {
    let full = r.full_register();
    (full.is_gpr64()).then(|| full.number())
}

pub(crate) fn mask(value: u64, width: usize) -> u64 {
    if width >= 8 {
        value
    } else {
        value & ((1 << (width * 8)) - 1)
    }
}

pub(crate) fn immediate(kind: OpKind) -> bool {
    matches!(
        kind,
        OpKind::Immediate8
            | OpKind::Immediate16
            | OpKind::Immediate32
            | OpKind::Immediate64
            | OpKind::Immediate8to16
            | OpKind::Immediate8to32
            | OpKind::Immediate8to64
            | OpKind::Immediate32to64
    )
}

/// `base + index * scale + displacement`, where what it is made of is known.
fn address(m: &UsedMemory, registers: &Registers) -> Held {
    let held = |r: Register| match r {
        Register::None => Held::Constant(0),
        r => index(r).map_or(Held::Unknown, |i| registers[i]),
    };
    let displacement = m.displacement();
    match (held(m.base()), held(m.index())) {
        (Held::Data, _) | (_, Held::Data) => Held::Data,
        (Held::Constant(b), Held::Constant(i)) => Held::Constant(
            b.wrapping_add(i.wrapping_mul(m.scale() as u64))
                .wrapping_add(displacement),
        ),
        (Held::Address { from, own }, Held::Constant(i)) => Held::Address {
            from: from
                .wrapping_add(i.wrapping_mul(m.scale() as u64) as i64)
                .wrapping_add(displacement as i64),
            own,
        },
        (Held::Constant(b), Held::Address { from, own }) if m.scale() == 1 => Held::Address {
            from: from.wrapping_add(b.wrapping_add(displacement) as i64),
            own,
        },
        _ => Held::Unknown,
    }
}

fn add(a: Held, b: Held, subtract: bool) -> Held {
    let signed = |n: u64| {
        if subtract {
            n.wrapping_neg()
        } else {
            n
        }
    };
    match (a, b) {
        (Held::Data, _) | (_, Held::Data) => Held::Data,
        (Held::Constant(a), Held::Constant(b)) => Held::Constant(a.wrapping_add(signed(b))),
        (Held::Address { from, own }, Held::Constant(n)) => Held::Address {
            from: from.wrapping_add(signed(n) as i64),
            own,
        },
        (Held::Constant(n), Held::Address { from, own }) if !subtract => Held::Address {
            from: from.wrapping_add(n as i64),
            own,
        },
        _ => Held::Unknown,
    }
}

/// Whether the branch is taken, where the flags say.
fn taken(condition: ConditionCode, flags: Flags) -> Option<bool> {
    let signed = |v: u64, width: usize| {
        let shift = 64 - 8 * width.min(8) as u32;
        ((v << shift) as i64) >> shift
    };
    let zero = |v: u64, width: usize| match condition {
        ConditionCode::e => Some(v == 0),
        ConditionCode::ne => Some(v != 0),
        ConditionCode::s => Some(signed(v, width) < 0),
        ConditionCode::ns => Some(signed(v, width) >= 0),
        _ => None,
    };
    match flags {
        Flags::Result(v, width) => zero(v, width),
        Flags::Known(a, b, width) => {
            let (sa, sb) = (signed(a, width), signed(b, width));
            match condition {
                ConditionCode::b => Some(a < b),
                ConditionCode::ae => Some(a >= b),
                ConditionCode::be => Some(a <= b),
                ConditionCode::a => Some(a > b),
                ConditionCode::l => Some(sa < sb),
                ConditionCode::ge => Some(sa >= sb),
                ConditionCode::le => Some(sa <= sb),
                ConditionCode::g => Some(sa > sb),
                _ => zero(mask(a.wrapping_sub(b), width), width),
            }
        }
        _ => None,
    }
}

/// The general registers `insn` writes, whole or in part.
pub(crate) fn written(info: &mut InstructionInfoFactory, insn: &Instruction) -> Vec<usize> {
    info.info(insn)
        .used_registers()
        .iter()
        .filter(|r| {
            matches!(
                r.access(),
                OpAccess::Write
                    | OpAccess::CondWrite
                    | OpAccess::ReadWrite
                    | OpAccess::ReadCondWrite
            )
        })
        .filter_map(|r| index(r.register()))
        .collect()
}

/// The registers a call may write.
pub(crate) const LOST: [Register; 9] = [
    Register::RAX,
    Register::RCX,
    Register::RDX,
    Register::RSI,
    Register::RDI,
    Register::R8,
    Register::R9,
    Register::R10,
    Register::R11,
];

const ARGUMENTS: [Register; 6] = [
    Register::RDI,
    Register::RSI,
    Register::RDX,
    Register::RCX,
    Register::R8,
    Register::R9,
];

pub(crate) fn calls(insn: &Instruction) -> bool {
    matches!(
        insn.flow_control(),
        FlowControl::Call | FlowControl::IndirectCall
    )
}

fn next(insn: &Instruction) -> Vec<u64> {
    match insn.flow_control() {
        FlowControl::Next | FlowControl::Call | FlowControl::IndirectCall => vec![insn.next_ip()],
        FlowControl::ConditionalBranch => vec![insn.near_branch_target(), insn.next_ip()],
        FlowControl::UnconditionalBranch => vec![insn.near_branch_target()],
        _ => Vec::new(),
    }
}

/// An instruction and where it goes; `None` outside the function.
pub(crate) struct Node {
    pub insn: Instruction,
    pub to: Vec<Option<usize>>,
}

/// A loop entered at one instruction only, with every way round to it.
pub(crate) struct Loop {
    pub first: usize,
    pub held: BTreeSet<usize>,
    /// The registers its instructions write.
    pub writes: BTreeSet<usize>,
}

/// A function's instructions, each before those it leads to but for the ways round a loop.
pub(crate) struct Function {
    pub nodes: Vec<Node>,
    pub loops: Vec<Loop>,
    /// The nearest instruction every path to each goes through, before it.
    pub through: Vec<usize>,
}

/// The steps left to read a function in. One the code could make take minutes is not read, and
/// says nothing; what is read is never cut short.
pub(crate) struct Work(pub u64);

impl Work {
    pub(crate) fn take(&mut self, steps: usize) -> Option<()> {
        self.0 = self.0.checked_sub(steps as u64)?;
        Some(())
    }
}

impl Function {
    /// `None` where it cannot be followed whole.
    pub(crate) fn read(bytes: &[u8], start: u64) -> Option<Function> {
        Self::read_within(bytes, start, &mut Work(u64::MAX))
    }

    /// [`Self::read`], given up where it takes more than `work`.
    pub(crate) fn read_within(bytes: &[u8], start: u64, work: &mut Work) -> Option<Function> {
        let mut decoder = Decoder::with_ip(64, bytes, start, DecoderOptions::NONE);
        let mut listing = BTreeMap::new();
        while decoder.can_decode() {
            work.take(1)?;
            let insn = decoder.decode();
            // A switch leads where this does not see.
            let switch = insn.flow_control() == FlowControl::IndirectBranch
                && !insn.is_ip_rel_memory_operand();
            if insn.is_invalid() || switch {
                return None;
            }
            listing.insert(insn.ip(), insn);
        }
        listing.get(&start)?;
        // Depth first, the last left first.
        let mut left = Vec::new();
        let mut seen = BTreeSet::from([start]);
        let mut open = vec![(start, 0)];
        while let Some((at, k)) = open.pop() {
            match next(&listing[&at]).get(k) {
                Some(to) => {
                    open.push((at, k + 1));
                    if listing.contains_key(to) && seen.insert(*to) {
                        open.push((*to, 0));
                    }
                }
                None => left.push(at),
            }
        }
        left.reverse();
        let place: HashMap<u64, usize> = left.iter().enumerate().map(|(i, at)| (*at, i)).collect();
        let nodes: Vec<Node> = left
            .iter()
            .map(|at| Node {
                insn: listing[at],
                to: next(&listing[at])
                    .iter()
                    .map(|to| place.get(to).copied())
                    .collect(),
            })
            .collect();
        let mut from = vec![Vec::new(); nodes.len()];
        for (i, node) in nodes.iter().enumerate() {
            for to in node.to.iter().flatten() {
                from[*to].push(i);
            }
        }
        // The nearest instruction every path to each goes through.
        let mut through = vec![usize::MAX; nodes.len()];
        through[0] = 0;
        let mut changed = true;
        while changed {
            changed = false;
            work.take(nodes.len())?;
            for i in 1..nodes.len() {
                let mut one = usize::MAX;
                for &p in from[i].iter().filter(|p| through[**p] != usize::MAX) {
                    let (mut a, mut b) = (p, if one == usize::MAX { p } else { one });
                    while a != b {
                        work.take(1)?;
                        if a > b {
                            a = through[a];
                        } else {
                            b = through[b];
                        }
                    }
                    one = a;
                }
                if through[i] != one {
                    through[i] = one;
                    changed = true;
                }
            }
        }
        let mut loops: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
        for (i, node) in nodes.iter().enumerate() {
            for &first in node.to.iter().flatten().filter(|to| **to <= i) {
                let mut at = i;
                while at > first {
                    work.take(1)?;
                    at = through[at];
                }
                if at != first {
                    return None;
                }
                let held = loops.entry(first).or_default();
                held.insert(first);
                let mut pending = vec![i];
                while let Some(at) = pending.pop() {
                    work.take(1)?;
                    if held.insert(at) {
                        pending.extend(&from[at]);
                    }
                }
            }
        }
        let mut info = InstructionInfoFactory::new();
        let loops = loops
            .into_iter()
            .map(|(first, held)| {
                let mut writes = BTreeSet::new();
                for i in &held {
                    writes.extend(written(&mut info, &nodes[*i].insn));
                    if calls(&nodes[*i].insn) {
                        writes.extend(LOST.map(|r| r.number()));
                    }
                }
                Loop {
                    first,
                    held,
                    writes,
                }
            })
            .collect();
        Some(Function {
            nodes,
            loops,
            through,
        })
    }
}

/// `insn` done to `state`; whether it touches the global below its first byte.
fn done(
    info: &mut InstructionInfoFactory,
    insn: &Instruction,
    global: u64,
    state: &mut State,
) -> bool {
    let registers = &mut state.registers;
    let mut below = false;
    let facts = info.info(insn);
    let (mut reads_data, mut reads_asked) = (false, false);
    for m in facts.used_memory() {
        if matches!(m.access(), OpAccess::None | OpAccess::NoMemAccess) {
            continue;
        }
        match address(m, registers) {
            Held::Address { from, own: true } => {
                reads_data = true;
                let width = m.memory_size().size() as u64;
                if width > 0 && m.segment() != Register::FS && m.segment() != Register::GS {
                    below |= from < 0;
                    state.touched.push((insn.ip(), from, width));
                }
            }
            Held::Data => reads_data = true,
            Held::Unknown => {
                let base = index(m.base()).map(|i| registers[i]);
                reads_asked |= base == Some(Held::Asked);
            }
            _ => {}
        }
    }
    let operand = |k: u32| -> Held {
        if k >= insn.op_count() {
            return Held::Unknown;
        }
        match insn.op_kind(k) {
            OpKind::Register => {
                let r = insn.op_register(k);
                match index(r).map(|i| registers[i]) {
                    Some(Held::Constant(v)) if !r.is_gpr8() => Held::Constant(mask(v, r.size())),
                    Some(Held::Data) => Held::Data,
                    Some(Held::Asked) => Held::Asked,
                    Some(held @ Held::Address { .. }) if r.size() == 8 => held,
                    _ => Held::Unknown,
                }
            }
            OpKind::Memory if reads_data => Held::Data,
            OpKind::Memory if reads_asked => Held::Asked,
            kind if immediate(kind) => Held::Constant(insn.immediate(k)),
            _ => Held::Unknown,
        }
    };
    let (a, b) = (operand(0), operand(1));
    let same = insn.op_count() == 2
        && insn.op0_kind() == OpKind::Register
        && insn.op1_kind() == OpKind::Register
        && insn.op0_register() == insn.op1_register();
    // What it leaves in the register it writes.
    let made = match insn.mnemonic() {
        Mnemonic::Lea if insn.is_ip_rel_memory_operand() => {
            let to = insn.ip_rel_memory_address();
            Some(Held::Address {
                from: to.wrapping_sub(global) as i64,
                own: to == global,
            })
        }
        Mnemonic::Lea => facts.used_memory().first().map(|m| address(m, registers)),
        Mnemonic::Mov => Some(b),
        Mnemonic::Movzx | Mnemonic::Movsx if b == Held::Asked => Some(b),
        Mnemonic::Movsxd => Some(match b {
            Held::Constant(v) => Held::Constant(v as i32 as i64 as u64),
            other => other,
        }),
        Mnemonic::Xor | Mnemonic::Sub if same => Some(Held::Constant(0)),
        Mnemonic::Add => Some(add(a, b, false)),
        Mnemonic::Sub => Some(add(a, b, true)),
        Mnemonic::Inc => Some(add(a, Held::Constant(1), false)),
        Mnemonic::Dec => Some(add(a, Held::Constant(1), true)),
        _ => None,
    };
    let data = reads_data
        || facts.used_registers().iter().any(|r| {
            matches!(
                r.access(),
                OpAccess::Read | OpAccess::CondRead | OpAccess::ReadWrite
            ) && index(r.register()).is_some_and(|i| registers[i] == Held::Data)
        });
    let destination =
        (insn.op_count() > 0 && insn.op0_kind() == OpKind::Register).then(|| insn.op0_register());
    if insn.rflags_modified() != 0 {
        let width = destination.map_or_else(|| insn.memory_size().size(), Register::size);
        let one_immediate = insn.op_count() == 2 && immediate(insn.op1_kind());
        let own = |h: Held| matches!(h, Held::Constant(_) | Held::Address { .. });
        state.flags = match (insn.mnemonic(), a, b) {
            (Mnemonic::Cmp | Mnemonic::Sub, Held::Constant(a), Held::Constant(b))
                if one_immediate =>
            {
                Flags::Known(mask(a, width), mask(b, width), width)
            }
            (Mnemonic::Cmp, Held::Data, Held::Asked) | (Mnemonic::Cmp, Held::Asked, Held::Data) => {
                Flags::Asked
            }
            // The global's bytes, or others, against a constant: no count.
            (Mnemonic::Cmp, Held::Data, _) | (Mnemonic::Cmp, _, Held::Data) => Flags::Unknown,
            (Mnemonic::Cmp, a, b) if own(a) || (own(b) && !one_immediate) => Flags::Count,
            (Mnemonic::Test, Held::Constant(a), Held::Constant(b)) => {
                Flags::Result(mask(a & b, width), width)
            }
            _ => Flags::Unknown,
        };
    }
    for i in written(&mut InstructionInfoFactory::new(), insn) {
        registers[i] = if data { Held::Data } else { Held::Unknown };
    }
    if let (Some(made), Some(r)) = (made, destination) {
        if let Some(i) = index(r) {
            registers[i] = match (made, r.size()) {
                (made, 8) => made,
                (Held::Constant(v), 4) => Held::Constant(mask(v, 4)),
                (Held::Asked, 4) => Held::Asked,
                (Held::Data, _) => Held::Data,
                _ => Held::Unknown,
            };
        }
    }
    if calls(insn) {
        for r in LOST {
            registers[r.number()] = Held::Unknown;
        }
        state.flags = Flags::Unknown;
    }
    below
}

/// What following a function, or one turn of a loop, came to.
#[derive(Default)]
struct Followed {
    /// What holds at every way round to the loop's first instruction.
    round: Option<State>,
    /// What holds where a decided comparison leaves the loop.
    left: Option<State>,
    /// Something this does not know may end the loop, or its count is held to something unknown.
    unsure: bool,
    /// What each loop is entered with.
    entered: BTreeMap<usize, State>,
    below: bool,
    steps: usize,
}

impl Function {
    /// The function from its first instruction, or one turn of `turn` from its own.
    fn follow(&self, turn: Option<&Loop>, state: State, global: u64) -> Followed {
        let mut out = Followed::default();
        let mut info = InstructionInfoFactory::new();
        let start = turn.map_or(0, |l| l.first);
        let mut pending = BTreeMap::from([(start, state)]);
        // Every way to an instruction is followed before it: they stand in that order.
        while let Some((i, mut state)) = pending.pop_first() {
            out.steps += 1;
            if let Some(inner) = self.loops.iter().find(|l| l.first == i) {
                if turn.is_none_or(|l| l.first != i) {
                    out.entered.insert(i, state.clone());
                    // Any turn of it: what it writes is not known.
                    for &r in &inner.writes {
                        state.registers[r] = Held::Unknown;
                    }
                    state.flags = Flags::Unknown;
                }
            }
            let node = &self.nodes[i];
            out.below |= done(&mut info, &node.insn, global, &mut state);
            let branch = node.insn.flow_control() == FlowControl::ConditionalBranch;
            let decided = if branch {
                taken(node.insn.condition_code(), state.flags)
            } else {
                Some(true)
            };
            out.unsure |= branch && decided.is_none() && state.flags == Flags::Count;
            for (k, &to) in node.to.iter().enumerate() {
                if decided.is_some_and(|first| first != (k == 0)) {
                    continue;
                }
                match (turn, to) {
                    (Some(l), Some(to)) if to == l.first => joined(&mut out.round, state.clone()),
                    (Some(l), to) if to.is_none_or(|to| !l.held.contains(&to)) => {
                        if decided.is_some() {
                            joined(&mut out.left, state.clone());
                        } else if state.flags != Flags::Asked {
                            out.unsure = true;
                        }
                    }
                    (_, Some(to)) if to > i => match pending.get_mut(&to) {
                        Some(s) => s.join(&state),
                        None => {
                            pending.insert(to, state.clone());
                        }
                    },
                    _ => {}
                }
            }
        }
        out
    }
}

/// The loop that went `touched`, each turn's accesses, over the global: `None` unless one begins
/// at its first byte and goes up by one step in every turn. The last turn may end before it.
fn over(function: u64, touched: &[Vec<Touch>]) -> Option<Scan> {
    let steps = |at: u64| -> Option<(i64, u64, u64, u64)> {
        let mut places = Vec::new();
        for (k, turn) in touched.iter().enumerate() {
            match turn.iter().find(|t| t.0 == at) {
                Some((_, from, width)) => places.push((*from, *width)),
                None if k + 1 == touched.len() => {}
                None => return None,
            }
        }
        let [(first, width), (second, _), ..] = places[..] else {
            return None;
        };
        let step = second - first;
        let even = places.windows(2).all(|w| w[1].0 - w[0].0 == step);
        (step > 0 && even).then_some((first, step as u64, places.len() as u64, width))
    };
    let mut found: Option<Scan> = None;
    for (at, ..) in touched.first()? {
        let Some((0, step, turns, width)) = steps(*at) else {
            continue;
        };
        let one = Scan {
            function,
            at: *at,
            turns,
            step,
            reaches: (turns - 1) * step + width.min(step),
        };
        if found.as_ref().is_none_or(|f| one.reaches > f.reaches) {
            found = Some(one);
        }
    }
    let mut found = found?;
    // A field read further into the same elements reaches further into the last.
    for (at, ..) in touched.first()? {
        if let Some((first, step, turns, width)) = steps(*at) {
            if first > 0 && step == found.step && turns == found.turns {
                let end = first as u64 + (turns - 1) * step + width;
                found.reaches = found.reaches.max(end.min(turns * step));
            }
        }
    }
    Some(found)
}

/// The loop of the function `[start, start + bytes)` that goes furthest over the global at
/// `global`, from its first byte; `None` where the instructions establish none.
pub fn scan(bytes: &[u8], start: u64, global: u64) -> Option<Scan> {
    let function = Function::read(bytes, start)?;
    let mut registers = [Held::Unknown; 16];
    for r in ARGUMENTS {
        registers[r.number()] = Held::Asked;
    }
    let state = State {
        registers,
        flags: Flags::Unknown,
        touched: Vec::new(),
    };
    let whole = function.follow(None, state, global);
    let mut below = whole.below;
    let mut steps = whole.steps;
    let mut found: Option<Scan> = None;
    for l in &function.loops {
        let Some(mut state) = whole.entered.get(&l.first).cloned() else {
            continue;
        };
        let mut touched = Vec::new();
        loop {
            state.touched.clear();
            let turn = function.follow(Some(l), state, global);
            below |= turn.below;
            steps += turn.steps;
            if steps > STEPS {
                return None;
            }
            if turn.unsure {
                break;
            }
            match (turn.round, turn.left) {
                (Some(round), None) => {
                    touched.push(round.touched.clone());
                    // With no access of a known place there is nothing to follow.
                    if touched[0].is_empty() {
                        break;
                    }
                    state = round;
                }
                (None, Some(left)) => {
                    touched.push(left.touched);
                    if let Some(one) = over(start, &touched) {
                        if found.as_ref().is_none_or(|f| one.reaches > f.reaches) {
                            found = Some(one);
                        }
                    }
                    break;
                }
                _ => break,
            }
        }
    }
    found.filter(|_| !below)
}
