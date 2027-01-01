// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Whether the instruction that a value of a set of constants cites names the number of the value
//! (atl-107.93): an equal compare, a test of bits, a case of a switch, an element of a table, or a
//! constant that goes where the set is used. What is asked of the instruction is found once
//! ([`read`]) and held to each value that cites it ([`Read::of`]).

use std::collections::{BTreeMap, BTreeSet};

use atlas_choices::constant_sets::{self as sets, Integer};
use atlas_choices::names::{integer_index, structure_sizes, MAX_INTEGER_ARITY};
use atlas_image::image::Image;
use atlas_shared::types::Sizes;
use iced_x86::{ConditionCode, FlowControl, Instruction, Mnemonic, OpKind};
use serde_json::{Map, Value};

use super::{Evidence, Subject};

mod flow;
mod values;

use flow::{target, width, Arrival, Flow, Followed, Goes, Place as Lies, State};
use values::{low, Element, Given, Held, Kept, Kind, Source};

/// What check calls the values of a set whose instruction does not show their number.
pub(crate) const NOT_SHOWN: &str = "number-not-shown";
/// What it calls a value whose instruction names another number.
pub(crate) const MISMATCH: &str = "number-mismatch";

/// How many instructions after a compare its flags are looked for in.
const FLAGS: usize = 32;
/// The most elements of a table that are read.
const ROWS: u64 = 1 << 16;

/// What of a function has a set as its type.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Place {
    /// An integer argument, from 0, or what it points to.
    Argument {
        place: u8,
        pointed: bool,
    },
    /// An argument on the stack, from 0.
    Word(u8),
    Returned,
    /// A field of what an integer argument points to.
    Field {
        place: u8,
        offset: i64,
        bytes: usize,
    },
}

/// A use of a set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Use {
    function: Function,
    place: Place,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Function {
    /// By its NID.
    Export(String),
    At(u64),
}

/// What a citation is worth.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Answer {
    Shown,
    /// The instruction names the number, and that it is of what the set is the type of is not
    /// shown.
    Unfollowed(String),
    /// It names a part of the number, or one that others have too, or what may be it: no proof, and
    /// nothing against the number, whatever else the instruction does.
    Part(String),
    /// It names another number.
    Mismatch(String),
    /// It names none.
    Not(String),
}

impl Answer {
    fn rank(&self) -> u8 {
        match self {
            Answer::Shown => 0,
            Answer::Unfollowed(_) => 1,
            Answer::Part(_) => 2,
            Answer::Mismatch(_) => 3,
            Answer::Not(_) => 4,
        }
    }
}

/// What asks for bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asks {
    /// Nothing: they are only kept.
    Nothing,
    Compare,
    /// A jump for a negative number, of the sign bit.
    Sign,
}

/// A row of a table: its address and the number there.
type Row = (u64, u64);

/// The ways of what an instruction makes to a place of the set, the arrivals of each in order.
type Arrivals = Vec<Vec<Arrival>>;

/// How a number that the instruction names stands to the value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Match {
    Yes,
    /// It is a part of the value, or other values have it too.
    Part,
    No,
}

/// What the cited instruction does with a number.
#[derive(Debug, Clone)]
enum Fact {
    /// `held` is asked to be the number, in so many bytes.
    Equal {
        held: Held,
        bytes: usize,
        number: u64,
    },
    /// These bits of `held` are asked for, or only kept.
    Bits {
        held: Held,
        bytes: usize,
        mask: u64,
        asks: Asks,
    },
    /// Each number up to `most` has a place of its own; not those of `default`.
    Index {
        held: Held,
        most: u64,
        default: Vec<u64>,
    },
    /// One of `numbers` is made, and arrives where the set is used on the ways `goes`. `table` has
    /// the address of each number that is read.
    Made {
        numbers: Vec<u64>,
        bytes: usize,
        goes: Arrivals,
        table: Vec<u64>,
    },
    /// The bit of `mask` that `held` is the number of is asked for.
    Member { held: Held, bytes: usize, mask: u64 },
    /// The elements that `held` is searched for in.
    Searched {
        held: Held,
        bytes: usize,
        numbers: Vec<u64>,
        table: Vec<u64>,
    },
    /// Nothing that proves one number, and why.
    Nothing(String),
    /// What may prove a number, and why that is not known.
    Undecided(String),
}

/// One way the cited code is reached: by a function that uses the set, or by none that is known.
#[derive(Debug, Clone)]
struct Reached {
    uses: Vec<Place>,
    /// Whether the code is of a function that the one using the set calls.
    called: bool,
    facts: Vec<Fact>,
}

/// What the instruction at an address was found to do with numbers.
#[derive(Debug, Clone)]
pub(crate) struct Read {
    base: Base,
    /// Where it is data, and no instruction: `ways` are of the instructions that read it.
    data: Option<u64>,
    ways: Vec<Reached>,
}

fn list<'v>(doc: &'v Map<String, Value>, section: &str) -> impl Iterator<Item = &'v Value> {
    let all = doc.get(section).and_then(Value::as_array);
    all.into_iter().flatten()
}

