// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-45, the human-assisted split: what a person needs to split a local decomp merged, read from
//! the instruction stream ([`crate::effects`]), never from the C's text; and the C as a person's
//! split shows it.
//!
//! - A local decomp keeps in a register: each **definition** (the instruction whose write of a
//!   register reaches a use, register copies followed back) with its **uses** (a call's argument,
//!   or a line), and the C's tokens printing it. A definition decomp keeps in a register varnode is
//!   split by decomp itself (a symbol limited by its first-use address, `type varnode`, ps4-abi
//!   ABI-156); one it keeps in none (a global's value it propagated, the spike of ATL-45) is shown
//!   renamed by the display only.
//! - A stack slot: its **ranges** between redefinitions, each with the type its uses give it (a
//!   pointer to it passed to a parameter of a known prototype, `ioctl`'s `_IOR` size, a store's
//!   width), boundaries for a person to approve. Its address is taken, so decomp is never told a
//!   range: the display renames the slot's tokens by each one's instruction and declares each
//!   range's variable.

use std::collections::{BTreeMap, BTreeSet};

use atlas_choices::annotations::{Global, Local, Register, Storage};
use atlas_shared::ioccom;

use crate::c::{whole_arguments, CLine, CToken, Given, Pseudo, ALIAS};
use crate::decomp::TokenKind;
use crate::effects::{Effects, FrameAccess, Value};
use crate::ghidra_facts::{Facts, Signature};

/// A token's place in the C: its line and its index there.
pub type At = (usize, usize);

/// A use of a definition or of a range: the instruction, and what it is (`sysctlnametomib arg0`,
/// `line 12`), and the line of the C it is on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Use {
    pub at: u64,
    pub what: String,
    pub line: Option<usize>,
}

/// One definition of a register local: the instruction writing it and the register.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Definition {
    pub at: u64,
    /// The register written, by its 64-bit name (`RAX`, `R15`).
    pub register: String,
    /// What a name for it is keyed by in annotations/: the register from this instruction.
    /// `None` for a register no local is kept in.
    pub key: Option<Storage>,
    /// What defines it: `g_trcmem_total.name`, `_getprogname()`, `the constant 0x1`.
    pub what: String,
    pub uses: Vec<Use>,
    /// The C's tokens printing it.
    pub tokens: Vec<At>,
    /// Whether decomp keeps it in a register varnode it splits by a symbol from `at`; else the
    /// display shows a person's name for it.
    pub decomp: bool,
    /// The type its uses give it, and why.
    pub inferred: Option<(String, String)>,
}

/// One range of a stack slot between redefinitions: its first and last instruction (inclusive).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotRange {
    pub from: u64,
    pub to: u64,
    pub inferred: Option<(String, String)>,
    pub uses: Vec<Use>,
    pub tokens: Vec<At>,
}

/// What the split panel of a local shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Panel {
    /// The local as the C names it, and where decomp keeps it.
    pub variable: String,
    pub storage: Storage,
    /// A register local's definitions, by address.
    pub definitions: Vec<Definition>,
    /// A stack slot's ranges, by address.
    pub ranges: Vec<SlotRange>,
    /// A stack slot's address passed to a call: each call.
    pub taken: Vec<Use>,
    /// The tokens no definition holds.
    pub unplaced: Vec<At>,
    /// Why nothing could be read, where nothing was.
    pub why: Option<String>,
}

/// The split panel of the local token `token` of line `line` of `p` names: its definitions, or
/// its ranges, from `effects` (the function's instructions), the facts' prototypes and the image's
/// globals `globals` (for the words). Refused for a token that is no local.
pub fn panel(
    p: &Pseudo,
    effects: &Effects,
    facts: &Facts,
    globals: &[Global],
    line: usize,
    token: usize,
) -> Result<Panel, String> {
    let t = p
        .lines
        .get(line)
        .and_then(|l| l.tokens.get(token))
        .ok_or_else(|| format!("line {line} of the C has no token {token}"))?;
    let storage = match (t.kind, t.local) {
        (TokenKind::Variable, Some(s)) => s,
        _ => return Err(format!("{:?} is no local of the C", t.text)),
    };
    let mut out = Panel {
        variable: t.text.clone(),
        storage,
        definitions: Vec::new(),
        ranges: Vec::new(),
        taken: Vec::new(),
        unplaced: Vec::new(),
        why: None,
    };
    match storage {
        Storage::Register { .. } => {
            let tokens = variable_tokens(p, storage, &t.text);
            let (defs, unplaced) = definitions(p, effects, facts, globals, &tokens, storage);
            out.definitions = defs;
            out.unplaced = unplaced;
            if out.definitions.is_empty() {
                out.why = Some(
                    "no use of it is a call's argument or a call's result: its definitions are not \
                     read from the instructions"
                        .into(),
                );
            }
        }
        Storage::Stack { offset } => match ranges(p, effects, facts, offset) {
            Ok((r, taken)) => {
                out.ranges = r;
                out.taken = taken;
            }
            Err(why) => out.why = Some(why),
        },
    }
    Ok(out)
}

