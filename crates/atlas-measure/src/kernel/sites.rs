// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The watched call sites of one image read (ATL-88.23, the plan's K3f): every call, tail call and
//! indirect call of a function of the watched table ([`super::watched`]), through an import or of
//! the image's own export; the function holding it decoded once, the paths from its entry to the
//! site (atlas-probe's `paths`, decision-27 D7), walked once with the paths that reach an
//! instruction in equal states merged and counted (decision-30), what each register and frame slot
//! holds in each state (`held`), and each position the row lists read out of those states
//! ([`super::arguments`]). A site, or the function holding it, that cannot be read whole is listed
//! with why.

use std::collections::{BTreeMap, BTreeSet};

use atlas_image::callsites::{self, Class, Site};
use atlas_image::sce::SceImage;
use atlas_image::strings::Strings;
use atlas_probe::values::form::{self, Flow};
use atlas_probe::values::held::{self, State};
use atlas_probe::values::paths::{states_to, NoPaths, STATE_LIMIT};
use atlas_probe::values::{Op, Step};
use atlas_probe::Module;
use iced_x86::{Decoder, DecoderOptions, InstructionInfoFactory};
use serde_json::{json, Map, Value};

use super::arguments::{arguments, Argument, Callee, NotEstablished, Place, Reason};
use super::watched::{readings, row_of, Watched};

/// One function's instructions, decoded once for every site in it.
#[derive(Debug, Clone)]
pub struct Function {
    pub start: u64,
    pub end: u64,
    /// Each instruction's address and how control leaves it, in address order.
    pub flow: Vec<(u64, Flow)>,
    /// Each instruction in the form, in the same order.
    pub steps: Vec<Step>,
}

/// Why a function, or one site, is not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NotRead {
    NoFunction,
    Undecodable {
        at: u64,
    },
    IndirectJump {
        at: u64,
    },
    /// More than `limit` distinct states reach one instruction on the way to it (decision-30).
    TooManyStates {
        limit: usize,
    },
    /// More paths reach it than a count holds (`limit`, `u64::MAX`).
    TooManyPaths {
        limit: u64,
    },
    Unreached,
}

impl NotRead {
    /// The `not_read` entry's keys but `at` (and `callee`): its `reason`, and its `limit` or
    /// `about`.
    pub fn keys(self) -> Map<String, Value> {
        let mut m = Map::new();
        let (reason, about, limit) = match self {
            NotRead::NoFunction => ("no-function", None, None),
            NotRead::Undecodable { at } => ("undecodable", Some(at), None),
            NotRead::IndirectJump { at } => ("indirect-jump", Some(at), None),
            NotRead::TooManyStates { limit } => ("too-many-states", None, Some(limit as u64)),
            NotRead::TooManyPaths { limit } => ("too-many-paths", None, Some(limit)),
            NotRead::Unreached => ("unreached", None, None),
        };
        m.insert("reason".into(), json!(reason));
        if let Some(l) = limit {
            m.insert("limit".into(), json!(l));
        }
        if let Some(a) = about {
            m.insert("about".into(), json!(hex(a)));
        }
        m
    }
}

fn hex(v: u64) -> String {
    format!("{v:#x}")
}