/// The places of `params` and `returns` that are of `set`, each asked of `bound` by its place in
/// the list and its type.
fn of_signature(
    (params, returns): (&[Value], &Value),
    set: &str,
    sizes: &Sizes,
    bound: impl Fn(Option<usize>, Option<&str>) -> bool,
) -> Vec<Place> {
    let pointed = |ty: Option<&str>| {
        let to = ty.and_then(|ty| ty.trim().strip_suffix('*'));
        to.and_then(sets::bare_type).as_deref() == Some(set)
    };
    let mut out = Vec::new();
    if bound(None, returns.as_str()) {
        out.push(Place::Returned);
    }
    let types: Vec<&str> = params.iter().filter_map(|p| p["type"].as_str()).collect();
    for (i, param) in params.iter().enumerate() {
        let ty = param["type"].as_str();
        let pointed = pointed(ty);
        if !pointed && !bound(Some(i), ty) {
            continue;
        }
        if types.len() != params.len() {
            // A type that is not known may take no register, or two.
            continue;
        }
        let mut registers = (0u8..).zip(0..MAX_INTEGER_ARITY as usize);
        let place =
            registers.find(|(_, n)| integer_index(types.iter().copied(), *n, sizes) == Some(i));
        let registers = MAX_INTEGER_ARITY as usize;
        match place {
            Some((place, _)) => out.push(Place::Argument { place, pointed }),
            // Where all before it are passed in registers and on the stack in order.
            None if !pointed
                && i >= registers
                && integer_index(types.iter().copied(), registers - 1, sizes)
                    == Some(registers - 1) =>
            {
                out.extend(u8::try_from(i - registers).map(Place::Word));
            }
            None => {}
        }
    }
    out
}

/// Every use of `set` by a function of the library: by `names`, and by what `annotations`, those
/// of the image read, say of its own functions.
pub(crate) fn uses(
    names: &Map<String, Value>,
    measured: &Value,
    set: &str,
    annotations: &[&Map<String, Value>],
    applies: impl FnMut(&Value) -> bool,
) -> Vec<Use> {
    let bindings = sets::with_own_types(names);
    let sizes = structure_sizes(names, measured);
    let is = |b: Option<&sets::Binding>| b.is_some_and(|b| b.set == set);
    let empty = Vec::new();
    let mut out = Vec::new();
    for entry in list(names, "functions") {
        let Some(name) = entry["function"].as_str() else {
            continue;
        };
        let params = entry["params"].as_array().unwrap_or(&empty);
        let bound = |place: Option<usize>, ty: Option<&str>| match place {
            Some(i) => is(sets::bound_to_param(&bindings, name, i, ty)),
            None => is(sets::bound_to_returns(&bindings, name, ty)),
        };
        let places = of_signature((params, &entry["returns"]), set, &sizes, bound);
        out.extend(places.into_iter().map(|place| Use {
            function: Function::Export(atlas_shared::nid(name)),
            place,
        }));
    }
    for entry in annotations.iter().flat_map(|doc| list(doc, "functions")) {
        let at = entry["address"].as_str().and_then(super::at);
        let params = entry["params"].as_array().unwrap_or(&empty);
        let bound = |_: Option<usize>, ty: Option<&str>| {
            ty.and_then(sets::bare_type).as_deref() == Some(set)
        };
        let places = of_signature((params, &entry["returns"]), set, &sizes, bound);
        out.extend(at.into_iter().flat_map(|at| {
            places.iter().map(move |place| Use {
                function: Function::At(at),
                place: place.clone(),
            })
        }));
    }
    for used in super::field::field_uses(names, measured, set, applies) {
        let field = &used.field;
        out.extend(field.takers.iter().map(|(nid, place)| Use {
            function: Function::Export(nid.clone()),
            place: Place::Field {
                place: *place,
                offset: field.offset as i64,
                bytes: field.width as usize,
            },
        }));
    }
    out
}

/// What the numbers of a set are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Base {
    bits: u32,
    /// Its kind is flags.
    flags: bool,
}

/// The base of `set`: of 32 bits where it has none that is known.
pub(crate) fn base(names: &Map<String, Value>, set: &str) -> Base {
    let entry = list(names, "constants").find(|s| s["set"] == set);
    let base = entry.and_then(|s| Integer::of(s["base"].as_str()?));
    Base {
        bits: base.map_or(32, |base| base.bits),
        flags: entry.is_some_and(|s| s["kind"] == "flags"),
    }
}

/// The conditions that are asked of the flags `i` leaves.
fn asked(flow: &Flow, i: &Instruction) -> Vec<ConditionCode> {
    let mut out = Vec::new();
    let mut open = vec![i.next_ip()];
    for _ in 0..FLAGS {
        let Some(next) = open.pop().and_then(|at| flow.instruction(at)) else {
            break;
        };
        let code = next.condition_code();
        if code != ConditionCode::None && !out.contains(&code) {
            out.push(code);
        }
        match next.flow_control() {
            FlowControl::ConditionalBranch => {
                open.extend([next.near_branch_target(), next.next_ip()]);
            }
            FlowControl::UnconditionalBranch => open.push(next.near_branch_target()),
            FlowControl::Next if next.rflags_modified() == 0 => open.push(next.next_ip()),
            _ => {}
        }
    }
    out
}

