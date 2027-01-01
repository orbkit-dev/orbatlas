// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The reading of one function: what each register, frame slot and vector holds before each
//! instruction, whatever way led there, and from that what the function reaches through its
//! arguments; and the functions it hands them to, read the same way for the constants they are
//! given.
//!
//! Every value is what all the ways to an instruction agree on, so an access is written only
//! where its offset holds on each.
//!
//! That nothing was lost of an argument is shown, not presumed. A value names every argument it
//! may be made from, whatever made it ([`Value::from`]), in the registers and in the frame slots
//! the function alone writes, and nowhere else: where one goes to any other place, or an
//! instruction with no rule here takes it, that is said ([`Summary::lost`], [`Summary::given`]).
//!
//! A question about more than arguments is asked on top of the same reading ([`Reader::known`]):
//! what holds before each instruction, where it writes, what it lets go of and where it goes on
//! are read here alone.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use atlas_format::reach::{By, Direction, ARGUMENTS, COPIES};
use iced_x86::{
    ConditionCode, Decoder, DecoderOptions, EncodingKind, FlowControl, Instruction,
    InstructionInfo, InstructionInfoFactory, Mnemonic, OpAccess, OpKind, Register, UsedMemory,
};

use super::copy::{joined, moves, Move, Piece, FIELD};
use super::value::{Base, From, Steps, Value, FRAME};
use super::Code;

mod lengths;
mod own;

pub use lengths::Length;
pub use own::{GivenOut, OwnRead, OwnReads};

/// The most constant arguments one function is read for; past them it is read once more for any.
pub const MAX_VARIANTS: usize = 64;

/// The most bytes a repeated string instruction of a constant count is taken for.
const MAX_REPEAT: u64 = 1 << 24;

/// What each argument register is given at a call that a constant decides: `None` is anything.
pub type Constants = [Option<i64>; ARGUMENTS as usize];

/// The bytes of the largest vector register: all of any one.
const WHOLE: u32 = 64;

const RAX: usize = 0;
const RCX: usize = 1;
const RDX: usize = 2;
const RBX: usize = 3;
const RSP: usize = 4;
const RBP: usize = 5;

/// The registers a function may find something of its caller's in: the arguments', then rax, r10
/// and r11, in which no convention passes one. A part of a function split from it does.
const INPUTS: [usize; 9] = [7, 6, 2, 1, 8, 9, RAX, 10, 11];

/// The registers a callee keeps, but the stack's own.
const KEPT: [usize; 6] = [RBX, RBP, 12, 13, 14, 15];

pub type Inputs = [Value; INPUTS.len()];

/// The registers a call leaves nothing known of.
pub const VOLATILE: [usize; 9] = [0, 1, 2, 6, 7, 8, 9, 10, 11];

/// The calls on the way to an instruction.
pub type Chain = Vec<u64>;

/// An access, without the way to it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    pub argument: u8,
    pub offset: i64,
    pub width: u64,
    pub direction: Direction,
    pub at: u64,
    pub function: u64,
    pub steps: Steps,
}

/// The pointer in a parameter register at a call of an import, without the way to it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Given {
    pub argument: u8,
    pub offset: i64,
    pub nid: String,
    pub library: Option<String>,
    pub parameter: u8,
    pub at: u64,
    pub function: u64,
    pub steps: Steps,
}

/// A copy of one object that an argument is, or is made, without the way to it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Copied {
    pub argument: u8,
    pub offset: i64,
    pub bytes: u64,
    pub direction: Direction,
    pub by: By,
    pub at: Vec<u64>,
    pub function: u64,
}

/// What a function reaches through its arguments, itself and in what it calls.
#[derive(Debug, Clone, Default)]
pub struct Summary {
    /// Each access with the shortest way to it (the lowest addresses among equal ones), and the
    /// byte it repeats where every way to it stores the same.
    pub accesses: BTreeMap<Place, (Chain, Option<u8>)>,
    pub given: BTreeMap<Given, Chain>,
    pub copies: BTreeMap<Copied, Chain>,
    /// The constant numbers handed on together with an argument ([`lengths`]).
    pub lengths: BTreeMap<Length, Chain>,
    /// For each input, the arguments first, what of it was not followed (atlas-format's
    /// `reach::LOST`).
    pub lost: [BTreeSet<&'static str>; INPUTS.len()],
    /// What the two registers of a returned value may be made from.
    returned: [From; 2],
    /// What each register no callee need keep ([`VOLATILE`]) may hold of the inputs at a return.
    leaves: [From; 16],
    /// The bytes read above the return address, from and to, counted from the stack pointer at the
    /// entry: its caller's. To [`i64::MAX`]: from an address taken there on.
    stack: BTreeSet<(i64, i64)>,
    /// It ends in code not read, which finds the arguments its caller passed it on the stack.
    onward: bool,
    /// The inputs past the arguments it keeps as they were where the reading ends: nothing of a
    /// caller's by any convention, but of the function's it is a part of.
    left: From,
}

fn shorter(chain: &Chain, than: &Chain) -> bool {
    (chain.len(), chain) < (than.len(), than)
}

fn bits(from: From) -> impl Iterator<Item = u8> {
    (0..INPUTS.len() as u8).filter(move |a| from & (1 << a) != 0)
}

impl Summary {
    fn lose(&mut self, from: From, why: &'static str) {
        for a in bits(from) {
            self.lost[usize::from(a)].insert(why);
        }
    }

    fn access(&mut self, place: Place, chain: Chain, fill: Option<u8>) {
        match self.accesses.entry(place) {
            std::collections::btree_map::Entry::Vacant(e) => {
                e.insert((chain, fill));
            }
            std::collections::btree_map::Entry::Occupied(mut e) => {
                let (there, byte) = e.get_mut();
                if *byte != fill {
                    *byte = None;
                }
                if shorter(&chain, there) {
                    *there = chain;
                }
            }
        }
    }

    fn give(&mut self, given: Given, chain: Chain) {
        let there = self.given.entry(given).or_insert_with(|| chain.clone());
        if shorter(&chain, there) {
            *there = chain;
        }
    }

    fn copy(&mut self, copied: Copied, chain: Chain) {
        let there = self.copies.entry(copied).or_insert_with(|| chain.clone());
        if shorter(&chain, there) {
            *there = chain;
        }
    }

    /// The inputs anything at all is done through.
    fn used(&self) -> From {
        let accesses = self.accesses.keys().map(|p| p.argument);
        let given = self.given.keys().map(|g| g.argument);
        let lost = bits(From::MAX).filter(|a| !self.lost[usize::from(*a)].is_empty());
        accesses.chain(given).chain(lost).fold(0, |m, a| m | 1 << a)
    }

    /// The inputs something is reached through. One only handed on, stored or given to code not read
    /// is none of them: that is said of every register an argument may be passed in.
    fn reached(&self) -> From {
        self.accesses.keys().fold(0, |m, p| m | 1 << p.argument)
    }

    /// The argument `value` points to, with the offset and the steps; or that it was not followed.
    fn pointer(&mut self, value: Value) -> Option<(u8, i64, Steps)> {
        let Value::Known {
            base: Base::Argument(argument),
            offset,
            steps,
            from,
        } = value
        else {
            self.lose(value.from(), "unknown-pointer");
            return None;
        };
        self.lose(from, "unknown-pointer");
        Some((argument, offset, steps))
    }

    /// What `callee` does through what it finds in its registers at the call at `at`.
    fn take(&mut self, callee: &Summary, inputs: &Inputs, at: u64) {
        let used = callee.used();
        let way = |chain: &Chain| std::iter::once(at).chain(chain.iter().copied()).collect();
        for (n, value) in (0u8..).zip(inputs) {
            if used & (1 << n) == 0 {
                continue;
            }
            let Some((argument, offset, steps)) = self.pointer(*value) else {
                continue;
            };
            self.lost[usize::from(argument)].extend(&callee.lost[usize::from(n)]);
            for (p, (chain, fill)) in &callee.accesses {
                if p.argument != n {
                    continue;
                }
                let steps = steps.plus(p.steps);
                if steps.is_any() {
                    self.lose(1 << argument, "unknown-index");
                    continue;
                }
                let place = Place {
                    argument,
                    offset: offset.wrapping_add(p.offset),
                    steps,
                    ..p.clone()
                };
                self.access(place, way(chain), *fill);
            }
            for (g, chain) in &callee.given {
                if g.argument != n {
                    continue;
                }
                let steps = steps.plus(g.steps);
                if steps.is_any() {
                    self.lose(1 << argument, "unknown-index");
                    continue;
                }
                let given = Given {
                    argument,
                    offset: offset.wrapping_add(g.offset),
                    steps,
                    ..g.clone()
                };
                self.give(given, way(chain));
            }
            // An element's, whichever it is, is no copy of the argument.
            for (c, chain) in &callee.copies {
                if c.argument == n && steps.is_exact() {
                    let copied = Copied {
                        argument,
                        offset: offset.wrapping_add(c.offset),
                        ..c.clone()
                    };
                    self.copy(copied, way(chain));
                }
            }
        }
    }

