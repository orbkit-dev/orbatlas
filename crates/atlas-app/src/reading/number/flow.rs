// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! One function followed from its entry: what each register and word of the stack holds before
//! each instruction, on every way there, and where what the cited instruction makes goes.

use std::collections::{BTreeMap, BTreeSet};

use atlas_image::image::Image;
use iced_x86::{
    ConditionCode, Decoder, DecoderOptions, FlowControl, Instruction, InstructionInfoFactory,
    Mnemonic, OpKind, Register,
};

use super::super::follow::is_cmov;
use super::super::Evidence;
use super::values::{low, Element, Held, Kept, Kind, Most, Source};

const RAX: usize = 0;
const RSP: usize = 4;
/// The registers that an integer argument is passed in, in order.
pub(super) const ARGUMENTS: [usize; 6] = [7, 6, 2, 1, 8, 9];
/// What a call leaves nothing known of.
const SCRATCH: [usize; 9] = [0, 1, 2, 6, 7, 8, 9, 10, 11];
/// The most instructions read for one function: every way to one, until nothing changes.
const MOST: usize = 60_000;

/// How far two ways are followed to where they meet.
const STRAIGHT: usize = 32;

/// Two values an instruction compared, and the register that the first is in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Flags {
    pub a: Held,
    pub b: Held,
    pub bytes: usize,
    register: Option<usize>,
}

/// What is known before an instruction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct State {
    pub registers: [Held; 16],
    /// Words of the stack by their place, each with its bytes.
    words: BTreeMap<i64, (Held, usize)>,
    pub flags: Option<Flags>,
    /// The lowest place of the stack whose address was kept or handed on: from there on another
    /// function may write.
    shared: Option<i64>,
}

impl State {
    /// At the entry of a function, whatever it is given.
    pub fn entry() -> State {
        let mut registers = [Held::UNKNOWN; 16];
        for (place, register) in ARGUMENTS.into_iter().enumerate() {
            registers[register] = Held::given(Source::Argument(place as u8));
        }
        registers[RSP] = Kind::Frame(0).into();
        let words = (0..8).map(|n| {
            let word = (Held::given(Source::Word(n)), 8);
            (8 + 8 * i64::from(n), word)
        });
        State {
            registers,
            words: words.collect(),
            flags: None,
            shared: None,
        }
    }

    /// At the entry of a function that is called here.
    pub fn called(mut self) -> State {
        if let Kind::Frame(at) = self.registers[RSP].kind {
            self.forget(at - 8, 8);
            self.registers[RSP] = Kind::Frame(at - 8).into();
        }
        self
    }

    fn join(&mut self, other: &State) -> bool {
        let before = self.clone();
        for (a, b) in self.registers.iter_mut().zip(&other.registers) {
            *a = a.either(b);
        }
        self.words = std::mem::take(&mut self.words)
            .into_iter()
            .filter_map(|(at, (a, bytes))| {
                let (b, width) = other.words.get(&at)?;
                (*width == bytes).then(|| (at, (a.either(b), bytes)))
            })
            .collect();
        if self.flags != other.flags {
            self.flags = None;
        }
        self.shared = match (self.shared, other.shared) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        *self != before
    }

    /// What is in `r`.
    pub fn register(&self, r: Register) -> Held {
        let high = matches!(r, Register::AH | Register::BH | Register::CH | Register::DH);
        if !r.is_gpr() {
            return Held::UNKNOWN;
        }
        let whole = &self.registers[r.full_register().number()];
        match high {
            true => whole.cut(2).shifted(8),
            false => whole.cut(r.size()),
        }
    }

    fn load(&self, at: i64, bytes: usize) -> Held {
        match self.words.get(&at) {
            Some((held, width)) if bytes <= *width => held.cut(bytes),
            _ => Held::UNKNOWN,
        }
    }

    fn forget(&mut self, at: i64, bytes: usize) {
        let end = at.saturating_add(bytes as i64);
        self.words
            .retain(|from, (_, width)| *from >= end || *from + *width as i64 <= at);
    }

    fn store(&mut self, at: i64, bytes: usize, held: Held) {
        self.forget(at, bytes);
        self.words.insert(at, (held, bytes));
    }

    fn forget_shared(&mut self) {
        if let Some(from) = self.shared {
            self.words
                .retain(|at, (_, width)| *at + *width as i64 <= from);
        }
    }