/// The facts of a compare of `held` with `number`, by the conditions `codes` asked of it.
fn compared(held: Held, bytes: usize, number: u64, codes: &[ConditionCode]) -> Vec<Fact> {
    use ConditionCode as C;
    let number = number & low(bytes);
    let has = |all: &[C]| codes.iter().any(|c| all.contains(c));
    let equal = |number| Fact::Equal {
        held: held.clone(),
        bytes,
        number,
    };
    let mut out = Vec::new();
    if has(&[C::e, C::ne]) {
        out.push(equal(number));
    }
    // A bound that leaves one number on one of its sides.
    let greatest = low(bytes);
    if has(&[C::b, C::ae]) && (number == 1 || number == greatest) {
        out.push(equal(if number == 1 { 0 } else { greatest }));
    }
    if has(&[C::a, C::be]) && (number == 0 || number == greatest - 1) {
        out.push(equal(if number == 0 { 0 } else { greatest }));
    }
    if number == 0 && has(&[C::s, C::ns, C::l, C::ge]) {
        out.push(Fact::Bits {
            held: held.clone(),
            bytes,
            mask: 1 << (8 * bytes - 1),
            asks: Asks::Sign,
        });
    }
    if out.is_empty() {
        out.push(Fact::Nothing(match codes.is_empty() {
            true => {
                format!("it compares with {number:#x}, and nothing that asks about it was found")
            }
            false => format!(
                "it compares with {number:#x} and asks for less or for more: a range names no \
                 single number, its bound neither"
            ),
        }));
    }
    out
}

/// The rows of `element` up to the bound of its index, each with its address.
fn rows(flow: &Flow, element: &Element, most: u64) -> Vec<Row> {
    let row = |n: u64| {
        let at = element.scale.checked_mul(n)?.checked_add(element.table)?;
        Some((at, flow.data(at, element.width.min(8))?))
    };
    (0..=most.min(ROWS)).map_while(row).collect()
}

/// The bits that `i` asks for by a number that is not constant, where its mask is.
fn member(flow: &Flow, i: &Instruction, state: &State) -> Option<Fact> {
    if i.mnemonic() != Mnemonic::Bt || i.op0_kind() != OpKind::Register {
        return None;
    }
    let bytes = width(i, 0);
    let asks = |code: &ConditionCode| matches!(code, ConditionCode::b | ConditionCode::ae);
    let mask = flow.operand(i, 0, state).as_number();
    let mask = mask.filter(|_| asked(flow, i).iter().any(asks))?;
    Some(Fact::Member {
        held: flow.operand(i, 1, state),
        bytes,
        mask,
    })
}