/// `[start, end)` decoded linearly (as `wrappers::read_stub_calls` decodes), each instruction
/// converted by `form::step` and `form::flow`; refused at the first undecodable byte (or bytes that
/// are not the image's) or indirect jump (D7). A `jmp` through one of `slots` (an import's GOT slot
/// or a data word its relocation fills) is a tail call: it leaves the function, as a jump to a PLT
/// entry does, and is no indirect jump (decision-29 point 2); a `jmp` through a register or a
/// computed table is one.
pub fn function(
    module: &Module,
    start: u64,
    end: u64,
    slots: &BTreeSet<u64>,
) -> Result<Function, NotRead> {
    let seg = module
        .segment_at(start)
        .map_err(|_| NotRead::Undecodable { at: start })?;
    let bytes = usize::try_from(start - seg.vaddr)
        .ok()
        .zip(usize::try_from(end.saturating_sub(start)).ok())
        .and_then(|(from, len)| seg.data.get(from..from.checked_add(len)?))
        .ok_or(NotRead::Undecodable { at: start })?;
    let mut decoder = Decoder::with_ip(64, bytes, start, DecoderOptions::NONE);
    let mut info = InstructionInfoFactory::new();
    let (mut flow, mut steps) = (Vec::new(), Vec::new());
    while decoder.can_decode() {
        let insn = decoder.decode();
        if insn.is_invalid() {
            return Err(NotRead::Undecodable { at: insn.ip() });
        }
        let mut f = form::flow(&insn);
        if f == Flow::IndirectJump
            && insn.is_ip_rel_memory_operand()
            && slots.contains(&insn.ip_rel_memory_address())
        {
            f = Flow::Return;
        }
        if f == Flow::IndirectJump {
            return Err(NotRead::IndirectJump { at: insn.ip() });
        }
        flow.push((insn.ip(), f));
        steps.push(form::step(&insn, &mut info));
    }
    Ok(Function {
        start,
        end,
        flow,
        steps,
    })
}

/// The distinct states just before the instruction at `at`, each with how many paths from the
/// function's entry reach it in that state (`paths::states_to`, at most [`STATE_LIMIT`] distinct
/// states at any instruction on the way, decision-30), and how many paths there are in all.
pub fn states_at(f: &Function, at: u64) -> Result<(Vec<(State, u64)>, u64), NotRead> {
    let to = f
        .flow
        .binary_search_by_key(&at, |(a, _)| *a)
        .map_err(|_| NotRead::Undecodable { at })?;
    let refused = |e: NoPaths| match e {
        NoPaths::IndirectJump { at } => NotRead::IndirectJump { at },
        NoPaths::TooManyStates { limit } | NoPaths::TooMany { limit } => {
            NotRead::TooManyStates { limit }
        }
        NoPaths::TooManyPaths => NotRead::TooManyPaths { limit: u64::MAX },
        NoPaths::Unreached => NotRead::Unreached,
        NoPaths::OutOfRange => NotRead::Undecodable { at },
    };
    let states = states_to(&f.flow, to, STATE_LIMIT, State::entry(), |s, i| {
        held::step(s, &f.steps[i])
    })
    .map_err(refused)?;
    let paths = states
        .iter()
        .try_fold(0u64, |sum, (_, n)| sum.checked_add(*n))
        .ok_or(refused(NoPaths::TooManyPaths))?;
    Ok((states, paths))
}

/// What each call of the image calls by an import, by the call's address: the import the site at
/// that address names (a call of its PLT entry, a jump to it, a call through its GOT slot or a data
/// word). `sites` is every site of every import.
pub fn import_callees(image: &callsites::Image<'_>, sites: &[Site]) -> BTreeMap<u64, Callee> {
    let mut out: BTreeMap<u64, Callee> = BTreeMap::new();
    for s in sites.iter().filter(|s| s.class != Class::Ref) {
        let i = &image.imports[s.import];
        out.entry(s.at).or_insert_with(|| Callee::Import {
            nid: i.nid.clone(),
            library: i.library.clone(),
            module: i.module.clone(),
        });
    }
    out
}

/// What each call of the function `f` calls: the import `imports` names at its address
/// ([`import_callees`]), else the address of the image it calls directly. A call none names is left
/// out: [`Callee::Indirect`].
pub fn callees(imports: &BTreeMap<u64, Callee>, f: &Function) -> BTreeMap<u64, Callee> {
    let mut out: BTreeMap<u64, Callee> = imports
        .range(f.start..f.end)
        .map(|(a, c)| (*a, c.clone()))
        .collect();
    for s in &f.steps {
        if let Op::Call {
            target: Some(target),
        } = s.op
        {
            out.entry(s.at).or_insert(Callee::Direct { target });
        }
    }
    out
}

/// A watched site: where it is, how it reaches the function, the function holding it and the row.
struct Watch {
    at: u64,
    class: Class,
    function: Option<(u64, u64)>,
    row: &'static Watched,
    nid: String,
    library: Option<String>,
}