/// The tokens of the C printing the local at `storage`, or a local the display names `name` (a
/// definition split out under a shared name): a use, never its declaration.
fn variable_tokens(p: &Pseudo, storage: Storage, name: &str) -> Vec<At> {
    let mut out = Vec::new();
    for (i, l) in p.lines.iter().enumerate() {
        for (j, t) in l.tokens.iter().enumerate() {
            let mine = t.local == Some(storage) || (t.text == name && t.local.is_some());
            if t.kind == TokenKind::Variable && mine && t.address.is_some() {
                out.push((i, j));
            }
        }
    }
    out
}

/// The function a call at `at` calls, as the C names it: the function token printing the call.
fn callee_at(p: &Pseudo, at: u64) -> Option<String> {
    p.lines
        .iter()
        .flat_map(|l| &l.tokens)
        .find(|t| t.kind == TokenKind::Function && t.passed.is_none() && t.address == Some(at))
        .map(|t| t.text.clone())
}

/// What the facts declare `name` with, where it is not Ghidra's guess.
fn signature(facts: &Facts, name: &str) -> Option<Signature> {
    facts
        .functions
        .values()
        .find(|f| f.name == name && !f.is_guess())
        .and_then(|f| f.prototype.signature())
}

/// The type of parameter `position` of `callee` by its known prototype, without the qualifiers
/// that say nothing of what it points at (`restrict`, `volatile`): `char * restrict` is `char *`.
fn param_type(facts: &Facts, callee: &str, position: usize) -> Option<String> {
    let s = signature(facts, callee)?;
    let ty = s.params?.get(position)?.0.clone();
    let words: Vec<&str> = ty
        .split_whitespace()
        .filter(|w| !matches!(*w, "restrict" | "__restrict" | "volatile"))
        .collect();
    let ty = words.join(" ").replace(" *", "*").replace('*', " *");
    let ty = ty.replace("  ", " ").trim().replace(" * *", " **");
    (!ty.is_empty()).then_some(ty)
}

/// An address of the image's data as a person named it: a field of an instance, an instance, a
/// scalar; else `[0x…]`.
fn global_words(globals: &[Global], at: u64) -> String {
    let Some(g) = globals.iter().find(|g| g.contains(at)) else {
        return format!("[{at:#x}]");
    };
    match (g.field_at(at), g.place(at)) {
        (Some(f), _) => format!("{}.{}", g.name, f.name),
        (None, Some((_, 0))) => g.name.clone(),
        (None, Some((_, off))) => format!("{}+{off:#x}", g.name),
        (None, None) => g.name.clone(),
    }
}

/// What a value is, in a person's words.
fn value_words(p: &Pseudo, globals: &[Global], v: &Value) -> String {
    match v {
        Value::String { text, .. } => format!("\"{text}\""),
        Value::Address(a) => format!("the address {a:#x}"),
        Value::Frame(slot) => format!("the address of the frame's {slot}"),
        Value::Result { call } => match callee_at(p, *call) {
            Some(name) => format!("{name}()"),
            None => format!("the result of the call at {call:#x}"),
        },
        Value::Global { at, .. } => global_words(globals, *at),
        Value::Constant(c) => format!("the constant {c:#x}"),
        Value::Unknown => "a value the instructions do not say".into(),
    }
}

/// Whether the token at `at` is the left side of an assignment: `x = …`.
fn assigned(lines: &[CLine], at: At) -> bool {
    lines[at.0].tokens[at.1 + 1..]
        .iter()
        .map(|t| t.text.trim())
        .find(|t| !t.is_empty())
        == Some("=")
}