/// What the instruction `i` in `state` does, where what it makes goes to `goes`.
fn facts(
    flow: &Flow,
    start: u64,
    i: &Instruction,
    state: &State,
    before: &BTreeMap<u64, State>,
    goes: &dyn Fn() -> Arrivals,
) -> Vec<Fact> {
    use Mnemonic as M;
    let bytes = width(i, 0);
    let codes = || asked(flow, i);
    let single = |n: u32| flow.operand(i, n, state).cut(bytes).as_number();
    let itself = i.op_count() == 2
        && i.op0_kind() == OpKind::Register
        && i.op1_kind() == OpKind::Register
        && i.op0_register() == i.op1_register();
    let immediate = (i.op_count() == 2).then(|| single(1)).flatten();
    let equality = |codes: &[ConditionCode]| {
        let of = [ConditionCode::e, ConditionCode::ne];
        codes.iter().any(|c| of.contains(c))
    };
    let first = || flow.operand(i, 0, state);
    let mut out = Vec::new();
    match i.mnemonic() {
        M::Cmp => {
            let (a, b) = (first(), flow.operand(i, 1, state));
            match (a.cut(bytes).as_number(), immediate) {
                (_, Some(n)) => out.extend(compared(a, bytes, n, &codes())),
                (Some(n), None) => out.extend(compared(b, bytes, n, &codes())),
                _ => {}
            }
        }
        M::Test if itself => out.extend(compared(first(), bytes, 0, &codes())),
        M::Test | M::And if immediate.is_some() => {
            out.push(Fact::Bits {
                held: first(),
                bytes,
                mask: immediate.unwrap_or(0),
                asks: match equality(&codes()) {
                    true => Asks::Compare,
                    false => Asks::Nothing,
                },
            });
        }
        M::Bt => {
            if let Some(n) = flow.operand(i, 1, state).as_number() {
                out.push(Fact::Bits {
                    held: first(),
                    bytes,
                    mask: 1 << (n % (8 * bytes as u64)),
                    asks: Asks::Compare,
                });
            } else {
                out.extend(member(flow, i, state));
            }
        }
        M::Sub | M::Add | M::Inc | M::Dec => {
            let codes = codes();
            if equality(&codes) {
                let after = flow.step(i, state, &mut Vec::new());
                if i.op0_kind() == OpKind::Register {
                    let held = after.register(i.op0_register());
                    out.extend(compared(held, bytes, 0, &codes));
                }
            }
        }
        _ => {}
    }
    // An entry of a table, by its index.
    let element = match i.flow_control() {
        FlowControl::IndirectBranch => Some(flow.operand(i, 0, state)),
        _ if i.op_count() == 2 && i.op1_kind() == OpKind::Memory && i.mnemonic() != M::Lea => {
            Some(flow.read(i, state))
        }
        _ => None,
    };
    if let Some(Kind::Element(element)) = element.map(|held| held.kind) {
        let index = element.index.clone();
        // The bound may have been asked of another copy of the index.
        let bound = index.as_ref().and_then(|index| {
            let whole = |held: &Held| held.most.filter(|most| most.bytes.is_none());
            let same = |held: &&Held| held.kind == index.kind && whole(held).is_some();
            let given = matches!(index.kind, Kind::Given(_));
            let other = || state.registers.iter().filter(|_| given).find(same);
            // So many low bytes of it may be all that the index has.
            let cut: Vec<Held> = state.registers.iter().map(|held| held.cut(4)).collect();
            let low = || cut.iter().filter(|_| given).find(same);
            whole(index).or_else(|| whole(other().or_else(low)?))
        });
        match (index, bound) {
            (Some(index), Some(most)) => {
                let (bound, other) = (most, most.other);
                let most = most.number;
                // A switch sends some of its entries where it sends every other number.
                let jumps = flow.evidence.tables.jumps(start, &Default::default());
                let mut tables = jumps.iter().filter_map(|(_, table)| table.as_ref());
                let table = tables.find(|table| table.at == element.table);
                let to = table.map_or(&[][..], |table| &table.targets);
                let default = (0..).zip(to).filter(|(_, to)| **to == other);
                let mut default = Some(default.map(|(n, _)| n).collect());
                if table.is_none() && i.flow_control() != FlowControl::IndirectBranch {
                    let rows = rows(flow, &element, most);
                    let signed = matches!(i.mnemonic(), M::Movsx | M::Movsxd);
                    let width = element.width.clamp(1, 8);
                    let carried = Kept {
                        bytes: width,
                        carried: if signed { bytes } else { width },
                    };
                    let numbers: Vec<u64> = rows.iter().map(|(_, n)| carried.of(*n)).collect();
                    let all = numbers.len() as u64 > most;
                    default = flow.defaults(i, before, &bound, &numbers).filter(|_| all);
                    out.push(Fact::Made {
                        numbers,
                        bytes,
                        goes: goes(),
                        table: rows.iter().map(|(at, _)| *at).collect(),
                    });
                }
                out.push(match default {
                    Some(default) => Fact::Index {
                        held: *index,
                        most,
                        default,
                    },
                    None => Fact::Undecided(
                        "it reads a table, and which of its entries are only what every other \
                         number gets is not known here"
                            .into(),
                    ),
                });
            }
            _ => out.push(Fact::Nothing(
                "it reads a table, and how many entries the table has is not known here".into(),
            )),
        }
    }
    // A number that it makes.
    let copies = is_cmov_or_copy(i) && immediate.is_none();
    if i.op_count() > 0 && !copies && !matches!(i.mnemonic(), M::Cmp | M::Test | M::Bt | M::Push) {
        let after = flow.step(i, state, &mut Vec::new());
        let held = match i.op0_kind() {
            OpKind::Register => after.register(i.op0_register()),
            OpKind::Memory if i.mnemonic() == M::Mov => flow.operand(i, 1, state).cut(bytes),
            _ => Held::UNKNOWN,
        };
        if let Kind::Numbers(numbers) = held.kind {
            out.push(Fact::Made {
                numbers,
                bytes,
                goes: goes(),
                table: Vec::new(),
            });
        }
    }
    // A table that the code searches from here on.
    if i.op0_kind() == OpKind::Register && matches!(i.mnemonic(), M::Lea | M::Mov) {
        let address = match flow.place(i, state) {
            Lies::At(at) if i.mnemonic() == M::Lea => matches!(at.kind, Kind::Image(_)),
            _ => immediate.is_some_and(|n| flow.is_data(n)),
        };
        if address {
            let mut by: Vec<(Held, usize, Vec<Row>)> = Vec::new();
            for (element, held, bytes) in flow.searched(start, state) {
                let Some(number) = flow.data(element.table, element.width.min(8)) else {
                    continue;
                };
                let row = (element.table, number);
                match by.iter_mut().find(|(h, b, _)| *h == held && *b == bytes) {
                    Some((_, _, rows)) => rows.push(row),
                    None => by.push((held, bytes, vec![row])),
                }
            }
            out.extend(by.into_iter().map(|(held, bytes, rows)| {
                let (table, numbers) = rows.into_iter().unzip();
                Fact::Searched {
                    held,
                    bytes,
                    numbers,
                    table,
                }
            }));
        }
    }
    if out.is_empty() {
        out.push(Fact::Nothing("it names no number".into()));
    }
    out
}

