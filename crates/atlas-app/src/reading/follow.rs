// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Whether an instruction compares a field of the structure an import was given with a number
//! (atl-107.96), read from the code and never run.
//!
//! The code is read by `atlas_measure::reach` alone: what each register and frame slot holds, where
//! an instruction writes, what a call leaves and where the code goes on. On top of that reading this
//! one keeps two things: which bytes of a structure may still be what the import gave, and which
//! registers hold bytes loaded from it. A third thing guards the first: which registers may hold an
//! address of the structure that code not read handed back.
//!
//! An address holds only where every way to an instruction agrees on it. That the field holds what
//! the import gave needs one way where the function has the structure in its own frame and sets the
//! whole field to zero on the others: a buffer is often cleared where the call is skipped, and in no
//! bit that is tested can a zero be seen. Any other write of the field counts on any way: of another
//! value, in a function that is handed the structure, and in all code that is not read.
//!
//! A call that is not read may write whatever it is given an address of, and is taken to keep none
//! of them. A function that has the structure of an argument filled is read as each caller in the
//! image calls it. Read alone, the structure may be anywhere but in the function's own frame: its
//! other arguments may point to it, it may be the image's own data, and its address may be in memory.
//! What is not followed (an address or a loaded value kept in memory, an index, a shift, a function
//! that hands the structure to its own caller) is said, never guessed. Nothing is shown in a function
//! with a jump that is not followed and may stay in it ([`super::ways`]), as one through a jump table:
//! the ways behind it lead to instructions that are read, and are not seen.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use atlas_image::callsites::{Class, Direct};
use atlas_measure::reach::{walk, Base, Code, Known, Reader, Target, Value};
use iced_x86::{
    ConditionCode, FlowControl, Instruction, InstructionInfo, InstructionInfoFactory, Mnemonic,
    OpAccess, OpKind, Register, RflagsBits,
};

/// The registers that pass arguments, the first of what a call finds ([`walk::State::inputs`]).
const PASSED: usize = 6;
/// The registers of [`walk::State::inputs`], in its order: the arguments, and the others that a
/// function read for its caller alone may find something in.
const INPUTS: [Register; 9] = [
    Register::RDI,
    Register::RSI,
    Register::RDX,
    Register::RCX,
    Register::R8,
    Register::R9,
    Register::RAX,
    Register::R10,
    Register::R11,
];
/// The registers a call returns in.
const RETURNED: u16 = 1 << 0 | 1 << 2;
/// Those a call leaves as they were: rbx, rbp and r12 to r15.
const KEPT: u16 = 0xf028;
/// How deep functions are followed into, and how many readings of functions one question takes.
const DEEPEST: usize = 48;
const MOST: usize = 4096;
/// How many readings one function takes of those: a function that calls itself with another address
/// each time has no end of them.
const EACH: usize = 64;
/// At how many addresses a function may have structures filled.
const FILLED: usize = 64;
/// How many instructions after a compare its flags are looked for in.
const FLAGS: usize = 16;

/// A field, and the imports that are given the structure it is of.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Field {
    pub(crate) offset: u64,
    /// Its bytes, 8 at most.
    pub(crate) width: u32,
    /// The structure's bytes, where they are known.
    pub(crate) size: Option<u64>,
    pub(crate) library: String,
    /// Each function by its NID, with the integer argument that points to the structure.
    pub(crate) takers: BTreeSet<(String, u8)>,
}

impl Field {
    /// How far from its start an address is still one of the structure.
    fn reach(&self) -> i64 {
        let least = self.offset + u64::from(self.width);
        i64::try_from(self.size.unwrap_or(0).max(least)).unwrap_or(i64::MAX)
    }

    pub(crate) fn mask(&self) -> u64 {
        low(self.width)
    }

    /// Every byte of it, a bit each.
    fn whole(&self) -> u8 {
        low(self.width)
            .to_le_bytes()
            .map(|b| b & 1)
            .iter()
            .rev()
            .fold(0, |m, b| m << 1 | b)
    }

    /// The place in the field of the byte `at` of the structure.
    fn byte(&self, at: i64) -> Option<u32> {
        let into = at.checked_sub_unsigned(self.offset)?;
        u32::try_from(into).ok().filter(|n| *n < self.width)
    }
}

/// What the code shows of an instruction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Shown {
    /// It compares the field with this number, in the field's own bits.
    Number(u64),
    /// It does something else, as is shown.
    Not(String),
    /// What it compares was not followed, and why.
    NotFollowed(String),
}

/// The low `bytes` bytes.
fn low(bytes: u32) -> u64 {
    if bytes >= 8 {
        u64::MAX
    } else {
        (1 << (8 * bytes)) - 1
    }
}

/// Every address one structure is known by where it starts: a function may be given it twice.
type Names = BTreeSet<(Base, i64)>;

/// What is known of the field's bytes, a bit each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
struct Bytes {
    /// On one way at least they hold what an import gave.
    given: u8,
    /// On one way at least something else may have written them, which no other way makes good.
    spoiled: u8,
    /// On one way at least the function that has the structure in its frame set all of them to zero.
    cleared: bool,
}

impl Bytes {
    const SPOILED: Bytes = Bytes {
        given: 0,
        spoiled: u8::MAX,
        cleared: false,
    };
    const CLEARED: Bytes = Bytes {
        given: 0,
        spoiled: 0,
        cleared: true,
    };

    fn either(self, other: Bytes) -> Bytes {
        Bytes {
            given: self.given | other.given,
            spoiled: self.spoiled | other.spoiled,
            cleared: self.cleared | other.cleared,
        }
    }

    fn are_given(self, bit: u8) -> bool {
        self.given & !self.spoiled & bit != 0
    }
}

/// What is known of a structure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
struct Given {
    bytes: Bytes,
    /// An address of it is somewhere that is not followed: any call that is not read may write it,
    /// and so may a write through a pointer nothing is known of.
    loose: bool,
    /// Nothing says where it is but the argument it was filled through: it may be the image's own
    /// data or a thread's, too.
    anywhere: bool,
    /// The general registers, a bit each, that may hold an address of it, or something made from
    /// one, that a call handed back: `atlas_measure::reach` does not say so of a structure on the
    /// stack.
    strays: u16,
    /// What a value is made from ([`Value::from`]) that may be an address of it: the arguments the
    /// function was given one in, in a way its caller does not know.
    bases: u16,
}

