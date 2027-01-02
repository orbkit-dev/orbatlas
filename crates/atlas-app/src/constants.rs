// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The Constants screen (ps4-abi ABI-136.21, decision-41): the constant sets of the library's names file,
//! grouped by what they are bound to, the arguments callers pass constants to with no set, one set's
//! values with where each comes from and what callers pass, its gaps and its steps, a FreeBSD
//! family's yield, and the edits that make a set and bind it. ⚠ Nothing here is a rule of its own:
//! the values and the gaps are [`atlas_choices::constant_sets`]'s, every edit is held to its `check`, and
//! the argument's values in the Functions view are the same computation progress counts.

use std::collections::{BTreeMap, BTreeSet};

use atlas_choices::constant_sets::{self as sets, Target};
use atlas_external::constants::Families;
use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::steps::{self, Kind, State, Steps};
use crate::{refuse, Refusal, Session};

/// One row of the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Row {
    /// The set's name; for a proposal, `<function> · arg <n>`.
    pub name: String,
    /// What it is bound to, or what callers pass, in a few words.
    pub sub: String,
    /// The sources of the names: `FreeBSD`, `yours`, `model`, or a combination; or `no set`.
    pub badge: String,
    /// How many values it names; for a proposal, how many distinct values callers pass.
    pub values: usize,
    /// A proposal's function and argument.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<usize>,
}

/// A group of the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Group {
    pub id: String,
    pub label: String,
    pub rows: Vec<Row>,
}

/// The list: sets bound to a type, sets bound to a parameter or a field, sets bound to nothing yet;
/// and every argument callers pass constants to, one row each (ATL-15).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct List {
    pub library: String,
    pub groups: Vec<Group>,
    pub arguments: Vec<ArgumentRow>,
}

/// One argument of the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ArgumentRow {
    pub nid: String,
    pub position: usize,
    pub function: String,
    pub param: Option<String>,
    pub ty: Option<String>,
    pub passed: usize,
    pub set: Option<String>,
    /// `type` or `own`.
    pub via: Option<String>,
    pub proposal: Option<String>,
    /// What callers pass it, as the C writes each value (ATL-55.9: its row says what is left).
    pub values: Vec<String>,
    /// What callers pass that the set bound to it does not name.
    pub gaps: Vec<String>,
}

fn badge(set: &sets::Set) -> String {
    let freebsd = set
        .members
        .iter()
        .any(|m| matches!(m.origin, sets::Origin::Freebsd { .. }));
    let own = set
        .members
        .iter()
        .any(|m| matches!(m.origin, sets::Origin::Person { .. }) && !m.origin.is_model());
    let model = set.members.iter().any(|m| m.origin.is_model());
    let parts: Vec<_> = [(freebsd, "FreeBSD"), (own, "yours"), (model, "model")]
        .into_iter()
        .filter_map(|(shown, word)| shown.then_some(word))
        .collect();
    if parts.is_empty() {
        "yours".into()
    } else {
        parts.join(" + ")
    }
}

/// The integer parameter at `position` of the names entry of `nid`, where it has one.
fn param_of(session: &Session, nid: &str, position: usize) -> Option<Value> {
    let entry = &session.names()["functions"][session.function_entry(nid)?];
    let params = entry["params"].as_array()?;
    let sizes = atlas_choices::names::structure_sizes(session.names(), session.measured());
    let positions = atlas_choices::names::integer_positions(params, &sizes);
    params
        .iter()
        .zip(positions)
        .find(|(_, p)| *p == Some(position as u64))
        .map(|(p, _)| p.clone())
}

/// A family as names/ names it: `(tree, header, prefix)`.
pub type Family3 = (String, String, String);

/// Every argument callers pass constants to, `(nid, position)`, with what they pass.
type Passed = Vec<(String, usize, Vec<sets::Passed>)>;

fn passed_everywhere(session: &Session) -> Passed {
    let mut out = Vec::new();
    for (nid, record) in session.measured()["functions"]
        .as_object()
        .into_iter()
        .flatten()
    {
        for a in record["call_constants"]["arguments"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let Some(p) = a["position"].as_u64() else {
                continue;
            };
            let passed = sets::passed(record, p as usize);
            if !passed.is_empty() {
                out.push((nid.clone(), p as usize, passed));
            }
        }
    }
    out
}

/// The name of the set bound to argument `position` of `nid`, where one is.
pub fn bound_set(session: &Session, nid: &str, position: usize) -> Option<String> {
    bound(session, nid, position).map(|b| b.set)
}

/// The parameter at `position` of `nid` as the C declares it: names/' entry, else FreeBSD's
/// prototype (a libc function's page); `libc` where a binding names it by the page's name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParamInfo {
    pub name: Option<String>,
    pub ty: Option<String>,
    pub libc: bool,
}

impl ParamInfo {
    /// The integer its type is, where it is a standard one.
    fn integer(&self) -> Option<sets::Integer> {
        self.ty.as_deref().and_then(sets::Integer::of)
    }
}

/// The [`ParamInfo`] of argument `position` of `nid`.
pub fn param_info(session: &Session, nid: &str, position: usize) -> ParamInfo {
    if session.function_entry(nid).is_some() {
        let p = param_of(session, nid, position);
        return ParamInfo {
            name: p
                .as_ref()
                .and_then(|p| p["name"].as_str().map(str::to_string)),
            ty: p.and_then(|p| p["type"].as_str().map(str::to_string)),
            libc: false,
        };
    }
    let function = crate::layouts::function_name(session, nid);
    let pages = session.freebsd_pages();
    let libc = atlas_choices::libc::libc_page(pages.iter().map(|(_, p)| p), &function).is_some();
    match session.freebsd_param(nid, position) {
        Some((name, ty)) => ParamInfo {
            name,
            ty: Some(ty),
            libc,
        },
        None => ParamInfo {
            libc,
            ..ParamInfo::default()
        },
    }
}

/// The set bound to argument `position` of `nid`, and the binding: its own, a libc page's name
/// for it, else its type's, as the decompiler reads them.
fn bound(session: &Session, nid: &str, position: usize) -> Option<sets::Binding> {
    let name = crate::layouts::function_name(session, nid);
    let info = param_info(session, nid, position);
    // decision-24: a parameter spelling a set's name takes its names, as the C reads them.
    let all = sets::with_own_types(session.names());
    if info.libc {
        if let Some(b) = info
            .name
            .as_deref()
            .and_then(|p| sets::bound_to_libc_param(&all, &name, p))
        {
            return Some(b.clone());
        }
    }
    // A binding names the parameter by its place in the list.
    let place = session.place_of(nid, position);
    sets::bound_to_param(&all, &name, place, info.ty.as_deref()).cloned()
}

/// A type a set may be bound to: a typedef the C spells, not a standard type a names file sizes
/// (`int32_t` is every integer's, `clockid_t` a clock's), nor anything through a pointer.
pub fn bindable_type(ty: &str) -> Option<String> {
    let t = sets::bare_type(ty)?;
    let standard = atlas_shared::types::SIZES.iter().any(|(n, _)| *n == t);
    (!standard && !t.starts_with("struct ") && !t.starts_with("enum ")).then_some(t)
}

/// The prefixes a type's words propose: `clockid_t` proposes `CLOCKID_` and `CLOCK_`.
fn type_prefixes(ty: &str) -> BTreeSet<String> {
    let t = ty.strip_suffix("_t").unwrap_or(ty);
    let mut out = BTreeSet::new();
    for w in t.split('_').filter(|w| w.len() >= 3) {
        out.insert(format!("{}_", w.to_uppercase()));
        for suffix in ["id", "type", "kind", "mode", "flags", "s"] {
            if let Some(stem) = w.strip_suffix(suffix).filter(|s| s.len() >= 3) {
                out.insert(format!("{}_", stem.to_uppercase()));
            }
        }
    }
    out
}

