// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The Constants screen (ABI-136.21, decision-41): the constant sets of the library's names file,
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

/// The families every reader takes: the repository's pinned trees, by the pinned clang.
fn families() -> &'static dyn Families {
    crate::settings::pinned_families()
}

/// One row of the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Row {
    /// The set's name; for a proposal, `<function> · arg <n>`.
    pub name: String,
    /// What it is bound to, or what callers pass, in a few words.
    pub sub: String,
    /// `FreeBSD`, `FreeBSD + yours`, `yours`, or `no set`.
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

/// The list: sets bound to a type, sets bound to a parameter or a field, sets bound to nothing yet,
/// and the arguments callers pass constants to with no set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct List {
    pub library: String,
    pub groups: Vec<Group>,
}

fn badge(set: &sets::Set) -> String {
    let freebsd = set
        .members
        .iter()
        .any(|m| matches!(m.origin, sets::Origin::Freebsd { .. }));
    let own = set
        .members
        .iter()
        .any(|m| matches!(m.origin, sets::Origin::Person { .. }));
    match (freebsd, own) {
        (true, true) => "FreeBSD + yours",
        (true, false) => "FreeBSD",
        _ => "yours",
    }
    .to_string()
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

/// The type of argument `position` of `nid` as names/ spells it.
pub fn param_type(session: &Session, nid: &str, position: usize) -> Option<String> {
    param_of(session, nid, position).and_then(|p| p["type"].as_str().map(str::to_string))
}

/// Every argument callers pass constants to, `(nid, position)`, with what they pass.
/// `(nid, position, [(value, sites)])`.
type Passed = Vec<(String, usize, Vec<(i64, usize)>)>;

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

/// The set bound to argument `position` of `nid`, and the binding.
fn bound(session: &Session, nid: &str, position: usize) -> Option<sets::Binding> {
    let name = crate::layouts::function_name(session, nid);
    let ty = param_type(session, nid, position);
    sets::bound_to_param(
        &sets::bindings(session.names()),
        &name,
        position,
        ty.as_deref(),
    )
    .cloned()
}

/// The list of [`List`].
pub fn list(session: &Session) -> List {
    let resolved = sets::sets(session.names(), families());
    let all = sets::bindings(session.names());
    let mut groups = vec![
        ("type", "bound to a type"),
        ("param", "bound to a parameter or a field"),
        ("unbound", "bound to nothing yet"),
        ("proposed", "proposed"),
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
    for (nid, position, passed) in passed_everywhere(session) {
        if bound(session, &nid, position).is_some() {
            continue;
        }
        let words: Vec<String> = passed.iter().map(|(v, _)| sets::value_words(*v)).collect();
        groups[3].rows.push(Row {
            name: format!(
                "{} · arg {position}",
                crate::layouts::function_name(session, &nid)
            ),
            sub: format!("callers pass {}; no set names them", words.join(", ")),
            badge: "no set".into(),
            values: passed.len(),
            nid: Some(nid),
            position: Some(position),
        });
    }
    // The arguments with the most values passed first: they gain most from a set.
    groups[3]
        .rows
        .sort_by(|a, b| b.values.cmp(&a.values).then(a.name.cmp(&b.name)));
    List {
        library: session.library().to_string(),
        groups,
    }
}

/// A value of the set as the middle column shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ValueRow {
    pub value: i64,
    /// As a person reads it: `15`, `0x80000000`.
    pub words: String,
    pub name: String,
    /// `freebsd` or `yours`, and the chip's text: `FreeBSD 11 @ 5ed7eb0d97ba sys/sys/time.h:401`.
    pub origin: String,
    pub from: String,
    /// How many call sites pass it, and the functions that are passed it.
    pub sites: usize,
    pub passed_to: Vec<String>,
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
}

/// The set named `name`, with its values, the gaps, where it is used and its steps.
pub fn set_view(session: &Session, name: &str) -> Result<SetView, Refusal> {
    let Some((set, unread)) = sets::sets(session.names(), families())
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
            via: if matches!(b.target, Target::Type(_)) {
                "type".into()
            } else {
                "own".into()
            },
        });
        for (v, n) in &values {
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
                format!("{function} · arg {param}"),
                Some(atlas_shared::nid(function)),
                Some(*param),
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
    preview.sort();
    preview.dedup();
    let values = set
        .members
        .iter()
        .map(|m| {
            let (origin, from) = match &m.origin {
                sets::Origin::Freebsd { .. } => ("freebsd", m.origin.words()),
                sets::Origin::Person { .. } => ("yours", m.origin.words()),
            };
            let (sites, to) = passed.get(&m.value).cloned().unwrap_or_default();
            ValueRow {
                value: m.value,
                words: sets::value_words(m.value),
                name: m.name.clone(),
                origin: origin.into(),
                from,
                sites,
                passed_to: to.into_iter().collect(),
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
    let steps = set_steps(&set, &entry, &raw_bindings, &gaps, unread.as_deref());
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
    })
}

/// A set's steps: name, kind, values, bind, gaps, done.
fn set_steps(
    set: &sets::Set,
    entry: &Value,
    bindings: &[Value],
    gaps: &[Gap],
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
        if gaps.is_empty() {
            "every value callers pass is named".to_string()
        } else {
            format!("callers pass {} that no name covers", words.join(", "))
        },
        done(gaps.is_empty()),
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
    let (members, none) = match families().family(tree, header, prefix) {
        Ok((_, _, m)) if m.is_empty() => (
            Vec::new(),
            Some(format!(
                "{header} defines no integer constant named {prefix}*"
            )),
        ),
        Ok((_, _, m)) => (m, None),
        Err(e) => (Vec::new(), Some(e)),
    };
    let passed = at
        .map(|(nid, p)| sets::passed(&session.measured()["functions"][nid], p))
        .unwrap_or_default();
    let (covers, misses): (Vec<_>, Vec<_>) = passed
        .iter()
        .partition(|(v, _)| members.iter().any(|(_, m, _)| m == v));
    Yield {
        tree: tree.into(),
        header: header.into(),
        prefix: prefix.into(),
        members: members.into_iter().map(|(n, v, l)| (v, n, l)).collect(),
        covers: covers.iter().map(|(v, _)| sets::value_words(*v)).collect(),
        misses: misses.iter().map(|(v, _)| sets::value_words(*v)).collect(),
        none,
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
    let Some(t) = crate::settings::tree(tree) else {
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
    let resolved = sets::sets(session.names(), families());
    let binding = bound(session, nid, position);
    if binding.is_none() && passed.is_empty() {
        return None;
    }
    let words = |l: &[(i64, usize)]| l.iter().map(|(v, _)| sets::value_words(*v)).collect();
    let found = binding
        .as_ref()
        .and_then(|b| resolved.iter().find(|(s, _)| s.name == b.set));
    let mut proposals: Vec<Proposal> = resolved
        .iter()
        .map(|(s, _)| Proposal {
            set: s.name.clone(),
            covers: passed
                .iter()
                .filter(|(v, _)| sets::names_value(s, *v))
                .count(),
        })
        .collect();
    proposals.sort_by(|a, b| b.covers.cmp(&a.covers).then(a.set.cmp(&b.set)));
    Some(ArgValues {
        set: binding.as_ref().map(|b| b.set.clone()),
        via: binding.as_ref().map(|b| {
            if matches!(b.target, Target::Type(_)) {
                "type".into()
            } else {
                "own".into()
            }
        }),
        names: found.map_or(0, |(s, _)| s.members.len()),
        gaps: found.map_or_else(Vec::new, |(s, _)| words(&sets::gaps(s, &passed))),
        passed: words(&passed),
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
    },
    Kind {
        name: String,
        kind: String,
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
}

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

fn apply(doc: &mut Map<String, Value>, edit: &Edit) -> Result<(), Refusal> {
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
        Edit::New { name, kind } => {
            if find(&mut constants, name).is_some() {
                return refuse(format!("a set is named {name:?} already"));
            }
            constants.push(json!({"set": name, "kind": kind}));
        }
        Edit::Kind { name, kind } => {
            let i = find(&mut constants, name).ok_or_else(|| Refusal(format!("no set {name}")))?;
            constants[i]["kind"] = json!(kind);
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
        } => {
            let i = find(&mut constants, name).ok_or_else(|| Refusal(format!("no set {name}")))?;
            let o = constants[i]
                .as_object_mut()
                .ok_or(Refusal("a set".into()))?;
            let values = o.entry("values").or_insert_with(|| json!([]));
            if let Some(v) = values.as_array_mut() {
                v.retain(|x| x["value"] != json!(value));
                v.push(json!({"value": value, "name": value_name, "sources": [source]}));
            }
        }
        Edit::RemoveValue { name, value } => {
            let i = find(&mut constants, name).ok_or_else(|| Refusal(format!("no set {name}")))?;
            let o = constants[i]
                .as_object_mut()
                .ok_or(Refusal("a set".into()))?;
            if let Some(v) = o.get_mut("values").and_then(Value::as_array_mut) {
                v.retain(|x| x["value"] != json!(value));
                if v.is_empty() {
                    o.remove("values");
                }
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

/// The source a body gives for `part`: `source`, a pick of the source form (ABI-136.19,
/// [`Session::constant_source_form`]), read by [`Session::source_of`] as a function's is.
fn source_in(session: &Session, part: &str, body: &Value) -> Result<Value, Refusal> {
    match body["source"].as_object() {
        Some(pick) => session
            .source_of(part, &[], pick, &|_| None)
            .map(|(s, _)| s)
            .map_err(|r| Refusal(r.message)),
        None => refuse("how do you know? a value or a binding needs its source, from the form"),
    }
}

/// A binding's target from a body: `type`, `function` and `param`, or `structure` and `field`.
fn target_in(body: &Value) -> Result<Target, Refusal> {
    let o = body
        .as_object()
        .ok_or(Refusal("the body is an object".into()))?;
    let mut t = Map::new();
    for k in ["type", "function", "param", "structure", "field"] {
        if let Some(v) = o.get(k) {
            t.insert(k.into(), v.clone());
        }
    }
    sets::target_of(&t).map_err(Refusal)
}

/// The edit a body asks of the set `name` (docs/serve-api.md, `POST .../constants/{set}`).
pub fn edit_of(session: &Session, name: &str, body: &Value) -> Result<Edit, Refusal> {
    let name = name.to_string();
    let text = |k: &str| body[k].as_str().map(str::to_string);
    Ok(match body["edit"].as_str().unwrap_or("") {
        "new" => Edit::New {
            name,
            kind: text("kind").unwrap_or_else(|| "enum".into()),
        },
        "kind" => Edit::Kind {
            name,
            kind: text("kind").ok_or(Refusal("kind: enum or flags".into()))?,
        },
        "from" => Edit::From {
            name,
            from: match (text("tree"), text("header"), text("prefix")) {
                (Some(t), Some(h), Some(p)) => Some((t, h, p)),
                (None, None, None) => None,
                _ => return refuse("a family is a tree, a header and a prefix, or none"),
            },
        },
        "value" => {
            let value = body["value"]
                .as_i64()
                .ok_or(Refusal("value: an integer".into()))?;
            Edit::Value {
                name,
                value,
                value_name: text("name").ok_or(Refusal("name: the value's name".into()))?,
                source: source_in(session, "value", body)?,
            }
        }
        "remove-value" => Edit::RemoveValue {
            name,
            value: body["value"]
                .as_i64()
                .ok_or(Refusal("value: an integer".into()))?,
        },
        "bind" => Edit::Bind {
            name,
            target: target_in(body)?,
            source: source_in(session, "binding", body)?,
        },
        "unbind" => Edit::Unbind {
            name,
            target: target_in(body)?,
        },
        "remove" => Edit::Remove { name },
        other => {
            return refuse(format!(
                "{other:?} is no edit of a set: new, kind, from, value, remove-value, bind, unbind,                  remove"
            ))
        }
    })
}

/// What an edit did, in words.
pub fn said(edit: &Edit) -> String {
    match edit {
        Edit::New { name, kind } => format!("a new set {name} ({kind})"),
        Edit::Kind { name, kind } => format!("{name} is {kind}"),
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
        Edit::RemoveValue { name, value } => {
            format!("{name}: {} named no more", sets::value_words(*value))
        }
        Edit::Bind { name, target, .. } => format!("{name} bound to {}", target.words()),
        Edit::Unbind { name, target } => format!("{name} unbound from {}", target.words()),
        Edit::Remove { name } => format!("{name} removed, with its bindings"),
    }
}

/// check's words for a set with neither a family nor values.
const EMPTY_SET: &str = "a set takes a FreeBSD family, values, or both";

impl Session {
    /// `edit`, held to check's rules for sets and bindings ([`sets::check`]) before it is made: a
    /// fault it would add refuses it, and nothing changes (decision-35).
    pub fn edit_constants(&mut self, edit: &Edit) -> Result<(), Refusal> {
        let mut doc = self.names().clone();
        apply(&mut doc, edit)?;
        let before: BTreeSet<String> = self.constant_faults(self.names()).into_iter().collect();
        let after = self.constant_faults(&doc);
        // A set made and not yet given values is the one fault an edit may leave: its values are
        // the next step, and a save refuses it until then.
        if let Some(f) = after
            .iter()
            .find(|f| !before.contains(*f) && !f.contains(EMPTY_SET))
        {
            return refuse(f.clone());
        }
        for key in ["constants", "bindings"] {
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

    fn constant_faults(&self, doc: &Map<String, Value>) -> Vec<String> {
        let trees = self.freebsd_trees().to_vec();
        let declares = |t: &str| crate::constants::declares_type(&trees, t);
        let pages = self.freebsd_pages();
        let libc_params = |f: &str| {
            let (_, p) = atlas_choices::libc::libc_page(pages.iter().map(|(_, p)| p), f)?;
            Some(p.params.iter().map(|q| q.name.clone()).collect())
        };
        sets::check(doc, families(), &declares, &libc_params)
            .into_iter()
            .map(|(at, code, why)| format!("{at}: {code}: {why}"))
            .collect()
    }
}

/// Whether a pinned tree declares the type `name`: as check asks it
/// ([`atlas_choices::names::HeaderMembers::declares_type`]).
pub fn declares_type(_trees: &[atlas_external::Tree], name: &str) -> bool {
    atlas_choices::names::HeaderMembers::declares_type(crate::settings::headers(), name)
}