/// An address of the image's own data, or one written out as a number.
fn is_fixed(value: Value) -> bool {
    matches!(
        value,
        Value::Known {
            base: Base::Image | Base::Number,
            ..
        }
    )
}

/// A structure a call gives on: its names here, those in the function called, and the registers that
/// may have an address of it in a way not known.
type Passed = (Names, Names, u16);

/// The structures of the kind. One of no name is known to be there, and at no address.
type Objects = BTreeMap<Names, Given>;

/// `objects` and what another way brings.
fn join(objects: &mut Objects, other: &Objects) {
    for (names, given) in other {
        let there = objects.entry(names.clone()).or_default();
        there.bytes = there.bytes.either(given.bytes);
        there.loose |= given.loose;
        there.anywhere |= given.anywhere;
        there.strays |= given.strays;
        there.bases |= given.bases;
    }
}

/// What a register was loaded from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// So far into a structure, whose field's bytes were these.
    Object { offset: i64, given: Bytes },
    /// Another address.
    Elsewhere { base: Base, offset: i64 },
}

/// One byte of a register or of a memory operand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Byte {
    /// The byte so far from the place it was loaded from.
    Loaded(u8),
    /// The sign of that byte, eight times.
    Sign(u8),
    Zero,
    Unknown,
}

/// A register some of whose bytes were loaded and not changed since.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Held {
    place: Place,
    bytes: [Byte; 8],
}

impl Held {
    fn either(self, other: Held) -> Option<Held> {
        let place = match (self.place, other.place) {
            (a, b) if a == b => a,
            (
                Place::Object { offset, given },
                Place::Object {
                    offset: o,
                    given: g,
                },
            ) if offset == o => Place::Object {
                offset,
                given: given.either(g),
            },
            _ => return None,
        };
        (self.bytes == other.bytes).then_some(Held { place, ..self })
    }

    /// Its low `from` bytes in a register written `to` bytes wide, the rest of what is written
    /// their sign or nothing.
    fn moved(self, from: usize, to: usize, signed: bool) -> Held {
        let fill = match self.bytes[from - 1] {
            _ if !signed => Byte::Zero,
            Byte::Loaded(n) | Byte::Sign(n) => Byte::Sign(n),
            other => other,
        };
        // A write of four bytes clears the rest; one of fewer leaves what was there.
        let above = if to >= 4 { Byte::Zero } else { Byte::Unknown };
        let mut bytes = [above; 8];
        bytes[..to].fill(fill);
        bytes[..from.min(to)].copy_from_slice(&self.bytes[..from.min(to)]);
        Held { bytes, ..self }
    }
}

/// What this reading adds to what holds before an instruction.
#[derive(Debug, Clone, PartialEq, Eq)]
struct State {
    held: [Option<Held>; 16],
    /// How many low bytes of each vector register are zero.
    zeros: [u32; 16],
    objects: Objects,
}

impl State {
    /// `i` and no call: the vectors it writes hold nothing known, but one it makes zero from itself.
    fn track_zeros(&mut self, i: &Instruction, facts: &InstructionInfo) {
        use Mnemonic as M;
        let written = facts.used_registers().iter();
        for r in written.filter(|r| walk::writes(r.access())) {
            if let Some(n) = vector(r.register()).filter(|n| *n < 16) {
                self.zeros[n] = 0;
            }
        }
        // The newer encoding clears all of the register, the older one 16 bytes.
        let (from, low) = match i.mnemonic() {
            M::Xorps | M::Xorpd | M::Pxor => (0, 16),
            M::Vxorps | M::Vxorpd | M::Vpxor => (1, 64),
            _ => return,
        };
        let itself = i.op_kind(from + 1) == OpKind::Register
            && i.op_register(from) == i.op_register(from + 1);
        if let Some(n) = vector(i.op0_register()).filter(|n| itself && *n < 16) {
            self.zeros[n] = low;
        }
    }

    /// Whether `i` is a plain store of nothing but zeros: those that are read here, and no other.
    fn stores_zero(&self, i: &Instruction, before: &walk::State) -> bool {
        use Mnemonic as M;
        if i.op_count() != 2 || i.op0_kind() != OpKind::Memory {
            return false;
        }
        let size = i.memory_size().size() as u32;
        let from = i.op1_register();
        match i.mnemonic() {
            M::Mov if i.op1_kind() != OpKind::Register => i.immediate(1) & low(size) == 0,
            M::Mov => full(from).filter(|_| !is_high(from)).is_some_and(|n| {
                let number = before.register(n).as_number();
                number.is_some_and(|number| number as u64 & low(size) == 0)
            }),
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
            | M::Vmovdqu => {
                let zeros = vector(from).and_then(|n| self.zeros.get(n));
                zeros.is_some_and(|zeros| *zeros >= size)
            }
            _ => false,
        }
    }

    fn join(&mut self, other: &State) -> bool {
        let before = self.clone();
        for (a, b) in self.held.iter_mut().zip(other.held) {
            *a = a.and_then(|a| a.either(b?));
        }
        for (a, b) in self.zeros.iter_mut().zip(other.zeros) {
            *a = (*a).min(b);
        }
        join(&mut self.objects, &other.objects);
        *self != before
    }

    fn load(&self, at: (Base, i64), size: usize, field: &Field) -> Held {
        let named = self.objects.iter().flat_map(|(names, given)| {
            let names = names.iter().filter(|name| name.0 == at.0);
            names.map(move |name| (at.1.checked_sub(name.1), given.bytes))
        });
        let inside = named.filter_map(|(into, given)| Some((into?, given)));
        let nearest = inside
            .filter(|(into, _)| (0..field.reach()).contains(into))
            .min();
        let mut bytes = [Byte::Unknown; 8];
        for (n, byte) in (0u8..).zip(bytes.iter_mut().take(size)) {
            *byte = Byte::Loaded(n);
        }
        Held {
            place: match nearest {
                Some((offset, given)) => Place::Object { offset, given },
                None => Place::Elsewhere {
                    base: at.0,
                    offset: at.1,
                },
            },
            bytes,
        }
    }