/// The tree families are proposed from: `11` where it is pinned, else the first.
fn proposal_tree(session: &Session) -> Option<String> {
    let trees = &session.tools().settings().ok()?.trees;
    trees
        .iter()
        .find(|t| t.name == "11")
        .or(trees.first())
        .map(|t| t.name.clone())
}

/// The families the parameter's type and name propose, read as text: `(family, defines, why)`,
/// the type's first, each most defines first.
fn text_families(session: &Session, info: &ParamInfo) -> Vec<(Family3, usize, String)> {
    let Some(tree) = proposal_tree(session) else {
        return Vec::new();
    };
    let Some(defines) = session.tools().defines(&tree) else {
        return Vec::new();
    };
    let mut asked: Vec<(BTreeSet<String>, String)> = Vec::new();
    if let Some(ty) = info.ty.as_deref().and_then(bindable_type) {
        asked.push((type_prefixes(&ty), format!("the parameter's type {ty}")));
    }
    if let Some(name) = &info.name {
        asked.push((
            atlas_external::constants::name_prefixes(name),
            format!("the parameter's name {name}"),
        ));
    }
    let mut out: Vec<(Family3, usize, String)> = Vec::new();
    for (prefixes, why) in asked {
        for (header, prefix, n) in defines.propose(prefixes.iter().map(String::as_str)) {
            let f = (tree.clone(), header, prefix);
            if !out.iter().any(|(g, _, _)| *g == f) {
                out.push((f, n, why.clone()));
            }
        }
    }
    out
}

/// `type` where a binding is the type's, else `own`.
fn via(b: &sets::Binding) -> String {
    if matches!(b.target, Target::Type(_)) {
        "type".into()
    } else {
        "own".into()
    }
}

/// Why no constant set is proposed for argument `position` of `record`, where none is (ATL-37):
/// the measurement saw it used as a pointer, or callers pass it only 0, which says nothing of a
/// set (NULL, or a default). `passed` is what callers pass it.
pub fn no_set_proposed(record: &Value, position: usize, passed: &[sets::Passed]) -> Option<String> {
    let pointer = record["classes"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|c| c["position"].as_u64() == Some(position as u64) && c["class"] == "pointer");
    if pointer {
        return Some("measured used as a pointer: no constant set names it".into());
    }
    (!passed.is_empty() && passed.iter().all(|p| p.register == 0))
        .then(|| "callers pass only 0: nothing to propose a set from".into())
}

/// The row of argument `position` of `nid`, which callers pass `passed`; its proposal read as text
/// alone ([`text_families`]), so the list asks no compiler.
fn argument_row(
    session: &Session,
    resolved: &[(sets::Set, Option<String>)],
    (nid, position): (&str, usize),
    passed: &[sets::Passed],
) -> ArgumentRow {
    let info = param_info(session, nid, position);
    let declared = info.integer();
    let binding = bound(session, nid, position);
    let quiet = no_set_proposed(&session.measured()["functions"][nid], position, passed);
    let proposal = match &binding {
        Some(_) => None,
        None if quiet.is_some() => None,
        None => covering_all(resolved, passed, declared)
            .or_else(|| {
                text_families(session, &info)
                    .first()
                    .map(|((_, _, prefix), _, _)| format!("{prefix}*"))
            })
            .or_else(|| {
                let (s, n) = best_set(resolved, passed, declared)?;
                (n > 0).then_some(s)
            }),
    };
    let set = binding
        .as_ref()
        .and_then(|b| resolved.iter().find(|(s, _)| s.name == b.set))
        .map(|(s, _)| s);
    let integer = match set {
        Some(_) => declared,
        None => integer_of(session, nid, position, &info),
    };
    let numbers = sets::read(passed, set, integer);
    ArgumentRow {
        nid: nid.to_string(),
        position,
        function: crate::layouts::function_name(session, nid),
        param: info.name,
        ty: info.ty,
        passed: numbers.values.len() + numbers.beyond.len(),
        set: binding.as_ref().map(|b| b.set.clone()),
        via: binding.as_ref().map(via),
        proposal,
        gaps: set.map_or_else(Vec::new, |s| words(&sets::gaps(s, &numbers.values))),
        values: all_words(&numbers),
    }
}

/// Values as a person reads each.
fn words(values: &[(i64, usize)]) -> Vec<String> {
    values.iter().map(|(v, _)| sets::value_words(*v)).collect()
}

/// Every number callers pass as a person reads it, those no set records after the others.
fn all_words(numbers: &sets::Numbers) -> Vec<String> {
    let mut out = words(&numbers.values);
    out.extend(numbers.beyond.iter().map(|(v, _)| format!("{v:#x}")));
    out
}

/// The base proposed for a set made for argument `position` of `nid` (decision-24): the width it is
/// measured at, else its declared type's, with the sign of that type, signed where none is known.
fn proposed_base(
    session: &Session,
    nid: &str,
    position: usize,
    info: &ParamInfo,
) -> Option<String> {
    use atlas_format::measured::FunctionRecord;
    let ty = info.ty.as_deref();
    let measured = session.measured()["functions"][nid]
        .function()
        .widths
        .iter()
        .flatten()
        .find(|w| w.position == position as u64)
        .map(|w| w.bits);
    let bits = measured.or_else(|| {
        let sizes = atlas_choices::names::structure_sizes(session.names(), session.measured());
        atlas_choices::names::prototype_type_size(ty?, &sizes).map(|s| s * 8)
    })?;
    sets::base_like(bits, ty)
}

/// The integer the values of an argument no set is bound to are read as: its declared type's, else
/// that of the base a set of it is proposed.
fn integer_of(
    session: &Session,
    nid: &str,
    position: usize,
    info: &ParamInfo,
) -> Option<sets::Integer> {
    info.integer()
        .or_else(|| sets::Integer::of(&proposed_base(session, nid, position, info)?))
}

/// An existing set naming every value passed, where one does.
fn covering_all(
    resolved: &[(sets::Set, Option<String>)],
    passed: &[sets::Passed],
    integer: Option<sets::Integer>,
) -> Option<String> {
    if passed.is_empty() {
        return None;
    }
    resolved
        .iter()
        .find(|(s, _)| {
            let numbers = sets::read(passed, Some(s), integer);
            numbers.beyond.is_empty() && sets::gaps(s, &numbers.values).is_empty()
        })
        .map(|(s, _)| s.name.clone())
}

/// The set naming most of the values passed, and how many.
fn best_set(
    resolved: &[(sets::Set, Option<String>)],
    passed: &[sets::Passed],
    integer: Option<sets::Integer>,
) -> Option<(String, usize)> {
    resolved
        .iter()
        .map(|(s, _)| (s.name.clone(), sets::covers(s, passed, integer)))
        .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0)))
}

/// The library's sets as types a step may spell (decision-24): each by its name, with its kind
/// and the base it records, where it records one.
pub fn set_types(session: &Session) -> Vec<(String, String, Option<String>)> {
    let bases = sets::bases(session.names());
    let mut out: Vec<(String, String, Option<String>)> = session
        .names()
        .get("constants")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let name = e["set"].as_str()?.to_string();
            let kind = e["kind"].as_str().unwrap_or("enum").to_string();
            let base = bases.get(&name).cloned();
            Some((name, kind, base))
        })
        .collect();
    out.sort();
    out
}