/// The definitions of a register local whose uses are `tokens`, and the tokens none holds: each use
/// that is a whole argument of a call is the definition the instructions trace that argument to;
/// each `x = f()` the call's result; each other token of decomp's merge group of one of them, that
/// one's.
fn definitions(
    p: &Pseudo,
    e: &Effects,
    facts: &Facts,
    globals: &[Global],
    tokens: &[At],
    own: Storage,
) -> (Vec<Definition>, Vec<At>) {
    let arguments: BTreeMap<At, (String, usize)> = whole_arguments(&p.lines)
        .into_iter()
        .map(|(at, callee, position)| (at, (callee, position)))
        .collect();
    // Every definition the instructions know: each call argument's origin, each call's result.
    let mut known: BTreeMap<u64, (String, Value)> = BTreeMap::new();
    for c in &e.calls {
        known.insert(c.at, ("RAX".into(), Value::Result { call: c.at }));
    }
    for c in &e.calls {
        for (v, o) in c.args.iter().zip(&c.origins) {
            if let Some((at, register)) = o {
                known
                    .entry(*at)
                    .or_insert_with(|| (register.clone(), v.clone()));
            }
        }
    }
    let mut defs: BTreeMap<u64, Definition> = BTreeMap::new();
    let mut held: BTreeMap<At, u64> = BTreeMap::new();
    let mut pending = Vec::new();
    let new_def = |at: u64, register: &str, value: &Value| Definition {
        at,
        register: register.to_string(),
        key: Register::named(register).map(|r| Storage::Register { register: r, at }),
        what: value_words(p, globals, value),
        uses: Vec::new(),
        tokens: Vec::new(),
        decomp: false,
        inferred: None,
    };
    for &(li, ti) in tokens {
        let t = &p.lines[li].tokens[ti];
        let Some(address) = t.address else { continue };
        if let Some((callee, position)) = arguments.get(&(li, ti)) {
            let origin = e.call(address).and_then(|c| {
                Some((
                    c.origins.get(*position)?.clone()?,
                    c.args[*position].clone(),
                ))
            });
            if let Some(((at, register), value)) = origin {
                let d = defs
                    .entry(at)
                    .or_insert_with(|| new_def(at, &register, &value));
                d.tokens.push((li, ti));
                d.uses.push(Use {
                    at: address,
                    what: format!("{callee} arg{position}"),
                    line: Some(li),
                });
                held.insert((li, ti), at);
                continue;
            }
        }
        if assigned(&p.lines, (li, ti)) {
            // What the assignment's right side is: a call printed there (its result), or a
            // global (the instruction that loads it, where one the instructions trace does).
            let rhs = p.lines[li].tokens[ti + 1..]
                .iter()
                .skip_while(|x| x.text.trim().is_empty() || x.text.trim() == "=")
                .find(|x| !x.text.trim().is_empty());
            let origin = match rhs {
                Some(r) if r.kind == TokenKind::Function && r.address == Some(address) => known
                    .get(&address)
                    .map(|(register, value)| (address, register.clone(), value.clone())),
                Some(r) => r.global.and_then(|g| {
                    known
                        .iter()
                        .find_map(|(at, (register, value))| match value {
                            Value::Global { at: read, .. } if *read == g => {
                                Some((*at, register.clone(), value.clone()))
                            }
                            _ => None,
                        })
                }),
                None => None,
            };
            if let Some((at, register, value)) = origin {
                let d = defs
                    .entry(at)
                    .or_insert_with(|| new_def(at, &register, &value));
                d.tokens.push((li, ti));
                held.insert((li, ti), at);
                continue;
            }
            // A value the instruction at the assignment computes (an arithmetic, a load, a
            // constant): defined there, in the register decomp keeps its value in.
            let kept = t
                .value
                .and_then(|g| p.values.get(g))
                .and_then(|v| v.storage)
                .or(Some(own).filter(|_| p.values.iter().all(|v| v.variable != t.text)));
            if let Some(Storage::Register { register, .. }) = kept {
                let d = defs.entry(address).or_insert_with(|| Definition {
                    what: format!("what line {} computes", li + 1),
                    ..new_def(address, register.name(), &Value::Unknown)
                });
                d.key = kept;
                d.tokens.push((li, ti));
                held.insert((li, ti), address);
                continue;
            }
        }
        pending.push((li, ti));
    }
    // decomp's merge groups: a token of a group one definition holds is that definition's.
    let mut by_group: BTreeMap<usize, BTreeSet<u64>> = BTreeMap::new();
    for (at, d) in &held {
        if let Some(g) = p.lines[at.0].tokens[at.1].value {
            by_group.entry(g).or_default().insert(*d);
        }
    }
    let one = (defs.len() == 1)
        .then(|| defs.keys().next().copied())
        .flatten();
    let mut unplaced = Vec::new();
    for (li, ti) in pending {
        let t = &p.lines[li].tokens[ti];
        // Every definition of its merge group: decomp joins them, so a use of the group is each's.
        let owners: Vec<u64> = match t.value {
            Some(g) => by_group
                .get(&g)
                .map(|s| s.iter().copied().collect())
                .unwrap_or_default(),
            None if p.values.iter().all(|v| v.variable != t.text) => one.into_iter().collect(),
            None => Vec::new(),
        };
        if owners.is_empty() {
            unplaced.push((li, ti));
            continue;
        }
        let what = match arguments.get(&(li, ti)) {
            Some((callee, position)) => format!("{callee} arg{position}"),
            None => format!("line {}", li + 1),
        };
        for o in owners {
            let Some(d) = defs.get_mut(&o) else { continue };
            d.tokens.push((li, ti));
            if !assigned(&p.lines, (li, ti)) {
                d.uses.push(Use {
                    at: t.address.unwrap_or(0),
                    what: what.clone(),
                    line: Some(li),
                });
            }
        }
    }
    let mut out: Vec<Definition> = defs.into_values().collect();
    for d in &mut out {
        d.uses.sort_by(|a, b| (a.at, &a.what).cmp(&(b.at, &b.what)));
        d.uses.dedup();
        d.tokens.sort();
        d.tokens.dedup();
        // decomp's own key for the value, where the definition's tokens print one merge group it
        // keeps in a register: what a symbol for it is told (its usepoint may be a copy's).
        let groups: BTreeSet<usize> = d
            .tokens
            .iter()
            .filter_map(|(i, j)| p.lines[*i].tokens[*j].value)
            .collect();
        if let [g] = groups.into_iter().collect::<Vec<_>>()[..] {
            if let Some(k) = p.values.get(g).and_then(|v| v.storage) {
                d.key = Some(k);
            }
        }
        d.decomp = d
            .key
            .is_some_and(|k| k == own || p.values.iter().any(|v| v.storage == Some(k)));
        d.inferred = inferred_of(p, facts, d, e);
    }
    (out, unplaced)
}

