// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The watched call sites of one image read (ATL-88.23, the plan's K3f): every call, tail call and
//! indirect call of a function of the watched table ([`super::watched`]), through an import or of
//! the image's own export; the function holding it decoded once, every path from its entry to the
//! site (atlas-probe's `paths`, decision-27 D7 and D8), what each register and frame slot holds
//! along each (`held`), and each position the row lists read out of those states
//! ([`super::arguments`]). A site, or the function holding it, that cannot be read whole is listed
//! with why.

use std::collections::{BTreeMap, BTreeSet};

use atlas_image::callsites::{self, Class, Site};
use atlas_image::sce::SceImage;
use atlas_probe::values::form::{self, Flow};
use atlas_probe::values::held::{self, State};
use atlas_probe::values::paths::{paths_to, NoPaths, PATH_LIMIT};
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
    Undecodable { at: u64 },
    IndirectJump { at: u64 },
    TooManyPaths { limit: usize },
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
/// are not the image's) or indirect jump (D7).
pub fn function(module: &Module, start: u64, end: u64) -> Result<Function, NotRead> {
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
        let f = form::flow(&insn);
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

/// The states just before the instruction at `at`, one per path from the function's entry
/// (`paths::paths_to`, at most [`PATH_LIMIT`]), in the order the paths come.
pub fn states_at(f: &Function, at: u64) -> Result<Vec<State>, NotRead> {
    let to = f
        .flow
        .binary_search_by_key(&at, |(a, _)| *a)
        .map_err(|_| NotRead::Undecodable { at })?;
    let paths = paths_to(&f.flow, to, PATH_LIMIT).map_err(|e| match e {
        NoPaths::IndirectJump { at } => NotRead::IndirectJump { at },
        NoPaths::TooMany { limit } => NotRead::TooManyPaths { limit },
        NoPaths::Unreached => NotRead::Unreached,
        NoPaths::OutOfRange => NotRead::Undecodable { at },
    })?;
    // The paths come depth first, so each shares a prefix with the one before: the state after
    // that prefix is kept (the evaluation is a fold), and only the rest is read.
    let mut out = Vec::with_capacity(paths.len());
    let mut kept: Vec<(usize, State)> = Vec::new();
    for path in &paths {
        let before = &path[..path.len() - 1];
        let common = kept
            .iter()
            .zip(before)
            .take_while(|((i, _), j)| i == *j)
            .count();
        kept.truncate(common);
        let mut state = kept.last().map_or_else(State::entry, |(_, s)| s.clone());
        for &i in &before[common..] {
            held::step(&mut state, &f.steps[i]);
            kept.push((i, state.clone()));
        }
        out.push(state);
    }
    Ok(out)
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

/// Objects with their `paths`, in atlas-format's `validate::order`.
pub fn counted(items: impl IntoIterator<Item = (Map<String, Value>, usize)>) -> Vec<Value> {
    let mut out: Vec<Value> = items
        .into_iter()
        .map(|(mut m, n)| {
            m.insert("paths".into(), json!(n));
            Value::Object(m)
        })
        .collect();
    out.sort_by(atlas_format::validate::order);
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
pub struct Decoded(BTreeMap<u64, Result<Function, NotRead>>);

impl Decoded {
    /// The function `[start, end)`, decoded the first time it is asked for.
    pub fn get(&mut self, module: &Module, (start, end): (u64, u64)) -> &Result<Function, NotRead> {
        self.0
            .entry(start)
            .or_insert_with(|| function(module, start, end))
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
    let mut maps: BTreeMap<u64, BTreeMap<u64, Callee>> = BTreeMap::new();
    for w in watched_sites(image, sce, sites, direct) {
        let mut callee = Map::new();
        callee.insert("name".into(), json!(w.row.name));
        callee.insert("nid".into(), json!(w.nid));
        if let Some(l) = &w.library {
            callee.insert("library".into(), json!(l));
        }
        let refused = |why: NotRead| {
            let mut e = Map::new();
            e.insert("at".into(), json!(hex(w.at)));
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
        let states = match states_at(f, w.at) {
            Ok(s) => s,
            Err(why) => {
                not_read.push(refused(why));
                continue;
            }
        };
        let map = maps.entry(f.start).or_insert_with(|| callees(&imports, f));
        let args = arguments(&states, &readings(w.row), module, map);
        found.push(json!({
            "at": hex(w.at),
            "class": w.class.name(),
            "function": hex(f.start),
            "callee": callee,
            "paths": states.len(),
            "arguments": args.iter().map(argument_json).collect::<Vec<_>>(),
        }));
    }
    (found, not_read)
}