/// The list of [`List`].
pub fn list(session: &Session) -> List {
    let resolved = sets::sets(session.names(), &session.tools().families());
    let all = sets::bindings(session.names());
    let mut groups = vec![
        ("type", "bound to a type"),
        ("param", "bound to a parameter or a field"),
        ("unbound", "bound to nothing yet"),
    ]
    .into_iter()
    .map(|(id, label)| Group {
        id: id.into(),
        label: label.into(),
        rows: Vec::new(),
    })
    .collect::<Vec<_>>();
    for (set, _) in &resolved {
        let mine: Vec<&sets::Binding> = all.iter().filter(|b| b.set == set.name).collect();
        let to_type = mine.iter().any(|b| matches!(b.target, Target::Type(_)));
        let sub = if mine.is_empty() {
            set.source_words()
        } else {
            mine.iter()
                .map(|b| b.target.words())
                .collect::<Vec<_>>()
                .join(", ")
        };
        let g = match (mine.is_empty(), to_type) {
            (true, _) => 2,
            (false, true) => 0,
            (false, false) => 1,
        };
        groups[g].rows.push(Row {
            name: set.name.clone(),
            sub,
            badge: badge(set),
            values: set.members.len(),
            nid: None,
            position: None,
        });
    }
    let mut arguments: Vec<ArgumentRow> = passed_everywhere(session)
        .iter()
        .map(|(nid, position, passed)| argument_row(session, &resolved, (nid, *position), passed))
        .collect();
    arguments.sort_by(|a, b| {
        a.function
            .cmp(&b.function)
            .then(a.position.cmp(&b.position))
    });
    List {
        library: session.library().to_string(),
        groups,
        arguments,
    }
}

/// A value callers pass, and the name the bound set gives it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PassedValue {
    pub value: i64,
    pub words: String,
    pub sites: usize,
    pub name: Option<String>,
    /// What another base than the one proposed reads it as, `(base, in words)`, where that is
    /// another number and no set is bound.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub by_base: Vec<(String, String)>,
}

/// A FreeBSD family proposed for an argument, read: what it covers, and its first `#define`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FamilyProposal {
    pub family: Family3,
    pub why: String,
    pub defines: usize,
    pub covers: Vec<String>,
    pub misses: Vec<String>,
    /// `(commit, header, line)` of its first member: the source a binding made from it cites.
    pub first: Option<(String, String, usize)>,
    pub none: Option<String>,
}

/// What a new set for an argument is filled with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Make {
    pub existing: Option<String>,
    pub name: String,
    /// The base proposed (decision-24): the width the argument is measured at, else its declared
    /// type's size, as a signed fixed-width integer, the kind proposed being one at a time.
    pub base: Option<String>,
    pub from: Option<Family3>,
    pub first: Option<(String, String, usize)>,
    /// What it may be bound to, the proposed first.
    pub targets: Vec<Target>,
}

/// One argument whole ([`argument`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Argument {
    pub row: ArgumentRow,
    pub passed: Vec<PassedValue>,
    pub gaps: Vec<String>,
    /// The sets that exist, those naming most first: `(set, how many it names)`.
    pub sets: Vec<(String, usize)>,
    pub families: Vec<FamilyProposal>,
    pub make: Make,
}

/// How many families an argument is shown, each read by the pinned clang.
const FAMILIES_SHOWN: usize = 6;

/// Argument `position` of `nid` whole: what callers pass and the name the bound set gives each,
/// the sets that exist, the FreeBSD families its type and name propose read and held to what is
/// passed, those covering most first, and what a new set for it is filled with.
pub fn argument(session: &Session, nid: &str, position: usize) -> Result<Argument, Refusal> {
    if session.measured()["functions"].get(nid).is_none() {
        return refuse(format!("{} measures no function {nid}", session.library()));
    }
    let record = &session.measured()["functions"][nid];
    let passed = sets::passed(record, position);
    let resolved = sets::sets(session.names(), &session.tools().families());
    let row = argument_row(session, &resolved, (nid, position), &passed);
    let set = row
        .set
        .as_ref()
        .and_then(|n| resolved.iter().find(|(s, _)| &s.name == n))
        .map(|(s, _)| s);
    let info = param_info(session, nid, position);
    let declared = info.integer();
    let integer = match set {
        Some(set) => set.integer().or(declared),
        None => integer_of(session, nid, position, &info),
    };
    let base = proposed_base(session, nid, position, &info);
    let numbers = sets::read(&passed, set, integer);
    let mut families: Vec<FamilyProposal> = text_families(session, &info)
        .into_iter()
        .take(FAMILIES_SHOWN)
        .map(|((tree, header, prefix), defines, why)| {
            let read = session.tools().families().family(&tree, &header, &prefix);
            let (members, first, none) = match read {
                Ok((_, commit, m)) => {
                    let first = m
                        .first()
                        .map(|(_, _, l)| (commit.clone(), header.clone(), *l));
                    (m, first, None)
                }
                Err(e) => (Vec::new(), None, Some(e)),
            };
            let (covers, misses) = held_to(&numbers, members.iter().map(|(_, m, _)| *m), integer);
            FamilyProposal {
                family: (tree, header, prefix),
                why,
                defines: if members.is_empty() {
                    defines
                } else {
                    members.len()
                },
                covers,
                misses,
                first,
                none,
            }
        })
        .collect();
    // Those naming most of what is passed first; of two alike, the kernel's header before the
    // guarded copy libc's headers carry of it.
    families.sort_by(|a, b| {
        b.covers
            .len()
            .cmp(&a.covers.len())
            .then(a.none.is_some().cmp(&b.none.is_some()))
            .then(
                b.family
                    .1
                    .starts_with("sys/")
                    .cmp(&a.family.1.starts_with("sys/")),
            )
    });
    // ATL-37: nothing proposed for a pointer, or for what is passed only 0.
    let quiet = no_set_proposed(record, position, &passed).is_some();
    if quiet {
        families.clear();
    }
    let mut covering: Vec<(String, usize)> = resolved
        .iter()
        .map(|(s, _)| (s.name.clone(), sets::covers(s, &passed, declared)))
        .collect();
    covering.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let function = row.function.clone();
    let ty = info.ty.as_deref().and_then(bindable_type);
    let mut targets = Vec::new();
    if let Some(t) = &ty {
        targets.push(Target::Type(t.clone()));
    }
    match (&info.name, info.libc) {
        (Some(p), true) => targets.push(Target::LibcParam {
            function: function.clone(),
            param: p.clone(),
        }),
        (_, true) => {}
        (_, false) => targets.push(Target::Param {
            function: function.clone(),
            param: session.place_of(nid, position),
        }),
    }
    let best = families
        .iter()
        .find(|f| !f.covers.is_empty() && f.none.is_none());
    let make = Make {
        existing: covering_all(&resolved, &passed, declared).filter(|_| !quiet),
        base,
        name: ty.clone().unwrap_or_else(|| match &info.name {
            Some(p) => format!("{function}_{p}"),
            None => format!("{function}_arg{position}"),
        }),
        from: best.map(|f| f.family.clone()),
        first: best.and_then(|f| f.first.clone()),
        targets,
    };
    Ok(Argument {
        gaps: set.map_or_else(Vec::new, |s| words(&sets::gaps(s, &numbers.values))),
        passed: passed_values(&passed, &numbers, set, integer, make.base.as_deref()),
        sets: covering,
        families,
        make,
        row,
    })
}