    /// What `callee` finds on the stack, called or jumped to in `state`: a slot it reads is not
    /// followed into it.
    fn take_stack(&mut self, callee: &Summary, state: &State, call: bool) {
        if callee.onward {
            self.lose(state.words(call), "stack");
        }
        let Some((aligned, at)) = slot_key(state.registers[RSP]) else {
            if !callee.stack.is_empty() {
                self.lose(state.slots_from(), "stack");
                self.stack.insert((ABOVE, i64::MAX));
            }
            return;
        };
        let entry = at - if call { ABOVE } else { 0 };
        for &(from, to) in &callee.stack {
            let start = entry.saturating_add(from);
            let end = if to == i64::MAX {
                to
            } else {
                entry.saturating_add(to)
            };
            let (least, most) = (
                state.bounds((aligned, start)).0,
                state.bounds((aligned, end)).1,
            );
            for (key, slot) in &state.slots {
                let (low, high) = state.bounds(*key);
                // What is passed whole is written for the call.
                let passed = to != i64::MAX || slot.fresh;
                if passed && low < most && least < high.saturating_add(slot.width) {
                    self.lose(slot.value.from(), "stack");
                }
            }
            if most > ABOVE && (to != i64::MAX || least >= ABOVE) {
                self.stack.insert((least.max(ABOVE), most));
            }
        }
    }
}

/// The first byte above the return address, counted from the stack pointer at the entry.
const ABOVE: i64 = 8;

/// Two numbers compared: `test` or `cmp`, and the bytes compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Compared {
    test: bool,
    a: u64,
    b: u64,
    width: u32,
}

/// The place of a frame slot: whether it is counted from the aligned stack pointer, and where.
type SlotKey = (bool, i64);

/// A frame slot the function alone writes, or what is left of one written in part: what it holds.
/// Bytes that are in none hold nothing made from an argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Slot {
    value: Value,
    width: i64,
    /// Written since the last call, so it may be an argument of the next.
    fresh: bool,
}

/// Whether `value` is what the function found in a register that passes no argument.
fn is_leftover(value: Value) -> bool {
    matches!(value, Value::Known { base: Base::Argument(a), offset: 0, steps, .. }
        if a >= ARGUMENTS && steps.is_exact())
}

/// What is known before an instruction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct State {
    registers: [Value; 16],
    slots: BTreeMap<SlotKey, Slot>,
    /// Each vector's low bytes that all are one value: the byte, and how many.
    vectors: [Option<(u8, u32)>; 16],
    compared: Option<Compared>,
    /// The least and the greatest the aligned stack pointer is from the one at the entry.
    aligned: Option<(i64, i64)>,
    /// What slots held whose place is no longer known.
    dropped: From,
    /// What each register may still hold of what the calls since its last write were given: a callee
    /// need not keep it, and may leave it.
    left_by_calls: [From; 16],
    /// How many low bytes of each register were written since, all else as the calls left it.
    written_low: [usize; 16],
    /// The return address was written, so a return jumps to another place.
    returns_elsewhere: bool,
}

impl State {
    fn entry(constants: &Constants) -> State {
        let mut registers = [Value::UNKNOWN; 16];
        for (n, register) in INPUTS.into_iter().enumerate() {
            registers[register] = match constants.get(n).copied().flatten() {
                Some(c) => Value::number(c),
                None => Value::exact(Base::Argument(n as u8), 0),
            };
        }
        registers[RSP] = Value::exact(Base::Frame, 0);
        State {
            registers,
            slots: BTreeMap::new(),
            vectors: [None; 16],
            compared: None,
            aligned: None,
            dropped: 0,
            left_by_calls: [0; 16],
            written_low: [0; 16],
            returns_elsewhere: false,
        }
    }

    /// `self` and what another way brings: whether anything changed.
    fn join(&mut self, other: &State) -> bool {
        let before = self.clone();
        for (a, b) in self.registers.iter_mut().zip(other.registers) {
            *a = a.either(b);
        }
        for (a, b) in self.vectors.iter_mut().zip(other.vectors) {
            *a = match (*a, b) {
                (Some((x, n)), Some((y, m))) if x == y => Some((x, n.min(m))),
                _ => None,
            };
        }
        if self.compared != other.compared {
            self.compared = None;
        }
        if self.aligned != other.aligned {
            self.unalign();
        }
        self.dropped |= other.dropped;
        for (a, b) in self.left_by_calls.iter_mut().zip(other.left_by_calls) {
            *a |= b;
        }
        for (a, b) in self.written_low.iter_mut().zip(other.written_low) {
            *a = (*a).min(b);
        }
        self.returns_elsewhere |= other.returns_elsewhere;
        let keys: BTreeSet<SlotKey> = self
            .slots
            .keys()
            .chain(other.slots.keys())
            .copied()
            .collect();
        for key in keys {
            let there = |s: &State| s.slots.get(&key).copied();
            let slot = match (there(self), there(other)) {
                (Some(a), Some(b)) if a.width == b.width => Slot {
                    value: a.value.either(b.value),
                    fresh: a.fresh | b.fresh,
                    ..a
                },
                (Some(a), Some(b)) => Slot {
                    value: Value::Unknown {
                        from: a.value.from() | b.value.from(),
                    },
                    width: a.width.max(b.width),
                    fresh: a.fresh | b.fresh,
                },
                // Missing on one way, it may hold what the other put there.
                (Some(a), None) | (None, Some(a)) => Slot {
                    value: a.value.forgotten(),
                    ..a
                },
                (None, None) => continue,
            };
            if key.0 && self.aligned.is_none() {
                self.dropped |= slot.value.from();
            } else {
                self.put(key, slot);
            }
        }
        *self != before
    }

    /// Two alignments, or another: what is counted from the aligned stack pointer is nothing known.
    fn unalign(&mut self) {
        self.aligned = None;
        for r in &mut self.registers {
            if matches!(
                r,
                Value::Known {
                    base: Base::Aligned,
                    ..
                }
            ) {
                *r = r.forgotten();
            }
        }
        let aligned = |(key, _): &(&SlotKey, &Slot)| key.0;
        for (_, slot) in self.slots.iter().filter(aligned) {
            self.dropped |= slot.value.from();
        }
        self.slots.retain(|(aligned, _), _| !aligned);
    }

    fn put(&mut self, key: SlotKey, slot: Slot) {
        if slot.value == Value::UNKNOWN {
            self.slots.remove(&key);
        } else {
            self.slots.insert(key, slot);
        }
    }

    /// The least and the greatest `key` is from the stack pointer at the entry.
    fn bounds(&self, key: SlotKey) -> (i64, i64) {
        match (key.0, self.aligned) {
            (false, _) => (key.1, key.1),
            (true, Some((least, most))) => {
                (least.saturating_add(key.1), most.saturating_add(key.1))
            }
            (true, None) => (i64::MIN, i64::MAX),
        }
    }

    /// A write of `width` bytes at `to` (`None`: of any number), `surely` or perhaps. Of a slot it
    /// covers only what is beside it is left; one it may cover may hold what it held.
    fn overwrite(&mut self, to: Value, width: Option<u64>, surely: bool) {
        if to.from() & FRAME == 0 {
            return;
        }
        let place = slot_key(to);
        self.returns_elsewhere |= self.may_write_return_address(to, width);
        for (key, slot) in std::mem::take(&mut self.slots) {
            let Some((aligned, offset)) = place else {
                self.leave(key, slot.forgotten());
                continue;
            };
            let end = width.map_or(i64::MAX, |w| offset.saturating_add_unsigned(w));
            if key.0 != aligned || width.is_none() || !surely {
                let (least, most) = self.bounds((aligned, offset));
                let most = most.saturating_add(end.saturating_sub(offset));
                let (from, to) = self.bounds(key);
                let apart = most <= from || to.saturating_add(slot.width) <= least;
                self.leave(key, if apart { slot } else { slot.forgotten() });
                continue;
            }
            let after = key.1 + slot.width;
            if after <= offset || end <= key.1 {
                self.leave(key, slot);
                continue;
            }
            for (from, to) in [(key.1, offset), (end, after)] {
                if from < to {
                    let beside = Slot {
                        width: to - from,
                        ..slot.forgotten()
                    };
                    self.leave((aligned, from), beside);
                }
            }
        }
    }

    /// Whether a write of `width` bytes at the frame address `to` may cover the return address. One of
    /// a width or at a place not known stays in the object it starts in.
    fn may_write_return_address(&self, to: Value, width: Option<u64>) -> bool {
        match (slot_key(to), to) {
            (Some(key), _) => {
                let (least, most) = self.bounds(key);
                let end = width.map_or(i64::MAX, |w| most.saturating_add_unsigned(w));
                least < ABOVE && end > 0 && (width.is_some() || most >= 0)
            }
            (
                None,
                Value::Known {
                    base: Base::Frame,
                    offset,
                    ..
                },
            ) => (0..ABOVE).contains(&offset),
            _ => false,
        }
    }

    /// `slot` at `key`, beside what is there of another.
    fn leave(&mut self, key: SlotKey, slot: Slot) {
        let both = match self.slots.get(&key) {
            Some(there) => Slot {
                value: Value::Unknown {
                    from: there.value.from() | slot.value.from(),
                },
                width: there.width.max(slot.width),
                fresh: there.fresh | slot.fresh,
            },
            None => slot,
        };
        self.put(key, both);
    }

    /// What `width` bytes at `address` (`None`: any number) hold: a slot, whole, or what those they
    /// may be of are made from.
    fn load(&self, address: Value, width: Option<u64>) -> Value {
        if address.from() & FRAME == 0 {
            return Value::UNKNOWN;
        }
        let Some((aligned, offset)) = slot_key(address) else {
            return Value::Unknown {
                from: self.slots_from(),
            };
        };
        let whole = self.slots.get(&(aligned, offset));
        if let Some(slot) = whole.filter(|s| width == u64::try_from(s.width).ok()) {
            if matches!(slot.value, Value::Known { .. }) {
                return slot.value;
            }
        }
        let (least, most) = self.bounds((aligned, offset));
        let end = width.map_or(i64::MAX, |w| most.saturating_add_unsigned(w));
        let from = self.slots.iter().filter(|(key, slot)| {
            let (from, to) = self.bounds(**key);
            if key.0 == aligned {
                let end = width.map_or(i64::MAX, |w| offset.saturating_add_unsigned(w));
                key.1 < end && offset < key.1 + slot.width
            } else {
                from < end && least < to.saturating_add(slot.width)
            }
        });
        Value::Unknown {
            from: from.fold(0, |m, (_, slot)| m | slot.value.from()),
        }
    }