/// The type a definition's own call or its uses give it: the callee's return type for a call's
/// result, else the parameter type of the first call it is passed to whose prototype is known.
fn inferred_of(p: &Pseudo, facts: &Facts, d: &Definition, e: &Effects) -> Option<(String, String)> {
    if e.call(d.at).is_some() && d.register == "RAX" {
        if let Some(callee) = callee_at(p, d.at) {
            if let Some(s) = signature(facts, &callee).filter(|s| !s.returns.trim().is_empty()) {
                let ty = s.returns.trim().to_string();
                return Some((ty.clone(), format!("{callee} returns {ty}")));
            }
        }
    }
    d.uses.iter().find_map(|u| {
        let (callee, position) = u.what.rsplit_once(" arg")?;
        let ty = param_type(facts, callee, position.parse().ok()?)?;
        Some((
            ty.clone(),
            format!("passed to {callee} as its {ty} at {:#x}", u.at),
        ))
    })
}

/// How sure a type a range's use gives is: a store's or a read's width alone, or a prototype's
/// parameter or an ioctl's size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Sure {
    Width,
    Named,
}

/// A type a slot's use gives it, how sure, and why.
type Typed = (String, Sure, String);

/// One instruction touching a slot: where, whether it writes the slot, the type it gives and how
/// sure, and its words.
struct Event {
    /// Where it begins: a call's, the instruction taking the slot's address for it.
    start: u64,
    at: u64,
    writes: bool,
    ty: Option<Typed>,
    what: String,
}

/// An unsigned integer type of `width` bytes; else bytes.
fn sized(width: u64) -> String {
    match width {
        1 => "uint8_t".into(),
        2 => "uint16_t".into(),
        4 => "uint32_t".into(),
        8 => "uint64_t".into(),
        n => format!("uint8_t [{n}]"),
    }
}

/// The size of a type a range is given, where it is known.
fn size_of(ty: &str) -> Option<u64> {
    atlas_shared::types::type_size(ty, &BTreeMap::new())
}

/// Whether two types a slot's uses give are one variable's: the same, or the same size where one
/// is a width alone.
fn agree(a: &Typed, b: &Typed) -> bool {
    a.0 == b.0 || ((a.1 == Sure::Width || b.1 == Sure::Width) && size_of(&a.0) == size_of(&b.0))
}

/// The frame slot the listing writes for a displacement from `rbp`.
fn frame_slot(displacement: i64) -> String {
    if displacement < 0 {
        format!("rbp-{:#x}", displacement.unsigned_abs())
    } else {
        format!("rbp+{displacement:#x}")
    }
}