fn is_cmov_or_copy(i: &Instruction) -> bool {
    use Mnemonic as M;
    super::follow::is_cmov(i.mnemonic())
        || matches!(
            i.mnemonic(),
            M::Mov | M::Movzx | M::Movsx | M::Movsxd | M::Pop | M::Xchg
        )
}

/// What arrives at a place of one of `uses`, of what goes as `goes` says.
fn arrives(goes: &[Goes], uses: &[Place], handed: &[(u64, Place)]) -> Vec<Arrival> {
    let arrived = goes.iter().filter_map(|goes| match goes {
        Goes::Returned(arrival) => uses.contains(&Place::Returned).then_some(*arrival),
        Goes::Stored(source, arrival) => {
            let first = uses.iter().any(|u| lies_in(u, *source) == Some(0));
            first.then_some(*arrival)
        }
        Goes::Handed(to, place, arrival) => {
            let argument = Place::Argument {
                place: *place,
                pointed: false,
            };
            let takes = handed
                .iter()
                .any(|(at, used)| at == to && *used == argument);
            takes.then_some(*arrival)
        }
    });
    let mut out = Vec::new();
    for arrival in arrived {
        if !out.contains(&arrival) {
            out.push(arrival);
        }
    }
    out
}

/// What is there of `number` after `way`, and how many low bytes of it are known.
fn arrived(way: &[Arrival], number: u64) -> (u64, usize) {
    way.iter().fold((number, 8), |(number, known), arrival| {
        let all = arrival.kept.bytes <= known;
        let known = if all {
            arrival.known
        } else {
            known.min(arrival.known)
        };
        (arrival.kept.of(number), known)
    })
}

/// How many bytes into the place `used` the source lies, where it is of it.
fn lies_in(used: &Place, source: Source) -> Option<u32> {
    match (used, source) {
        (
            Place::Argument {
                place,
                pointed: false,
            },
            Source::Argument(n),
        ) => (*place == n).then_some(0),
        (
            Place::Argument {
                place,
                pointed: true,
            },
            Source::Pointed(n, at),
        ) => (*place == n && (0..8).contains(&at)).then_some(at as u32),
        (Place::Word(place), Source::Word(n)) => (*place == n).then_some(0),
        (
            Place::Field {
                place,
                offset,
                bytes,
            },
            Source::Pointed(n, at),
        ) => (*place == n && (*offset..*offset + *bytes as i64).contains(&at))
            .then(|| (at - offset) as u32),
        _ => None,
    }
}

/// The instructions of the functions at `functions`, and of those that they call directly, that take
/// the address of the data at `at`, or the nearest one before it, or read a table there.
fn readers(image: &Image, evidence: &Evidence, at: u64, functions: &[u64]) -> Vec<u64> {
    let flow = Flow {
        image,
        evidence,
        at: 0,
        made_by: None,
    };
    let mut open = functions.to_vec();
    let mut seen = BTreeSet::new();
    let mut found: BTreeMap<u64, BTreeSet<u64>> = BTreeMap::new();
    while let Some(start) = open.pop() {
        if !seen.insert(start) {
            continue;
        }
        for (ip, state) in flow.follow(start, State::entry()).before {
            let Some(i) = flow.instruction(ip) else {
                continue;
            };
            if functions.contains(&start) {
                let called = target(&i);
                open.extend(called.filter(|to| evidence.calls_directly(image, start, *to)));
            }
            let table = match (i.mnemonic(), flow.place(&i, &state)) {
                (Mnemonic::Lea, Lies::At(held)) => match held.kind {
                    Kind::Image(table) => Some(table),
                    _ => None,
                },
                (Mnemonic::Lea, _) => None,
                (_, Lies::Element(element)) => Some(element.table),
                (Mnemonic::Mov, _) => {
                    let number = flow.operand(&i, 1, &state).as_number();
                    number.filter(|n| flow.is_data(*n))
                }
                _ => None,
            };
            let code = |at: u64| evidence.functions.iter().any(|(s, e)| *s <= at && at < *e);
            if let Some(table) = table.filter(|table| *table <= at && !code(*table)) {
                found.entry(table).or_default().insert(ip);
            }
        }
    }
    let nearest = found.pop_last().map(|(_, readers)| readers);
    nearest.into_iter().flatten().collect()
}