    /// The bytes of operand `n`, with how many it has.
    fn operand(
        &self,
        i: &Instruction,
        n: u32,
        before: &walk::State,
        field: &Field,
    ) -> Option<(Held, usize)> {
        match i.op_kind(n) {
            OpKind::Register => {
                let r = i.op_register(n);
                let held = self.held[full(r)?]?;
                let mut bytes = held.bytes;
                bytes.rotate_left(usize::from(is_high(r)));
                Some((Held { bytes, ..held }, r.size()))
            }
            OpKind::Memory => {
                let size = i.memory_size().size();
                let at = exact(before.operand_address(i)?)?;
                (1..=8)
                    .contains(&size)
                    .then(|| (self.load(at, size, field), size))
            }
            _ => None,
        }
    }
}

fn exact(value: Value) -> Option<(Base, i64)> {
    match value {
        Value::Known {
            base,
            offset,
            steps,
            ..
        } if steps.is_exact() && base != Base::Number => Some((base, offset)),
        _ => None,
    }
}

/// Nothing says which address it is, or that it is none: a multiple of an unknown number too.
fn is_unknown(value: Value) -> bool {
    match value {
        Value::Unknown { .. } => true,
        Value::Known { base, steps, .. } => base == Base::Number && !steps.is_exact(),
    }
}

/// The number of the vector register `r` is of.
fn vector(r: Register) -> Option<usize> {
    r.is_vector_register().then(|| r.full_register().number())
}

/// Whether an address in the segment `r` is one of a thread's own data.
fn is_a_threads(r: Register) -> bool {
    matches!(r, Register::FS | Register::GS)
}

fn is_high(r: Register) -> bool {
    matches!(r, Register::AH | Register::BH | Register::CH | Register::DH)
}

/// The number of the full register `r` is of.
fn full(r: Register) -> Option<usize> {
    r.is_gpr().then(|| r.full_register().number())
}

/// What is known before each instruction of a function that is reached, and the structures as the
/// function leaves them.
struct Flow {
    before: BTreeMap<u64, State>,
    exit: Objects,
}

/// The code of an image, read for one [`Field`].
pub(crate) struct Follow<'a> {
    reader: Reader<'a>,
    /// Each function's end by its start.
    ends: BTreeMap<u64, u64>,
    field: &'a Field,
    /// The functions that call or jump to each function, itself left out: none of a call that lies
    /// in no function known.
    callers: BTreeMap<u64, BTreeSet<u64>>,
    /// Where the structures start that each function has an import fill, by a function it calls
    /// too: each is one from the function's start on, for its address may go somewhere before.
    filled: BTreeMap<u64, Names>,
    known: HashMap<u64, Rc<Known>>,
    /// The first jump of each function that is not followed and may stay in it.
    stays: HashMap<u64, Option<u64>>,
    /// How often each function was read.
    times: HashMap<u64, usize>,
    flows: BTreeMap<(u64, Objects), Option<Rc<Flow>>>,
}

/// How an instruction compares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Compare {
    /// With the bits of a mask.
    Bits(u64),
    /// Of the whole operand.
    Equal(u64),
    /// Of the operand's sign.
    Sign,
}

impl<'a> Follow<'a> {
    /// `code` is the image's, of the functions `functions`, held to the ceilings that are measured:
    /// an import with none may take every register, whatever was left there. `calls` are the places
    /// that refer to a function.
    pub(crate) fn new(
        code: &'a Code,
        functions: &[(u64, u64)],
        calls: &[Direct],
        field: &'a Field,
    ) -> Self {
        let mut callers: BTreeMap<u64, BTreeSet<u64>> = BTreeMap::new();
        for call in calls.iter().filter(|call| call.class != Class::Ref) {
            let by = call.function.map(|(start, _)| start);
            if by != Some(call.target) {
                callers.entry(call.target).or_default().extend(by);
            }
        }
        Follow {
            reader: Reader::new(code),
            ends: functions.iter().copied().collect(),
            field,
            callers,
            filled: BTreeMap::new(),
            known: HashMap::new(),
            stays: HashMap::new(),
            times: HashMap::new(),
            flows: BTreeMap::new(),
        }
    }

    /// The function that `at` lies in.
    fn function_of(&self, at: u64) -> Option<u64> {
        let (start, end) = self.ends.range(..=at).next_back()?;
        (at < *end).then_some(*start)
    }

    fn known(&mut self, start: u64) -> Rc<Known> {
        if let Some(made) = self.known.get(&start) {
            return Rc::clone(made);
        }
        let made = Rc::new(self.reader.known(start));
        self.known.insert(start, Rc::clone(&made));
        made
    }

    /// Where the function at `start` has a jump that may lead to any instruction of it.
    fn stays(&mut self, start: u64) -> Option<u64> {
        if let Some(found) = self.stays.get(&start) {
            return *found;
        }
        let known = self.known(start);
        let found = super::ways::staying(&self.reader, &known, start).pop_first();
        self.stays.insert(start, found);
        found
    }

    /// Whether what starts at `to` may cover the structure `names`, or is an address in it.
    fn points_to(&self, before: &walk::State, to: Value, names: &Names, given: &Given) -> bool {
        let inside = |name: &(Base, i64)| {
            exact(to).is_some_and(|(base, at)| {
                base == name.0 && (0..self.field.reach()).contains(&at.saturating_sub(name.1))
            })
        };
        let last = self.field.offset as i64 + i64::from(self.field.width) - 1;
        to.from() & given.bases != 0
            || given.anywhere && is_fixed(to)
            || names.iter().any(|name| {
                inside(name) || before.may_cover(to, None, (name.0, name.1.saturating_add(last)))
            })
    }