/// The ranges of the stack slot at `offset` (from the stack at the function's entry) between its
/// redefinitions, and each call its address is passed to. A range starts where the slot is written
/// as a type that does not agree with the range before it; reads and writes that agree extend it.
pub fn ranges(
    p: &Pseudo,
    e: &Effects,
    facts: &Facts,
    offset: i64,
) -> Result<(Vec<SlotRange>, Vec<Use>), String> {
    if !e.framed {
        return Err(
            "the function sets up no frame at rbp (push rbp; mov rbp, rsp): its stack slots are \
             not read from the instructions"
                .into(),
        );
    }
    let displacement = offset + 8;
    let slot = frame_slot(displacement);
    let mut events = Vec::new();
    for u in e.frame.iter().filter(|u| u.displacement == displacement) {
        match &u.access {
            FrameAccess::Store(v) => events.push(Event {
                start: u.at,
                at: u.at,
                writes: true,
                ty: Some((
                    sized(u.width),
                    Sure::Width,
                    format!("written {} bytes", u.width),
                )),
                what: match v {
                    Value::Constant(c) => format!("{c:#x} written ({} bytes)", u.width),
                    _ => format!("written ({} bytes)", u.width),
                },
            }),
            FrameAccess::Load => events.push(Event {
                start: u.at,
                at: u.at,
                writes: false,
                ty: Some((
                    sized(u.width),
                    Sure::Width,
                    format!("read {} bytes", u.width),
                )),
                what: format!("read ({} bytes)", u.width),
            }),
            FrameAccess::Address => {}
        }
    }
    let mut taken = Vec::new();
    for c in &e.calls {
        for (position, v) in c.args.iter().enumerate() {
            if *v != Value::Frame(slot.clone()) {
                continue;
            }
            let callee = callee_at(p, c.at).unwrap_or_else(|| format!("the call at {:#x}", c.at));
            let what = format!("{callee} arg{position}");
            taken.push(Use {
                at: c.at,
                what: what.clone(),
                line: line_of(p, c.at),
            });
            let (ty, writes) = passed_type(facts, &callee, position, &c.args);
            let start = c
                .origins
                .get(position)
                .and_then(|o| o.as_ref().map(|(a, _)| *a))
                .filter(|a| *a < c.at)
                .unwrap_or(c.at);
            events.push(Event {
                start,
                at: c.at,
                writes,
                ty,
                what,
            });
        }
    }
    events.sort_by_key(|x| (x.start, x.at));
    let mut out: Vec<(SlotRange, Option<Typed>)> = Vec::new();
    for ev in events {
        let starts = match out.last() {
            None => true,
            Some((_, have)) => {
                ev.writes
                    && match (have, &ev.ty) {
                        (Some(a), Some(b)) => !agree(a, b),
                        _ => false,
                    }
            }
        };
        if starts {
            out.push((
                SlotRange {
                    from: ev.start,
                    to: ev.at,
                    inferred: None,
                    uses: Vec::new(),
                    tokens: Vec::new(),
                },
                None,
            ));
        }
        let Some((r, have)) = out.last_mut() else {
            continue;
        };
        r.to = r.to.max(ev.at);
        r.uses.push(Use {
            at: ev.at,
            what: ev.what,
            line: line_of(p, ev.at),
        });
        if let Some(b) = ev.ty {
            let better = match have {
                None => true,
                Some(a) => agree(a, &b) && b.1 > a.1,
            };
            if better {
                *have = Some(b);
            }
        }
    }
    let ranges = out
        .into_iter()
        .map(|(mut r, ty)| {
            r.inferred = ty.map(|(t, _, why)| (t, why));
            r.tokens = slot_tokens(p, Storage::Stack { offset }, r.from, r.to);
            r
        })
        .collect();
    Ok((ranges, taken))
}

/// The type a pointer to a slot passed to parameter `position` of `callee` gives it, and whether
/// the call writes the slot: `ioctl`'s command's `_IOR`/`_IOWR` size; a parameter of a known
/// prototype, `T *` giving `T`, a `char *` followed by a constant giving `char [n]` (a buffer and
/// its size), a `const` one read only.
fn passed_type(
    facts: &Facts,
    callee: &str,
    position: usize,
    args: &[Value],
) -> (Option<Typed>, bool) {
    if callee == "ioctl" && position == 2 {
        if let Some(Value::Constant(c)) = args.get(1) {
            if let Some(i) = ioccom::decode(*c) {
                let writes = matches!(
                    i.direction,
                    ioccom::Direction::Out | ioccom::Direction::InOut
                );
                return (
                    Some((
                        sized(u64::from(i.length)),
                        Sure::Named,
                        format!(
                            "{} by ioctl's command {c:#x}, {} bytes",
                            if writes { "written" } else { "read" },
                            i.length
                        ),
                    )),
                    writes,
                );
            }
        }
    }
    let Some(ty) = param_type(facts, callee, position) else {
        return (None, true);
    };
    let Some(base) = ty.strip_suffix('*').map(str::trim) else {
        return (None, true);
    };
    let constant = base.starts_with("const ");
    let element = base.trim_start_matches("const ").trim();
    if element.is_empty() || element == "void" {
        return (None, !constant);
    }
    if element == "char" {
        if let Some(Value::Constant(n)) = args.get(position + 1) {
            if !constant && *n > 0 && *n <= 0x10000 {
                return (
                    Some((
                        format!("char [{n}]"),
                        Sure::Named,
                        format!("passed to {callee} as its {ty}, {n} bytes"),
                    )),
                    true,
                );
            }
        }
    }
    (
        Some((
            element.to_string(),
            Sure::Named,
            format!("passed to {callee} as its {ty}"),
        )),
        !constant,
    )
}