/// What the instruction at `at`, in `image`, does with a number for the set that `uses` are the
/// uses of and whose numbers are of `base`. `described` is the function submitted, where one is.
pub(crate) fn read(
    image: &Image,
    evidence: &Evidence,
    at: u64,
    uses: &[Use],
    base: Base,
    described: Subject,
) -> Read {
    let mut ways = Vec::new();
    let flow = |at, made_by| Flow {
        image,
        evidence,
        at,
        made_by,
    };
    let found = flow(at, None);
    let exported = |used: &Use| match &used.function {
        Function::At(at) => Some(*at),
        Function::Export(nid) => {
            let mut exports = image.exports().iter();
            let found = exports.find(|(_, nids)| nids.contains(nid));
            found.map(|(at, _)| *at)
        }
    };
    let mut placed: Vec<(u64, Place)> = uses
        .iter()
        .filter_map(|used| Some((exported(used)?, used.place.clone())))
        .collect();
    let mut functions: Vec<u64> = placed.iter().map(|(at, _)| *at).collect();
    // A number may be handed to an import that takes the set.
    for used in uses {
        let Function::Export(nid) = &used.function else {
            continue;
        };
        let imports = image.plt().iter().filter(|(_, (import, _))| import == nid);
        placed.extend(imports.map(|(at, _)| (*at, used.place.clone())));
    }
    let described = described.ok().flatten();
    functions.extend(described);
    functions.sort_unstable();
    functions.dedup();
    let (Some(start), Some(i)) = (evidence.function_start(image, at), found.instruction(at)) else {
        // A table may lie among the code.
        for reader in readers(image, evidence, at, &functions) {
            ways.extend(read(image, evidence, reader, uses, base, Ok(described)).ways);
        }
        return Read {
            base,
            data: Some(at),
            ways,
        };
    };
    let of = |function: u64| -> Vec<Place> {
        let own = placed.iter().filter(|(at, _)| *at == function);
        own.map(|(_, place)| place.clone()).collect()
    };
    let look = |followed: &Followed, goes: &dyn Fn() -> Arrivals| match followed.before.get(&at) {
        Some(state) => {
            let mut out = facts(&found, start, &i, state, &followed.before, goes);
            // The mask of a `bt` that it makes.
            for (at, state) in &followed.before {
                let other = found.instruction(*at).filter(|other| other.ip() != i.ip());
                let bt = other.filter(|other| {
                    other.mnemonic() == Mnemonic::Bt && found.operand(other, 0, state).cited
                });
                out.extend(bt.and_then(|bt| member(&found, &bt, state)));
            }
            out
        }
        None if followed.whole => vec![Fact::Nothing("no way of the function leads to it".into())],
        // Behind a jump that is not read: nothing is known there.
        None => {
            let mut state = State::entry();
            state.registers = [Held::UNKNOWN; 16];
            facts(&found, start, &i, &state, &BTreeMap::new(), &Vec::new)
        }
    };
    for function in functions {
        let uses = of(function);
        if function == start {
            let followed = found.follow(start, State::entry());
            let goes = || {
                let arrived = arrives(&followed.goes, &uses, &placed);
                arrived.into_iter().map(|arrival| vec![arrival]).collect()
            };
            ways.push(Reached {
                facts: look(&followed, &goes),
                uses,
                called: false,
            });
        } else if evidence.calls_directly(image, function, start) {
            let outer = found.follow(function, State::entry());
            for (site, state) in &outer.before {
                let call = found.instruction(*site);
                let Some(call) = call.filter(|c| target(c) == Some(start)) else {
                    continue;
                };
                let mut entry = state.clone();
                entry.flags = None;
                if call.flow_control() == FlowControl::Call {
                    entry = entry.called();
                }
                let followed = found.follow(start, entry);
                let goes = || {
                    // What it returns goes on in the function that calls it.
                    let returned = arrives(&followed.goes, &[Place::Returned], &[]);
                    let uses: Vec<Place> = uses
                        .iter()
                        .filter(|u| **u != Place::Returned)
                        .cloned()
                        .collect();
                    let arrived = arrives(&followed.goes, &uses, &placed);
                    let mut out: Arrivals = arrived.into_iter().map(|a| vec![a]).collect();
                    if !returned.is_empty() {
                        let back = flow(0, Some(start)).follow(function, State::entry());
                        for after in arrives(&back.goes, &of(function), &placed) {
                            out.extend(returned.iter().map(|first| vec![*first, after]));
                        }
                    }
                    out
                };
                ways.push(Reached {
                    facts: look(&followed, &goes),
                    uses: uses.clone(),
                    called: true,
                });
            }
        }
    }
    if ways.is_empty() {
        let followed = found.follow(start, State::entry());
        let goes = || {
            let arrived = arrives(&followed.goes, &[], &placed);
            arrived.into_iter().map(|arrival| vec![arrival]).collect()
        };
        ways.push(Reached {
            facts: look(&followed, &goes),
            uses: Vec::new(),
            called: false,
        });
    }
    Read {
        base,
        data: None,
        ways,
    }
}

/// What is known of the value that an instruction compares.
enum Operand {
    /// It is the one that the set is the type of, from this byte of it on.
    Is(Given, u32),
    Other(String),
    Unknown,
}

impl Fact {
    /// The fact of the rows that lie in the `bytes` bytes from `at` on, where it is of a table and
    /// has one there.
    fn within(&self, at: u64, bytes: u64) -> Option<Fact> {
        let mut fact = self.clone();
        let (Fact::Made { numbers, table, .. } | Fact::Searched { numbers, table, .. }) = &mut fact
        else {
            return None;
        };
        let inside = |row: u64| at <= row && row - at < bytes;
        let rows = std::mem::take(table)
            .into_iter()
            .zip(std::mem::take(numbers));
        (*table, *numbers) = rows.filter(|(row, _)| inside(*row)).unzip();
        (!numbers.is_empty()).then_some(fact)
    }
}