    /// What a call leaves: nothing below the stack pointer, and nothing it was passed.
    fn below_the_stack(&mut self) {
        let top = slot_key(self.registers[RSP]);
        for (key, slot) in std::mem::take(&mut self.slots) {
            let slot = Slot {
                fresh: false,
                ..slot
            };
            let Some(top) = top else {
                self.put(key, slot.forgotten());
                continue;
            };
            let (least, most) = self.bounds(top);
            let (from, to) = self.bounds(key);
            if (key.0 == top.0 && key.1 >= top.1) || from >= most {
                self.put(key, slot);
            } else if to.saturating_add(slot.width) > least {
                self.put(key, slot.forgotten());
            }
        }
    }

    /// Everything the slots are made from.
    fn slots_from(&self) -> From {
        self.slots.values().fold(0, |m, s| m | s.value.from())
    }

    /// What the slots written since the last call are made from, at or above the stack pointer: an
    /// argument past the sixth is one of them, at a call or a jump out of the function.
    pub fn words(&self, call: bool) -> From {
        let from = slot_key(self.registers[RSP]).map(|(aligned, at)| {
            let first = (aligned, at + if call { 0 } else { ABOVE });
            self.bounds(first).0
        });
        self.slots
            .iter()
            .filter(|(key, s)| {
                let end = self.bounds(**key).1.saturating_add(s.width);
                s.fresh && !is_leftover(s.value) && from.is_none_or(|from| end > from)
            })
            .fold(0, |m, (_, s)| m | s.value.from())
    }

    /// Everything any register or slot is made from.
    fn alive(&self) -> From {
        let registers = self.registers.iter().copied();
        let all = registers.chain(self.slots.values().map(|s| s.value));
        all.filter(|v| !is_leftover(*v))
            .fold(0, |m, v| m | v.from())
    }

    /// The inputs past the arguments that are somewhere as they were.
    fn leftover(&self) -> From {
        let registers = self.registers.iter().copied();
        let all = registers.chain(self.slots.values().map(|s| s.value));
        all.filter(|v| is_leftover(*v)).fold(0, |m, v| m | v.from())
    }

    /// What is in each register a function called here may find something in: at `n` what is
    /// [`Base::Argument`]`(n)` there.
    pub fn inputs(&self) -> Inputs {
        INPUTS.map(|r| self.registers[r])
    }

    /// The address a memory operand names: `None` in another segment (a thread's).
    fn address(
        &self,
        segment: Register,
        base: Register,
        index: Register,
        rest: (u32, u64),
    ) -> Option<Value> {
        if is_a_threads(segment) {
            return None;
        }
        let part = |r: Register| match r {
            Register::None => Value::number(0),
            r if r.is_gpr64() => self.registers[r.number()],
            r if r.is_gpr() => self.registers[r.full_register().number()].forgotten(),
            _ => Value::UNKNOWN,
        };
        let (scale, displacement) = rest;
        let scale = i64::from(scale);
        // One register twice is one value: `x + 2 * x` is a multiple of 3, whatever `x` is.
        let sum = if base == index {
            part(index).times(scale + 1)
        } else {
            part(base).plus(part(index).times(scale))
        };
        Some(sum.plus(Value::number(displacement as i64)))
    }

    /// What the general register `n` holds.
    pub fn register(&self, n: usize) -> Value {
        self.registers[n]
    }

    /// Whether the stack pointer is one the function aligned, by one bound: what
    /// [`Base::Aligned`] counts from.
    pub fn is_aligned(&self) -> bool {
        self.aligned.is_some()
    }

    /// Whether the return address was written, so that a return goes to another place.
    pub fn returns_elsewhere(&self) -> bool {
        self.returns_elsewhere
    }

    /// What an earlier call may have left of what it was given in the general register `n`, no
    /// instruction having written it since.
    pub fn left_by_calls(&self, n: usize) -> From {
        self.left_by_calls[n]
    }

    /// Whether `width` bytes from `to` on (`None`: any number) may cover the byte `at`, an offset
    /// from the frame's or an argument's base. An address made of that base in a way not followed
    /// may; one made of anything else is taken for another object's.
    pub fn may_cover(&self, to: Value, width: Option<u64>, at: (Base, i64)) -> bool {
        let of = Value::exact(at.0, 0).from();
        let (base, offset) = match to {
            Value::Known {
                base,
                offset,
                steps,
                ..
            } if steps.is_exact() => (base, offset),
            _ => return to.from() & of != 0,
        };
        let end = |from: i64| width.map_or(i64::MAX, |w| from.saturating_add_unsigned(w));
        if base == at.0 {
            return offset <= at.1 && at.1 < end(offset);
        }
        match (slot_key(to), slot_key(Value::exact(at.0, at.1))) {
            (Some(to), Some(at)) => {
                let ((least, most), (from, until)) = (self.bounds(to), self.bounds(at));
                least <= until && from < end(most)
            }
            _ => false,
        }
    }

    /// Each address `i` writes at, with the bytes (`None`: any number) and whether it surely does;
    /// none in a thread's segment.
    pub fn writes(
        &self,
        i: &Instruction,
        facts: &InstructionInfo,
    ) -> Vec<(Value, Option<u64>, bool)> {
        let memory = facts.used_memory().iter();
        let written = memory.filter(|m| writes(m.access()) && i.mnemonic() != Mnemonic::Lea);
        written
            .filter_map(|m| {
                let width = match repeat(i, self, element(i, m)) {
                    Repeat::Once(n) | Repeat::Times(n) => Some(n),
                    Repeat::Unknown => None,
                };
                Some((self.place(i, m)?, width, surely(m.access())))
            })
            .collect()
    }

    /// What the registers `i` reads may still hold of what an earlier call was given: a callee
    /// need not keep them, and may leave it there.
    pub fn left_over(&self, facts: &InstructionInfo) -> From {
        let read = facts.used_registers().iter().filter(|r| reads(r.access()));
        read.fold(0, |all, r| {
            let n = r.register().full_register().number();
            let left = r.register().is_gpr() && r.register().size() > self.written_low[n];
            all | if left { self.left_by_calls[n] } else { 0 }
        })
    }

    /// The address of the instruction's memory operand.
    pub fn operand_address(&self, i: &Instruction) -> Option<Value> {
        if i.is_ip_rel_memory_operand() {
            return Some(Value::exact(Base::Image, i.ip_rel_memory_address() as i64));
        }
        self.address(
            i.memory_segment(),
            i.memory_base(),
            i.memory_index(),
            (i.memory_index_scale(), i.memory_displacement64()),
        )
    }

    fn used_address(&self, m: &UsedMemory) -> Option<Value> {
        self.address(
            m.segment(),
            m.base(),
            m.index(),
            (m.scale(), m.displacement()),
        )
    }

    /// Where `i` reads or writes at `m`: a bit's number in a register moves it by any amount.
    fn place(&self, i: &Instruction, m: &UsedMemory) -> Option<Value> {
        use Mnemonic as M;
        let address = self.used_address(m)?;
        let bit = matches!(i.mnemonic(), M::Bt | M::Bts | M::Btr | M::Btc)
            && i.op1_kind() == OpKind::Register;
        Some(if bit {
            address.plus(Value::UNKNOWN)
        } else {
            address
        })
    }

    /// What operand `n` holds, an immediate's sign carried up.
    fn operand(&self, i: &Instruction, n: u32) -> Value {
        match i.op_kind(n) {
            OpKind::Register => {
                let r = i.op_register(n);
                match r.size() {
                    8 if r.is_gpr() => self.registers[r.number()],
                    4 if r.is_gpr() => self.registers[r.full_register().number()].low(),
                    _ if r.is_gpr() => self.registers[r.full_register().number()].forgotten(),
                    _ => Value::UNKNOWN,
                }
            }
            OpKind::Memory => {
                let width = Some(i.memory_size().size() as u64).filter(|w| *w > 0);
                self.operand_address(i)
                    .map_or(Value::UNKNOWN, |a| self.load(a, width))
            }
            OpKind::Immediate8
            | OpKind::Immediate8_2nd
            | OpKind::Immediate16
            | OpKind::Immediate32
            | OpKind::Immediate64
            | OpKind::Immediate8to16
            | OpKind::Immediate8to32
            | OpKind::Immediate8to64
            | OpKind::Immediate32to64 => Value::number(i.immediate(n) as i64),
            _ => Value::UNKNOWN,
        }
    }

    /// The number operand `n` is, and its width where it says one.
    fn number(&self, i: &Instruction, n: u32) -> Option<(u64, u32)> {
        let width = match i.op_kind(n) {
            OpKind::Register => {
                let r = i.op_register(n);
                if matches!(r, Register::AH | Register::BH | Register::CH | Register::DH)
                    || !r.is_gpr()
                {
                    return None;
                }
                let v = self.registers[r.full_register().number()].as_number()?;
                return Some((v as u64, r.size() as u32));
            }
            OpKind::Memory => i.memory_size().size() as u32,
            _ => 0,
        };
        Some((self.operand(i, n).as_number()? as u64, width))
    }

    /// The one byte every byte of `width` from operand `n` is.
    fn repeated(&self, i: &Instruction, n: u32, width: u64) -> Option<u8> {
        if i.op_kind(n) == OpKind::Register {
            let r = i.op_register(n);
            if let Some(v) = vector(r) {
                return self.vectors[v]
                    .filter(|(_, bytes)| u64::from(*bytes) >= width)
                    .map(|(byte, _)| byte);
            }
        }
        repeated_byte(self.number(i, n)?.0 as i64, width)
    }
}

