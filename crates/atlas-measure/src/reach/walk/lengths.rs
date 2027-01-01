// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The constant numbers the code hands on together with an argument (atl-107.95): the two halves
//! `{pointer, number}` of a pair in the function's own frame whose address is given to a call. That
//! such a number is the length of what the pointer points at the code does not say, and neither
//! does this.
//!
//! A number in another argument register is not listed: it is as often an operation code, a flag or
//! the size of something else, beside a pointer that is only left over in its register, and nothing
//! in the code tells the one from the other.
//!
//! The walk keeps no frame slot at or above an address the function takes, for it may be written
//! through that. A pair is such a slot by its nature. So its bytes are followed here, beside the
//! walk and over its states, from the store of each half to the call: until another store covers
//! them, on any way; until a store through a pointer that may be an address taken before; and until
//! a call, where an address at or below them was given to that or an earlier one. Where two ways
//! meet, what they do not agree on is gone, but for an address one of them left 0: a pointer that is
//! not handed on there.

use iced_x86::{ConditionCode, Instruction, InstructionInfoFactory, Mnemonic, OpKind, Register};

use super::*;

/// The largest number taken for a length.
const LONGEST: u64 = 1 << 24;

/// A constant handed on with an argument, without the way to the call.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Length {
    pub argument: u8,
    pub offset: i64,
    pub bytes: u64,
    /// The instructions that set it, by address: the one that has the number or reads it from the
    /// image, and the one that stores it in the pair.
    pub set: BTreeSet<u64>,
    /// The constant's address in the image, where it is read from there.
    pub data: Option<u64>,
    /// The register of the call that has the pair's address.
    pub parameter: u8,
    pub at: u64,
    pub function: u64,
    /// The register of this function's own caller the number came in; `None` where the code of the
    /// function has it.
    input: Option<u8>,
}

/// Where a number comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Origin {
    /// The instruction that has it, or that reads it at an address of the image.
    Code { at: u64, data: Option<u64> },
    /// What the function was called with.
    Input(u8),
}

/// What a register holds on every way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Held {
    value: Value,
    /// An address that is 0 on some way.
    or_null: bool,
    /// Of a number.
    origin: Option<Origin>,
}

impl Held {
    fn of(value: Value, origin: Option<Origin>) -> Option<Held> {
        let exact = matches!(value, Value::Known { steps, .. } if steps.is_exact());
        exact.then_some(Held {
            value,
            or_null: false,
            origin: origin.filter(|_| value.as_number().is_some()),
        })
    }

    fn either(self, other: Held) -> Option<Held> {
        let null = |h: Held| h.value.as_number() == Some(0);
        let address = |h: Held| h.value.as_number().is_none();
        if self.value == other.value {
            let origin = self.origin.filter(|o| other.origin == Some(*o));
            return Some(Held {
                or_null: self.or_null || other.or_null,
                origin,
                ..self
            });
        }
        let or_null = |h: Held| Held { or_null: true, ..h };
        match (null(self), null(other)) {
            (true, false) if address(other) => Some(or_null(other)),
            (false, true) if address(self) => Some(or_null(self)),
            _ => None,
        }
    }

    /// The argument it points to and how far from its start.
    fn argument(self) -> Option<(u8, i64)> {
        match self.value {
            Value::Known {
                base: Base::Argument(a),
                offset,
                ..
            } if a < ARGUMENTS => Some((a, offset)),
            _ => None,
        }
    }

    /// The number and where it comes from.
    fn number(self) -> Option<(u64, Origin)> {
        let n = u64::try_from(self.value.as_number()?).ok()?;
        Some((n, self.origin?)).filter(|_| (1..=LONGEST).contains(&n))
    }
}

/// What one store left in the frame.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Piece {
    width: i64,
    holds: Holds,
    /// The store.
    at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Holds {
    Pointer(Held),
    Bytes(Vec<u8>, Origin),
}