    /// `width` bytes written from `to` on, `surely` or not: the code's own. `zero`: all are 0.
    fn write(
        &self,
        before: &walk::State,
        (to, width, surely): (Value, Option<u64>, bool),
        zero: bool,
        objects: &mut Objects,
    ) {
        for (names, given) in objects {
            if given.loose && is_unknown(to)
                || given.anywhere && is_fixed(to)
                || to.from() & given.bases != 0
            {
                given.bytes = Bytes::SPOILED;
            }
            let own = names
                .iter()
                .all(|name| matches!(name.0, Base::Frame | Base::Aligned));
            let at = exact(to).filter(|_| own && surely && zero && !names.is_empty());
            let clears = at.is_some_and(|(base, at)| {
                let end = width.map_or(at, |w| at.saturating_add_unsigned(w));
                let mut names = names.iter().filter(|name| name.0 == base);
                names.any(|name| {
                    let first = name.1.saturating_add_unsigned(self.field.offset);
                    at <= first && first.saturating_add(self.field.width.into()) <= end
                })
            });
            if clears {
                given.bytes = Bytes::CLEARED;
                continue;
            }
            for n in 0..self.field.width {
                let into = self.field.offset as i64 + i64::from(n);
                let covers = |name: &(Base, i64)| {
                    before.may_cover(to, width, (name.0, name.1.saturating_add(into)))
                };
                if names.iter().any(covers) {
                    given.bytes.spoiled |= 1 << n;
                }
            }
        }
    }

    /// Whether the input `n` may still hold an address of the structure that
    /// an earlier call was given: a compiler that knows what that call leaves need not set it again.
    fn left_in(before: &walk::State, n: usize, names: &Names, given: &Given) -> bool {
        made_of(before.left_by_calls(INPUTS[n].number()), names, given)
    }

    /// The registers, of the first `inputs`, that may be an address of the structure and are not
    /// known to be which: by the bits of their registers.
    fn astray(&self, before: &walk::State, inputs: usize, names: &Names, given: &Given) -> u16 {
        let values = before.inputs();
        (0..inputs).fold(0, |all, n| {
            let bit = 1 << INPUTS[n].number();
            let value = values[n];
            let may = given.strays & bit != 0
                || exact(value).is_none_or(|(base, _)| names.iter().all(|n| n.0 != base))
                    && self.points_to(before, value, names, given)
                || given.loose && is_unknown(value)
                || Self::left_in(before, n, names, given);
            all | if may { bit } else { 0 }
        })
    }

    /// Code that is not read is given the first `arguments` arguments and `others`, and returns:
    /// what it was given it may write, and hand back.
    fn unread(
        &self,
        before: &walk::State,
        arguments: usize,
        others: &[Value],
        objects: &mut Objects,
    ) {
        let inputs = before.inputs();
        for (names, given) in objects {
            let mut values = inputs[..arguments].iter().chain(others);
            let reached = given.loose
                || self.astray(before, arguments, names, given) != 0
                || values.any(|v| self.points_to(before, *v, names, given));
            given.strays &= KEPT;
            if reached {
                given.bytes = Bytes::SPOILED;
                given.strays |= RETURNED;
            }
        }
    }

    /// What every call does before the code it goes to.
    fn leave(i: &Instruction, before: &walk::State, objects: &mut Objects) {
        let top = exact(before.register(Register::RSP.number()));
        let words = before.words(walk::is_call(i));
        for (names, given) in objects {
            // Below the stack pointer a call writes what it likes.
            let below = |top: (Base, i64)| {
                let mut names = names.iter();
                names.any(|name| name.0 == top.0 && name.1 < top.1)
            };
            if top.is_some_and(below) {
                given.bytes = Bytes::SPOILED;
            }
            // An address among the arguments on the stack is found there by a load.
            given.loose |= made_of(words, names, given);
        }
    }

    /// The structures as a function finds them that is called in `before`, each beside its names
    /// here: those an argument has an address of, by each that has, those one may have an address of
    /// in a way not known, with these registers, and those any code may find.
    fn passed(&self, before: &walk::State, objects: &Objects) -> Vec<Passed> {
        let inputs = before.inputs();
        let mut out = Vec::new();
        for (names, given) in objects {
            let mut there = Names::new();
            for (n, value) in (0u8..).zip(inputs) {
                let Some((base, at)) = exact(value) else {
                    continue;
                };
                for name in names.iter().filter(|name| name.0 == base) {
                    there.insert((Base::Argument(n), name.1.wrapping_sub(at)));
                }
            }
            let astray = self.astray(before, INPUTS.len(), names, given);
            if !there.is_empty() || given.loose || astray != 0 {
                out.push((names.clone(), there, astray));
            }
        }
        out
    }

    /// The structures of `passed` as the function called finds them.
    fn inside(passed: &[Passed], objects: &Objects) -> Objects {
        let mut inside = Objects::new();
        for (here, there, strays) in passed {
            let argument = |n: &usize| *strays & 1 << INPUTS[*n].number() != 0;
            let bases = (0..INPUTS.len()).filter(argument);
            let given = Given {
                strays: 0,
                bases: bases.fold(0, |all, n| {
                    all | Value::exact(Base::Argument(n as u8), 0).from()
                }),
                ..objects[here]
            };
            join(&mut inside, &Objects::from([(there.clone(), given)]));
        }
        inside
    }

    /// The structures after the call, or the jump out of the function, at `i`.
    fn call(&mut self, i: &Instruction, before: &walk::State, objects: &mut Objects, depth: usize) {
        Self::leave(i, before, objects);
        match self.reader.target(i) {
            Some(Target::Import(nid, library)) => {
                let taken = self.reader.taken(&nid, library.as_deref());
                self.unread(before, taken, &[], objects);
                for name in self.fills(i, before) {
                    self.give(name, objects);
                }
            }
            Some(Target::Function(start)) => {
                let passed = self.passed(before, objects);
                let mut left = Objects::new();
                if !passed.is_empty() {
                    let inside = Self::inside(&passed, objects);
                    if let Some(flow) = self.flow(start, &inside, depth + 1) {
                        left.clone_from(&flow.exit);
                    }
                }
                for given in objects.values_mut() {
                    given.strays &= KEPT;
                }
                for (here, there, _) in passed {
                    // One that is not read, as a function inside itself, may write there.
                    let unread = Given {
                        bytes: Bytes::SPOILED,
                        strays: RETURNED,
                        ..Given::default()
                    };
                    let left = left.get(&there).copied().unwrap_or(unread);
                    if let Some(given) = objects.get_mut(&here) {
                        given.bytes.given &= left.bytes.given;
                        given.bytes.spoiled |= left.bytes.spoiled;
                        given.loose |= left.loose;
                        given.strays |= left.strays;
                    }
                }
            }
            _ => self.unread(before, PASSED, &[], objects),
        }
    }