/// The first line of the C printing the instruction at `at`.
fn line_of(p: &Pseudo, at: u64) -> Option<usize> {
    p.lines.iter().position(|l| l.prints(at))
}

/// The tokens of the slot at `storage` whose instruction is in `[from, to]`: a token's own
/// instruction, else its line's.
fn slot_tokens(p: &Pseudo, storage: Storage, from: u64, to: u64) -> Vec<At> {
    let mut out = Vec::new();
    for (i, l) in p.lines.iter().enumerate() {
        for (j, t) in l.tokens.iter().enumerate() {
            if t.kind != TokenKind::Variable || t.local != Some(storage) {
                continue;
            }
            let inside = match t.address {
                Some(a) => (from..=to).contains(&a),
                None => {
                    !l.addresses.is_empty() && l.addresses.iter().all(|a| (from..=to).contains(a))
                }
            };
            if inside {
                out.push((i, j));
            }
        }
    }
    out
}

/// The C as a person's split shows it (ATL-45), after [`crate::c::c_of`]: each name decomp was told
/// for a definition sharing its person's name shown as that name, and declared once; each range of
/// a stack slot a person named shown by its name on the tokens of its instructions, and declared
/// under the slot's declaration; each definition a person named that decomp keeps in no register
/// (so its symbol attached to nothing) shown by its name on its tokens. Each display-only name says
/// so on its token. `effects` are the function's (`None` where its instructions cannot be read: the
/// last is then left as decomp printed it). The line → address map stays right: no line of an
/// instruction is added or removed.
pub fn show(p: &mut Pseudo, effects: Option<&Effects>, facts: &Facts, given: &Given) {
    if let Some(aliases) = given.aliases.get(&p.address) {
        for t in p.lines.iter_mut().flat_map(|l| l.tokens.iter_mut()) {
            if let Some(name) = aliases.get(&t.text) {
                t.text.clone_from(name);
            }
        }
        for a in &mut p.annotations {
            for (alias, name) in aliases {
                *a = a.replace(alias.as_str(), name);
            }
        }
        dedupe_declarations(p, None);
    }
    // Decomp may declare one forced union slot twice, once for each recovered use.
    let unions: BTreeSet<&str> = given
        .decomp
        .renames
        .get(&p.address)
        .into_iter()
        .flatten()
        .filter(|r| matches!(r.storage, Storage::Stack { .. }))
        .filter(|r| {
            r.ty.as_ref().is_some_and(|ty| {
                given.described.iter().any(|d| {
                    d.name == *ty && matches!(d.shape, crate::ghidra_facts::Shape::Union { .. })
                })
            })
        })
        .map(|r| r.name.as_str())
        .collect();
    if !unions.is_empty() {
        dedupe_declarations(p, Some(&unions));
    }
    let mut slots: BTreeMap<i64, Vec<&Local>> = BTreeMap::new();
    for l in given.ranges.iter().filter(|l| l.function == p.address) {
        if let (Storage::Stack { offset }, Some(_)) = (l.storage, l.range) {
            slots.entry(offset).or_default().push(l);
        }
    }
    for (_, mut ranges) in slots {
        ranges.sort_by_key(|r| r.range.map(|(from, _)| from));
        show_ranges(p, &ranges);
    }
    if let Some(e) = effects {
        show_unkept(p, e, facts, given);
    }
}

/// The declarations printed twice (one name several definitions share, told to decomp as one
/// symbol each): the later ones dropped. A declaration is a line of no instruction declaring one
/// variable.
fn dedupe_declarations(p: &mut Pseudo, names: Option<&BTreeSet<&str>>) {
    let mut seen = BTreeSet::new();
    let mut i = 0;
    let mut dropped = false;
    while i < p.lines.len() {
        let l = &p.lines[i];
        let declares = l.addresses.is_empty()
            && l.tokens.iter().any(|t| {
                t.kind == TokenKind::Variable
                    && names.is_none_or(|names| names.contains(t.text.as_str()))
            })
            && l.text().trim_end().ends_with(';')
            && !l.text().contains('=');
        if declares && !seen.insert(l.text().trim().to_string()) {
            p.lines.remove(i);
            dropped = true;
            continue;
        }
        i += 1;
    }
    if dropped {
        for (k, v) in p.values.iter_mut().enumerate() {
            v.line = p
                .lines
                .iter()
                .position(|l| l.tokens.iter().any(|t| t.value == Some(k)));
        }
    }
}