/// Each number of `numbers`, which `passed` is as `integer`, with its name in `set`; where no set is bound,
/// with what each base a set may be given instead of `base` reads it as.
fn passed_values(
    passed: &[sets::Passed],
    numbers: &sets::Numbers,
    set: Option<&sets::Set>,
    integer: Option<sets::Integer>,
    base: Option<&str>,
) -> Vec<PassedValue> {
    // A set is never narrower than the argument ([`sets::NOT_THE_BASE`]).
    let least = base.and_then(sets::Integer::of).map_or(32, |i| i.bits);
    let bases: Vec<(&str, sets::Integer)> = sets::BASES
        .iter()
        .filter_map(|b| Some((*b, sets::Integer::of(b)?)))
        .filter(|(_, i)| set.is_none() && i.bits >= least)
        .collect();
    let mut out: Vec<PassedValue> = numbers
        .values
        .iter()
        .map(|(v, n)| PassedValue {
            value: *v,
            words: sets::value_words(*v),
            sites: *n,
            name: set.and_then(|s| s.name_of(*v)).map(str::to_string),
            by_base: Vec::new(),
        })
        .collect();
    out.extend(numbers.beyond.iter().map(|(v, n)| PassedValue {
        value: *v as i64,
        words: format!("{v:#x}"),
        sites: *n,
        name: None,
        by_base: Vec::new(),
    }));
    for value in &mut out {
        let reads = |p: &&sets::Passed| {
            all_words(&sets::read(&[**p], None, integer)) == [value.words.clone()]
        };
        let Some(p) = passed.iter().find(reads).filter(|_| set.is_none()) else {
            continue;
        };
        value.by_base = bases
            .iter()
            .filter_map(|(b, i)| {
                let read = sets::read(&[*p], None, Some(*i));
                let words = all_words(&read).pop()?;
                (words != value.words).then(|| (b.to_string(), words))
            })
            .collect();
    }
    out
}

/// Which of `numbers` a family's `members` name, and which not, as a person reads each; `integer`
/// reads a member as it read the numbers.
fn held_to(
    numbers: &sets::Numbers,
    members: impl Iterator<Item = i64>,
    integer: Option<sets::Integer>,
) -> (Vec<String>, Vec<String>) {
    let members: BTreeSet<i64> = members.map(|m| member_as(m, integer)).collect();
    let (covers, misses): (Vec<_>, Vec<_>) = numbers
        .values
        .iter()
        .partition(|(v, _)| members.contains(v));
    (words(&covers), words(&misses))
}

/// A `#define`'s value as `integer` holds it.
fn member_as(member: i64, integer: Option<sets::Integer>) -> i64 {
    integer.and_then(|i| i.held(member)).unwrap_or(member)
}

/// A value of the set as the middle column shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ValueRow {
    pub value: i64,
    /// As a person reads it: `15`, `0x80000000`.
    pub words: String,
    pub name: String,
    /// `freebsd`, `yours` or `model`, and the chip's text: `FreeBSD 11 @ 5ed7eb0d97ba sys/sys/time.h:401`.
    pub origin: String,
    pub from: String,
    /// How many call sites pass it, and the functions that are passed it.
    pub sites: usize,
    pub passed_to: Vec<String>,
    /// The person's note on it (ATL-85), where the entry records one.
    pub note: Option<String>,
    /// The sources a value of the person's records, as names/ holds them; none for FreeBSD's.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<Value>,
}

/// A value callers pass that the set does not name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Gap {
    pub value: i64,
    pub words: String,
    pub sites: usize,
    pub passed_to: Vec<String>,
}

/// A parameter or field the set applies to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Use {
    pub label: String,
    /// The function, for a parameter; its position.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<usize>,
    /// `type` or `own`: through its type's binding, or its own.
    pub via: String,
}

/// One set, as the middle column and the right panel show it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SetView {
    pub name: String,
    pub kind: String,
    /// `{tree, header, prefix}` where it takes a FreeBSD family.
    pub from: Option<Value>,
    /// Why the family was not read, where it was not.
    pub unread: Option<String>,
    pub source: String,
    pub bindings: Vec<Value>,
    pub values: Vec<ValueRow>,
    pub gaps: Vec<Gap>,
    pub used_by: Vec<Use>,
    /// The call as the C reads with the set: `clock_gettime(CLOCK_PROCESS_CPUTIME_ID, …)`, one per
    /// value passed, a gap left a number.
    pub preview: Vec<String>,
    pub steps: Steps,
    /// Its lines of `library`'s own header, as the generator writes them (decision-19).
    pub header: Vec<String>,
    /// The `#include` its FreeBSD family is reached by, where it takes one.
    pub include: Option<String>,
    /// The base the header's typedef of it names (decision-24), where it writes one.
    pub base: Option<String>,
    /// Whether a pinned FreeBSD header declares its name as a type: no typedef, no base of ours.
    pub freebsd_type: bool,
    /// The person's note on the set (ATL-85), where the entry records one.
    pub note: Option<String>,
}