/// The byte every one of the low `width` bytes of `n` is; none past the eight it has.
fn repeated_byte(n: i64, width: u64) -> Option<u8> {
    let bytes = n.to_le_bytes();
    let bytes = bytes.get(..usize::try_from(width).ok()?)?;
    bytes.iter().all(|b| *b == bytes[0]).then_some(bytes[0])
}

impl Slot {
    /// Holding nothing known, but made from what it was.
    fn forgotten(self) -> Slot {
        Slot {
            value: self.value.forgotten(),
            ..self
        }
    }
}

/// Whether an address in `segment` is counted from a thread's own base.
fn is_a_threads(segment: Register) -> bool {
    matches!(segment, Register::FS | Register::GS)
}

fn vector(r: Register) -> Option<usize> {
    Some(r.number()).filter(|n| r.is_vector_register() && *n < 16)
}

/// The slot an address of the frame is, exactly.
fn slot_key(address: Value) -> Option<SlotKey> {
    match address {
        Value::Known {
            base,
            offset,
            steps,
            ..
        } if steps.is_exact() => match base {
            Base::Frame => Some((false, offset)),
            Base::Aligned => Some((true, offset)),
            _ => None,
        },
        _ => None,
    }
}

/// The lowest frame address the function takes, by what it is counted from: a slot at or above it
/// may be written through it, so none is kept there. The third is the lowest it takes above the
/// return address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Taken([i64; 3]);

impl Taken {
    const NONE: Taken = Taken([i64::MAX; 3]);

    fn add(&mut self, address: Value) {
        if let Value::Known { base, offset, .. } = address {
            let of = match base {
                Base::Frame => 0,
                Base::Aligned => 1,
                _ => return,
            };
            self.0[of] = self.0[of].min(offset);
            if of == 0 && offset >= ABOVE {
                self.0[2] = self.0[2].min(offset);
            }
        }
    }

    /// Whether the function alone writes the `width` bytes at `key`.
    fn spares(&self, state: &State, key: SlotKey, width: i64) -> bool {
        let below = |of: usize| {
            let taken = self.0[of];
            if taken == i64::MAX {
                return true;
            }
            if (of == 1) == key.0 {
                return key.1 + width <= taken;
            }
            state.bounds(key).1.saturating_add(width) <= state.bounds((of == 1, taken)).0
        };
        below(0) && below(1)
    }
}

/// Where a call or a jump out of the function goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Function(u64),
    Import(String, Option<String>),
    /// Through a register or a word no relocation fills.
    Unnamed,
    /// An address no function starts at.
    Outside,
}

pub fn is_call(i: &Instruction) -> bool {
    i.is_call_near() || i.is_call_near_indirect() || i.is_call_far() || i.is_call_far_indirect()
}

pub fn is_system_call(i: &Instruction) -> bool {
    matches!(
        i.mnemonic(),
        Mnemonic::Syscall | Mnemonic::Sysenter | Mnemonic::Int
    )
}

/// A function's instructions, and what is known before each that a way leads to, whatever it is
/// called with.
#[derive(Debug)]
pub struct Known {
    pub body: Rc<BTreeMap<u64, Instruction>>,
    pub states: BTreeMap<u64, State>,
    taken: Taken,
}

impl Known {
    /// The values the instruction `i` puts where the reading does not follow them: in memory that is
    /// no slot of the function's own, in a register that is no general one, or where no rule says.
    /// Not those a call is given.
    pub fn lets_go(&self, i: &Instruction, state: &State, facts: &InstructionInfo) -> Vec<Value> {
        if leak(i, state, facts, &self.taken).is_empty() {
            return Vec::new();
        }
        sources(i, state, facts, values_read(i, facts))
    }
}

/// The functions of an image read, each once for the constants it is given.
pub struct Reader<'a> {
    code: &'a Code,
    bodies: HashMap<u64, Rc<BTreeMap<u64, Instruction>>>,
    /// The moves from memory to memory of each function.
    moves: HashMap<u64, Rc<Vec<Move>>>,
    /// Each function's place among those that call one another in a ring.
    rings: HashMap<u64, usize>,
    summaries: HashMap<(u64, Constants), Rc<Summary>>,
    variants: HashMap<u64, usize>,
    /// The ceiling of each import a call was held to, by its library and NID.
    pub ceilings: BTreeMap<String, BTreeMap<String, u8>>,
}