/// Why a range's name is the display's.
fn range_words(r: &Local, slot: &str) -> String {
    let (from, to) = r.range.unwrap_or_default();
    format!(
        "{} is {slot} from {from:#x} to {to:#x}, named by a person: display only (ATL-45), decomp \
         keeps the slot as one variable, its address taken",
        r.name
    )
}

/// The declaration line of the local at `storage`: a line of no instruction naming it.
fn declaration_of(p: &Pseudo, storage: Storage) -> Option<usize> {
    p.lines.iter().position(|l| {
        l.addresses.is_empty()
            && l.tokens.iter().any(|t| {
                t.kind == TokenKind::Variable && t.local == Some(storage) && t.display.is_none()
            })
    })
}

/// A slot's named ranges shown (`ranges`, ordered by their first instruction): each token of the
/// slot shown by the name of the range its instruction is in, or the range it follows until the
/// next one begins (the slot keeps its value until it is redefined); an element `[0]` of an
/// array slot dropped for a range of no array, and its address (an array's name) written `&name`;
/// each range's variable declared under the slot's.
fn show_ranges(p: &mut Pseudo, ranges: &[&Local]) {
    let Some(first) = ranges.first() else { return };
    let storage = first.storage;
    let Some(d) = declaration_of(p, storage) else {
        return;
    };
    let decl = &p.lines[d];
    let slot = decl
        .tokens
        .iter()
        .find(|t| t.kind == TokenKind::Variable && t.local == Some(storage))
        .map_or_else(String::new, |t| t.text.clone());
    let array_slot = decl.text().contains('[');
    let pick = |a: u64| -> Option<&Local> {
        let k = ranges
            .iter()
            .rposition(|r| r.range.is_some_and(|(from, _)| from <= a))?;
        let (_, to) = ranges[k].range?;
        let next = ranges
            .get(k + 1)
            .and_then(|r| r.range)
            .map(|(from, _)| from);
        (a <= to || next.is_none_or(|n| a < n)).then_some(ranges[k])
    };
    for i in 0..p.lines.len() {
        let line_at = p.lines[i].addresses.first().copied();
        let mut j = p.lines[i].tokens.len();
        while j > 0 {
            j -= 1;
            let t = &p.lines[i].tokens[j];
            if t.kind != TokenKind::Variable || t.local != Some(storage) || t.display.is_some() {
                continue;
            }
            let Some(r) = t.address.or(line_at).and_then(pick) else {
                continue;
            };
            let array = r.ty.as_deref().is_some_and(|t| t.contains('['));
            let line = &mut p.lines[i];
            let index: Vec<&str> = line.tokens[j + 1..]
                .iter()
                .take(3)
                .map(|t| t.text.trim())
                .collect();
            let element = index == ["[", "0", "]"];
            let addressed = line.tokens[..j]
                .iter()
                .rev()
                .map(|t| t.text.trim())
                .find(|t| !t.is_empty())
                == Some("&");
            let t = &mut line.tokens[j];
            t.text = if !array && array_slot && !element && !addressed {
                format!("&{}", r.name)
            } else {
                r.name.clone()
            };
            t.person = true;
            t.display = Some(range_words(r, &slot));
            t.local_range = r.range;
            if !array && element {
                line.tokens.drain(j + 1..j + 4);
            }
        }
    }
    let indent = p.lines[d]
        .tokens
        .first()
        .filter(|t| t.kind == TokenKind::Syntax && t.text.trim().is_empty())
        .map(|t| t.text.clone());
    for (k, r) in ranges.iter().enumerate() {
        let Some((from, to)) = r.range else { continue };
        let mut line = CLine::default();
        if let Some(i) = &indent {
            line.tokens
                .push(CToken::plain(TokenKind::Syntax, i.clone(), None));
        }
        let ty = r.ty.clone().unwrap_or_else(|| "?".into());
        let (base, count) = match atlas_shared::types::array(&ty) {
            Some((b, n)) => (b.trim().to_string(), format!(" [{n}]")),
            None => (ty.clone(), String::new()),
        };
        let mut ty_token = CToken::plain(TokenKind::Type, base, None);
        ty_token.person = true;
        line.tokens.push(ty_token);
        line.tokens
            .push(CToken::plain(TokenKind::Syntax, " ".into(), None));
        let mut var = CToken::plain(TokenKind::Variable, r.name.clone(), None);
        var.local = Some(r.storage);
        var.local_range = r.range;
        var.person = true;
        var.display = Some(range_words(r, &slot));
        line.tokens.push(var);
        line.tokens
            .push(CToken::plain(TokenKind::Syntax, format!("{count};"), None));
        line.tokens.push(CToken::plain(
            TokenKind::Comment,
            format!(" /* {slot} from {from:#x} to {to:#x}: display only (ATL-45) */"),
            None,
        ));
        p.lines.insert(d + 1 + k, line);
    }
    relocate_values(p);
}