/// The import sites (every site of every import, `sites`) and the image's own direct references to
/// its watched exports (`direct`) that are calls of a watched function.
fn watched_sites(
    image: &callsites::Image<'_>,
    sce: &SceImage,
    sites: &[Site],
    direct: &[callsites::Direct],
) -> Vec<Watch> {
    let mut out = Vec::new();
    for s in sites.iter().filter(|s| s.class != Class::Ref) {
        let i = &image.imports[s.import];
        if let Some(row) = row_of(&i.nid) {
            out.push(Watch {
                at: s.at,
                class: s.class,
                function: s.function,
                row,
                nid: i.nid.clone(),
                library: i.library.clone(),
            });
        }
    }
    for d in direct.iter().filter(|d| d.class != Class::Ref) {
        let Some(e) = sce
            .exports
            .iter()
            .find(|e| e.is_function && e.address == d.target && row_of(&e.nid).is_some())
        else {
            continue;
        };
        out.push(Watch {
            at: d.at,
            class: d.class,
            function: d.function,
            row: row_of(&e.nid).expect("found by its row"),
            nid: e.nid.clone(),
            library: Some(e.library.clone()),
        });
    }
    out.sort_by_key(|w| w.at);
    out.dedup_by_key(|w| w.at);
    out
}

/// The addresses of the image's own function exports a watched row names: what [`calls`] asks the
/// call sites' scan for.
pub fn watched_exports(sce: &SceImage) -> BTreeSet<u64> {
    sce.exports
        .iter()
        .filter(|e| e.is_function && row_of(&e.nid).is_some())
        .map(|e| e.address)
        .collect()
}

/// A value object, as the plan's 4.4 writes it, `paths` aside.
fn value_json(v: &super::arguments::Value) -> Map<String, Value> {
    use super::arguments::Value as V;
    let mut m = Map::new();
    match v {
        V::Integer { value, bits } => {
            m.insert("value".into(), json!(hex(*value)));
            m.insert("bits".into(), json!(bits));
        }
        V::Command { value } => {
            m.insert("value".into(), json!(hex(u64::from(*value))));
            m.insert("bits".into(), json!(32));
            if let Some(c) = atlas_shared::ioccom::decode(u64::from(*value)) {
                m.insert(
                    "decoded".into(),
                    json!({
                        "direction": atlas_format::schema::direction_name(c.direction),
                        "size": c.length,
                        "group": format!("{:#04x}", c.group),
                        "number": c.number,
                    }),
                );
            }
        }
        V::String { text, address } => {
            m.insert("string".into(), json!(text));
            m.insert("address".into(), json!(hex(*address)));
        }
        V::Array {
            entries,
            width,
            place,
        } => {
            m.insert("array".into(), json!(entries));
            m.insert("width".into(), json!(width));
            match place {
                Place::Stack => {
                    m.insert("where".into(), json!("stack"));
                }
                Place::Image { address } => {
                    m.insert("where".into(), json!("image"));
                    m.insert("address".into(), json!(hex(*address)));
                }
            }
        }
        V::FromCall { at, callee } => {
            let mut c = Map::new();
            c.insert("at".into(), json!(hex(*at)));
            match callee {
                Callee::Import { nid, library, .. } => {
                    c.insert("nid".into(), json!(nid));
                    if let Some(l) = library {
                        c.insert("library".into(), json!(l));
                    }
                    if let Some(w) = row_of(nid) {
                        c.insert("name".into(), json!(w.name));
                    }
                }
                Callee::Direct { target } => {
                    c.insert("target".into(), json!(hex(*target)));
                }
                Callee::Indirect => {
                    c.insert("indirect".into(), json!(true));
                }
            }
            m.insert("from_call".into(), Value::Object(c));
        }
        V::Address { address } => {
            m.insert("address".into(), json!(hex(*address)));
        }
    }
    m
}

/// A `not_established` object, `paths` aside.
pub fn reason_json(n: &NotEstablished) -> Map<String, Value> {
    let mut m = Map::new();
    let (code, about) = n.reason.code();
    m.insert("reason".into(), json!(code));
    if let Some(a) = about {
        m.insert("about".into(), json!(hex(a)));
    }
    if let Some(i) = n.index {
        m.insert("index".into(), json!(i));
    }
    if let Reason::CountTooLarge { count } = n.reason {
        m.insert("count".into(), json!(count));
    }
    m
}