    /// Where the structures start that the call or jump at `i` has an import fill. One in the
    /// image's own data is left out: any code of the image may write it.
    fn fills(&self, i: &Instruction, before: &walk::State) -> Names {
        let Some(Target::Import(nid, library)) = self.reader.target(i) else {
            return Names::new();
        };
        if library.as_deref() != Some(self.field.library.as_str()) {
            return Names::new();
        }
        (0u8..)
            .zip(before.inputs())
            .take(PASSED)
            .filter(|(n, _)| self.field.takers.contains(&(nid.clone(), *n)))
            .filter_map(|(_, value)| exact(value))
            .filter(|(base, _)| *base != Base::Image)
            .collect()
    }

    /// Finds [`Self::filled`] of every function that has a structure filled, from `callers`, those
    /// that call the imports, up through what calls them; none where there are too many to follow.
    fn find_filled(&mut self, callers: &BTreeSet<u64>) -> Option<()> {
        let mut open = callers.clone();
        open.retain(|start| self.ends.contains_key(start));
        while let Some(start) = open.pop_first() {
            let known = self.known(start);
            let mut names = Names::new();
            for (at, before) in &known.states {
                let Some(i) = known.body.get(at) else {
                    continue;
                };
                names.extend(self.fills(i, before));
                let Some(Target::Function(to)) = self.reader.target(i) else {
                    continue;
                };
                if !walk::is_call(i) && known.body.contains_key(&to) {
                    continue;
                }
                let there = self.filled.get(&to).into_iter().flatten();
                names.extend(there.filter_map(|name| {
                    let Base::Argument(n) = name.0 else {
                        return None;
                    };
                    let (base, at) = exact(*before.inputs().get(usize::from(n))?)?;
                    (base != Base::Image).then(|| (base, at.wrapping_add(name.1)))
                }));
            }
            if names.len() > FILLED {
                return None;
            }
            if self.filled.get(&start).unwrap_or(&Names::new()) != &names {
                self.filled.insert(start, names);
                open.extend(self.callers.get(&start).into_iter().flatten());
                open.retain(|start| self.ends.contains_key(start));
            }
        }
        Some(())
    }

    /// The structure at `name` that a function has filled, where what calls it says nothing of it.
    /// It may be anywhere but in the function's own frame: any other argument may point to it, it may
    /// be the image's own data, and its address may be in memory. A caller that is read says more.
    fn unsaid(name: (Base, i64)) -> Given {
        let Base::Argument(own) = name.0 else {
            return Given::default();
        };
        let others = (0..PASSED as u8).filter(|n| *n != own);
        Given {
            loose: true,
            anywhere: true,
            bases: others.fold(0, |all, n| all | Value::exact(Base::Argument(n), 0).from()),
            ..Given::default()
        }
    }

    /// The import fills the structure at `name`: every one that is filled is there
    /// ([`Self::filled`]).
    fn give(&self, name: (Base, i64), objects: &mut Objects) {
        let whole = Bytes {
            given: self.field.whole(),
            ..Bytes::default()
        };
        let found = objects
            .iter_mut()
            .filter(|(names, _)| names.contains(&name));
        found.for_each(|(_, given)| given.bytes = whole);
    }

    /// What `i`, no call, does with the registers that may hold an address handed back. What is made
    /// from one may be one. Where one is used in a write, as the value or in the address, or goes to
    /// a register of another kind, the structure is loose, and a write there ends its bytes.
    fn stray(i: &Instruction, facts: &InstructionInfo, given: &mut Given) {
        let strays = given.strays;
        let holds = |r: Register| full(r).is_some_and(|n| strays & 1 << n != 0);
        let used = facts.used_registers();
        let mut read = used.iter().filter(|r| walk::reads(r.access()));
        if read.any(|r| holds(r.register())) {
            let mut memory = facts.used_memory().iter();
            let stores = i.mnemonic() != Mnemonic::Lea && memory.any(|m| walk::writes(m.access()));
            let to = used.iter().filter(|r| walk::writes(r.access()));
            let moves = |r: Register| r.is_gpr() && r != Register::RSP;
            given.loose |= stores || to.clone().any(|r| !moves(r.register()));
            let to = to.filter(|r| r.register().full_register() != Register::RSP);
            for n in to.filter_map(|r| full(r.register())) {
                given.strays |= 1 << n;
            }
            return;
        }
        for r in used.iter() {
            let whole = r.access() == OpAccess::Write && r.register().size() >= 4;
            if let Some(n) = full(r.register()).filter(|_| whole) {
                given.strays &= !(1 << n);
            }
        }
    }