/// The set named `name` of `library`, with its values, the gaps, where it is used, its steps and
/// its lines of the header.
pub fn set_view(session: &Session, library: &str, name: &str) -> Result<SetView, Refusal> {
    let Some((set, unread)) = sets::sets(session.names(), &session.tools().families())
        .into_iter()
        .find(|(s, _)| s.name == name)
    else {
        return refuse(format!("no set is named {name:?}"));
    };
    let entry = session
        .names()
        .get("constants")
        .unwrap_or(&Value::Null)
        .as_array()
        .and_then(|l| l.iter().find(|e| e["set"] == name))
        .cloned()
        .unwrap_or(Value::Null);
    let raw_bindings: Vec<Value> = session
        .names()
        .get("bindings")
        .unwrap_or(&Value::Null)
        .as_array()
        .into_iter()
        .flatten()
        .filter(|b| b["set"] == name)
        .cloned()
        .collect();
    // Every argument the set applies to, and what its callers pass.
    let mut used_by = Vec::new();
    let mut passed: BTreeMap<i64, (usize, BTreeSet<String>)> = BTreeMap::new();
    let mut beyond: BTreeSet<u64> = BTreeSet::new();
    let mut preview = Vec::new();
    for (nid, position, values) in passed_everywhere(session) {
        let Some(b) = bound(session, &nid, position).filter(|b| b.set == name) else {
            continue;
        };
        let function = crate::layouts::function_name(session, &nid);
        used_by.push(Use {
            label: format!("{function} · arg {position}"),
            nid: Some(nid.clone()),
            position: Some(position),
            // A parameter spelling the set's own name, no binding names/ holds (decision-24).
            via: if b.target == Target::Type(name.to_string()) && b.sources.is_null() {
                "typed".into()
            } else if matches!(b.target, Target::Type(_)) {
                "type".into()
            } else {
                "own".into()
            },
        });
        let declared = param_info(session, &nid, position).integer();
        let numbers = sets::read(&values, Some(&set), declared);
        beyond.extend(numbers.beyond.iter().map(|(v, _)| *v));
        for (v, n) in &numbers.values {
            let slot = passed.entry(*v).or_default();
            slot.0 += n;
            slot.1.insert(function.clone());
            let shown = set
                .name_of(*v)
                .map_or_else(|| sets::value_words(*v), str::to_string);
            let mut args: Vec<String> = (0..position).map(|_| "…".to_string()).collect();
            args.push(shown);
            preview.push(format!("{function}({}, …);", args.join(", ")));
        }
    }
    // Every binding, as the bound thing is known: a type's every parameter and field, a parameter
    // no call site passes a constant to, a field.
    // An argument's row and its label count integer arguments; a binding and a list count places.
    let number = |function: &str, place: usize| {
        session
            .argument_at(&atlas_shared::nid(function), place)
            .unwrap_or(place)
    };
    for b in sets::bindings(session.names())
        .iter()
        .filter(|b| b.set == name)
    {
        let (label, nid, position, via) = match &b.target {
            Target::Type(t) => (
                format!("every parameter and field of the type {t}"),
                None,
                None,
                "type",
            ),
            Target::Param { function, param } => (
                format!("{function} · arg {}", number(function, *param)),
                Some(atlas_shared::nid(function)),
                Some(number(function, *param)),
                "own",
            ),
            Target::Field { structure, offset } => (
                format!("{structure} · field {offset:#x}"),
                None,
                None,
                "own",
            ),
            Target::Returns { function } => (
                format!("what {function} returns"),
                Some(atlas_shared::nid(function)),
                None,
                "own",
            ),
            Target::LibcParam { function, param } => {
                (format!("{function} · {param}"), None, None, "own")
            }
        };
        if !used_by.iter().any(|u| u.label == label) {
            used_by.push(Use {
                label,
                nid,
                position,
                via: via.into(),
            });
        }
    }
    // decision-24: a set is a type, so its names apply wherever names/ spells its name, with no
    // binding names/ holds: what a function returns, a parameter's type, a field's.
    for place in sets::spelled(session.names(), name) {
        let (label, nid, position) = match place {
            sets::Spelled::Returns { function } => (
                format!("what {function} returns"),
                Some(atlas_shared::nid(&function)),
                None,
            ),
            sets::Spelled::Param { function, param } => (
                format!("{function} · arg {}", number(&function, param)),
                Some(atlas_shared::nid(&function)),
                Some(number(&function, param)),
            ),
            sets::Spelled::Field { structure, field } => {
                (format!("{structure} · field {field}"), None, None)
            }
        };
        let listed = used_by.iter().any(|u| {
            u.label == label || (position.is_some() && u.nid == nid && u.position == position)
        });
        if !listed {
            used_by.push(Use {
                label,
                nid,
                position,
                via: "typed".into(),
            });
        }
    }
    preview.sort();
    preview.dedup();
    let values = set
        .members
        .iter()
        .map(|m| {
            let (origin, from) = match &m.origin {
                sets::Origin::Freebsd { .. } => ("freebsd", m.origin.words()),
                sets::Origin::Person { .. } => (
                    if m.origin.is_model() {
                        "model"
                    } else {
                        "yours"
                    },
                    m.origin.words_over(session.lib.hardware.as_ref()),
                ),
            };
            let (sites, to) = passed.get(&m.value).cloned().unwrap_or_default();
            let recorded = entry["values"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|v| v["value"].as_i64() == Some(m.value))
                .filter(|_| origin != "freebsd")
                .unwrap_or(&Value::Null);
            ValueRow {
                value: m.value,
                words: sets::value_words(m.value),
                name: m.name.clone(),
                origin: origin.into(),
                from,
                sites,
                passed_to: to.into_iter().collect(),
                note: note_of(recorded),
                sources: recorded["sources"].as_array().cloned().unwrap_or_default(),
            }
        })
        .collect();
    let gaps: Vec<Gap> = passed
        .iter()
        .filter(|(v, _)| !sets::names_value(&set, **v))
        .map(|(v, (n, to))| Gap {
            value: *v,
            words: sets::value_words(*v),
            sites: *n,
            passed_to: to.iter().cloned().collect(),
        })
        .collect();
    let steps = set_steps(
        &set,
        &entry,
        &raw_bindings,
        (&gaps, &beyond),
        unread.as_deref(),
    );
    // decision-24: its typedef, before the prototypes, then its values after them.
    let path = format!("names/{library}.yaml");
    let headers = session.tools().headers();
    let typedef = atlas_generate::generate::set_typedef(
        session.names(),
        &path,
        &|t| headers.declares_type(t),
        name,
    );
    Ok(SetView {
        name: set.name.clone(),
        kind: set.kind.clone(),
        from: entry.get("from").cloned(),
        unread,
        source: set.source_words(),
        bindings: raw_bindings,
        values,
        gaps,
        used_by,
        preview,
        steps,
        header: typedef
            .iter()
            .cloned()
            .chain(atlas_generate::generate::set_block(
                session.names(),
                &path,
                &session.tools().families(),
                name,
                session.lib.hardware.as_ref(),
            ))
            .collect(),
        include: atlas_generate::generate::family_include(&set),
        base: (!typedef.is_empty())
            .then(|| sets::bases(session.names()).remove(name))
            .flatten(),
        freebsd_type: headers.declares_type(name),
        note: note_of(&entry),
    })
}

/// A person's note on an entry of names/ (ATL-85), where it records one that says something.
fn note_of(entry: &Value) -> Option<String> {
    entry["note"]
        .as_str()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(str::to_string)
}

/// A set's steps: name, kind, values, bind, gaps, done.
fn set_steps(
    set: &sets::Set,
    entry: &Value,
    bindings: &[Value],
    (gaps, beyond): (&[Gap], &BTreeSet<u64>),
    unread: Option<&str>,
) -> Steps {
    let done = |b: bool| if b { State::Done } else { State::Todo };
    let mut out = vec![
        steps::step(Kind::SetName, "name", set.name.clone(), State::Done),
        steps::step(
            Kind::SetKind,
            "kind",
            match set.kind.as_str() {
                "flags" => "flags (values OR'd together)",
                _ => "enum (one value at a time)",
            },
            done(entry.get("kind").is_some()),
        ),
    ];
    let mut values = steps::step(
        Kind::Values,
        "values",
        if set.members.is_empty() {
            "none yet: a FreeBSD header's #defines by prefix, or values of your own".to_string()
        } else {
            format!("{} value(s): {}", set.members.len(), set.source_words())
        },
        done(!set.members.is_empty() && unread.is_none()),
    );
    if let Some(why) = unread {
        values.why = why.to_string();
    }
    out.push(values);
    out.push(steps::step(
        Kind::Bind,
        "bind",
        if bindings.is_empty() {
            "bound to nothing: a type, or one parameter or field".to_string()
        } else {
            bindings
                .iter()
                .filter_map(|b| sets::target_of(b.as_object()?).ok())
                .map(|t| t.words())
                .collect::<Vec<_>>()
                .join(", ")
        },
        done(!bindings.is_empty()),
    ));
    let words: Vec<String> = gaps.iter().map(|g| g.words.clone()).collect();
    let mut gap = steps::step(
        Kind::Gaps,
        "gaps",
        if !gaps.is_empty() {
            format!("callers pass {} that no name covers", words.join(", "))
        } else if !beyond.is_empty() {
            let beyond: Vec<String> = beyond.iter().map(|v| format!("{v:#x}")).collect();
            format!(
                "callers pass {}, more than a set records",
                beyond.join(", ")
            )
        } else {
            "every value callers pass is named".to_string()
        },
        done(gaps.is_empty() && beyond.is_empty()),
    );
    if !gaps.is_empty() {
        gap.why = "a value no name covers stays a number in the C until you name it".into();
    }
    out.push(gap);
    let all = out.iter().all(|s| s.state == State::Done);
    out.push(steps::step(
        Kind::Done,
        "done",
        if all {
            "named"
        } else {
            "when the rest is done"
        },
        if all { State::Done } else { State::Waiting },
    ));
    let total = out.len();
    let finished = out.iter().filter(|s| s.state == State::Done).count();
    steps::list(
        set.name.clone(),
        atlas_generate::progress::Group::Untouched,
        100.0 * finished as f64 / total as f64,
        all,
        out,
    )
}

/// What a FreeBSD family yields, and which of `passed` it covers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Yield {
    pub tree: String,
    pub header: String,
    pub prefix: String,
    /// `(value, name, line)` per `#define`.
    pub members: Vec<(i64, String, usize)>,
    pub covers: Vec<String>,
    pub misses: Vec<String>,
    /// Why nothing was read.
    pub none: Option<String>,
    /// `(commit, header, line)` of its first member: what a binding made from it cites.
    pub first: Option<(String, String, usize)>,
}