/// Objects with their `paths`, in atlas-format's `schema::order`.
pub fn counted(items: impl IntoIterator<Item = (Map<String, Value>, u64)>) -> Vec<Value> {
    let mut out: Vec<Value> = items
        .into_iter()
        .map(|(mut m, n)| {
            m.insert("paths".into(), json!(n));
            Value::Object(m)
        })
        .collect();
    out.sort_by(atlas_format::schema::order);
    out
}

fn argument_json(a: &Argument) -> Value {
    json!({
        "position": a.position,
        "reading": a.reading.word(),
        "values": counted(a.values.iter().map(|(v, n)| (value_json(v), *n))),
        "not_established": counted(a.not_established.iter().map(|(r, n)| (reason_json(r), *n))),
    })
}

/// Every function holding a site, decoded once, by its start.
#[derive(Default)]
pub struct Decoded {
    functions: BTreeMap<u64, Result<Function, NotRead>>,
    /// The image's import slots and data words: a `jmp` through one is a tail call ([`function`]).
    slots: BTreeSet<u64>,
}

impl Decoded {
    /// For an image whose imports are reached through `slots` (their GOT slots and the data words
    /// their relocations fill).
    pub fn new(slots: BTreeSet<u64>) -> Decoded {
        Decoded {
            functions: BTreeMap::new(),
            slots,
        }
    }

    /// For the image `image`: every import's slots and data words.
    pub fn of(image: &callsites::Image<'_>) -> Decoded {
        Decoded::new(
            image
                .imports
                .iter()
                .flat_map(|i| i.slots.iter().chain(&i.data).copied())
                .collect(),
        )
    }

    /// The function `[start, end)`, decoded the first time it is asked for.
    pub fn get(&mut self, module: &Module, (start, end): (u64, u64)) -> &Result<Function, NotRead> {
        let slots = &self.slots;
        self.functions
            .entry(start)
            .or_insert_with(|| function(module, start, end, slots))
    }
}

/// The `calls` section's `found` and `not_read`, each sorted by address: every watched site of the
/// image (`sites`: every site of every import; `direct`: the references to `watched_exports`).
pub fn calls(
    image: &callsites::Image<'_>,
    sites: &[Site],
    direct: &[callsites::Direct],
    module: &Module,
    sce: &SceImage,
    decoded: &mut Decoded,
) -> (Vec<Value>, Vec<Value>) {
    let (mut found, mut not_read) = (Vec::new(), Vec::new());
    let imports = import_callees(image, sites);
    let bytes = Strings::new(module);
    let mut maps: BTreeMap<u64, BTreeMap<u64, Callee>> = BTreeMap::new();
    for w in watched_sites(image, sce, sites, direct) {
        let mut callee = Map::new();
        callee.insert("name".into(), json!(w.row.name));
        callee.insert("nid".into(), json!(w.nid));
        if let Some(l) = &w.library {
            callee.insert("library".into(), json!(l));
        }
        // A site not read names the function holding it, where one does (ATL-97).
        let refused = |why: NotRead| {
            let mut e = Map::new();
            e.insert("at".into(), json!(hex(w.at)));
            if let Some((start, _)) = w.function {
                e.insert("function".into(), json!(hex(start)));
            }
            e.insert("callee".into(), Value::Object(callee.clone()));
            e.extend(why.keys());
            Value::Object(e)
        };
        let Some(extent) = w.function else {
            not_read.push(refused(NotRead::NoFunction));
            continue;
        };
        let f = match decoded.get(module, extent) {
            Ok(f) => f,
            Err(why) => {
                not_read.push(refused(*why));
                continue;
            }
        };
        let (states, paths) = match states_at(f, w.at) {
            Ok(s) => s,
            Err(why) => {
                not_read.push(refused(why));
                continue;
            }
        };
        let map = maps.entry(f.start).or_insert_with(|| callees(&imports, f));
        let args = arguments(&states, &readings(w.row), &bytes, map);
        found.push(json!({
            "at": hex(w.at),
            "class": w.class.name(),
            "function": hex(f.start),
            "callee": callee,
            "paths": paths,
            "arguments": args.iter().map(argument_json).collect::<Vec<_>>(),
        }));
    }
    (found, not_read)
}