impl<'a> Reader<'a> {
    pub fn new(code: &'a Code) -> Reader<'a> {
        Reader {
            code,
            bodies: HashMap::new(),
            moves: HashMap::new(),
            rings: HashMap::new(),
            summaries: HashMap::new(),
            variants: HashMap::new(),
            ceilings: BTreeMap::new(),
        }
    }

    /// What the function at `start` reaches, whatever it is called with.
    pub fn read(&mut self, start: u64) -> Rc<Summary> {
        self.find_rings(start);
        self.summary(start, [None; ARGUMENTS as usize])
    }

    /// What is known before each instruction of the function at `start`, whatever it is called with.
    pub fn known(&mut self, start: u64) -> Known {
        self.find_rings(start);
        let (states, taken) = self.states(start, &[None; ARGUMENTS as usize]);
        Known {
            body: self.body(start),
            states,
            taken,
        }
    }

    /// The instructions of the function at `start`, by address, as far as they decode.
    fn body(&mut self, start: u64) -> Rc<BTreeMap<u64, Instruction>> {
        let code = self.code;
        let made = self.bodies.entry(start).or_insert_with(|| {
            let mut decoder = Decoder::with_ip(64, code.bytes(start), start, DecoderOptions::NONE);
            let mut out = BTreeMap::new();
            while decoder.can_decode() {
                let i = decoder.decode();
                if i.is_invalid() {
                    break;
                }
                out.insert(i.ip(), i);
            }
            Rc::new(out)
        });
        Rc::clone(made)
    }

    /// The functions the one at `start` calls or jumps to by address, one start of them each once.
    fn called(&mut self, start: u64) -> Vec<u64> {
        let body = self.body(start);
        let mut out: Vec<u64> = body
            .values()
            .filter(|i| i.is_call_near() || i.is_jmp_short_or_near() || i.is_jcc_short_or_near())
            .map(|i| i.near_branch_target())
            .filter(|t| (!body.contains_key(t) || *t == start) && self.code.is_function(*t))
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Tarjan's rings of the calls from `root`, with no recursion of its own: a call inside one is
    /// not followed, so what a function is read as does not depend on what led to it.
    fn find_rings(&mut self, root: u64) {
        if self.rings.contains_key(&root) {
            return;
        }
        let mut index: HashMap<u64, usize> = HashMap::from([(root, 0)]);
        let mut low: HashMap<u64, usize> = HashMap::from([(root, 0)]);
        let mut open = vec![root];
        let mut way = vec![(root, self.called(root), 0)];
        while let Some((at, calls, next)) = way.last_mut() {
            let at = *at;
            if let Some(&to) = calls.get(*next) {
                *next += 1;
                if self.rings.contains_key(&to) {
                    continue;
                }
                if let Some(&seen) = index.get(&to) {
                    let l = low[&at].min(seen);
                    low.insert(at, l);
                    continue;
                }
                let n = index.len();
                index.insert(to, n);
                low.insert(to, n);
                open.push(to);
                let calls = self.called(to);
                way.push((to, calls, 0));
                continue;
            }
            way.pop();
            if let Some((parent, _, _)) = way.last() {
                let l = low[parent].min(low[&at]);
                low.insert(*parent, l);
            }
            if low[&at] == index[&at] {
                let ring = self.rings.values().max().map_or(0, |n| n + 1);
                while let Some(f) = open.pop() {
                    self.rings.insert(f, ring);
                    if f == at {
                        break;
                    }
                }
            }
        }
    }

    fn summary(&mut self, start: u64, mut constants: Constants) -> Rc<Summary> {
        if !self.summaries.contains_key(&(start, constants))
            && constants.iter().any(Option::is_some)
        {
            let read = self.variants.entry(start).or_default();
            if *read >= MAX_VARIANTS {
                constants = [None; ARGUMENTS as usize];
            } else {
                *read += 1;
            }
        }
        if let Some(made) = self.summaries.get(&(start, constants)) {
            return Rc::clone(made);
        }
        let made = Rc::new(self.walk(start, &constants));
        self.summaries.insert((start, constants), Rc::clone(&made));
        made
    }

    /// The states before every instruction of the function a way leads to, with the lowest frame
    /// address it takes. Which slots are kept depends on that and it on what is read, so the
    /// reading is repeated until it takes no lower one.
    fn states(&mut self, start: u64, constants: &Constants) -> (BTreeMap<u64, State>, Taken) {
        let body = self.body(start);
        let mut taken = Taken::NONE;
        loop {
            let mut states = BTreeMap::from([(start, State::entry(constants))]);
            let mut pending = BTreeSet::from([start]);
            let mut info = InstructionInfoFactory::new();
            let mut lower = taken;
            while let Some(at) = pending.pop_first() {
                let Some(i) = body.get(&at) else { continue };
                let mut state = states[&at].clone();
                self.step(&mut info, start, i, &mut state, &taken, &mut lower);
                for to in successors(i, &state) {
                    if !body.contains_key(&to) {
                        continue;
                    }
                    let changed = match states.get_mut(&to) {
                        Some(there) => there.join(&state),
                        None => {
                            states.insert(to, state.clone());
                            true
                        }
                    };
                    if changed {
                        pending.insert(to);
                    }
                }
            }
            if lower == taken {
                return (states, taken);
            }
            taken = lower;
        }
    }

    /// `state` after `i`, a frame address it takes put in `lower`.
    fn step(
        &mut self,
        info: &mut InstructionInfoFactory,
        start: u64,
        i: &Instruction,
        state: &mut State,
        taken: &Taken,
        lower: &mut Taken,
    ) {
        let old = state.clone();
        let facts = info.info(i);
        if i.rflags_modified() != 0 || is_call(i) || is_system_call(i) {
            state.compared = match i.mnemonic() {
                Mnemonic::Cmp | Mnemonic::Test => {
                    old.number(i, 0)
                        .zip(old.number(i, 1))
                        .map(|((a, x), (b, y))| Compared {
                            test: i.mnemonic() == Mnemonic::Test,
                            a,
                            b,
                            width: x.max(y),
                        })
                }
                _ => None,
            };
        }
        // Memory: a frame write takes what it covers, and a plain store of a register or a number
        // to a slot the function alone writes puts it there.
        for (to, width, surely) in old.writes(i, facts) {
            state.overwrite(to, width, surely);
            if let Some((key, slot)) = stored(i, &old, to, taken) {
                state.put(key, slot);
            }
        }
        // Registers: what a rule below does not say is made from everything the instruction reads.
        let read = values_read(i, facts);
        let source = made_from(i, &old, facts, read);
        let mut unknown = false;
        for r in facts.used_registers() {
            if !writes(r.access()) {
                continue;
            }
            let register = r.register();
            if register.is_gpr() {
                let n = register.full_register().number();
                let kept = if register.size() < 4 || !surely(r.access()) {
                    old.registers[n].from()
                } else {
                    0
                };
                state.registers[n] = Value::Unknown {
                    from: source | kept,
                };
                if surely(r.access()) {
                    state.written_low[n] = state.written_low[n].max(low_bytes(register));
                    if register.size() >= 4 {
                        state.left_by_calls[n] = 0;
                    }
                }
            }
            if let Some(v) = vector(register) {
                state.vectors[v] = None;
            }
        }
        if i.op_count() > 0 && i.op0_kind() == OpKind::Register {
            let to = i.op0_register();
            if let Some(value) = made(i, &old).filter(|_| to.is_gpr()) {
                match to.size() {
                    8 => state.registers[to.number()] = value,
                    4 => state.registers[to.full_register().number()] = value.low(),
                    _ => {}
                }
            }
            if let (Some(v), Some(fill)) = (vector(to), filled(i, &old)) {
                state.vectors[v] = Some(fill);
            }
        }
        if i.mnemonic() == Mnemonic::Cdqe {
            state.registers[RAX] = old.registers[RAX].signed_low();
        }
        if i.is_string_instruction() {
            advance(i, &old, state, facts);
        }
        let rsp = old.registers[RSP];
        let moved = i.stack_pointer_increment();
        if is_call(i) {
            state.registers[RSP] = rsp;
            state.left_by_calls = self.left(start, i, &old);
            state.written_low = [0; 16];
            for r in VOLATILE {
                state.registers[r] = Value::UNKNOWN;
            }
            state.vectors = [None; 16];
            state.below_the_stack();
            let [first, second] = self.returned(start, i, &old);
            state.registers[RAX] = Value::Unknown { from: first };
            state.registers[RDX] = Value::Unknown { from: second };
        } else if is_system_call(i) {
            // The kernel keeps most: none is known, and each may hold what it held.
            state.registers[RSP] = rsp;
            let given = given(&old.inputs());
            for r in VOLATILE {
                state.registers[r] = old.registers[r].forgotten();
            }
            for r in [RAX, RDX] {
                state.registers[r] = Value::Unknown {
                    from: given | old.registers[r].from(),
                };
            }
            state.vectors = [None; 16];
        } else if i.mnemonic() == Mnemonic::Leave {
            state.registers[RSP] = old.registers[RBP].plus(Value::number(8));
            state.registers[RBP] = old.load(old.registers[RBP], Some(8));
        } else if i.mnemonic() == Mnemonic::And && i.op0_register() == Register::RSP {
            self.align(i, &old, state);
        } else if moved != 0 {
            state.registers[RSP] = rsp.plus(Value::number(i64::from(moved)));
            if i.mnemonic() == Mnemonic::Pop && i.op0_kind() == OpKind::Register {
                let to = i.op0_register();
                if to.is_gpr64() && to != Register::RSP {
                    state.registers[to.number()] = old.load(rsp, Some(8));
                }
            }
        }
        // A frame address in a register but the stack's own two, or stored, or in a value made in
        // a way not followed.
        for (n, v) in state.registers.iter().enumerate() {
            if n != RSP && n != RBP && *v != old.registers[n] {
                lower.add(*v);
                unknown |= matches!(v, Value::Unknown { .. });
            }
        }
        let stores = facts.used_memory().iter().any(|m| writes(m.access()));
        if stores || unknown {
            for n in numbers(read) {
                lower.add(old.registers[n]);
            }
        }
    }

    /// `and rsp, -alignment`: a new base, whose distance from the old is bounded.
    fn align(&self, i: &Instruction, old: &State, state: &mut State) {
        let mask = old.operand(i, 1).as_number();
        state.registers[RSP] = old.registers[RSP].forgotten();
        state.unalign();
        if let (Some(mask), Some((false, at))) = (mask, slot_key(old.registers[RSP])) {
            let alignment = mask.wrapping_neg();
            if alignment > 0 && alignment & (alignment - 1) == 0 {
                state.aligned = Some((at.saturating_sub(alignment - 1), at));
                state.registers[RSP] = Value::exact(Base::Aligned, 0);
            }
        }
    }

    /// What the two registers a call at `i` returns in may be made from: of code not read, all it
    /// is given. An address of the stack returned stays in its object.
    fn returned(&mut self, start: u64, i: &Instruction, state: &State) -> [From; 2] {
        let all = match self.target(i) {
            Some(Target::Function(to)) if self.rings.get(&to) != self.rings.get(&start) => {
                let callee = self.summary(to, [None; ARGUMENTS as usize]);
                through(&callee, &state.inputs())
            }
            Some(Target::Import(nid, library)) => {
                let taken = self.taken(&nid, library.as_deref());
                [given(&state.inputs()[..taken]) | state.words(true); 2]
            }
            _ => [given(&state.inputs()[..PASSED]) | state.words(true); 2],
        };
        all.map(|from| from & !FRAME)
    }

    /// What each register may still hold after the call, or the jump out of the function, at `i`: of a
    /// function read, what it leaves there; of code not read, what stood there. Nothing in those it
    /// returns in ([`Reader::returned`]), nor in those it keeps. An address of the stack is said only of a
    /// function read: what any other leaves no compiler knows.
    fn left(&mut self, start: u64, i: &Instruction, state: &State) -> [From; 16] {
        let held = |r: usize| state.registers[r].from() | state.left_by_calls[r];
        let mut left = [0; 16];
        let callee = match self.target(i) {
            Some(Target::Function(to)) if self.rings.get(&to) != self.rings.get(&start) => {
                Some(self.summary(to, [None; ARGUMENTS as usize]))
            }
            _ => None,
        };
        for r in VOLATILE {
            left[r] = match &callee {
                _ if r == RAX || r == RDX => 0,
                Some(callee) => (0..INPUTS.len())
                    .filter(|n| callee.leaves[r] & (1 << n) != 0)
                    .fold(0, |all, n| all | held(INPUTS[n])),
                None => held(r) & !FRAME,
            };
        }
        left
    }

    /// How many registers the import `nid` of `library` may take: as many as its ceiling allows, and
    /// every one where it has none that counts.
    pub fn taken(&mut self, nid: &str, library: Option<&str>) -> usize {
        let Some((library, most)) = library.zip(self.code.ceilings.of(library, nid)) else {
            return PASSED;
        };
        let held = self.ceilings.entry(library.to_string()).or_default();
        held.insert(nid.to_string(), most);
        usize::from(most)
    }

    /// Where a call goes, or a jump out of the function; `None` for any other instruction.
    pub fn target(&self, i: &Instruction) -> Option<Target> {
        let named = |import: Option<&(String, Option<String>)>| {
            import.map(|(nid, library)| Target::Import(nid.clone(), library.clone()))
        };
        if i.is_call_near() || i.is_jmp_short_or_near() || i.is_jcc_short_or_near() {
            let to = i.near_branch_target();
            return Some(
                named(self.code.plt.get(&to)).unwrap_or(if self.code.is_function(to) {
                    Target::Function(to)
                } else {
                    Target::Outside
                }),
            );
        }
        if is_call(i) || i.flow_control() == FlowControl::IndirectBranch {
            let slot = i
                .is_ip_rel_memory_operand()
                .then(|| i.ip_rel_memory_address());
            return Some(
                named(slot.and_then(|s| self.code.got.get(&s))).unwrap_or(Target::Unnamed),
            );
        }
        None
    }

    fn walk(&mut self, start: u64, constants: &Constants) -> Summary {
        let body = self.body(start);
        let (states, taken) = self.states(start, constants);
        let mut out = Summary::default();
        let mut info = InstructionInfoFactory::new();
        for (at, state) in &states {
            let i = &body[at];
            let facts = info.info(i);
            for m in facts.used_memory() {
                accesses(i, state, m, start, &mut out);
                above(i, state, m, &mut out);
            }
            leaks(i, state, facts, &taken, &mut out);
            // A register used as a call left it.
            out.lose(state.left_over(facts), "unknown-pointer");
            out.lose(state.dropped, "stack");
            if is_system_call(i) {
                let passed = given(&state.inputs()[..PASSED]) | state.registers[10].from();
                out.lose(passed, "system-call");
            }
            if i.mnemonic() == Mnemonic::Std {
                // A string instruction would run downwards from here on.
                out.lose(state.alive(), "instruction");
            }
            if i.flow_control() == FlowControl::Return {
                out.returned[0] |= state.registers[RAX].from();
                out.returned[1] |= state.registers[RDX].from();
                for r in VOLATILE {
                    out.leaves[r] |= state.registers[r].from() | state.left_by_calls[r];
                }
                if state.returns_elsewhere || state.registers[RSP] != Value::exact(Base::Frame, 0) {
                    // A jump, to code not read.
                    out.unread(state, "indirect-jump");
                    out.onward = true;
                    for returned in &mut out.returned {
                        *returned |= state.alive();
                    }
                }
            }
            // Out of the function, by a call or for good.
            let leaves = successors(i, state)
                .into_iter()
                .any(|to| !body.contains_key(&to));
            if is_call(i) || leaves || i.flow_control() == FlowControl::IndirectBranch {
                self.leave(start, i, state, &body, &mut out);
            }
        }
        let moves = Rc::clone(
            self.moves
                .entry(start)
                .or_insert_with(|| Rc::new(moves(&body))),
        );
        copies(&moves, &body, &states, start, &mut out);
        self.lengths(start, &body, &states, &taken, &mut out);
        if taken.0[2] != i64::MAX {
            out.stack.insert((taken.0[2], i64::MAX));
        }
        out
    }

    /// What becomes of the arguments at a call, or a jump out of the function.
    fn leave(
        &mut self,
        start: u64,
        i: &Instruction,
        state: &State,
        body: &BTreeMap<u64, Instruction>,
        out: &mut Summary,
    ) {
        let call = is_call(i);
        let inputs = state.inputs();
        // The next instruction is none of the function's: after a call that is the end of one that
        // does not return.
        let ends = matches!(
            i.flow_control(),
            FlowControl::UnconditionalBranch | FlowControl::IndirectBranch
        );
        let last = call && self.code.ends.get(&start) == Some(&i.next_ip());
        if !ends && !last && !body.contains_key(&i.next_ip()) {
            out.unread(state, "unread-code");
        }
        let Some(target) = self.target(i) else {
            return;
        };
        if !call && i.is_jcc_short_or_near() && body.contains_key(&i.near_branch_target()) {
            return;
        }
        let taken = match &target {
            Target::Import(nid, library) => self.taken(nid, library.as_deref()),
            _ => PASSED,
        };
        // What a call or a jump by the convention passes on.
        let given = given(&inputs[..taken]) | state.words(call);
        if !call {
            // To a part of the function, which finds all there is, or for good: then the stack
            // pointer and the registers a callee keeps are what they were.
            if state.registers[RSP] != Value::exact(Base::Frame, 0) {
                out.unread(state, "unread-code");
            }
            let kept = KEPT.into_iter().map(|r| state.registers[r].from());
            out.lose(kept.fold(0, |m, f| m | f), "unread-code");
        }
        match target {
            Target::Function(to) if self.rings.get(&to) != self.rings.get(&start) => {
                let mut constants = [None; ARGUMENTS as usize];
                for (constant, value) in constants.iter_mut().zip(inputs) {
                    *constant = value.as_number();
                }
                let callee = self.summary(to, constants);
                out.take(&callee, &inputs, i.ip());
                out.take_stack(&callee, state, call);
                let reached = callee.reached();
                for (n, r) in INPUTS.into_iter().enumerate() {
                    if reached & (1 << n) != 0 {
                        out.lose(state.left_by_calls[r], "unknown-pointer");
                    }
                }
                if !call {
                    let [first, second] = through(&callee, &inputs);
                    out.returned[0] |= first;
                    out.returned[1] |= second;
                    let left = self.left(start, i, state);
                    for (all, from) in out.leaves.iter_mut().zip(left) {
                        *all |= from;
                    }
                    out.onward |= callee.onward;
                    for (n, value) in inputs.iter().enumerate() {
                        if callee.left & (1 << n) == 0 {
                            continue;
                        }
                        if is_leftover(*value) {
                            out.left |= value.from();
                        } else {
                            out.lose(value.from(), "unread-code");
                        }
                    }
                }
                return;
            }
            Target::Function(_) if call => out.lose(given, "recursion"),
            Target::Function(_) => out.unread(state, "recursion"),
            Target::Import(nid, library) => {
                for (parameter, value) in (0u8..).zip(inputs).take(taken) {
                    let Some((argument, offset, steps)) = out.pointer(value) else {
                        continue;
                    };
                    if steps.is_any() {
                        out.lose(1 << argument, "unknown-index");
                        continue;
                    }
                    let given = Given {
                        argument,
                        offset,
                        nid: nid.clone(),
                        library: library.clone(),
                        parameter,
                        at: i.ip(),
                        function: start,
                        steps,
                    };
                    if let Some(copied) = copied_by_import(&given, &inputs) {
                        out.copy(copied, Vec::new());
                    }
                    out.give(given, Vec::new());
                }
                out.lose(state.words(call), "stack");
            }
            Target::Unnamed if call => out.lose(given, "indirect-call"),
            Target::Unnamed => out.unread(state, "indirect-jump"),
            Target::Outside => out.unread(state, "unread-code"),
        }
        if !call {
            out.onward = true;
            for returned in &mut out.returned {
                *returned |= given;
            }
        }
    }
}

impl Summary {
    /// Code not read finds everything that is in `state`.
    fn unread(&mut self, state: &State, why: &'static str) {
        self.lose(state.alive(), why);
        self.left |= state.leftover();
    }
}

/// The registers a call passes arguments in.
const PASSED: usize = ARGUMENTS as usize;

/// What the registers `passed` to a call are made from.
fn given(passed: &[Value]) -> From {
    passed.iter().fold(0, |m, v| m | v.from())
}

/// What `callee`'s two returned registers are made from, given `inputs`.
fn through(callee: &Summary, inputs: &Inputs) -> [From; 2] {
    let of = |from| bits(from).fold(0, |m, a| m | inputs[usize::from(a)].from());
    callee.returned.map(of)
}

/// Whether a write is one whatever the values are.
fn surely(access: OpAccess) -> bool {
    matches!(access, OpAccess::Write | OpAccess::ReadWrite)
}

pub fn writes(access: OpAccess) -> bool {
    matches!(
        access,
        OpAccess::Write | OpAccess::CondWrite | OpAccess::ReadWrite | OpAccess::ReadCondWrite
    )
}

pub fn reads(access: OpAccess) -> bool {
    matches!(
        access,
        OpAccess::Read | OpAccess::CondRead | OpAccess::ReadWrite | OpAccess::ReadCondWrite
    )
}

/// The instructions that may follow `i`, the one a compare of two numbers decides alone.
pub fn successors(i: &Instruction, state: &State) -> Vec<u64> {
    let (to, next) = (i.near_branch_target(), i.next_ip());
    match i.flow_control() {
        FlowControl::Next | FlowControl::Call | FlowControl::IndirectCall => vec![next],
        FlowControl::Interrupt if i.mnemonic() == Mnemonic::Int => vec![next],
        FlowControl::UnconditionalBranch => vec![to],
        FlowControl::ConditionalBranch => match decided(i.condition_code(), state.compared) {
            Some(true) => vec![to],
            Some(false) => vec![next],
            None => vec![to, next],
        },
        // A transaction may start over at its other way.
        FlowControl::XbeginXabortXend if i.mnemonic() == Mnemonic::Xbegin => vec![to, next],
        FlowControl::XbeginXabortXend => vec![next],
        FlowControl::Return
        | FlowControl::IndirectBranch
        | FlowControl::Interrupt
        | FlowControl::Exception => Vec::new(),
    }
}

/// Whether the condition holds of the two numbers compared; `None` where they are not known.
fn decided(condition: ConditionCode, compared: Option<Compared>) -> Option<bool> {
    let c = compared.filter(|c| matches!(c.width, 1 | 2 | 4 | 8))?;
    let shift = 64 - 8 * c.width;
    let signed = |n: u64| ((n << shift) as i64) >> shift;
    let unsigned = |n: u64| (n << shift) >> shift;
    // A test compares the common bits with zero; its carry and overflow are clear.
    let (a, b) = if c.test { (c.a & c.b, 0) } else { (c.a, c.b) };
    let (u, v) = (unsigned(a), unsigned(b));
    let (s, t) = (signed(a), signed(b));
    Some(match condition {
        ConditionCode::e => u == v,
        ConditionCode::ne => u != v,
        ConditionCode::b => u < v,
        ConditionCode::ae => u >= v,
        ConditionCode::be => u <= v,
        ConditionCode::a => u > v,
        ConditionCode::l => s < t,
        ConditionCode::ge => s >= t,
        ConditionCode::le => s <= t,
        ConditionCode::g => s > t,
        ConditionCode::s => signed(a.wrapping_sub(b)) < 0,
        ConditionCode::ns => signed(a.wrapping_sub(b)) >= 0,
        _ => return None,
    })
}

/// How many bytes a memory operand is.
enum Repeat {
    Once(u64),
    /// A string instruction of a constant count, all of its turns.
    Times(u64),
    /// One whose count is not known, or an operand whose width is not.
    Unknown,
}

/// The bytes one turn of `i` reads or writes at `m`: a repeated instruction's operand says none.
fn element(i: &Instruction, m: &UsedMemory) -> u64 {
    if i.is_string_instruction() {
        i.memory_size().size() as u64
    } else {
        m.memory_size().size() as u64
    }
}

/// How much `i` reads or writes where one turn of it takes `width` bytes.
fn repeat(i: &Instruction, state: &State, width: u64) -> Repeat {
    if width == 0 {
        return Repeat::Unknown;
    }
    let repeated = i.has_rep_prefix() || i.has_repne_prefix();
    if !i.is_string_instruction() || !repeated {
        return Repeat::Once(width);
    }
    // A scan or a compare ends where it finds what it looks for.
    let whole = matches!(
        i.mnemonic(),
        Mnemonic::Stosb
            | Mnemonic::Stosw
            | Mnemonic::Stosd
            | Mnemonic::Stosq
            | Mnemonic::Movsb
            | Mnemonic::Movsw
            | Mnemonic::Movsd
            | Mnemonic::Movsq
            | Mnemonic::Lodsb
            | Mnemonic::Lodsw
            | Mnemonic::Lodsd
            | Mnemonic::Lodsq
    );
    state.registers[RCX]
        .as_number()
        .filter(|_| whole)
        .and_then(|n| u64::try_from(n).ok())
        .and_then(|n| n.checked_mul(width))
        .filter(|n| *n <= MAX_REPEAT)
        .map_or(Repeat::Unknown, Repeat::Times)
}

/// The pointers a string instruction moves past what it did, and the count it leaves.
fn advance(i: &Instruction, old: &State, state: &mut State, facts: &InstructionInfo) {
    let done = match repeat(i, old, i.memory_size().size() as u64) {
        Repeat::Once(n) => Value::number(n as i64),
        Repeat::Times(n) => {
            state.registers[RCX] = Value::number(0);
            Value::number(n as i64)
        }
        Repeat::Unknown => old.registers[RCX].forgotten(),
    };
    for r in facts.used_registers() {
        let n = r.register().full_register().number();
        if matches!(r.register(), Register::RSI | Register::RDI) && writes(r.access()) {
            state.registers[n] = old.registers[n].plus(done);
        }
    }
}

/// Whether `i` stores its second operand as it is.
fn is_store(i: &Instruction) -> bool {
    use Mnemonic as M;
    i.op_count() == 2
        && i.op0_kind() == OpKind::Memory
        && matches!(
            i.mnemonic(),
            M::Mov
                | M::Movnti
                | M::Movaps
                | M::Movups
                | M::Movapd
                | M::Movupd
                | M::Movdqa
                | M::Movdqu
                | M::Movntps
                | M::Movntpd
                | M::Movntdq
                | M::Movd
                | M::Movq
                | M::Movss
                | M::Movsd
                | M::Movlps
                | M::Movlpd
                | M::Vmovaps
                | M::Vmovups
                | M::Vmovapd
                | M::Vmovupd
                | M::Vmovdqa
                | M::Vmovdqu
                | M::Vmovntps
                | M::Vmovntpd
                | M::Vmovntdq
                | M::Vmovd
                | M::Vmovq
                | M::Vmovss
                | M::Vmovsd
                | M::Vmovlps
                | M::Vmovlpd
        )
}

/// The accesses of the memory operand `m` of `i`.
fn accesses(i: &Instruction, state: &State, m: &UsedMemory, function: u64, out: &mut Summary) {
    use Mnemonic as M;
    // A cache line named for what holds it, not read.
    let named = matches!(
        i.mnemonic(),
        M::Lea | M::Clflush | M::Clflushopt | M::Clwb | M::Cldemote
    );
    if named || !(reads(m.access()) || writes(m.access())) {
        return;
    }
    let width = match repeat(i, state, element(i, m)) {
        // Repeated no times.
        Repeat::Times(0) => return,
        Repeat::Once(n) | Repeat::Times(n) => Some(n),
        Repeat::Unknown => None,
    };
    let Some(address) = state.place(i, m) else {
        return out.lose(
            address_from(state, [m.base(), m.index()]),
            "unknown-pointer",
        );
    };
    let Some((argument, offset, steps)) = out.pointer(address) else {
        return;
    };
    if steps.is_any() {
        return out.lose(1 << argument, "unknown-index");
    }
    let Some(width) = width else {
        return out.lose(1 << argument, "repeat");
    };
    for (direction, does) in [
        (Direction::Read, reads(m.access())),
        (Direction::Write, writes(m.access())),
    ] {
        if !does {
            continue;
        }
        let stored = matches!(
            i.mnemonic(),
            Mnemonic::Stosb | Mnemonic::Stosw | Mnemonic::Stosd | Mnemonic::Stosq
        );
        let fill = if direction == Direction::Read || width == 1 {
            None
        } else if stored {
            state.registers[RAX]
                .as_number()
                .and_then(|n| repeated_byte(n, element(i, m)))
        } else if is_store(i) {
            state.repeated(i, 1, width)
        } else {
            None
        };
        let place = Place {
            argument,
            offset,
            width,
            direction,
            at: i.ip(),
            function,
            steps,
        };
        // The whole of a string instruction repeated a constant number of times.
        let moved = matches!(
            i.mnemonic(),
            Mnemonic::Movsb | Mnemonic::Movsw | Mnemonic::Movsd | Mnemonic::Movsq
        );
        if moved
            && i.is_string_instruction()
            && steps.is_exact()
            && width > element(i, m).max(FIELD)
        {
            let copied = Copied {
                argument,
                offset,
                bytes: width,
                direction,
                by: By::String,
                at: vec![i.ip()],
                function,
            };
            out.copy(copied, Vec::new());
        }
        out.access(place, Vec::new(), fill);
    }
}

/// The copy an import that copies memory makes of what it is `given`, for a constant number of
/// bytes.
fn copied_by_import(given: &Given, inputs: &Inputs) -> Option<Copied> {
    let copies = COPIES.iter().any(|n| atlas_shared::nid(n) == given.nid);
    let direction = match given.parameter {
        0 => Direction::Write,
        1 => Direction::Read,
        _ => return None,
    };
    let bytes = inputs[2].as_number().and_then(|n| u64::try_from(n).ok())?;
    (copies && bytes > 0 && given.steps.is_exact()).then(|| Copied {
        argument: given.argument,
        offset: given.offset,
        bytes,
        direction,
        by: By::Import,
        at: vec![given.at],
        function: given.function,
    })
}

/// The copies the function's own moves make of an argument, or to one: the moves whose place in the
/// argument is one distance from their place at the other end, all counted from one origin there.
fn copies(
    moves: &[Move],
    body: &BTreeMap<u64, Instruction>,
    states: &BTreeMap<u64, State>,
    function: u64,
    out: &mut Summary,
) {
    let mut found: BTreeMap<_, Vec<Piece>> = BTreeMap::new();
    for m in moves {
        for (direction, of, other) in [
            (Direction::Read, m.from, m.to),
            (Direction::Write, m.to, m.from),
        ] {
            let address = states
                .get(&of.at)
                .and_then(|s| s.operand_address(&body[&of.at]));
            let Some(Value::Known {
                base: Base::Argument(argument),
                offset,
                steps,
                ..
            }) = address
            else {
                continue;
            };
            if !steps.is_exact() {
                continue;
            }
            let apart = offset.wrapping_sub(other.displacement);
            let piece = Piece {
                offset,
                width: m.width,
                at: of.at,
            };
            let object = (argument, direction, other.origin, apart);
            found.entry(object).or_default().push(piece);
        }
    }
    for ((argument, direction, ..), pieces) in found {
        if let Some((offset, bytes, at)) = joined(pieces) {
            let copied = Copied {
                argument,
                offset,
                bytes,
                direction,
                by: By::Moves,
                at,
                function,
            };
            out.copy(copied, Vec::new());
        }
    }
}

/// What the registers an address is counted from are made from.
fn address_from(state: &State, registers: [Register; 2]) -> From {
    let general = registers.into_iter().filter(|r| r.is_gpr());
    general.fold(0, |m, r| {
        m | state.registers[r.full_register().number()].from()
    })
}

/// What `i` reads at `m` of its caller's frame.
fn above(i: &Instruction, state: &State, m: &UsedMemory, out: &mut Summary) {
    if !reads(m.access()) || i.flow_control() == FlowControl::Return {
        return;
    }
    let Some(address) = state.place(i, m) else {
        return;
    };
    if address.from() & FRAME == 0 {
        return;
    }
    let range = match (slot_key(address), address) {
        (Some(key), _) => {
            let (least, most) = state.bounds(key);
            let width = match repeat(i, state, element(i, m)) {
                Repeat::Once(n) | Repeat::Times(n) => n,
                Repeat::Unknown => u64::MAX,
            };
            (least, most.saturating_add_unsigned(width))
        }
        // An index stays in the object it starts in.
        (
            None,
            Value::Known {
                base: Base::Frame,
                offset,
                ..
            },
        ) if offset < 0 => return,
        (
            None,
            Value::Known {
                base: Base::Aligned,
                ..
            },
        ) => return,
        _ => (ABOVE, i64::MAX),
    };
    if range.1 > ABOVE {
        out.stack.insert((range.0.max(ABOVE), range.1));
    }
}

/// The general registers `i` reads for their value, a bit each: not those of an address it reads or
/// writes at, but of one it makes or names; nor those a call or a jump leaves in place.
fn values_read(i: &Instruction, facts: &InstructionInfo) -> u16 {
    use Mnemonic as M;
    if is_call(i) || i.flow_control() == FlowControl::IndirectBranch {
        return 0;
    }
    let bit = |r: Register| {
        if r.is_gpr() {
            1u16 << r.full_register().number()
        } else {
            0
        }
    };
    let memory = facts.used_memory().iter();
    let address = memory.fold(0, |m, u| m | bit(u.base()) | bit(u.index()));
    let used = facts.used_registers().iter();
    let implicit = used
        .filter(|r| reads(r.access()))
        .fold(0, |m, r| m | bit(r.register()));
    let explicit = (0..i.op_count())
        .filter(|n| i.op_kind(*n) == OpKind::Register && reads(facts.op_access(*n)))
        .fold(0, |m, n| m | bit(i.op_register(n)));
    // One of these may be the address's too.
    let more = match i.mnemonic() {
        M::Cmpxchg => 1 << RAX,
        M::Cmpxchg8b | M::Cmpxchg16b => 1 << RAX | 1 << RBX | 1 << RCX | 1 << RDX,
        _ => 0,
    };
    (implicit & !address) | explicit | more
}

/// The registers of a mask, by number.
fn numbers(registers: u16) -> impl Iterator<Item = usize> {
    (0..16).filter(move |n| registers & (1 << n) != 0)
}

/// What a result `i` makes in a way not followed may be made from: the registers it reads and what
/// it loads.
fn made_from(i: &Instruction, state: &State, facts: &InstructionInfo, read: u16) -> From {
    given(&sources(i, state, facts, read))
}

/// The values of the registers `read`, and what `i` loads.
fn sources(i: &Instruction, state: &State, facts: &InstructionInfo, read: u16) -> Vec<Value> {
    let registers = numbers(read).map(|n| state.registers[n]);
    let memory = facts.used_memory().iter().filter(|m| reads(m.access()));
    let loaded = memory.filter_map(|m| {
        let width = match repeat(i, state, element(i, m)) {
            Repeat::Once(n) | Repeat::Times(n) => Some(n),
            Repeat::Unknown => None,
        };
        Some(state.load(state.place(i, m)?, width))
    });
    registers.chain(loaded).collect()
}

/// How many of the low bytes of a general register a write of `r`, it or a part of it, covers.
fn low_bytes(r: Register) -> usize {
    match r {
        Register::AH | Register::BH | Register::CH | Register::DH => 0,
        _ => r.size(),
    }
}

/// Whether `i` only compares what it reads, and leaves the answer in the flags.
fn compares(i: &Instruction) -> bool {
    use Mnemonic as M;
    matches!(
        i.mnemonic(),
        M::Cmp
            | M::Test
            | M::Bt
            | M::Ptest
            | M::Vptest
            | M::Comiss
            | M::Comisd
            | M::Ucomiss
            | M::Ucomisd
            | M::Vcomiss
            | M::Vcomisd
            | M::Vucomiss
            | M::Vucomisd
    )
}

/// How `i` takes what it reads out of the registers and slots the reading follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Leak {
    /// To memory that is no slot of the function's own, or to a register that is no general one.
    Stored,
    /// A register no convention passes anything in, pushed to align the stack.
    Kept,
    /// To where no rule here says.
    Instruction,
}

/// What `i`, neither a call nor a jump by a register, does with an argument it reads that is not
/// followed.
fn leak(i: &Instruction, state: &State, facts: &InstructionInfo, taken: &Taken) -> Vec<Leak> {
    use Mnemonic as M;
    let harmless = matches!(
        i.mnemonic(),
        M::Lea
            | M::Nop
            | M::Prefetchnta
            | M::Prefetcht0
            | M::Prefetcht1
            | M::Prefetcht2
            | M::Prefetchw
    );
    let mut out = Vec::new();
    let mut writes_memory = false;
    for m in facts.used_memory().iter().filter(|m| writes(m.access())) {
        writes_memory = true;
        let to = state.place(i, m);
        if to.is_some_and(|to| stored(i, state, to, taken).is_some()) {
            continue;
        }
        let source = i.op_count().saturating_sub(1);
        let kept =
            matches!(i.mnemonic(), M::Push | M::Mov) && is_leftover(state.operand(i, source));
        if kept && to.is_some_and(|to| to.from() & FRAME != 0) {
            out.push(Leak::Kept);
        } else {
            out.push(Leak::Stored);
        }
    }
    let written = || facts.used_registers().iter().filter(|r| writes(r.access()));
    if written().any(|r| !r.register().is_gpr()) {
        out.push(Leak::Stored);
    } else if !writes_memory
        && written().next().is_none()
        && !compares(i)
        && i.flow_control() == FlowControl::Next
        && !harmless
    {
        out.push(Leak::Instruction);
    }
    out
}

/// What `i` takes of the arguments to where the reading does not follow it.
fn leaks(
    i: &Instruction,
    state: &State,
    facts: &InstructionInfo,
    taken: &Taken,
    out: &mut Summary,
) {
    if is_call(i) || i.flow_control() == FlowControl::IndirectBranch {
        // Through the pointer itself.
        let why = if is_call(i) {
            "indirect-call"
        } else {
            "indirect-jump"
        };
        return out.lose(state.operand(i, 0).from(), why);
    }
    if is_system_call(i) || i.flow_control() == FlowControl::Return {
        return;
    }
    let from = made_from(i, state, facts, values_read(i, facts));
    if from == 0 {
        return;
    }
    for leak in leak(i, state, facts, taken) {
        match leak {
            Leak::Stored => out.lose(from, "stored"),
            Leak::Kept => out.left |= from,
            Leak::Instruction => out.lose(from, "instruction"),
        }
    }
}

/// The slot a plain store or a push of `i` to `to` fills, where the function alone writes it.
fn stored(i: &Instruction, state: &State, to: Value, taken: &Taken) -> Option<(SlotKey, Slot)> {
    let (value, width) = match i.mnemonic() {
        Mnemonic::Push if i.stack_pointer_increment() == -8 => (state.operand(i, 0), 8),
        Mnemonic::Mov if i.op0_kind() == OpKind::Memory => {
            let value = state.operand(i, 1);
            match i.memory_size().size() {
                8 => (value, 8),
                4 => (value.low(), 4),
                _ => return None,
            }
        }
        _ => return None,
    };
    let key = slot_key(to)?;
    taken.spares(state, key, width).then_some((
        key,
        Slot {
            value,
            width,
            fresh: true,
        },
    ))
}

/// What `i` leaves in its first operand, a general register, where it is followed.
fn made(i: &Instruction, state: &State) -> Option<Value> {
    use Mnemonic as M;
    let of = |n: u32| state.operand(i, n);
    let itself = i.op_count() == 2
        && i.op1_kind() == OpKind::Register
        && i.op0_register() == i.op1_register();
    Some(match i.mnemonic() {
        M::Xor | M::Sub if itself => Value::number(0),
        // The carry alone.
        M::Sbb if itself => Value::UNKNOWN,
        M::Lea => {
            if i.memory_base().is_gpr32() || i.memory_index().is_gpr32() {
                return None;
            }
            // A segment is no part of the address `lea` makes.
            if i.is_ip_rel_memory_operand() {
                Value::exact(Base::Image, i.ip_rel_memory_address() as i64)
            } else {
                state.address(
                    Register::DS,
                    i.memory_base(),
                    i.memory_index(),
                    (i.memory_index_scale(), i.memory_displacement64()),
                )?
            }
        }
        M::Mov if i.op0_register().size() >= 4 => of(1),
        M::Movsxd => of(1).signed_low(),
        M::Add if itself => of(0).times(2),
        M::Add => of(0).plus(of(1)),
        M::Sub => of(0).minus(of(1)),
        M::Inc => of(0).plus(Value::number(1)),
        M::Dec => of(0).plus(Value::number(-1)),
        M::Shl => {
            let by = of(1).as_number().filter(|n| (0..32).contains(n))?;
            of(0).times(1 << by)
        }
        M::Imul if i.op_count() == 3 => of(1).times(of(2).as_number()?),
        M::Imul if i.op_count() == 2 => match (of(0).as_number(), of(1).as_number()) {
            (_, Some(n)) => of(0).times(n),
            (Some(n), None) => of(1).times(n),
            _ => return None,
        },
        _ if i.condition_code() != ConditionCode::None && i.op_count() == 2 => of(0).either(of(1)),
        _ => return None,
    })
}

/// The one byte `i` leaves in the low bytes of its first operand, a vector, and how many.
fn filled(i: &Instruction, state: &State) -> Option<(u8, u32)> {
    use Mnemonic as M;
    let size = i.op0_register().size() as u32;
    let vex = i.encoding() != EncodingKind::Legacy;
    let (a, b) = if i.op_count() >= 3 { (1, 2) } else { (0, 1) };
    let register = |n: u32| (i.op_kind(n) == OpKind::Register).then(|| i.op_register(n));
    let itself = i.op_count() >= 2 && register(a).is_some() && register(a) == register(b);
    let (byte, bytes) = match i.mnemonic() {
        M::Xorps | M::Xorpd | M::Pxor | M::Vxorps | M::Vxorpd | M::Vpxor if itself => (0, size),
        M::Pcmpeqb
        | M::Pcmpeqw
        | M::Pcmpeqd
        | M::Pcmpeqq
        | M::Vpcmpeqb
        | M::Vpcmpeqw
        | M::Vpcmpeqd
        | M::Vpcmpeqq
            if itself =>
        {
            (0xff, size)
        }
        // A compare whose predicate is true of any two.
        M::Vcmpps | M::Vcmppd if itself && i.immediate8() & 0xf == 0xf => (0xff, size),
        M::Movaps
        | M::Movups
        | M::Movapd
        | M::Movupd
        | M::Movdqa
        | M::Movdqu
        | M::Vmovaps
        | M::Vmovups
        | M::Vmovapd
        | M::Vmovupd
        | M::Vmovdqa
        | M::Vmovdqu
            if i.op_count() == 2 =>
        {
            let (byte, bytes) = state.vectors[vector(register(1)?)?]?;
            (byte, bytes.min(size))
        }
        _ => return None,
    };
    // An instruction of the newer encoding clears what is above the part it names; one of the older
    // leaves it, and nothing is known of it.
    let cleared = vex && byte == 0 && bytes == size;
    Some((byte, if cleared { WHOLE } else { bytes }))
}