    /// `state` after `i`, no call and no jump out of the function.
    fn step(
        &self,
        i: &Instruction,
        known: &Known,
        before: &walk::State,
        facts: &InstructionInfo,
        state: &mut State,
    ) {
        use Mnemonic as M;
        let old = state.clone();
        // Where an address of the structure goes that is not followed, or one that an earlier call
        // may have left is used.
        let left = before.left_over(facts);
        let gone = known.lets_go(i, before, facts);
        for (names, given) in &mut state.objects {
            given.loose |= made_of(left, names, given)
                || gone
                    .iter()
                    .any(|v| self.points_to(before, *v, names, given));
            Self::stray(i, facts, given);
        }
        let zero = old.stores_zero(i, before);
        for written in before.writes(i, facts) {
            self.write(before, written, zero, &mut state.objects);
        }
        // `writes` leaves out a thread's own data.
        let mut memory = facts.used_memory().iter();
        if memory.any(|m| walk::writes(m.access()) && is_a_threads(m.segment())) {
            for given in state.objects.values_mut().filter(|given| given.anywhere) {
                given.bytes = Bytes::SPOILED;
            }
        }
        state.track_zeros(i, facts);
        // From `std` on a string instruction writes downwards, which `writes` does not say. The
        // reading of `atlas_measure::reach` loses everything there, too. The kernel gives the flags
        // back as they were.
        let turns = (i.rflags_set() | i.rflags_written()) & RflagsBits::DF != 0;
        if turns && !walk::is_system_call(i) {
            for given in state.objects.values_mut() {
                given.bytes = Bytes::SPOILED;
            }
        }
        if walk::is_system_call(i) {
            // It takes r10 too.
            let fourth = before.register(Register::R10.number());
            for (names, given) in &mut state.objects {
                if given.strays & 1 << Register::R10.number() != 0 {
                    given.bytes = Bytes::SPOILED;
                }
                let mut one = Objects::from([(names.clone(), *given)]);
                self.unread(before, PASSED, &[fourth], &mut one);
                *given = one[names];
            }
            for r in walk::VOLATILE {
                state.held[r] = None;
            }
            state.zeros = [0; 16];
        }
        for r in facts.used_registers() {
            if let Some(n) = full(r.register()).filter(|_| walk::writes(r.access())) {
                state.held[n] = None;
            }
        }
        // Another alignment of the stack pointer: what was counted from the last is no more.
        if i.mnemonic() == M::And && i.op0_register() == Register::RSP {
            forget_aligned(&mut state.objects);
        }
        if i.op_count() != 2 || i.op0_kind() != OpKind::Register || is_high(i.op0_register()) {
            return;
        }
        let to = i.op0_register();
        let Some(n) = full(to) else {
            return;
        };
        let moved = |signed: bool| {
            let (held, size) = old.operand(i, 1, before, self.field)?;
            Some(held.moved(size, to.size(), signed))
        };
        state.held[n] = match i.mnemonic() {
            M::Mov | M::Movzx => moved(false),
            M::Movsx | M::Movsxd => moved(true),
            m if is_cmov(m) => old.held[n].and_then(|h| {
                let kept = h.moved(to.size(), to.size(), false);
                kept.either(moved(false)?)
            }),
            _ => return,
        };
    }

    /// The function at `start` read with the structures `objects`; none where it is being read
    /// already, or lies too deep, or was read too often, or too much was read.
    fn flow(&mut self, start: u64, objects: &Objects, depth: usize) -> Option<Rc<Flow>> {
        let key = (start, objects.clone());
        if let Some(made) = self.flows.get(&key) {
            return made.clone();
        }
        if depth > DEEPEST || self.flows.len() >= MOST {
            return None;
        }
        let times = self.times.entry(start).or_default();
        *times += 1;
        if *times > EACH {
            return None;
        }
        self.flows.insert(key.clone(), None);
        let known = self.known(start);
        let starts = self.filled.get(&start).cloned().unwrap_or_default();
        let mut info = InstructionInfoFactory::new();
        let entry = State {
            held: [None; 16],
            zeros: [0; 16],
            objects: objects.clone(),
        };
        let mut before = BTreeMap::from([(start, entry)]);
        // The structures at the ways out; at none, nothing is left of them.
        let mut exit = objects.clone();
        exit.values_mut().for_each(|given| given.bytes.given = 0);
        let mut open = BTreeSet::from([start]);
        while let Some(at) = open.pop_first() {
            let (Some(i), Some(there)) = (known.body.get(&at), known.states.get(&at)) else {
                continue;
            };
            let mut state = before[&at].clone();
            if !there.is_aligned() {
                forget_aligned(&mut state.objects);
            }
            for name in &starts {
                if !state.objects.keys().any(|names| names.contains(name)) {
                    let given = Self::unsaid(*name);
                    state.objects.insert(Names::from([*name]), given);
                }
            }
            let next = walk::successors(i, there);
            let is_call = walk::is_call(i);
            if is_call {
                self.call(i, there, &mut state.objects, depth);
                for r in walk::VOLATILE {
                    state.held[r] = None;
                }
                state.zeros = [0; 16];
            } else {
                self.step(i, &known, there, info.info(i), &mut state);
            }
            let rsp = there.register(Register::RSP.number());
            let returned = i.flow_control() == FlowControl::Return
                && rsp == Value::exact(Base::Frame, 0)
                && !there.returns_elsewhere();
            let named = matches!(
                self.reader.target(i),
                Some(Target::Function(_) | Target::Import(..))
            );
            let jumps = i.flow_control() == FlowControl::IndirectBranch
                || next.iter().any(|to| !known.body.contains_key(to));
            if returned {
                let mut left = state.objects.clone();
                for (names, given) in &mut left {
                    for n in walk::VOLATILE {
                        if self.points_to(there, there.register(n), names, given) {
                            given.strays |= 1 << n;
                        }
                    }
                }
                join(&mut exit, &left);
            } else if !is_call && (jumps || i.flow_control() == FlowControl::Return) {
                let mut left = state.objects.clone();
                if named {
                    // A call whose return is this function's.
                    self.call(i, there, &mut left, depth);
                }
                // A part of the function finds the registers a callee keeps, too, and the frame.
                let kept = [Register::RBX, Register::RBP, Register::R12, Register::R13]
                    .into_iter()
                    .chain([Register::R14, Register::R15]);
                let kept: Vec<Value> = kept.map(|r| there.register(r.number())).collect();
                for (names, given) in &mut left {
                    let kept = kept.iter().any(|v| self.points_to(there, *v, names, given));
                    if kept || given.loose {
                        given.bytes = Bytes::SPOILED;
                    }
                    if !named || rsp != Value::exact(Base::Frame, 0) {
                        given.bytes = Bytes::SPOILED;
                        given.strays |= RETURNED;
                    }
                }
                join(&mut exit, &left);
            }
            for to in next.into_iter().filter(|to| known.body.contains_key(to)) {
                let changed = match before.entry(to) {
                    std::collections::btree_map::Entry::Vacant(e) => {
                        e.insert(state.clone());
                        true
                    }
                    std::collections::btree_map::Entry::Occupied(mut e) => e.get_mut().join(&state),
                };
                if changed {
                    open.insert(to);
                }
            }
        }
        let flow = Some(Rc::new(Flow { before, exit }));
        self.flows.insert(key, flow.clone());
        flow
    }