/// What `prefix` in `header` of `tree` yields, held to what callers pass to `nid`'s argument
/// `position` where one is given.
pub fn family(
    session: &Session,
    tree: &str,
    header: &str,
    prefix: &str,
    at: Option<(&str, usize)>,
) -> Yield {
    let (members, none, first) = match session.tools().families().family(tree, header, prefix) {
        Ok((_, _, m)) if m.is_empty() => (
            Vec::new(),
            Some(format!(
                "{header} defines no integer constant named {prefix}*"
            )),
            None,
        ),
        Ok((_, commit, m)) => {
            let first = m.first().map(|(_, _, l)| (commit, header.to_string(), *l));
            (m, None, first)
        }
        Err(e) => (Vec::new(), Some(e), None),
    };
    let integer = at.and_then(|(nid, p)| integer_of(session, nid, p, &param_info(session, nid, p)));
    let passed = at
        .map(|(nid, p)| sets::passed(&session.measured()["functions"][nid], p))
        .unwrap_or_default();
    let numbers = sets::read(&passed, None, integer);
    let (covers, misses) = held_to(&numbers, members.iter().map(|(_, m, _)| *m), integer);
    Yield {
        tree: tree.into(),
        header: header.into(),
        prefix: prefix.into(),
        members: members
            .into_iter()
            .map(|(n, v, l)| (member_as(v, integer), n, l))
            .collect(),
        covers,
        misses,
        none,
        first,
    }
}

/// A header a family may come from, proposed for an argument.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HeaderProposal {
    pub header: String,
    pub prefix: String,
    /// How many `#define`s by that prefix the header's text has.
    pub defines: usize,
}

/// Headers of `tree` that `#define` a family named for a word of the argument's name (`clock_id`
/// proposes `CLOCK_*`), most defines first ([`sets::propose_headers`]). The values come from clang
/// once one is chosen ([`family`]).
/// `name`, where given, stands for the parameter's name: a word a person proposes from.
pub fn headers(
    session: &Session,
    tree: &str,
    nid: &str,
    position: usize,
    name: Option<&str>,
) -> Vec<HeaderProposal> {
    let Some(t) = session.tools().tree(tree) else {
        return Vec::new();
    };
    let name = name.map(str::to_string).unwrap_or_else(|| {
        param_of(session, nid, position)
            .and_then(|p| p["name"].as_str().map(str::to_string))
            .unwrap_or_default()
    });
    atlas_external::constants::propose_headers(t, &name)
        .into_iter()
        .map(|(header, prefix, defines)| HeaderProposal {
            header,
            prefix,
            defines,
        })
        .collect()
}

/// An argument's values, as its step in the Functions view shows them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ArgValues {
    /// The set bound to it, where one is: its name, `type` or `own`, and how many values it names.
    pub set: Option<String>,
    pub via: Option<String>,
    pub names: usize,
    /// What callers pass, as a person reads each.
    pub passed: Vec<String>,
    pub gaps: Vec<String>,
    /// The sets that could be bound, those whose values cover what callers pass first.
    pub proposals: Vec<Proposal>,
}

/// A set proposed for an argument.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Proposal {
    pub set: String,
    /// How many of the values callers pass it names.
    pub covers: usize,
}

/// The values of argument `position` of `nid`: the bound set, or the sets to bind; `None` where
/// no set is bound and callers pass no constant.
pub fn arg_values(session: &Session, nid: &str, position: usize) -> Option<ArgValues> {
    let record = &session.measured()["functions"][nid];
    let passed = sets::passed(record, position);
    let resolved = sets::sets(session.names(), &session.tools().families());
    let binding = bound(session, nid, position);
    if binding.is_none() && passed.is_empty() {
        return None;
    }
    let found = binding
        .as_ref()
        .and_then(|b| resolved.iter().find(|(s, _)| s.name == b.set))
        .map(|(s, _)| s);
    let info = param_info(session, nid, position);
    let declared = info.integer();
    let integer = match found {
        Some(_) => declared,
        None => integer_of(session, nid, position, &info),
    };
    let numbers = sets::read(&passed, found, integer);
    let mut proposals: Vec<Proposal> = resolved
        .iter()
        .map(|(s, _)| Proposal {
            set: s.name.clone(),
            covers: sets::covers(s, &passed, declared),
        })
        .collect();
    proposals.sort_by(|a, b| b.covers.cmp(&a.covers).then(a.set.cmp(&b.set)));
    if no_set_proposed(record, position, &passed).is_some() {
        proposals.clear();
    }
    Some(ArgValues {
        set: binding.as_ref().map(|b| b.set.clone()),
        via: binding.as_ref().map(|b| {
            if matches!(b.target, Target::Type(_)) {
                "type".into()
            } else {
                "own".into()
            }
        }),
        names: found.map_or(0, |s| s.members.len()),
        gaps: found.map_or_else(Vec::new, |s| words(&sets::gaps(s, &numbers.values))),
        passed: all_words(&numbers),
        proposals,
    })
}

// --- the edits ------------------------------------------------------------------------------------

/// What a person does to the sets and bindings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    /// A new set.
    New {
        name: String,
        kind: String,
        /// Its base (decision-24), where it is given.
        base: Option<String>,
    },
    Kind {
        name: String,
        kind: String,
    },
    /// Its base changed after it is made (decision-24), with the source it rests on, recorded among
    /// the set's `sources` for `base`, in place of the one an earlier base had.
    Base {
        name: String,
        base: String,
        source: Value,
    },
    /// The family it takes, or none.
    From {
        name: String,
        from: Option<(String, String, String)>,
    },
    /// A value of the person's, with its source.
    Value {
        name: String,
        value: i64,
        value_name: String,
        source: Value,
        /// The constant of the system's files that the name is taken from.
        name_source: Option<Value>,
        /// The person's note on it (ATL-85), where given: no source.
        note: Option<String>,
    },
    /// The person's note on the set (ATL-85), or none.
    Note {
        name: String,
        note: Option<String>,
    },
    RemoveValue {
        name: String,
        value: i64,
    },
    /// A binding, with its source.
    Bind {
        name: String,
        target: Target,
        source: Value,
    },
    Unbind {
        name: String,
        target: Target,
    },
    Remove {
        name: String,
    },
    /// The set renamed `to`, wherever names/ spells it ([`sets::rename`], decision-24).
    Rename {
        name: String,
        to: String,
    },
}

/// The keys of names/ a set's edit may change: its entries and bindings, and, a set renamed, the
/// places typed as it.
const EDITED: [&str; 4] = ["constants", "bindings", "functions", "structures"];

fn target_value(t: &Target) -> Map<String, Value> {
    let mut m = Map::new();
    match t {
        Target::Type(ty) => {
            m.insert("type".into(), json!(ty));
        }
        Target::Param { function, param } => {
            m.insert("function".into(), json!(function));
            m.insert("param".into(), json!(param));
        }
        Target::Field { structure, offset } => {
            m.insert("structure".into(), json!(structure));
            m.insert("field".into(), json!(offset));
        }
        Target::Returns { function } => {
            m.insert("function".into(), json!(function));
            m.insert("returns".into(), json!(true));
        }
        Target::LibcParam { function, param } => {
            m.insert("function".into(), json!(function));
            m.insert("param".into(), json!(param));
        }
    }
    m
}

/// Why a value that the set `set` does not record itself is not edited or removed.
pub(crate) fn not_yours(set: &str, value: i64) -> String {
    format!(
        "{set} has no value {value} of yours: a value a FreeBSD header defines is that header's, \
         and not edited"
    )
}