/// The constant a vector register was loaded with: its bytes, and where from.
type Loaded = (Vec<u8>, Origin);

/// What is known before an instruction, beside the walk's state.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Beside {
    held: [Option<Held>; 16],
    vectors: [Option<Loaded>; 16],
    pieces: BTreeMap<SlotKey, Piece>,
    /// The lowest frame address given to a call or stored so far.
    escaped: Taken,
}

/// Everything of the frame may be written.
const ALL: Taken = Taken([i64::MIN; 3]);

impl Beside {
    fn entry(state: &State) -> Beside {
        let mut held = [None; 16];
        for (n, value) in state.registers.iter().enumerate() {
            let input = INPUTS.iter().position(|r| *r == n);
            let input = input.and_then(|i| u8::try_from(i).ok());
            held[n] = Held::of(*value, input.map(Origin::Input));
        }
        Beside {
            held,
            vectors: [const { None }; 16],
            pieces: BTreeMap::new(),
            escaped: Taken::NONE,
        }
    }

    /// `self` and what another way brings to the place `there` is the state of: whether anything
    /// changed.
    fn join(&mut self, other: &Beside, there: &State) -> bool {
        let before = self.clone();
        for (a, b) in self.held.iter_mut().zip(other.held) {
            *a = a.zip(b).and_then(|(a, b)| a.either(b));
        }
        for (a, b) in self.vectors.iter_mut().zip(&other.vectors) {
            if a != b {
                *a = None;
            }
        }
        self.pieces.retain(|key, piece| {
            other.pieces.get(key) == Some(piece) && (!key.0 || there.aligned.is_some())
        });
        for (a, b) in self.escaped.0.iter_mut().zip(other.escaped.0) {
            *a = (*a).min(b);
        }
        *self != before
    }

    /// A frame address `value` is made from is where another may write through it.
    fn escape(&mut self, value: Value) {
        match value {
            Value::Known {
                base: Base::Frame | Base::Aligned,
                ..
            } => self.escaped.add(value),
            v if v.from() & FRAME != 0 => self.escaped = ALL,
            _ => {}
        }
    }

    /// Code not followed may have written through every address it has.
    fn written_elsewhere(&mut self, state: &State) {
        let escaped = self.escaped;
        self.pieces
            .retain(|key, piece| escaped.spares(state, *key, piece.width));
    }

    /// A write of `width` bytes at `to` (`None`: of any number).
    fn overwrite(&mut self, state: &State, to: Value, width: Option<u64>) {
        let Some((aligned, offset)) = slot_key(to) else {
            let own = matches!(
                to,
                Value::Known {
                    base: Base::Argument(_) | Base::Image,
                    ..
                }
            );
            if to.from() & FRAME != 0 {
                self.pieces.clear();
            } else if !own {
                self.written_elsewhere(state);
            }
            return;
        };
        let (least, most) = state.bounds((aligned, offset));
        let end = |from: i64| width.map_or(i64::MAX, |w| from.saturating_add_unsigned(w));
        self.pieces.retain(|key, piece| {
            if key.0 == aligned {
                return key.1.saturating_add(piece.width) <= offset || end(offset) <= key.1;
            }
            let (from, to) = state.bounds(*key);
            to.saturating_add(piece.width) <= least || end(most) <= from
        });
    }
}

/// Whether `i` moves its second operand to its first as it is, all of the first's bytes.
pub(super) fn is_load(i: &Instruction) -> bool {
    use Mnemonic as M;
    i.op_count() == 2
        && i.op0_kind() == OpKind::Register
        && matches!(
            i.mnemonic(),
            M::Mov
                | M::Movaps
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
        )
}

/// What `i` loads of the image's constant data.
fn constant(code: &Code, i: &Instruction) -> Option<Loaded> {
    if !is_load(i) || !i.is_ip_rel_memory_operand() || is_a_threads(i.memory_segment()) {
        return None;
    }
    let from = i.ip_rel_memory_address();
    let bytes = code.constant(from, i.memory_size().size())?;
    let origin = Origin::Code {
        at: i.ip(),
        data: Some(from),
    };
    Some((bytes.to_vec(), origin))
}