impl Reached {
    fn operand(&self, held: &Held) -> Operand {
        let Kind::Given(given) = &held.kind else {
            return Operand::Unknown;
        };
        let mut found = self.uses.iter().filter_map(|u| lies_in(u, given.source));
        if let Some(from) = found.next() {
            return Operand::Is(*given, from);
        }
        let words = match given.source {
            _ if self.uses.is_empty() => return Operand::Unknown,
            Source::Returned(_) => return Operand::Unknown,
            Source::Argument(n) => format!("integer argument {n} of the function"),
            Source::Word(n) => format!("argument {n} on the stack"),
            Source::Pointed(n, at) => format!("what lies at +{at:#x} of integer argument {n}"),
        };
        Operand::Other(words)
    }

    /// `value` held to the numbers that the instruction asks of `held`.
    fn asked(
        &self,
        held: &Held,
        shows: impl Fn(Option<(&Given, u32)>) -> Match,
        named: &str,
    ) -> Answer {
        let operand = self.operand(held);
        let holds = match &operand {
            Operand::Is(given, from) => shows(Some((given, *from))),
            // What was done to the value before is known whatever the value is.
            _ => match &held.kind {
                Kind::Given(given) => shows(Some((given, 0))),
                _ => shows(None),
            },
        };
        match holds {
            Match::Yes => {}
            Match::Part => {
                return Answer::Part(format!(
                    "{named}, which the number has in common with others: it is not this one alone"
                ))
            }
            Match::No => return Answer::Mismatch(named.into()),
        }
        match operand {
            Operand::Is(..) => Answer::Shown,
            Operand::Other(what) => Answer::Not(format!(
                "{named}, of {what}, which is not what the set is the type of"
            )),
            Operand::Unknown if self.uses == [Place::Returned] => Answer::Not(format!(
                "{named}, and the set is what the function returns: a compare does not show that"
            )),
            Operand::Unknown if self.called => Answer::Not(format!(
                "{named}, and that the value the set is the type of arrives there from the \
                 function that is given it is not shown"
            )),
            Operand::Unknown => Answer::Unfollowed(format!(
                "{named}, and where the value it asks about comes from was not followed"
            )),
        }
    }