/// Each merged value's first line again, after lines were added or taken away.
fn relocate_values(p: &mut Pseudo) {
    for (k, v) in p.values.iter_mut().enumerate() {
        v.line = p
            .lines
            .iter()
            .position(|l| l.tokens.iter().any(|t| t.value == Some(k)));
    }
}

/// Each register definition a person named whose symbol decomp attached to no value (it keeps the
/// value in no register: the spike of ATL-45) shown by its name on the tokens printing it.
fn show_unkept(p: &mut Pseudo, e: &Effects, facts: &Facts, given: &Given) {
    let named: Vec<&crate::decomp::Rename> = given
        .decomp
        .renames
        .get(&p.address)
        .map(|r| r.iter().collect())
        .unwrap_or_default();
    let aliases = given.aliases.get(&p.address);
    for r in named {
        if !matches!(r.storage, Storage::Register { .. }) {
            continue;
        }
        let kept = p
            .lines
            .iter()
            .flat_map(|l| &l.tokens)
            .any(|t| t.local == Some(r.storage) && t.address.is_some());
        if kept {
            continue;
        }
        let person = aliases
            .and_then(|a| a.get(&r.name))
            .cloned()
            .unwrap_or_else(|| r.name.clone());
        // The definition at the name's key, among every register local's.
        let mut found = None;
        let variables: BTreeSet<(String, Storage)> = p
            .lines
            .iter()
            .flat_map(|l| &l.tokens)
            .filter(|t| t.kind == TokenKind::Variable && t.address.is_some() && t.display.is_none())
            .filter_map(|t| {
                let s = t.local?;
                matches!(s, Storage::Register { .. }).then(|| (t.text.clone(), s))
            })
            .collect();
        for (name, storage) in variables {
            let tokens = variable_tokens(p, storage, &name);
            let (defs, _) = definitions(p, e, facts, &given.globals, &tokens, storage);
            if let Some(d) = defs.into_iter().find(|d| d.key == Some(r.storage)) {
                found = Some(d);
                break;
            }
        }
        let Some(d) = found else { continue };
        let words = format!(
            "{person} is the value {} defines at {:#x} ({}), named by a person: display only \
             (ATL-45), decomp keeps it in no register a symbol splits",
            d.register, d.at, d.what
        );
        let was = d
            .tokens
            .first()
            .map(|(i, j)| p.lines[*i].tokens[*j].text.clone());
        for (i, j) in &d.tokens {
            let t = &mut p.lines[*i].tokens[*j];
            t.text.clone_from(&person);
            t.person = true;
            t.display = Some(words.clone());
            // The displayed definition owns this name, rather than the merged local
            // decomp printed. Keep that choice identity for editors and submission.
            t.local = Some(r.storage);
        }
        // Declared as the variable it was printed as, where nothing declares the name yet.
        let declared = p.lines.iter().any(|l| {
            l.addresses.is_empty()
                && l.tokens
                    .iter()
                    .any(|t| t.kind == TokenKind::Variable && t.text == person)
        });
        let decl = was.and_then(|was| {
            p.lines
                .iter()
                .position(|l| {
                    l.addresses.is_empty()
                        && l.tokens
                            .iter()
                            .any(|t| t.kind == TokenKind::Variable && t.text == was)
                })
                .map(|k| (k, was))
        });
        if let (false, Some((k, was))) = (declared, decl) {
            let mut line = p.lines[k].clone();
            for t in &mut line.tokens {
                if t.kind == TokenKind::Variable && t.text == was {
                    t.text.clone_from(&person);
                    t.person = true;
                    t.display = Some(words.clone());
                    t.local = Some(r.storage);
                }
            }
            line.tokens.push(CToken::plain(
                TokenKind::Comment,
                " /* display only (ATL-45) */".into(),
                None,
            ));
            p.lines.insert(k + 1, line);
            relocate_values(p);
        }
        let head = format!("not applied: {}: ", r.name);
        p.annotations.retain(|a| !a.starts_with(&head));
        p.annotations.push(format!(
            "{person}: shown by the display only (ATL-45): decomp keeps the value {} defines at \
             {:#x} in no register a symbol splits",
            d.register, d.at
        ));
    }
}

/// The name a person's name is told to decomp by, for its `n`th definition (from 1).
pub fn alias(name: &str, n: usize) -> String {
    if n <= 1 {
        name.to_string()
    } else {
        format!("{name}{ALIAS}{n}")
    }
}