/// The `syscalls` section's `found` and `not_read`, each sorted by address (ATL-88.24, the plan's
/// K3h): every `syscall` instruction of every function of `starts` (`stubs::starts`, with its
/// extent) but a stub's own (the third instruction of a start `stubs` names, at its start + 10),
/// its number `rax` read at 64 bits on every path from the function's entry. A start whose extent
/// is not known is not read for them. An instruction two starts' extents hold is listed once.
pub fn syscalls(
    module: &Module,
    starts: &[super::stubs::Start],
    stubs: &BTreeSet<u64>,
    decoded: &mut Decoded,
) -> (Vec<Value>, Vec<Value>) {
    let mut by_at: BTreeMap<u64, Result<Value, Value>> = BTreeMap::new();
    for start in starts {
        let Some(size) = start.size else { continue };
        let end = start.address.saturating_add(size);
        let own = stubs.contains(&start.address).then_some(start.address + 10);
        let at: Vec<u64> = syscall_instructions(module, start.address, end)
            .into_iter()
            .filter(|a| Some(*a) != own && !by_at.contains_key(a))
            .collect();
        if at.is_empty() {
            continue;
        }
        let refused = |a: u64, why: NotRead| {
            let mut e = Map::new();
            e.insert("at".into(), json!(hex(a)));
            e.insert("function".into(), json!(hex(start.address)));
            e.extend(why.keys());
            Value::Object(e)
        };
        let f = match decoded.get(module, (start.address, end)) {
            Ok(f) => f,
            Err(why) => {
                for a in at {
                    by_at.insert(a, Err(refused(a, *why)));
                }
                continue;
            }
        };
        for a in at {
            let entry = match states_at(f, a) {
                Ok((states, paths)) => Ok(syscall_entry(f.start, a, &states, paths)),
                Err(why) => Err(refused(a, why)),
            };
            by_at.insert(a, entry);
        }
    }
    let (mut found, mut not_read) = (Vec::new(), Vec::new());
    for e in by_at.into_values() {
        match e {
            Ok(v) => found.push(v),
            Err(v) => not_read.push(v),
        }
    }
    (found, not_read)
}

/// The addresses of the `syscall` instructions of `[start, end)` decoded linearly; none where the
/// bytes are not the image's (the function's own refusal is read where one is found).
fn syscall_instructions(module: &Module, start: u64, end: u64) -> Vec<u64> {
    let Ok(seg) = module.segment_at(start) else {
        return Vec::new();
    };
    let Some(bytes) = usize::try_from(start - seg.vaddr)
        .ok()
        .zip(usize::try_from(end.saturating_sub(start)).ok())
        .and_then(|(from, len)| seg.data.get(from..from.checked_add(len)?))
    else {
        return Vec::new();
    };
    Decoder::with_ip(64, bytes, start, DecoderOptions::NONE)
        .into_iter()
        .filter(|i| i.mnemonic() == iced_x86::Mnemonic::Syscall)
        .map(|i| i.ip())
        .collect()
}

/// What `rax` holds at a syscall on each path (K3h rule 4): a constant below
/// `0x80000000` its number, one at or above it `not-a-number` (decision-28 point 6); not known, the
/// reason K3e gives; a call's result or an address, `computed` at the instruction that wrote rax.
pub fn syscall_number(state: &State) -> Result<u64, Reason> {
    use atlas_probe::values::held::Held;
    let written = state.written(atlas_probe::values::Gpr::Rax);
    match state.read(atlas_probe::values::Reg::r64(atlas_probe::values::Gpr::Rax)) {
        Held::Const { value, .. } if value < atlas_format::schema::SYSCALL_LIMIT => Ok(value),
        Held::Const { .. } => Err(Reason::NotANumber { at: written }),
        Held::Unknown(w) => Err(super::arguments::why(w)),
        _ => Err(Reason::Computed {
            at: written.unwrap_or_default(),
        }),
    }
}