    fn share(&mut self, held: &Held) {
        if let Kind::Frame(at) = held.kind {
            self.shared = Some(self.shared.map_or(at, |from| from.min(at)));
        }
    }
}

/// Where an operand in memory lies.
pub(super) enum Place {
    At(Held),
    Element(Element),
}

/// What arrives somewhere of what the cited instruction made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Arrival {
    pub kept: Kept,
    /// How many low bytes are known there.
    pub known: usize,
}

impl Arrival {
    fn of(held: &Held) -> Option<Arrival> {
        let known = held.bytes;
        held.kept.map(|kept| Arrival { kept, known })
    }
}

/// Where what the cited instruction makes goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Goes {
    /// The function returns it.
    Returned(Arrival),
    /// It is stored at what a pointer that the function was given points to.
    Stored(Source, Arrival),
    /// It is this argument of a call of the function at the address.
    Handed(u64, u8, Arrival),
}

/// A function followed.
pub(super) struct Followed {
    pub before: BTreeMap<u64, State>,
    pub goes: Vec<Goes>,
    /// Whether every way was followed.
    pub whole: bool,
}

pub(super) struct Flow<'a> {
    pub image: &'a Image,
    pub evidence: &'a Evidence,
    /// The cited instruction.
    pub at: u64,
    /// The function whose return is what the cited instruction makes.
    pub made_by: Option<u64>,
}