    fn of(&self, fact: &Fact, value: i64, base: Base) -> Answer {
        let bytes_of_set = base.bits as usize / 8;
        let whole = low(bytes_of_set);
        let asked = value as u64 & whole;
        let exactly = |same: bool| if same { Match::Yes } else { Match::No };
        // Whether `given` of `bytes` bytes is `number` where the value is this one: and no other, or
        // others that have the same bits there.
        let equal = |given: Option<(&Given, u32)>, bytes: usize, number: u64| match given {
            Some((given, from)) => {
                let own = asked.checked_shr(8 * from).unwrap_or(0);
                let seen = given.seen(bytes);
                let signed = value < 0 && seen == low(seen.count_ones() as usize / 8);
                let below = asked & low(from as usize);
                let all = own & !seen == 0 && below == 0;
                // That a few bits are clear says no number.
                let clear = own == 0 && seen.count_ones() < 8;
                match given.of(own) & low(bytes) == number & low(bytes) {
                    false => Match::No,
                    true if (all || signed) && !clear => Match::Yes,
                    true => Match::Part,
                }
            }
            None => {
                let mask = low(bytes);
                let fits = asked & !mask == 0 || value < 0;
                exactly(fits && asked & mask == number & whole)
            }
        };
        match fact {
            Fact::Nothing(why) => Answer::Not(why.clone()),
            Fact::Undecided(why) => Answer::Part(why.clone()),
            Fact::Equal {
                held,
                bytes,
                number,
            } => {
                let add = match &held.kind {
                    Kind::Given(given) => given.add,
                    _ => 0,
                };
                let named = number.wrapping_sub(add) & low(*bytes);
                self.asked(
                    held,
                    |given| equal(given, *bytes, *number),
                    &format!("it compares with {named:#x}"),
                )
            }
            Fact::Bits {
                held,
                bytes,
                mask,
                asks,
            } => {
                let shows = |given: Option<(&Given, u32)>| match given {
                    Some((given, from)) if given.add == 0 => {
                        let of = mask & given.mask & low(*bytes);
                        let of = of.checked_shl(given.shift).unwrap_or(0) & given.kept;
                        let there = asked.checked_shr(8 * from) == Some(of);
                        exactly(asked != 0 && there && of.checked_shl(8 * from) == Some(asked))
                    }
                    Some(_) => Match::No,
                    None => exactly(asked != 0 && asked == mask & low(*bytes)),
                };
                let mask = mask & low(*bytes);
                if mask.count_ones() as usize > 4 * bytes {
                    return Answer::Not(format!(
                        "it asks for any bit but those of {:#x}: what is left names no single \
                         number",
                        !mask & low(*bytes)
                    ));
                }
                let named = format!("it takes the bits {mask:#x}");
                match (asks, self.asked(held, shows, &named)) {
                    (Asks::Sign, _) if !base.flags => Answer::Not(
                        "it asks whether the value is negative, which many numbers are".into(),
                    ),
                    (Asks::Nothing, _) if mask.count_ones() > 1 => Answer::Part(format!(
                        "{named}, and asks for no number: the compare behind it does"
                    )),
                    (Asks::Compare, _) if mask.count_ones() > 1 => Answer::Part(format!(
                        "{named}, and asks whether any of them is set, which many numbers have"
                    )),
                    // A bit that no compare asks about is no number of its own.
                    (Asks::Nothing, Answer::Mismatch(why)) => Answer::Not(why),
                    (_, answer) => answer,
                }
            }
            Fact::Index {
                held,
                most,
                default,
            } => {
                let shows = |given: Option<(&Given, u32)>| {
                    let index = match given {
                        Some((given, from)) => given.of(asked.checked_shr(8 * from).unwrap_or(0)),
                        None => asked,
                    };
                    match index <= *most {
                        true if default.contains(&index) => Match::Part,
                        inside => exactly(inside),
                    }
                };
                let named = format!("it takes one of {} entries of a table", most + 1);
                match self.asked(held, shows, &named) {
                    Answer::Mismatch(_) => {
                        Answer::Mismatch(format!("{named}, and the number has none"))
                    }
                    answer => answer,
                }
            }
            Fact::Made {
                numbers,
                bytes,
                goes,
                ..
            } => {
                let words: Vec<String> =
                    numbers.iter().take(8).map(|n| format!("{n:#x}")).collect();
                let named = format!("it makes {}", words.join(" or "));
                let arrives = |n: &u64| {
                    goes.iter().any(|way| {
                        let (there, known) = arrived(way, *n);
                        known >= bytes_of_set && there & whole == asked
                    })
                };
                let mut named_here = numbers
                    .iter()
                    .filter(|n| equal(None, *bytes, **n) == Match::Yes)
                    .peekable();
                if named_here.peek().is_none() {
                    return Answer::Mismatch(named);
                }
                match named_here.any(arrives) {
                    true => Answer::Shown,
                    false => Answer::Not(format!(
                        "{named}, and that this goes unchanged where the set is used (what the \
                         function returns, what a pointer it is given points to, or an argument of \
                         a function that takes the set) is not shown"
                    )),
                }
            }
            Fact::Member { held, bytes, mask } => {
                // The instruction takes the number modulo its bits, and only the value itself is
                // the number of the bit.
                let named = format!("it asks for one of the bits of {mask:#x}");
                let Operand::Is(given, 0) = self.operand(held) else {
                    return Answer::Not(format!(
                        "{named}, by a number that is not shown to be what the set is the type of"
                    ));
                };
                let itself = given.add == 0 && given.shift == 0 && asked & !given.seen(8) == 0;
                match itself && asked < 8 * *bytes as u64 {
                    false => Answer::Not(format!("{named}, by another number than the value")),
                    true if mask >> asked & 1 == 1 => Answer::Shown,
                    true => Answer::Mismatch(format!("{named}, and bit {asked} is clear")),
                }
            }
            Fact::Searched {
                held,
                bytes,
                numbers,
                ..
            } => {
                let shows = |given: Option<(&Given, u32)>| {
                    let all = || numbers.iter().map(|n| equal(given, *bytes, *n));
                    let one = all().find(|m| *m == Match::Yes);
                    let part = || all().find(|m| *m == Match::Part);
                    one.or_else(part).unwrap_or(Match::No)
                };
                let named = format!("it is searched in the {} rows of a table", numbers.len());
                match self.asked(held, shows, &named) {
                    Answer::Mismatch(_) => {
                        Answer::Mismatch(format!("{named}, and none has the number"))
                    }
                    answer => answer,
                }
            }
        }
    }
}

impl Read {
    /// What the citation, of what `quoted` says, is worth for `value`.
    pub(crate) fn of(&self, value: i64, quoted: Option<&str>) -> Answer {
        let bytes = quoted.map_or(0, |quoted| quoted.split_whitespace().count());
        let answers = self.ways.iter().flat_map(|way| {
            let facts = way.facts.iter().filter_map(|fact| match self.data {
                Some(at) => fact.within(at, bytes as u64),
                None => Some(fact.clone()),
            });
            facts.map(|fact| way.of(&fact, value, self.base))
        });
        let best = answers.min_by_key(Answer::rank);
        best.unwrap_or_else(|| {
            Answer::Not(match self.data {
                Some(_) => "no code that was followed takes these bytes for a \
                            number of the set: cite the instruction that reads them"
                    .into(),
                None => "nothing of it was followed".into(),
            })
        })
    }
}

#[cfg(test)]
#[path = "../../tests/reading/number.rs"]
mod tests;