/// A `syscalls.found` entry: the numbers and reasons over `states` (each with how many of the
/// `paths` reach the syscall in it), grouped.
fn syscall_entry(function: u64, at: u64, states: &[(State, u64)], paths: u64) -> Value {
    let mut numbers: BTreeMap<u64, u64> = BTreeMap::new();
    let mut reasons: BTreeMap<NotEstablished, u64> = BTreeMap::new();
    for (s, count) in states {
        match syscall_number(s) {
            Ok(n) => *numbers.entry(n).or_default() += count,
            Err(reason) => {
                *reasons
                    .entry(NotEstablished {
                        reason,
                        index: None,
                    })
                    .or_default() += count
            }
        }
    }
    let values = counted(numbers.into_iter().map(|(nr, n)| {
        let mut m = Map::new();
        m.insert("nr".into(), json!(nr));
        (m, n)
    }));
    json!({
        "at": hex(at),
        "function": hex(function),
        "paths": paths,
        "values": values,
        "not_established": counted(reasons.iter().map(|(r, n)| (reason_json(r), *n))),
    })
}

/// Every address of a segment that is not writable where a string with one of `prefixes` reads
/// (atlas-image's `strings`), with its text and whether it starts a string: `true` where the byte
/// before it is no printable text (`Strings::all`'s, after a NUL, and one after other data);
/// `false` for one that starts inside another string (a tail the linker merged, `"/dev/x"` inside
/// `"y/dev/x"`), which is listed only where something refers to it (decision-28 point 11).
/// ATL-88.25, the plan's K3i.
pub fn string_candidates(module: &Module, prefixes: &[&str]) -> BTreeMap<u64, (String, bool)> {
    let mut out: BTreeMap<u64, (String, bool)> = BTreeMap::new();
    let strings = Strings::new(module);
    for (a, text) in strings.all() {
        if prefixes.iter().any(|p| text.starts_with(p)) {
            out.insert(a, (text, true));
        }
    }
    for seg in module.segments.iter().filter(|s| !s.writable) {
        for p in prefixes
            .iter()
            .map(|p| p.as_bytes())
            .filter(|p| !p.is_empty())
        {
            for (o, _) in seg
                .data
                .windows(p.len())
                .enumerate()
                .filter(|(_, w)| *w == p)
            {
                let a = seg.vaddr + o as u64;
                if out.contains_key(&a) {
                    continue;
                }
                if let Ok(text) = strings.c_string(a) {
                    let inside = o > 0 && (0x20..=0x7e).contains(&seg.data[o - 1]);
                    out.insert(a, (text, !inside));
                }
            }
        }
    }
    out
}

/// The `strings` section's `found`: each of `candidates` that starts a string, and each other that
/// something refers to, with what refers to it: an instruction's rip-relative operand (`direct`, a
/// reference of class ref to it: `code`) and a data word the loader fills with its address (an
/// `R_X86_64_RELATIVE` of `relocations` whose addend it is: `data`). Sorted by address, each
/// string's refs by `at`; a string nothing refers to is listed with none.
pub fn strings_found(
    candidates: &BTreeMap<u64, (String, bool)>,
    direct: &[callsites::Direct],
    relocations: &[atlas_probe::module::Reloc],
) -> Vec<Value> {
    let mut refs: BTreeMap<u64, BTreeMap<u64, &str>> = BTreeMap::new();
    for d in direct.iter().filter(|d| d.class == Class::Ref) {
        if candidates.contains_key(&d.target) {
            refs.entry(d.target).or_default().insert(d.at, "code");
        }
    }
    for r in relocations {
        if let atlas_probe::module::RelocKind::Relative { addend } = r.kind {
            let a = addend as u64;
            if candidates.contains_key(&a) {
                refs.entry(a).or_default().insert(r.offset, "data");
            }
        }
    }
    candidates
        .iter()
        .filter(|(a, (_, starts))| *starts || refs.contains_key(a))
        .map(|(a, (text, _))| {
            let list: Vec<Value> = refs
                .get(a)
                .into_iter()
                .flatten()
                .map(|(at, kind)| json!({"at": hex(*at), "kind": kind}))
                .collect();
            json!({"address": hex(*a), "text": text, "refs": list})
        })
        .collect()
}