impl Flow<'_> {
    pub fn instruction(&self, at: u64) -> Option<Instruction> {
        let segment = self.image.module().segment_at(at).ok()?;
        let from = usize::try_from(at - segment.vaddr).ok()?;
        let bytes = segment.data.get(from..).filter(|_| segment.executable)?;
        let bytes = &bytes[..bytes.len().min(15)];
        let i = Decoder::with_ip(64, bytes, at, DecoderOptions::NONE).decode();
        (!i.is_invalid()).then_some(i)
    }

    /// Whether `at` is in no code: an immediate that says so is an address.
    pub fn is_data(&self, at: u64) -> bool {
        let segment = self.image.module().segment_at(at);
        segment.is_ok_and(|segment| !segment.executable)
    }

    /// The bytes that the image has at `at`, with what a loader at address 0 puts there. A table may
    /// lie among the code.
    pub fn data(&self, at: u64, bytes: usize) -> Option<u64> {
        let over = at.saturating_sub(7)..at.saturating_add(bytes as u64);
        if let Some((word, to)) = self.evidence.relocated.range(over).next() {
            return to.filter(|_| *word == at && bytes == 8);
        }
        let segment = self.image.module().segment_at(at).ok()?;
        let from = usize::try_from(at - segment.vaddr).ok()?;
        let found = segment.data.get(from..from.checked_add(bytes)?)?;
        let whole = |all: u64, b: &u8| all << 8 | u64::from(*b);
        Some(found.iter().rev().fold(0, whole))
    }

    /// The end of the function at `start`: as the image says, or the next start that is known.
    pub fn end(&self, start: u64) -> u64 {
        let functions = &self.evidence.functions;
        if let Some((_, end)) = functions.iter().find(|(s, _)| *s == start) {
            return *end;
        }
        let exports = self.image.exports().keys().copied();
        let starts = functions.iter().map(|f| f.0).chain(exports);
        let next = starts.filter(|s| *s > start).min();
        next.unwrap_or(u64::MAX)
    }

    pub fn place(&self, i: &Instruction, state: &State) -> Place {
        if matches!(i.memory_segment(), Register::FS | Register::GS) {
            return Place::At(Held::UNKNOWN);
        }
        if i.is_ip_rel_memory_operand() {
            return Place::At(Kind::Image(i.ip_rel_memory_address()).into());
        }
        let part = |r: Register| match r {
            Register::None => Held::number(0),
            r => state.register(r),
        };
        let (base, index) = (part(i.memory_base()), part(i.memory_index()));
        let scale = u64::from(i.memory_index_scale());
        let base = base.plus(&Held::number(i.memory_displacement64()), 8);
        if let Some(n) = index.as_number() {
            return Place::At(base.plus(&Held::number(n.wrapping_mul(scale)), 8));
        }
        let table = |held: &Held| match (&held.kind, held.as_number()) {
            (Kind::Image(at), _) => Some(*at),
            (_, Some(at)) => self.is_data(at).then_some(at),
            _ => None,
        };
        let of = |table: u64, index: Held, scale: u64| {
            Place::Element(Element {
                table,
                scale,
                width: i.memory_size().size(),
                index: Some(Box::new(index)),
            })
        };
        match (table(&base), table(&index)) {
            (Some(at), _) => of(at, index, scale),
            (None, Some(at)) if scale == 1 => of(at, base, 1),
            _ => Place::At(base.plus(&index, 8)),
        }
    }

    /// What lies in memory where the instruction `i` reads it.
    pub fn read(&self, i: &Instruction, state: &State) -> Held {
        let width = i.memory_size().size();
        match self.place(i, state) {
            Place::At(at) => {
                let element = |table| Element {
                    table,
                    scale: 0,
                    width,
                    index: None,
                };
                let kind = match &at.kind {
                    Kind::Frame(from) => return state.load(*from, width),
                    Kind::Image(table) => Kind::Element(element(*table)),
                    Kind::Given(g) if g.kept == u64::MAX && g.shift == 0 => match g.source {
                        Source::Argument(n) if g.mask == u64::MAX => {
                            let held = Held::given(Source::Pointed(n, g.add as i64));
                            return held.cut(width.min(8));
                        }
                        _ => Kind::Unknown,
                    },
                    _ => Kind::Unknown,
                };
                let cited = at.cited && matches!(kind, Kind::Element(_));
                Held {
                    cited,
                    ..kind.into()
                }
            }
            Place::Element(element) => Kind::Element(element).into(),
        }
    }

    /// Operand `n` of `i`.
    pub fn operand(&self, i: &Instruction, n: u32, state: &State) -> Held {
        match i.op_kind(n) {
            OpKind::Register => state.register(i.op_register(n)),
            OpKind::Memory => self.read(i, state),
            OpKind::NearBranch16 | OpKind::NearBranch32 | OpKind::NearBranch64 => Held::UNKNOWN,
            _ => i.try_immediate(n).map_or(Held::UNKNOWN, Held::number),
        }
    }

    /// What `i` makes of its first operand, where it is known: and nothing where it is not.
    fn made(&self, i: &Instruction, state: &State) -> Held {
        use Mnemonic as M;
        let bytes = width(i, 0);
        let operand = |n: u32| self.operand(i, n, state).cut(bytes.min(width(i, n)));
        let itself = i.op_count() == 2
            && i.op0_kind() == OpKind::Register
            && i.op1_kind() == OpKind::Register
            && i.op0_register() == i.op1_register();
        let two = |f: fn(u64, u64) -> u64| {
            let kind = operand(0).with(&operand(1), f);
            Held::from(kind).cut(bytes)
        };
        let negative = |held: Held| held.with(&Held::number(0), |a, _| a.wrapping_neg());
        match i.mnemonic() {
            M::Mov => self.operand(i, 1, state),
            M::Movzx => self.operand(i, 1, state),
            M::Movsx | M::Movsxd => {
                let from = self.operand(i, 1, state);
                from.extended(width(i, 1)).cut(bytes)
            }
            M::Lea => match self.place(i, state) {
                Place::At(at) => at.cut(bytes),
                Place::Element(_) => Held::UNKNOWN,
            },
            M::Xor | M::Sub if itself => Held::number(0),
            M::Sbb if itself => Kind::Numbers(vec![0, low(bytes)]).into(),
            M::Xor => two(|a, b| a ^ b),
            M::Or => match operand(1).as_number() {
                Some(n) if n == low(bytes) => Held::number(n),
                _ => two(|a, b| a | b),
            },
            M::And => match operand(1).as_number() {
                Some(mask) => operand(0).and(mask),
                None => two(|a, b| a & b),
            },
            M::Shl | M::Sal => two(|a, b| a.checked_shl(b as u32 & 63).unwrap_or(0)),
            M::Shr => match operand(1).as_number() {
                Some(by) => operand(0).shifted(by as u32 & 63),
                None => Held::UNKNOWN,
            },
            M::Imul if i.op_count() == 2 => two(u64::wrapping_mul),
            M::Add => operand(0).plus(&operand(1), bytes),
            M::Sub => operand(0).plus(&negative(operand(1)).into(), bytes),
            M::Inc => operand(0).plus(&Held::number(1), bytes),
            M::Dec => operand(0).plus(&Held::number(u64::MAX), bytes),
            M::Neg => Held::from(negative(operand(0))).cut(bytes),
            M::Not => Held::from(operand(0).with(&Held::number(0), |a, _| !a)).cut(bytes),
            _ if is_set(i) => Kind::Numbers(vec![0, 1]).into(),
            m if is_cmov(m) => self.operand(i, 0, state).either(&self.operand(i, 1, state)),
            _ => Held::UNKNOWN,
        }
    }

    /// What holds after `i`.
    pub fn step(&self, i: &Instruction, state: &State, goes: &mut Vec<Goes>) -> State {
        use Mnemonic as M;
        let mut next = state.clone();
        let cited = i.ip() == self.at;
        let calls =
            i.flow_control() == FlowControl::Call || i.flow_control() == FlowControl::IndirectCall;
        if calls {
            self.hand(i, state, goes);
            next.flags = None;
            for register in ARGUMENTS {
                next.share(&state.registers[register]);
            }
            next.forget_shared();
            for register in SCRATCH {
                next.registers[register] = Held::UNKNOWN;
            }
            let made = self.made_by.is_some() && self.made_by == target(i);
            next.registers[RAX] = Held {
                cited: made,
                kept: made.then(|| Kept::whole(8)),
                ..Held::given(Source::Returned(i.ip()))
            };
            return next;
        }
        match i.mnemonic() {
            M::Push => {
                let mut held = self.operand(i, 0, state);
                held.cited |= cited;
                held.kept = held.kept.or(cited.then(|| Kept::whole(8)));
                next.share(&held);
                if let Kind::Frame(at) = state.registers[RSP].kind {
                    next.store(at - 8, 8, held);
                    next.registers[RSP] = Kind::Frame(at - 8).into();
                }
                return next;
            }
            M::Pop => {
                if let Kind::Frame(at) = state.registers[RSP].kind {
                    next.registers[RSP] = Kind::Frame(at + 8).into();
                    if i.op0_kind() == OpKind::Register {
                        let r = i.op0_register();
                        self.put(&mut next, r, state.load(at, 8));
                    }
                }
                return next;
            }
            M::Leave => {
                let base = &state.registers[5];
                if let Kind::Frame(at) = base.kind {
                    next.registers[5] = state.load(at, 8);
                    next.registers[RSP] = Kind::Frame(at + 8).into();
                }
                return next;
            }
            _ => {}
        }
        let compares = matches!(i.mnemonic(), M::Cmp | M::Test);
        // What the cited instruction makes of an address goes on with what is made of it.
        let mut made = self.made(i, state);
        let made_here = cited && !compares;
        made.cited |= made_here;
        if made_here {
            made.kept = Some(Kept::whole(width(i, 0)));
        }
        let mut info = InstructionInfoFactory::new();
        let facts = info.info(i);
        if i.rflags_modified() != 0 {
            next.flags = self.flags(i, state, &made);
        }
        let to = (i.op_count() > 0 && !compares).then(|| i.op0_kind());
        // A write of 32 bits is said to be one of the whole register.
        let first = (to == Some(OpKind::Register)).then(|| i.op0_register());
        for used in facts.used_registers() {
            let r = used.register();
            if !atlas_measure::reach::walk::writes(used.access()) || !r.is_gpr() {
                continue;
            }
            match first.filter(|first| first.full_register() == r.full_register()) {
                Some(first) => self.put(&mut next, first, made.clone()),
                None => {
                    let held = Held {
                        cited: made_here,
                        ..Held::UNKNOWN
                    };
                    self.put(&mut next, r, held);
                }
            }
        }
        let written = facts
            .used_memory()
            .iter()
            .any(|m| atlas_measure::reach::walk::writes(m.access()));
        if written {
            let bytes = i.memory_size().size();
            let Place::At(at) = self.place(i, state) else {
                return next;
            };
            match &at.kind {
                Kind::Frame(from) if to == Some(OpKind::Memory) && bytes <= 8 => {
                    next.store(*from, bytes, made.cut(bytes.max(1)));
                }
                Kind::Frame(from) => next.forget(*from, bytes.max(8)),
                kind => {
                    let arrival = made.kept.map(|_| made.cut(bytes.clamp(1, 8)));
                    let arrival = arrival.and_then(|held| Arrival::of(&held));
                    if let (Kind::Given(g), Some(arrival)) = (kind, arrival) {
                        if let Source::Argument(n) = g.source {
                            let known = bytes.min(8);
                            let to = Source::Pointed(n, g.add as i64);
                            goes.push(Goes::Stored(to, Arrival { known, ..arrival }));
                        }
                    }
                    next.share(&made);
                    if !matches!(kind, Kind::Given(_)) {
                        next.forget_shared();
                    }
                }
            }
        }
        next
    }

    fn put(&self, state: &mut State, r: Register, held: Held) {
        let n = r.full_register().number();
        let bytes = r.size();
        if let Some(flags) = &mut state.flags {
            // The instruction that compares may be the one that writes it.
            if flags.register == Some(n) && held != flags.a {
                flags.register = None;
            }
        }
        if let (Kind::Frame(_), false) = (&held.kind, n == RSP || n == 5) {
            state.share(&held);
        }
        let high = matches!(r, Register::AH | Register::BH | Register::CH | Register::DH);
        let there = &state.registers[n];
        // What a write of fewer bytes leaves above them.
        let zeros = there.bytes == 8 && there.as_number().is_some_and(|n| n & !low(bytes) == 0);
        state.registers[n] = match bytes {
            _ if high => Held {
                cited: held.cited,
                ..Held::UNKNOWN
            },
            4 | 8 => held.cut(bytes),
            _ if zeros => held.cut(bytes),
            _ => Held {
                bytes,
                ..held.cut(bytes)
            },
        };
    }

    fn flags(&self, i: &Instruction, state: &State, made: &Held) -> Option<Flags> {
        use Mnemonic as M;
        let bytes = width(i, 0);
        let register = (i.op0_kind() == OpKind::Register && i.op0_register().is_gpr())
            .then(|| i.op0_register().full_register().number());
        let (a, b) = match i.mnemonic() {
            M::Cmp => (self.operand(i, 0, state), self.operand(i, 1, state)),
            M::Test if i.op0_kind() == OpKind::Register && i.op0_register() == i.op1_register() => {
                (self.operand(i, 0, state), Held::number(0))
            }
            M::Add | M::Sub | M::Inc | M::Dec | M::And | M::Or | M::Xor => {
                (made.cut(bytes), Held::number(0))
            }
            _ => return None,
        };
        Some(Flags {
            a,
            b: b.cut(bytes.min(b.bytes)),
            bytes,
            register,
        })
    }

    /// The arguments of the call or the jump `i` that the cited instruction may have made.
    fn hand(&self, i: &Instruction, state: &State, goes: &mut Vec<Goes>) {
        let Some(to) = target(i) else {
            return;
        };
        for (place, register) in (0u8..).zip(ARGUMENTS) {
            if let Some(arrival) = Arrival::of(&state.registers[register]) {
                goes.push(Goes::Handed(to, place, arrival));
            }
        }
    }

    /// Where `i` goes on in the function from `start` to `end`, and what holds there.
    fn ways(
        &self,
        i: &Instruction,
        next: State,
        (start, end): (u64, u64),
        goes: &mut Vec<Goes>,
        whole: &mut bool,
    ) -> Vec<(u64, State)> {
        let inside = |to: u64| start <= to && to < end;
        let leave = |next: &State, goes: &mut Vec<Goes>| {
            self.hand(i, next, goes);
            if self.made_by.is_some() && self.made_by == target(i) {
                let (kept, known) = (Kept::whole(8), 8);
                goes.push(Goes::Returned(Arrival { kept, known }));
            }
        };
        match i.flow_control() {
            FlowControl::Return => {
                goes.extend(Arrival::of(&next.registers[RAX]).map(Goes::Returned));
                Vec::new()
            }
            FlowControl::UnconditionalBranch => {
                let to = i.near_branch_target();
                if inside(to) {
                    return vec![(to, next)];
                }
                leave(&next, goes);
                Vec::new()
            }
            FlowControl::ConditionalBranch => {
                let to = i.near_branch_target();
                let on = i.next_ip();
                let mut out = vec![(on, bounded(&next, i, false, to))];
                if inside(to) {
                    out.push((to, bounded(&next, i, true, on)));
                } else {
                    leave(&next, goes);
                }
                out
            }
            FlowControl::IndirectBranch => {
                let jumps = self.evidence.tables.jumps(start, &BTreeSet::new());
                let table = jumps.iter().find(|(at, _)| *at == i.ip());
                let Some((_, Some(table))) = table else {
                    *whole = false;
                    return Vec::new();
                };
                let to: BTreeSet<u64> = table.targets.iter().copied().collect();
                to.into_iter()
                    .filter(|to| inside(*to))
                    .map(|to| (to, next.clone()))
                    .collect()
            }
            FlowControl::Next | FlowControl::Call | FlowControl::IndirectCall => {
                match inside(i.next_ip()) {
                    true => vec![(i.next_ip(), next)],
                    false => Vec::new(),
                }
            }
            _ => Vec::new(),
        }
    }

    /// The function at `start` followed from `entry`.
    pub fn follow(&self, start: u64, entry: State) -> Followed {
        let extent = (start, self.end(start));
        let mut before = BTreeMap::from([(start, entry)]);
        let mut open = BTreeSet::from([start]);
        let mut goes = Vec::new();
        let mut whole = true;
        for _ in 0..MOST {
            let Some(at) = open.pop_first() else {
                return Followed {
                    before,
                    goes,
                    whole,
                };
            };
            let Some(i) = self.instruction(at) else {
                whole = false;
                continue;
            };
            let next = self.step(&i, &before[&at], &mut goes);
            for (to, state) in self.ways(&i, next, extent, &mut goes, &mut whole) {
                let changed = match before.get_mut(&to) {
                    Some(there) => there.join(&state),
                    None => {
                        before.insert(to, state);
                        true
                    }
                };
                if changed {
                    open.insert(to);
                }
            }
        }
        Followed {
            before,
            goes,
            whole: false,
        }
    }

    /// The entries of `rows`, which the cited load `i` reads behind the bound `most`, that are what
    /// every other number gets: where the way past the bound meets the one of the load, it holds
    /// the same number or the same address. `None` where that is not known: the ways are not seen to
    /// meet, or it is no integer register.
    pub fn defaults(
        &self,
        i: &Instruction,
        before: &BTreeMap<u64, State>,
        most: &Most,
        rows: &[u64],
    ) -> Option<Vec<u64>> {
        let straight = |mut at: u64, mut state: State| {
            let mut out = Vec::new();
            let mut ended = false;
            for _ in 0..STRAIGHT {
                let Some(i) = self.instruction(at) else {
                    break;
                };
                out.push((at, state.clone()));
                at = match i.flow_control() {
                    FlowControl::Next | FlowControl::Call | FlowControl::IndirectCall => {
                        state = self.step(&i, &state, &mut Vec::new());
                        i.next_ip()
                    }
                    FlowControl::UnconditionalBranch => i.near_branch_target(),
                    flow => {
                        ended = flow == FlowControl::Return;
                        break;
                    }
                };
            }
            (out, ended)
        };
        let after = |at: u64| {
            let i = self.instruction(at)?;
            Some(self.step(&i, before.get(&at)?, &mut Vec::new()))
        };
        let (past, past_ended) = straight(most.other, after(most.jump?)?);
        let (ours, ours_ended) = straight(i.next_ip(), after(i.ip())?);
        let meet = past.iter().find_map(|(at, a)| {
            let (_, b) = ours.iter().find(|(other, _)| other == at)?;
            Some((a, b))
        });
        let ends = || match (past.last(), ours.last()) {
            (Some((_, a)), Some((_, b))) if past_ended && ours_ended => Some((a, b)),
            _ => None,
        };
        let (past, ours) = meet.or_else(ends)?;
        // What a register that is not followed holds there is not known.
        if i.op0_kind() != OpKind::Register || !i.op0_register().is_gpr() {
            return None;
        }
        let mut out = Vec::new();
        for (held, other) in ours.registers.iter().zip(&past.registers) {
            let loaded = held.kept.is_some() || held.cited;
            match (&other.kind, held.kept) {
                (Kind::Image(to), Some(kept)) if kept.bytes == 8 => {
                    out.extend((0..).zip(rows).filter(|(_, n)| *n == to).map(|(n, _)| n));
                }
                (Kind::Image(_), _) if loaded => return None,
                (Kind::Numbers(all), Some(kept)) => {
                    let same = |n: &u64| all.iter().any(|m| kept.of(*n) == m & low(held.bytes));
                    out.extend((0..).zip(rows).filter(|(_, n)| same(n)).map(|(n, _)| n));
                }
                // No constant: every number behind the bound has an entry of its own.
                _ => {}
            }
        }
        Some(out)
    }

    /// The elements that the code compares from the cited instruction on, a loop turn by turn:
    /// each with the other side of the compare. What is not decided goes both ways.
    pub fn searched(&self, start: u64, state: &State) -> Vec<(Element, Held, usize)> {
        let extent = (start, self.end(start));
        let mut open = vec![(self.at, state.clone())];
        let mut split: BTreeMap<u64, usize> = BTreeMap::new();
        let mut out = Vec::new();
        let mut left = MOST;
        while let Some((mut at, mut state)) = open.pop() {
            while left > 0 {
                left -= 1;
                let Some(i) = self.instruction(at) else {
                    break;
                };
                let next = self.step(&i, &state, &mut Vec::new());
                let mut ways = self.ways(&i, next, extent, &mut Vec::new(), &mut true);
                let flags = match i.flow_control() {
                    FlowControl::ConditionalBranch => state.flags.clone(),
                    _ => None,
                };
                let code = i.condition_code();
                let same = match code {
                    ConditionCode::e => Some(true),
                    ConditionCode::ne => Some(false),
                    _ => None,
                };
                let mut taken = None;
                if let (Some(f), Some(jumps_if_same)) = (flags, same) {
                    let element = |held: &Held| match &held.kind {
                        Kind::Element(e) if held.cited && e.index.is_none() => Some(e.clone()),
                        _ => None,
                    };
                    let found = match (element(&f.a), element(&f.b)) {
                        (Some(e), None) => Some((e, f.b.clone())),
                        (None, Some(e)) => Some((e, f.a.clone())),
                        _ => None,
                    };
                    if let Some((element, other)) = found {
                        out.push((element, other, f.bytes));
                        // The next row is read where this one is not the one.
                        taken = Some(!jumps_if_same);
                    } else if let (Some(a), Some(b)) = (f.a.as_number(), f.b.as_number()) {
                        let mask = low(f.bytes);
                        taken = Some((a & mask == b & mask) == jumps_if_same);
                    }
                }
                if let Some(taken) = taken {
                    let to = match taken {
                        true => i.near_branch_target(),
                        false => i.next_ip(),
                    };
                    ways.retain(|(way, _)| *way == to);
                } else if ways.len() > 1 {
                    let times = split.entry(at).or_default();
                    *times += 1;
                    if *times > 4 {
                        break;
                    }
                }
                let Some((to, held)) = ways.pop() else {
                    break;
                };
                open.extend(ways);
                (at, state) = (to, held);
            }
        }
        out
    }
}