fn little(bytes: &[u8]) -> Option<u64> {
    let mut all = [0; 8];
    all.get_mut(..bytes.len())?.copy_from_slice(bytes);
    Some(u64::from_le_bytes(all))
}

/// What the store `i` puts in the frame, where it is a pointer or a constant.
fn piece(i: &Instruction, state: &State, beside: &Beside) -> Option<Piece> {
    let width = i.memory_size().size();
    let holds = match i.op1_kind() {
        _ if !is_store(i) => return None,
        OpKind::Register => {
            let r = i.op1_register();
            if let Some(v) = vector(r) {
                let (bytes, origin) = beside.vectors[v].as_ref()?;
                Holds::Bytes(bytes.get(..width)?.to_vec(), *origin)
            } else if r.is_gpr() && r.size() == width && width == 8 {
                let held = beside.held[r.full_register().number()]?;
                match (held.argument(), held.number()) {
                    (Some(_), _) => Holds::Pointer(held),
                    (None, Some((n, origin))) => Holds::Bytes(n.to_le_bytes().to_vec(), origin),
                    _ => return None,
                }
            } else {
                return None;
            }
        }
        _ => {
            let n = state.operand(i, 1).as_number()?;
            let origin = Origin::Code {
                at: i.ip(),
                data: None,
            };
            Holds::Bytes(n.to_le_bytes().get(..width)?.to_vec(), origin)
        }
    };
    Some(Piece {
        width: i64::try_from(width).ok()?,
        holds,
        at: i.ip(),
    })
}

/// What `i` leaves in the register `n`, `after` being the walk's state behind it.
fn left_in(code: &Code, i: &Instruction, n: usize, beside: &Beside, after: &State) -> Option<Held> {
    let to = i.op0_register();
    let first = i.op_count() > 0
        && i.op0_kind() == OpKind::Register
        && to.is_gpr()
        && to.full_register().number() == n;
    if !first || to.size() < 4 {
        return Held::of(after.registers[n], None);
    }
    let from = (i.op_count() == 2 && i.op1_kind() == OpKind::Register)
        .then(|| i.op1_register())
        .filter(|r| r.is_gpr() && r.size() == to.size());
    let source = from.and_then(|r| beside.held[r.full_register().number()]);
    if i.mnemonic() == Mnemonic::Mov && from.is_some() {
        return if to.size() == 8 {
            source
        } else {
            // The low half: of a number that fits, the number; of an address nothing.
            Held::of(after.registers[n], source.and_then(|s| s.origin))
        };
    }
    if i.mnemonic() == Mnemonic::Mov && i.op1_kind() != OpKind::Memory {
        let origin = Origin::Code {
            at: i.ip(),
            data: None,
        };
        return Held::of(after.registers[n], Some(origin));
    }
    if let Some((bytes, origin)) = constant(code, i) {
        let n = i64::try_from(little(&bytes)?).ok()?;
        return Held::of(Value::number(n), Some(origin));
    }
    // A conditional move: either of the two.
    if i.condition_code() != ConditionCode::None && to.size() == 8 && from.is_some() {
        return beside.held[n]?.either(source?);
    }
    Held::of(after.registers[n], None)
}