    /// The number that the instruction `i` compares with, whatever it compares.
    fn compare(known: &Known, i: &Instruction) -> Option<Compare> {
        use Mnemonic as M;
        let immediate = |n: u32| {
            let of = !matches!(i.op_kind(n), OpKind::Register | OpKind::Memory);
            of.then(|| i.immediate(n))
        };
        let zero = |code: ConditionCode| match code {
            ConditionCode::e | ConditionCode::ne => Some(Compare::Equal(0)),
            ConditionCode::s | ConditionCode::ns | ConditionCode::l | ConditionCode::ge => {
                Some(Compare::Sign)
            }
            _ => None,
        };
        // The condition its flags decide.
        let flags = || {
            let after = known.body.range(i.next_ip()..).take(FLAGS);
            for (_, next) in after {
                if next.condition_code() != ConditionCode::None {
                    return Some(next.condition_code());
                }
                let goes_on = matches!(next.flow_control(), FlowControl::Next);
                if !goes_on || next.rflags_modified() != 0 {
                    return None;
                }
            }
            None
        };
        let itself = i.op0_kind() == OpKind::Register
            && i.op1_kind() == OpKind::Register
            && i.op0_register() == i.op1_register();
        match i.mnemonic() {
            M::Test if itself => zero(flags()?),
            M::Test => Some(Compare::Bits(immediate(1)?)),
            // It makes a number of its own, and tests bits only where the zero of it is asked for.
            M::And if i.op0_kind() == OpKind::Register => match flags()? {
                _ if itself => None,
                ConditionCode::e | ConditionCode::ne => Some(Compare::Bits(immediate(1)?)),
                _ => None,
            },
            M::Bt => {
                let bits = match i.op0_kind() {
                    OpKind::Register => i.op0_register().size(),
                    _ => i.memory_size().size(),
                } as u64
                    * 8;
                Some(Compare::Bits(1 << (immediate(1)? % bits)))
            }
            M::Cmp => {
                let number = immediate(1)?;
                match (number, flags()?) {
                    (0, code) => zero(code),
                    (n, ConditionCode::e | ConditionCode::ne) => Some(Compare::Equal(n)),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// What `compare` of the instruction `i` says of the field in `state`.
    fn shown(
        &self,
        i: &Instruction,
        compare: Compare,
        before: &walk::State,
        state: &State,
    ) -> Shown {
        let field = self.field;
        let not_followed = || {
            Shown::NotFollowed(
                "where the value it compares was loaded from is not followed: its address or the \
                 value itself was kept in memory, calculated, or differs between the ways that \
                 lead there"
                    .into(),
            )
        };
        let Some((held, size)) = state.operand(i, 0, before, field) else {
            return not_followed();
        };
        let (offset, given) = match held.place {
            Place::Object { offset, given } => (offset, given),
            Place::Elsewhere { base, offset } => {
                return Shown::NotFollowed(format!(
                    "the value it compares is loaded from {}, which is not known to be of a \
                     structure that one of these functions was given",
                    words(base, offset)
                ))
            }
        };
        let bytes = &held.bytes[..size];
        // Where the function set the field to zero itself, its own zero is what is compared.
        let own = compare == Compare::Equal(0) && given.cleared;
        let other = |what: String| {
            let loaded = bytes.iter().filter(|b| matches!(b, Byte::Loaded(_)));
            Shown::Not(format!(
                "it {what} in the {:#x} bytes at +{:#x} of the structure, and the field is {:#x} \
                 bytes at +{:#x}",
                loaded.count(),
                offset + bytes_from(bytes),
                field.width,
                field.offset
            ))
        };
        // Each byte that is compared: the place in the field, and the bits of it.
        let mut seen: Vec<(u32, u8)> = Vec::new();
        let place = |n: u8| field.byte(offset + i64::from(n));
        match compare {
            Compare::Bits(_) | Compare::Sign => {
                let mask = match compare {
                    Compare::Bits(mask) => mask & low(size as u32),
                    _ => 1 << (8 * size - 1),
                };
                for (byte, bits) in bytes.iter().zip(mask.to_le_bytes()) {
                    let (n, bits) = match byte {
                        _ if bits == 0 => continue,
                        Byte::Loaded(n) => (n, bits),
                        // The sign of a value that was extended is the sign of what was loaded.
                        Byte::Sign(n) if compare == Compare::Sign => (n, 0x80),
                        Byte::Unknown => return not_followed(),
                        _ => return other(format!("tests {mask:#x}")),
                    };
                    match place(*n) {
                        Some(at) => seen.push((at, bits)),
                        None => return other(format!("tests {mask:#x}")),
                    }
                }
            }
            Compare::Equal(number) => {
                let number = number.to_le_bytes();
                for (byte, value) in bytes.iter().zip(number) {
                    let fits = match byte {
                        Byte::Loaded(n) => match place(*n) {
                            Some(at) => {
                                seen.push((at, value));
                                true
                            }
                            None => false,
                        },
                        Byte::Sign(n) => {
                            let sign = number[usize::from(*n)] & 0x80 != 0;
                            value == if sign { 0xff } else { 0 }
                        }
                        Byte::Zero => value == 0,
                        Byte::Unknown => return not_followed(),
                    };
                    if !fits {
                        return other("compares a number".into());
                    }
                }
                if seen.len() != field.width as usize {
                    return other("compares a number".into());
                }
            }
        }
        if own || seen.iter().any(|(at, _)| !given.are_given(1 << at)) {
            return Shown::NotFollowed(
                "the field's bytes there are not known to be what one of these functions gave: \
                 none was called before, the code wrote them itself since, or gave the structure to \
                 another import or to a call that is not followed, or its address went where it is not \
                 followed, or another argument of the function may point to it too"
                    .into(),
            );
        }
        let number = seen
            .iter()
            .fold(0, |all, (at, bits)| all | u64::from(*bits) << (8 * at));
        Shown::Number(number)
    }

    /// What the code shows of the instruction at `at`. It is read from each of `callers`, the
    /// functions that call one of the imports, and from each function that gives one of them its
    /// structure. The best of what these show counts: read without its caller, a function knows
    /// nothing better than read from one ([`Self::unsaid`]).
    pub(crate) fn read(&mut self, at: u64, callers: &BTreeSet<u64>) -> Shown {
        let Some(own) = self.function_of(at) else {
            return Shown::NotFollowed("the image bounds no function there".into());
        };
        let body = self.known(own);
        let compared = body
            .body
            .get(&at)
            .and_then(|i| Some((*i, Self::compare(&body, i)?)));
        let Some((i, compare)) = compared else {
            return Shown::Not(
                "it compares nothing with a number: a value is read at a test of its bits (test, \
                 bt, an and whose result is only asked to be zero, or the sign of a test of a \
                 register with itself) or at a compare for equality (cmp)"
                    .into(),
            );
        };
        if let Some(jump) = self.stays(own) {
            return Shown::NotFollowed(format!(
                "the jump at {jump:#x} is not followed and may lead to any instruction of \
                 fn_{own:x}, as one through a jump table does"
            ));
        }
        if self.find_filled(callers).is_none() {
            return Shown::NotFollowed(
                "a function that calls itself gives the import too many addresses to follow".into(),
            );
        }
        let has = self.filled.iter().filter(|(_, names)| !names.is_empty());
        let mut open: Vec<(u64, Objects)> =
            has.map(|(start, _)| (*start, Objects::new())).collect();
        let mut seen = BTreeSet::new();
        let mut found: Option<Shown> = None;
        while let Some(next) = open.pop() {
            if seen.len() >= MOST || !seen.insert(next.clone()) {
                continue;
            }
            let (start, objects) = next;
            // What is not seen may change all that such a function hands on.
            if self.stays(start).is_some() {
                continue;
            }
            let Some(flow) = self.flow(start, &objects, 0) else {
                continue;
            };
            let known = self.known(start);
            if start == own {
                if let (Some(state), Some(before)) = (flow.before.get(&at), known.states.get(&at)) {
                    let shown = self.shown(&i, compare, before, state);
                    if rank(&shown) > found.as_ref().map_or(0, rank) {
                        found = Some(shown);
                    }
                }
            }
            for (at, state) in &flow.before {
                let (i, before) = (&known.body[at], &known.states[at]);
                let leaves = walk::is_call(i)
                    || walk::successors(i, before)
                        .iter()
                        .any(|to| !known.body.contains_key(to));
                let Some(Target::Function(to)) = self.reader.target(i).filter(|_| leaves) else {
                    continue;
                };
                let mut objects = state.objects.clone();
                if !before.is_aligned() {
                    forget_aligned(&mut objects);
                }
                Self::leave(i, before, &mut objects);
                let mut passed = self.passed(before, &objects);
                passed.retain(|(_, there, _)| !there.is_empty());
                if !passed.is_empty() {
                    open.push((to, Self::inside(&passed, &objects)));
                }
            }
        }
        found.unwrap_or_else(|| {
            Shown::NotFollowed(format!(
                "no way was followed from a call of one of these functions to fn_{own:x} with the \
                 structure in an argument, nor to that instruction where it makes the call itself"
            ))
        })
    }
}

/// Whether a value made from `from` may be made from an address of the structure.
fn made_of(from: u16, names: &Names, given: &Given) -> bool {
    let mut of = names.iter().map(|name| Value::exact(name.0, 0).from());
    from & given.bases != 0 || of.any(|of| of & from != 0)
}

/// The structures counted from the aligned stack pointer are at no address known any more.
fn forget_aligned(objects: &mut Objects) {
    objects.retain(|names, _| names.iter().all(|name| name.0 != Base::Aligned));
}

/// Where the first loaded byte of `bytes` was, from the start of what was loaded.
fn bytes_from(bytes: &[Byte]) -> i64 {
    let loaded = bytes.iter().filter_map(|b| match b {
        Byte::Loaded(n) => Some(i64::from(*n)),
        _ => None,
    });
    loaded.min().unwrap_or(0)
}

/// Of what several ways to an instruction show, the one that is told: the best, and what was not
/// followed before what is another's.
fn rank(shown: &Shown) -> u8 {
    match shown {
        Shown::Number(_) => 3,
        Shown::NotFollowed(_) => 2,
        Shown::Not(_) => 1,
    }
}

pub(super) fn is_cmov(m: Mnemonic) -> bool {
    use Mnemonic as M;
    matches!(
        m,
        M::Cmova
            | M::Cmovae
            | M::Cmovb
            | M::Cmovbe
            | M::Cmove
            | M::Cmovg
            | M::Cmovge
            | M::Cmovl
            | M::Cmovle
            | M::Cmovne
            | M::Cmovno
            | M::Cmovnp
            | M::Cmovns
            | M::Cmovo
            | M::Cmovp
            | M::Cmovs
    )
}

/// An address in words.
fn words(base: Base, offset: i64) -> String {
    let and = |offset: i64| match offset {
        0 => String::new(),
        n if n < 0 => format!(" - {:#x}", n.unsigned_abs()),
        n => format!(" + {n:#x}"),
    };
    match base {
        Base::Argument(n) => format!("what argument {n} of its function points to{}", and(offset)),
        Base::Frame | Base::Aligned => "another place of its function's frame".into(),
        Base::Image => format!("the image's own data at {offset:#x}"),
        Base::Number => format!("the address {offset:#x}"),
    }
}

#[cfg(test)]
#[path = "../../tests/reading/follow.rs"]
mod tests;