/// `state` where the conditional jump `i` is `taken` or not; `other` is where it goes else.
fn bounded(state: &State, i: &Instruction, taken: bool, other: u64) -> State {
    let mut out = state.clone();
    let Some(flags) = &state.flags else {
        return out;
    };
    let (Some(register), Some(n)) = (flags.register, flags.b.as_number()) else {
        return out;
    };
    let most = match (i.condition_code(), taken) {
        (ConditionCode::a, false) | (ConditionCode::be, true) => Some(n),
        (ConditionCode::ae, false) | (ConditionCode::b, true) => n.checked_sub(1),
        _ => None,
    };
    if let Some(number) = most {
        out.registers[register].most = Some(Most {
            number,
            other,
            bytes: Some(flags.bytes),
            jump: Some(i.ip()),
        });
    }
    out
}

/// Where the call or the jump `i` goes, where it says so itself: a function may lie at address 0.
pub(super) fn target(i: &Instruction) -> Option<u64> {
    let near = matches!(
        i.op0_kind(),
        OpKind::NearBranch16 | OpKind::NearBranch32 | OpKind::NearBranch64
    );
    near.then(|| i.near_branch_target())
}

/// The bytes of operand `n`.
pub(super) fn width(i: &Instruction, n: u32) -> usize {
    if n >= i.op_count() {
        return 8;
    }
    match i.op_kind(n) {
        OpKind::Register => i.op_register(n).size().min(8),
        OpKind::Memory if i.mnemonic() != Mnemonic::Lea => i.memory_size().size().clamp(1, 8),
        _ if n > 0 => width(i, 0),
        _ => 8,
    }
}

/// Whether `i` makes 0 or 1 of a condition.
pub(super) fn is_set(i: &Instruction) -> bool {
    let conditional = i.condition_code() != ConditionCode::None;
    conditional && i.flow_control() == FlowControl::Next && !is_cmov(i.mnemonic())
}