fn apply(doc: &mut Map<String, Value>, edit: &Edit) -> Result<(), Refusal> {
    if let Edit::Rename { name, to } = edit {
        if !sets::rename(doc, name, to.trim()) {
            return refuse(format!("no set is named {name:?}"));
        }
        return Ok(());
    }
    let list = |doc: &mut Map<String, Value>, key: &str| -> Vec<Value> {
        doc.get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let mut constants = list(doc, "constants");
    let mut bindings = list(doc, "bindings");
    let find = |c: &mut Vec<Value>, name: &str| c.iter().position(|e| e["set"] == name);
    match edit {
        Edit::New { name, kind, base } => {
            if find(&mut constants, name).is_some() {
                return refuse(format!("a set is named {name:?} already"));
            }
            let mut set = json!({"set": name, "kind": kind});
            if let Some(b) = base {
                set["base"] = json!(b);
            }
            constants.push(set);
        }
        Edit::Kind { name, kind } => {
            let i = find(&mut constants, name).ok_or_else(|| Refusal(format!("no set {name}")))?;
            constants[i]["kind"] = json!(kind);
        }
        Edit::Base { name, base, source } => {
            let i = find(&mut constants, name).ok_or_else(|| Refusal(format!("no set {name}")))?;
            let o = constants[i]
                .as_object_mut()
                .ok_or(Refusal("a set".into()))?;
            o.insert("base".into(), json!(base));
            let sources = o.entry("sources").or_insert_with(|| json!([]));
            if let Some(list) = sources.as_array_mut() {
                list.retain(|s| s["for"] != json!(["base"]));
                list.push(source.clone());
            }
        }
        Edit::From { name, from } => {
            let i = find(&mut constants, name).ok_or_else(|| Refusal(format!("no set {name}")))?;
            let o = constants[i]
                .as_object_mut()
                .ok_or(Refusal("a set".into()))?;
            match from {
                Some((tree, header, prefix)) => {
                    o.insert(
                        "from".into(),
                        json!({"tree": tree, "header": header, "prefix": prefix}),
                    );
                }
                None => {
                    o.remove("from");
                }
            }
        }
        Edit::Value {
            name,
            value,
            value_name,
            source,
            name_source,
            note,
        } => {
            let i = find(&mut constants, name).ok_or_else(|| Refusal(format!("no set {name}")))?;
            let o = constants[i]
                .as_object_mut()
                .ok_or(Refusal("a set".into()))?;
            let values = o.entry("values").or_insert_with(|| json!([]));
            if let Some(v) = values.as_array_mut() {
                let sources: Vec<&Value> = std::iter::once(source).chain(name_source).collect();
                let mut entry = json!({"value": value, "name": value_name, "sources": sources});
                if let Some(n) = note.as_ref().filter(|n| !n.trim().is_empty()) {
                    entry["note"] = json!(n.trim());
                }
                // A value named again keeps its place in the file; a new one comes last.
                match v.iter().position(|x| x["value"] == json!(value)) {
                    Some(k) => {
                        v[k] = entry;
                        let mut seen = false;
                        v.retain(|x| {
                            let it = x["value"] == json!(value);
                            let keep = !(it && seen);
                            seen |= it;
                            keep
                        });
                    }
                    None => v.push(entry),
                }
            }
        }
        Edit::Note { name, note } => {
            let i = find(&mut constants, name).ok_or_else(|| Refusal(format!("no set {name}")))?;
            let o = constants[i]
                .as_object_mut()
                .ok_or(Refusal("a set".into()))?;
            match note.as_ref().map(|n| n.trim()).filter(|n| !n.is_empty()) {
                Some(n) => {
                    o.insert("note".into(), json!(n));
                }
                None => {
                    o.remove("note");
                }
            }
        }
        Edit::RemoveValue { name, value } => {
            let i = find(&mut constants, name).ok_or_else(|| Refusal(format!("no set {name}")))?;
            let o = constants[i]
                .as_object_mut()
                .ok_or(Refusal("a set".into()))?;
            let values = o.get_mut("values").and_then(Value::as_array_mut);
            let Some(v) = values.filter(|v| v.iter().any(|x| x["value"] == json!(value))) else {
                return refuse(not_yours(name, *value));
            };
            v.retain(|x| x["value"] != json!(value));
            if v.is_empty() {
                o.remove("values");
            }
        }
        Edit::Bind {
            name,
            target,
            source,
        } => {
            if find(&mut constants, name).is_none() {
                return refuse(format!("no set is named {name:?}"));
            }
            let t = target_value(target);
            bindings.retain(|b| {
                b.as_object().and_then(|o| sets::target_of(o).ok()).as_ref() != Some(target)
            });
            let mut b = Map::new();
            b.insert("set".into(), json!(name));
            b.extend(t);
            b.insert("sources".into(), json!([source]));
            bindings.push(Value::Object(b));
        }
        Edit::Unbind { name, target } => {
            bindings.retain(|b| {
                !(b["set"] == name.as_str()
                    && b.as_object().and_then(|o| sets::target_of(o).ok()).as_ref() == Some(target))
            });
        }
        Edit::Remove { name } => {
            constants.retain(|e| e["set"] != name.as_str());
            bindings.retain(|b| b["set"] != name.as_str());
        }
        // Made above, wherever names/ spells it.
        Edit::Rename { .. } => {}
    }
    for (key, v) in [("constants", constants), ("bindings", bindings)] {
        if v.is_empty() {
            doc.remove(key);
        } else {
            doc.insert(key.into(), Value::Array(v));
        }
    }
    Ok(())
}

/// What an edit did, in words.
pub fn said(edit: &Edit) -> String {
    match edit {
        Edit::New { name, kind, .. } => format!("a new set {name} ({kind})"),
        Edit::Kind { name, kind } => format!("{name} is {kind}"),
        Edit::Base { name, base, .. } => format!("{name} is a typedef of {base}"),
        Edit::From {
            name,
            from: Some((t, h, p)),
        } => {
            format!("{name} takes {p}* from FreeBSD {t} {h}")
        }
        Edit::From { name, from: None } => format!("{name} takes no FreeBSD family"),
        Edit::Value {
            name,
            value,
            value_name,
            ..
        } => format!("{name}: {value_name} = {}", sets::value_words(*value)),
        Edit::Note {
            name,
            note: Some(_),
        } => format!("{name} has your note"),
        Edit::Note { name, note: None } => format!("{name} has no note"),
        Edit::RemoveValue { name, value } => {
            format!("{name}: {} named no more", sets::value_words(*value))
        }
        Edit::Bind { name, target, .. } => format!("{name} bound to {}", target.words()),
        Edit::Unbind { name, target } => format!("{name} unbound from {}", target.words()),
        Edit::Remove { name } => format!("{name} removed, with its bindings"),
        Edit::Rename { name, to } => format!("{name} renamed {to}, wherever it is spelled"),
    }
}

/// The field of a set a refusal of [`Session::edit_constants`] is about, where it names one: the
/// set's `base` (decision-24), missing or no fixed-width integer, so the field asking it says it.
pub fn refused_field(r: &Refusal) -> Option<&'static str> {
    let at = r.0.split(": ").next()?;
    at.ends_with(".base").then_some("base")
}

impl Session {
    /// `edit`, held to check's rules for sets and bindings ([`sets::check`]) before it is made: a
    /// fault it would add refuses it, and nothing changes (ps4-abi decision-35).
    pub fn edit_constants(&mut self, edit: &Edit) -> Result<(), Refusal> {
        let mut doc = self.names().clone();
        apply(&mut doc, edit)?;
        let before: BTreeSet<sets::Found> =
            self.constant_faults(self.names()).into_iter().collect();
        let after = self.constant_faults(&doc);
        // A set made and not yet given values is the one fault an edit may leave: its values are
        // the next step, and a save refuses it until then. A set of one's own is made with its
        // base (decision-24, owner 2026-10-14): one without is refused here, at `base`
        // ([`refused_field`]).
        let empty = |(_, code, why): &sets::Found| *code == "bad-set" && why == sets::EMPTY_SET;
        if let Some((at, code, why)) = after.iter().find(|f| !before.contains(*f) && !empty(f)) {
            return refuse(format!("{at}: {code}: {why}"));
        }
        for key in EDITED {
            if doc.get(key) == self.names().get(key) {
                continue;
            }
            match doc.get(key).cloned() {
                Some(v) => {
                    *self.list_mut(key)? = v.as_array().cloned().unwrap_or_default();
                }
                None => {
                    self.list_mut(key)?;
                    self.lib.names.remove(key);
                }
            }
        }
        Ok(())
    }