impl Reader<'_> {
    /// The constants the function hands on with an argument, over the walk's `states` of it.
    pub(super) fn lengths(
        &mut self,
        start: u64,
        body: &BTreeMap<u64, Instruction>,
        states: &BTreeMap<u64, State>,
        taken: &Taken,
        out: &mut Summary,
    ) {
        // Every string instruction is taken to go upward, and behind `std` it does not.
        if body.values().any(|i| i.mnemonic() == Mnemonic::Std) {
            return;
        }
        // Nothing is handed on where nothing is called and no way leaves the function.
        let calls = body.values().any(|i| {
            let branches = i.is_jmp_short_or_near() || i.is_jcc_short_or_near();
            is_call(i)
                || i.flow_control() == FlowControl::IndirectBranch
                || (branches && !body.contains_key(&i.near_branch_target()))
        });
        let Some(first) = states.get(&start).filter(|_| calls) else {
            return;
        };
        let mut before = BTreeMap::from([(start, Beside::entry(first))]);
        let mut pending = BTreeSet::from([start]);
        let mut info = InstructionInfoFactory::new();
        while let Some(at) = pending.pop_first() {
            let (Some(i), Some(state)) = (body.get(&at), states.get(&at)) else {
                continue;
            };
            let mut after = state.clone();
            self.step(&mut info, start, i, &mut after, taken, &mut taken.clone());
            let beside = self.after(&mut info, i, state, &after, before[&at].clone());
            for to in successors(i, &after) {
                let Some(there) = states.get(&to) else {
                    continue;
                };
                let changed = match before.get_mut(&to) {
                    Some(b) => b.join(&beside, there),
                    None => {
                        before.insert(to, beside.clone());
                        true
                    }
                };
                if changed {
                    pending.insert(to);
                }
            }
        }
        for (at, beside) in &before {
            let i = &body[at];
            let leaves = successors(i, &states[at])
                .into_iter()
                .any(|to| !body.contains_key(&to));
            if is_call(i) || leaves || i.flow_control() == FlowControl::IndirectBranch {
                self.handed_with(start, i, &states[at], beside, out);
            }
        }
    }

    /// `beside` after `i`, the walk's states before and behind it `state` and `after`.
    fn after(
        &self,
        info: &mut InstructionInfoFactory,
        i: &Instruction,
        state: &State,
        after: &State,
        beside: Beside,
    ) -> Beside {
        let facts = info.info(i);
        let mut out = beside.clone();
        let call = is_call(i) || is_system_call(i);
        let writes_memory = facts
            .used_memory()
            .iter()
            .any(|m| writes(m.access()) && i.mnemonic() != Mnemonic::Lea);
        for m in facts.used_memory() {
            if !writes(m.access()) || i.mnemonic() == Mnemonic::Lea {
                continue;
            }
            let Some(to) = state.place(i, m) else {
                continue;
            };
            let width = match repeat(i, state, element(i, m)) {
                Repeat::Once(n) | Repeat::Times(n) => Some(n),
                Repeat::Unknown => None,
            };
            out.overwrite(state, to, width);
            if let (Some(key), true) = (slot_key(to), surely(m.access())) {
                if let Some(piece) = piece(i, state, &beside) {
                    out.pieces.insert(key, piece);
                }
            }
        }
        // An address that goes to memory or to a register not followed may be written through.
        let elsewhere = facts
            .used_registers()
            .iter()
            .any(|r| writes(r.access()) && !r.register().is_gpr());
        if (writes_memory || elsewhere) && !call {
            for n in numbers(values_read(i, facts)) {
                out.escape(state.registers[n]);
            }
        }
        if call {
            for value in state.inputs() {
                out.escape(value);
            }
            out.written_elsewhere(state);
            // What is below the stack pointer is the callee's.
            let top = slot_key(state.registers[RSP]);
            out.pieces.retain(|key, _| {
                top.is_some_and(|top| {
                    if key.0 == top.0 {
                        key.1 >= top.1
                    } else {
                        state.bounds(*key).0 >= state.bounds(top).1
                    }
                })
            });
            for r in VOLATILE {
                out.held[r] = None;
            }
            out.vectors = [const { None }; 16];
            return out;
        }
        if i.mnemonic() == Mnemonic::And && i.op0_register() == Register::RSP {
            out.pieces.retain(|key, _| !key.0);
        }
        for r in facts.used_registers() {
            if !writes(r.access()) {
                continue;
            }
            if r.register().is_gpr() {
                let n = r.register().full_register().number();
                out.held[n] = left_in(self.code, i, n, &beside, after);
            } else if let Some(v) = vector(r.register()) {
                out.vectors[v] = constant(self.code, i).filter(|_| {
                    i.op0_kind() == OpKind::Register && vector(i.op0_register()) == Some(v)
                });
            }
        }
        out
    }

    /// What goes with an argument to the call `i`, or the jump out of the function.
    fn handed_with(
        &mut self,
        start: u64,
        i: &Instruction,
        state: &State,
        beside: &Beside,
        out: &mut Summary,
    ) {
        let Some(target) = self.target(i) else {
            return;
        };
        let inputs = INPUTS.map(|r| beside.held[r]);
        let mut passed = PASSED;
        let mut callee = None;
        match &target {
            Target::Import(nid, library) => {
                passed = self.taken(nid, library.as_deref());
            }
            Target::Function(to) if self.rings.get(to) != self.rings.get(&start) => {
                let mut constants = [None; ARGUMENTS as usize];
                for (constant, value) in constants.iter_mut().zip(state.inputs()) {
                    *constant = value.as_number();
                }
                callee = Some(self.summary(*to, constants));
            }
            _ => {}
        }
        let mut found = Vec::new();
        if let Some(callee) = &callee {
            // What it hands on of what it is given here.
            for (length, chain) in &callee.lengths {
                let Some((argument, offset)) =
                    inputs[usize::from(length.argument)].and_then(Held::argument)
                else {
                    continue;
                };
                let mut length = Length {
                    argument,
                    offset: offset.wrapping_add(length.offset),
                    ..length.clone()
                };
                if let Some(input) = length.input {
                    let Some((_, origin)) = inputs[usize::from(input)].and_then(Held::number)
                    else {
                        continue;
                    };
                    length.from(origin);
                }
                let way = std::iter::once(i.ip()).chain(chain.iter().copied());
                found.push((length, way.collect()));
            }
        }
        // A pair is stored for a call: a jump out of the function leaves its frame behind.
        let passed = if is_call(i) { passed } else { 0 };
        for (n, held) in inputs.iter().enumerate().take(passed) {
            let Some(key) = held.and_then(|h| slot_key(h.value)) else {
                continue;
            };
            let pointer = beside.pieces.get(&key).map(|p| &p.holds);
            let number = beside.pieces.get(&(key.0, key.1 + 8));
            let (Some(Holds::Pointer(pointer)), Some(number)) = (pointer, number) else {
                continue;
            };
            let (Some((argument, offset)), Holds::Bytes(bytes, origin)) =
                (pointer.argument(), &number.holds)
            else {
                continue;
            };
            // The whole second half: what is above a shorter store is not known.
            let Some(bytes) = bytes.get(..8).and_then(little) else {
                continue;
            };
            if !(1..=LONGEST).contains(&bytes) {
                continue;
            }
            let mut length = Length {
                argument,
                offset,
                bytes,
                set: BTreeSet::from([number.at]),
                data: None,
                parameter: n as u8,
                at: i.ip(),
                function: start,
                input: None,
            };
            length.from(*origin);
            found.push((length, Vec::new()));
        }
        for (length, chain) in found {
            out.lengthen(length, chain);
        }
    }
}

impl Length {
    /// Its number comes from `origin`.
    fn from(&mut self, origin: Origin) {
        match origin {
            Origin::Code { at, data } => {
                self.set.insert(at);
                self.data = data;
                self.input = None;
            }
            Origin::Input(n) => self.input = Some(n),
        }
    }

    /// Whether the code read has the number, and not a caller of it.
    pub fn is_set(&self) -> bool {
        self.input.is_none()
    }
}

impl Summary {
    fn lengthen(&mut self, length: Length, chain: Chain) {
        let there = self.lengths.entry(length).or_insert_with(|| chain.clone());
        if shorter(&chain, there) {
            *there = chain;
        }
    }
}