    /// ATL-85: the person's notes on the set `name` of the names file, where it is one: the
    /// family's, and each value's by its value. Never a source: the notes are said as theirs.
    pub fn set_notes(&self, name: &str) -> Option<(Option<String>, BTreeMap<i64, String>)> {
        let entry = self
            .names()
            .get("constants")?
            .as_array()?
            .iter()
            .find(|e| e["set"] == name)?;
        let values = entry["values"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| Some((v["value"].as_i64()?, note_of(v)?)))
            .collect();
        Some((note_of(entry), values))
    }

    /// ATL-85: the refusals of a set's rows as typed (`rows`), held to atlas-choices' rules for
    /// the rows of a set of one's own of `base` ([`atlas_choices::family_rows::row_refusals`]),
    /// a name a pinned FreeBSD header `#define`s refused as check refuses it.
    pub fn row_refusals(
        &self,
        base: &str,
        rows: &[atlas_choices::family_rows::Row],
    ) -> Vec<atlas_choices::family_rows::RowRefusal> {
        let headers = self.tools().headers();
        let freebsd_define = |n: &str| headers.freebsd_define(n);
        atlas_choices::family_rows::row_refusals(rows, base.trim(), &freebsd_define)
    }

    /// The refusals of `rows`, values of the set `set`, against its other values (its FreeBSD
    /// family's included), `was` the value a row edits in place
    /// ([`atlas_choices::family_rows::set_refusals`]), after the rows' own
    /// ([`Session::row_refusals`], held to the set's base): in row and field order, one per
    /// field.
    pub fn set_row_refusals(
        &self,
        set: &str,
        was: Option<i64>,
        rows: &[atlas_choices::family_rows::Row],
    ) -> Vec<atlas_choices::family_rows::RowRefusal> {
        let base = sets::bases(self.names()).remove(set).unwrap_or_default();
        let members: Vec<(i64, String)> = sets::sets(self.names(), &self.tools().families())
            .into_iter()
            .find(|(s, _)| s.name == set)
            .map(|(s, _)| s.members.into_iter().map(|m| (m.value, m.name)).collect())
            .unwrap_or_default();
        let mut out = self.row_refusals(&base, rows);
        out.extend(atlas_choices::family_rows::set_refusals(
            rows, &members, was,
        ));
        out.sort_by_key(|r| (r.row, r.field));
        out.dedup_by_key(|r| (r.row, r.field));
        out
    }

    /// Whether the set `set` records `value` as a value of the person's (its `values`), not one
    /// its FreeBSD family defines.
    pub fn person_value(&self, set: &str, value: i64) -> bool {
        self.names()
            .get("constants")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|e| e["set"] == set)
            .flat_map(|e| e["values"].as_array().into_iter().flatten())
            .any(|v| v["value"].as_i64() == Some(value))
    }

    fn constant_faults(&self, doc: &Map<String, Value>) -> Vec<sets::Found> {
        let headers = self.tools().headers();
        let declares = |t: &str| headers.declares_type(t);
        let pages = self.freebsd_pages();
        let libc_params = |f: &str| {
            let (_, p) = atlas_choices::libc::libc_page(pages.iter().map(|(_, p)| p), f)?;
            Some(p.params.iter().map(|q| q.name.clone()).collect())
        };
        let freebsd_define = |n: &str| headers.freebsd_define(n);
        sets::check(
            doc,
            Some(self.measured()),
            &self.tools().families(),
            &declares,
            &libc_params,
            &freebsd_define,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_rename_preserves_cascaded_structure_id_with_no_reference_control() {
        for cascade in [true, false] {
            let root = atlas_testkit::temp::TempDir::new().unwrap();
            let doc = json!({"schema":atlas_choices::names::SCHEMA,"library":"libSynthetic",
                "constants":[{"set":"Before", "kind":"enum", "base":"int32_t",
                    "values":[{"value":1,"name":"ONE"}]}],
                "structures":[{"id":"str_092f1e9653fe1ad65c5cf65e28cb87664f1dcb9bdeb04d1bf0f5a1ee0eb67cb9", "structure":"Container","measured":"layout","fields":[
                    {"offset":0,"name":"word","type":if cascade { "Before" } else { "int32_t" }}
                ]}]
            });
            let text = atlas_choices::names::write(doc.as_object().unwrap(), "");
            let mut session = Session::from_parts(
                crate::NamesPath::new(root.join("names/libSynthetic.yaml")).unwrap(),
                json!({"library":"libSynthetic","functions":{},"structures":{}}),
                Some(&text),
            )
            .unwrap();
            session
                .edit_constants(&Edit::Rename {
                    name: "Before".into(),
                    to: "After".into(),
                })
                .unwrap();
            if cascade {
                let expected = doc["structures"][0]["id"].clone();
                assert_eq!(session.names()["structures"][0]["id"], expected);
                session
                    .name_structure("layout", "RenamedContainer")
                    .unwrap();
                assert_eq!(session.names()["structures"][0]["id"], expected);
            } else {
                assert_eq!(session.names()["structures"], doc["structures"]);
            }
        }
    }

    #[test]
    fn a_typedef_is_bindable_and_a_standard_type_is_not() {
        assert_eq!(bindable_type("clockid_t").as_deref(), Some("clockid_t"));
        assert_eq!(
            bindable_type("const clockid_t").as_deref(),
            Some("clockid_t")
        );
        // Control: every integer's type, a pointer and a structure name no set.
        for not in ["int32_t", "int", "clockid_t *", "struct timespec"] {
            assert_eq!(bindable_type(not), None, "{not}");
        }
    }

    /// ATL-37: an argument measured used as a pointer, or passed only 0, is proposed no set. The
    /// control: an integer argument passed 0 and 4, and a pointer at another position.
    #[test]
    fn a_pointer_or_a_zero_alone_is_proposed_no_set() {
        let record = json!({"classes": [{"position": 1, "class": "pointer"},
                                        {"position": 0, "class": "integer"}]});
        let passed = |register, sites| sets::Passed {
            register,
            narrow: true,
            sites,
        };
        assert!(no_set_proposed(&record, 1, &[passed(4, 2)]).is_some_and(|w| w.contains("pointer")));
        assert!(no_set_proposed(&record, 0, &[passed(0, 3)]).is_some_and(|w| w.contains("only 0")));
        assert!(no_set_proposed(&json!({}), 2, &[passed(0, 1)]).is_some());
        // Controls.
        assert_eq!(
            no_set_proposed(&record, 0, &[passed(0, 3), passed(4, 1)]),
            None
        );
        assert_eq!(no_set_proposed(&record, 2, &[passed(4, 1)]), None);
        assert_eq!(no_set_proposed(&record, 0, &[]), None);
    }

    #[test]
    fn a_type_s_words_propose_its_prefix() {
        let p = type_prefixes("clockid_t");
        assert!(p.contains("CLOCK_") && p.contains("CLOCKID_"), "{p:?}");
        assert!(type_prefixes("sce_kernel_mode_t").contains("KERNEL_"));
        // Control: a short word proposes nothing.
        assert!(type_prefixes("id_t").is_empty());
    }
}
