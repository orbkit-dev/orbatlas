// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Constant sets (ps4-abi decision-41): the names of the values a type or a parameter takes, from a pinned
//! FreeBSD header by prefix, or a person's, or both, and a person's binding of a set to a type, a
//! parameter or a field. docs/names-schema.md, "Constant sets", is the specification.
//!
//! A set is a choice and lives in names/; the values FreeBSD's header gives are transposed into
//! external/freebsd-man/constants/ by `ps4-abi external-freebsd-man`, never hand-edited; what callers
//! pass is measured (`call_constants`, ps4-abi ABI-160). A set reaches its library's header as
//! orbatlas decision-19 has it: a person's names as `#define`, FreeBSD's family by including its
//! header (atlas-generate's `constants`).

use std::collections::{BTreeMap, BTreeSet};

use atlas_format::measured::FunctionRecord;
use serde_json::{Map, Value};

use atlas_external::constants::Families;

/// The kinds of set: one value at a time, or values OR'd together.
pub const KINDS: &[&str] = &["enum", "flags"];
pub const SET_KEYS: &[&str] = &["set", "kind", "from", "values", "sources", "note"];
pub const FAMILY_KEYS: &[&str] = &["tree", "header", "prefix"];
pub const VALUE_KEYS: &[&str] = &["value", "name", "sources", "note"];
pub const BINDING_KEYS: &[&str] = &[
    "set",
    "type",
    "function",
    "param",
    "returns",
    "structure",
    "field",
    "sources",
    "note",
];

/// One value of a set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub value: i64,
    pub name: String,
    pub origin: Origin,
}

/// Where a value of a set comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    /// A pinned FreeBSD header: its tree's label, the header relative to the tree, and the line of
    /// the `#define`.
    Freebsd {
        tree: String,
        commit: String,
        header: String,
        line: usize,
    },
    /// A person's, with the sources as names/ writes them.
    Person { sources: Value },
}

impl Origin {
    /// `FreeBSD 11 @ 5ed7eb0d97ba sys/sys/time.h:401`, or `yours: <source>`.
    pub fn words(&self) -> String {
        match self {
            Origin::Freebsd {
                tree, header, line, ..
            } => format!("{tree} {header}:{line}"),
            Origin::Person { sources } => {
                let said: Vec<String> = sources
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(crate::names::describe_source)
                    .collect();
                format!("a person's: {}", said.join("; "))
            }
        }
    }
}

/// A set with every value it names, FreeBSD's first and a person's on top, by value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Set {
    pub name: String,
    pub kind: String,
    /// The FreeBSD family it takes, `(tree, header, prefix)`, where it takes one.
    pub from: Option<(String, String, String)>,
    pub members: Vec<Member>,
}

impl Set {
    /// The name of `value`, where the set names it. A flags set names a value only where it is one
    /// of its members; an OR of several is decomp's to spell.
    pub fn name_of(&self, value: i64) -> Option<&str> {
        self.members
            .iter()
            .find(|m| m.value == value)
            .map(|m| m.name.as_str())
    }

    /// Where the set's values come from, in words: the FreeBSD family and whether a person added.
    pub fn source_words(&self) -> String {
        let mut parts = Vec::new();
        if let Some((tree, header, prefix)) = &self.from {
            let label = self
                .members
                .iter()
                .find_map(|m| match &m.origin {
                    Origin::Freebsd { tree, .. } => Some(tree.clone()),
                    Origin::Person { .. } => None,
                })
                .unwrap_or_else(|| format!("FreeBSD {tree}"));
            parts.push(format!("{prefix}* from {label} {header}"));
        }
        let own = self
            .members
            .iter()
            .filter(|m| matches!(m.origin, Origin::Person { .. }))
            .count();
        if own > 0 {
            parts.push(format!("{own} value(s) a person named"));
        }
        parts.join(", and ")
    }
}

/// What a binding binds a set to.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Target {
    /// Every parameter and field of this type, in every function of the file.
    Type(String),
    /// One parameter, by its position.
    Param { function: String, param: usize },
    /// One field, by its offset.
    Field { structure: String, offset: u64 },
    /// What a function returns (ps4-abi ABI-165): one of names/, or a libc function.
    Returns { function: String },
    /// A parameter of a libc function, by the name its pinned page gives it (ps4-abi ABI-165): `open`'s
    /// `flags`.
    LibcParam { function: String, param: String },
}

impl Target {
    pub fn words(&self) -> String {
        match self {
            Target::Type(t) => format!("the type {t}"),
            Target::Returns { function } => format!("what {function} returns"),
            Target::LibcParam { function, param } => format!("{function}'s {param}"),
            Target::Param { function, param } => format!("{function} argument {param}"),
            Target::Field { structure, offset } => format!("{structure} field at {offset:#x}"),
        }
    }
}

/// One binding, as names/ holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    pub set: String,
    pub target: Target,
    pub sources: Value,
}

/// A binding's target, from its entry: exactly one of `type`, `function`+`param`,
/// `structure`+`field`.
pub fn target_of(entry: &Map<String, Value>) -> Result<Target, String> {
    let ty = entry.get("type").and_then(Value::as_str);
    let function = entry.get("function").and_then(Value::as_str);
    let structure = entry.get("structure").and_then(Value::as_str);
    match (ty, function, structure) {
        (Some(t), None, None) if !entry.contains_key("param") && !entry.contains_key("field") => {
            Ok(Target::Type(t.to_string()))
        }
        (None, Some(f), None) if entry.get("returns") == Some(&Value::Bool(true)) => {
            if entry.contains_key("param") || entry.contains_key("field") {
                return Err("a return value's binding names no parameter and no field".into());
            }
            Ok(Target::Returns {
                function: f.to_string(),
            })
        }
        (None, Some(f), None) if !entry.contains_key("field") && !entry.contains_key("returns") => {
            if let Some(name) = entry.get("param").and_then(Value::as_str) {
                return Ok(Target::LibcParam {
                    function: f.to_string(),
                    param: name.to_string(),
                });
            }
            let param = entry.get("param").and_then(Value::as_u64).ok_or(
                "a function's binding names the parameter by its position, param (a libc \
                     function's by its page's name), or returns: true",
            )?;
            Ok(Target::Param {
                function: f.to_string(),
                param: param as usize,
            })
        }
        (None, None, Some(s)) if !entry.contains_key("param") => {
            let offset = entry
                .get("field")
                .and_then(Value::as_u64)
                .ok_or("a structure's binding names the field by its offset, field")?;
            Ok(Target::Field {
                structure: s.to_string(),
                offset,
            })
        }
        _ => {
            Err("a binding is to a type, to function+param, or to structure+field, and one".into())
        }
    }
}

/// Every binding of `names` whose target reads.
pub fn bindings(names: &Map<String, Value>) -> Vec<Binding> {
    items(names, "bindings")
        .iter()
        .filter_map(|b| {
            let o = b.as_object()?;
            Some(Binding {
                set: o.get("set")?.as_str()?.to_string(),
                target: target_of(o).ok()?,
                sources: o.get("sources").cloned().unwrap_or(Value::Null),
            })
        })
        .collect()
}

fn items<'v>(doc: &'v Map<String, Value>, key: &str) -> &'v [Value] {
    doc.get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

// --- the sets, resolved ---------------------------------------------------------------------------

/// Every set of `names` with its values: FreeBSD's family through `families`, then a person's on
/// top. A set whose family cannot be read keeps a person's values, and `why` says what was not read.
pub fn sets(names: &Map<String, Value>, families: &dyn Families) -> Vec<(Set, Option<String>)> {
    let mut out = Vec::new();
    for entry in items(names, "constants") {
        let Some(name) = entry["set"].as_str() else {
            continue;
        };
        let mut members = Vec::new();
        let mut why = None;
        let from = entry.get("from").map(|f| {
            let part = |k: &str| f[k].as_str().unwrap_or("").to_string();
            (part("tree"), part("header"), part("prefix"))
        });
        if let Some((tree, header, prefix)) = &from {
            match families.family(tree, header, prefix) {
                Ok((label, commit, family)) => {
                    for (n, v, line) in family {
                        members.push(Member {
                            value: v,
                            name: n,
                            origin: Origin::Freebsd {
                                tree: label.clone(),
                                commit: commit.clone(),
                                header: header.clone(),
                                line,
                            },
                        });
                    }
                }
                Err(e) => why = Some(e),
            }
        }
        for v in entry["values"].as_array().into_iter().flatten() {
            let (Some(value), Some(n)) = (v["value"].as_i64(), v["name"].as_str()) else {
                continue;
            };
            members.push(Member {
                value,
                name: n.to_string(),
                origin: Origin::Person {
                    sources: v.get("sources").cloned().unwrap_or(Value::Null),
                },
            });
        }
        out.push((
            Set {
                name: name.to_string(),
                kind: entry["kind"].as_str().unwrap_or("enum").to_string(),
                from,
                members,
            },
            why,
        ));
    }
    out
}

/// The spelling a parameter or field's type is bound by: qualifiers off, and nothing through a
/// pointer (a `clockid_t *` holds an address, not a clock).
pub fn bare_type(spelling: &str) -> Option<String> {
    let s = spelling
        .split_whitespace()
        .filter(|w| !matches!(*w, "const" | "volatile"))
        .collect::<Vec<_>>()
        .join(" ");
    (!s.contains('*') && !s.contains('[') && !s.is_empty()).then_some(s)
}

/// The set bound to argument `param` of `function`, whose type is `ty`: the parameter's own
/// binding, else its type's (ps4-abi decision-41).
pub fn bound_to_param<'b>(
    bindings: &'b [Binding],
    function: &str,
    param: usize,
    ty: Option<&str>,
) -> Option<&'b Binding> {
    let own = bindings.iter().find(|b| {
        b.target
            == Target::Param {
                function: function.to_string(),
                param,
            }
    });
    own.or_else(|| {
        let t = bare_type(ty?)?;
        bindings
            .iter()
            .find(|b| b.target == Target::Type(t.clone()))
    })
}

/// The set bound to what `function` returns (ps4-abi ABI-165).
pub fn bound_to_returns<'b>(bindings: &'b [Binding], function: &str) -> Option<&'b Binding> {
    bindings.iter().find(|b| {
        b.target
            == Target::Returns {
                function: function.to_string(),
            }
    })
}

/// The set bound to the parameter a libc function's page names `param` (ps4-abi ABI-165).
pub fn bound_to_libc_param<'b>(
    bindings: &'b [Binding],
    function: &str,
    param: &str,
) -> Option<&'b Binding> {
    bindings.iter().find(|b| {
        b.target
            == Target::LibcParam {
                function: function.to_string(),
                param: param.to_string(),
            }
    })
}

/// The set bound to the field at `offset` of `structure`, whose type is `ty`.
pub fn bound_to_field<'b>(
    bindings: &'b [Binding],
    structure: &str,
    offset: u64,
    ty: Option<&str>,
) -> Option<&'b Binding> {
    let own = bindings.iter().find(|b| {
        b.target
            == Target::Field {
                structure: structure.to_string(),
                offset,
            }
    });
    own.or_else(|| {
        let t = bare_type(ty?)?;
        bindings
            .iter()
            .find(|b| b.target == Target::Type(t.clone()))
    })
}

/// The values measured at call sites of argument `position` (`call_constants`, ps4-abi ABI-160), each with
/// how many sites passed it, as the value the parameter's C type reads: a 32-bit load's value
/// sign-extended, so `mov $-1, %edi` is -1.
pub fn passed(record: &impl FunctionRecord, position: usize) -> Vec<(i64, usize)> {
    let mut out = Vec::new();
    let record = record.function();
    let arguments = record.call_constants.iter().flat_map(|c| &c.arguments);
    for a in arguments.filter(|a| a.position == position as u64) {
        for v in &a.values {
            let Some(raw) = v
                .value
                .strip_prefix("0x")
                .and_then(|h| u64::from_str_radix(h, 16).ok())
            else {
                continue;
            };
            let sites = v.sites.len();
            let narrow = v.sites.iter().all(|s| s.bits == Some(32));
            let value = if narrow {
                i64::from(raw as u32 as i32)
            } else {
                raw as i64
            };
            out.push((value, sites));
        }
    }
    out
}

/// The values callers pass that `set` does not name: the gaps (ps4-abi decision-41). A flags set names a
/// value made of its members OR'd together.
pub fn gaps(set: &Set, passed: &[(i64, usize)]) -> Vec<(i64, usize)> {
    passed
        .iter()
        .filter(|(v, _)| !names_value(set, *v))
        .copied()
        .collect()
}

/// Whether `set` names `value`: one of its members, or for flags, an OR of them (zero included only
/// where a member is zero).
pub fn names_value(set: &Set, value: i64) -> bool {
    if set.name_of(value).is_some() {
        return true;
    }
    if set.kind != "flags" || value == 0 {
        return false;
    }
    let covered = set
        .members
        .iter()
        .filter(|m| m.value != 0 && m.value & value == m.value)
        .fold(0i64, |acc, m| acc | m.value);
    covered == value
}

/// What an argument's values are: the set bound to it, how, what callers pass, and the gaps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArgValues {
    pub set: Set,
    /// The binding that gives it: the parameter's own, or its type's.
    pub binding: Binding,
    pub passed: Vec<(i64, usize)>,
    pub gaps: Vec<(i64, usize)>,
    /// Why the set's FreeBSD family could not be read, where it could not.
    pub unread: Option<String>,
}

/// The values of argument `param` of `function` (named as names/ names it), whose type is `ty`:
/// the set bound to it, if any, with what `record`'s callers pass and what the set does not name.
pub fn argument_values(
    names: &Map<String, Value>,
    families: &dyn Families,
    function: &str,
    param: usize,
    ty: Option<&str>,
    record: &impl FunctionRecord,
) -> Option<ArgValues> {
    let all = bindings(names);
    let binding = bound_to_param(&all, function, param, ty)?.clone();
    let (set, unread) = sets(names, families)
        .into_iter()
        .find(|(s, _)| s.name == binding.set)?;
    let passed = passed(record, param);
    let gaps = gaps(&set, &passed);
    Some(ArgValues {
        set,
        binding,
        passed,
        gaps,
        unread,
    })
}

/// A value as a person reads it: decimal below 4096, else hex, negative ones signed.
pub fn value_words(v: i64) -> String {
    match v {
        -4095..=4095 => v.to_string(),
        v if v < 0 => format!("-{:#x}", v.unsigned_abs()),
        v => format!("{v:#x}"),
    }
}

// --- the check ------------------------------------------------------------------------------------

/// A contradiction check finds in a names file's constant sets and bindings.
pub type Found = (String, &'static str, String);

/// What [`check`] says, as a `bad-set`, of a set with neither a family nor values: the one fault a
/// set just made may have, until it is given its values.
pub const EMPTY_SET: &str = "a set takes a FreeBSD family, values, or both";

/// The code [`check`] refuses a person's name by that a pinned FreeBSD header `#define`s
/// (decision-19).
pub const FREEBSD_NAME: &str = "freebsd-name";

/// What `ps4-abi check` refuses of `names`' constant sets and bindings (docs/names-schema.md,
/// "Constant sets"): a key the schema lacks, a kind other than enum or flags, a set twice, a family
/// of no pinned tree or matching nothing, a value or a name twice, a value without a source, a
/// binding to no set, to a type no parameter, field or FreeBSD header has, to a function, parameter,
/// structure or field the file does not have, a target bound twice, or a binding without a source;
/// and a person's name that a pinned FreeBSD header `#define`s, which `freebsd_define` says where
/// (decision-19: the header that writes it as a `#define` may include FreeBSD's).
pub fn check(
    names: &Map<String, Value>,
    families: &dyn Families,
    declares_type: &dyn Fn(&str) -> bool,
    libc_params: &dyn Fn(&str) -> Option<Vec<Option<String>>>,
    freebsd_define: &dyn Fn(&str) -> Option<String>,
) -> Vec<Found> {
    let mut out: Vec<Found> = Vec::new();
    let mut add = |at: String, code: &'static str, why: String| out.push((at, code, why));
    let mut seen_sets = BTreeSet::new();
    for (i, entry) in items(names, "constants").iter().enumerate() {
        let at = format!("constants[{i}]");
        let Some(o) = entry.as_object() else {
            add(at, "bad-set", "a set is an object".into());
            continue;
        };
        for k in o.keys().filter(|k| !SET_KEYS.contains(&k.as_str())) {
            add(
                format!("{at}.{k}"),
                "unknown-key",
                format!("a set has no key {k:?}"),
            );
        }
        let name = o.get("set").and_then(Value::as_str).unwrap_or("");
        if !crate::names::is_c_identifier(name) {
            add(
                format!("{at}.set"),
                "bad-set",
                "a set is named by a C identifier, which the decompiler takes as its type's".into(),
            );
        }
        if !seen_sets.insert(name.to_string()) {
            add(
                format!("{at}.set"),
                "set-twice",
                format!("{name} is named twice"),
            );
        }
        if !o
            .get("kind")
            .and_then(Value::as_str)
            .is_some_and(|k| KINDS.contains(&k))
        {
            add(
                format!("{at}.kind"),
                "bad-set",
                "kind is \"enum\" or \"flags\"".into(),
            );
        }
        let mut members: Vec<(i64, String, String)> = Vec::new();
        match o.get("from") {
            None => {}
            Some(Value::Object(from)) => {
                for k in from.keys().filter(|k| !FAMILY_KEYS.contains(&k.as_str())) {
                    add(
                        format!("{at}.from.{k}"),
                        "unknown-key",
                        format!("a family has no key {k:?}"),
                    );
                }
                let part = |k: &str| from.get(k).and_then(Value::as_str).unwrap_or("");
                let (tree, header, prefix) = (part("tree"), part("header"), part("prefix"));
                if prefix.is_empty() || header.is_empty() || tree.is_empty() {
                    add(
                        format!("{at}.from"),
                        "bad-set",
                        "a family is {tree, header, prefix}, each named".into(),
                    );
                } else {
                    match families.family(tree, header, prefix) {
                        Ok((_, _, family)) if family.is_empty() => add(
                            format!("{at}.from"),
                            "prefix-matches-nothing",
                            format!("{header} defines no integer constant named {prefix}*"),
                        ),
                        Ok((_, _, family)) => members.extend(
                            family
                                .into_iter()
                                .map(|(n, v, _)| (v, n, format!("{at}.from"))),
                        ),
                        Err(e) => add(format!("{at}.from"), "family-unread", e),
                    }
                }
            }
            Some(_) => add(
                format!("{at}.from"),
                "bad-set",
                "a family is {tree, header, prefix}".into(),
            ),
        }
        let values = o.get("values");
        if values.is_some_and(|v| !v.is_array()) {
            add(format!("{at}.values"), "bad-set", "values is a list".into());
        }
        for (j, v) in values
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let vat = format!("{at}.values[{j}]");
            let Some(vo) = v.as_object() else {
                add(vat, "bad-set", "a value is an object".into());
                continue;
            };
            for k in vo.keys().filter(|k| !VALUE_KEYS.contains(&k.as_str())) {
                add(
                    format!("{vat}.{k}"),
                    "unknown-key",
                    format!("a value has no key {k:?}"),
                );
            }
            let (Some(value), Some(n)) = (
                vo.get("value").and_then(Value::as_i64),
                vo.get("name").and_then(Value::as_str),
            ) else {
                add(
                    vat,
                    "bad-set",
                    "a value is {value: an integer, name}".into(),
                );
                continue;
            };
            if !crate::names::is_c_identifier(n) {
                add(
                    format!("{vat}.name"),
                    "bad-set",
                    format!("{n:?} is no C identifier"),
                );
            } else if let Some(at) = freebsd_define(n) {
                add(
                    format!("{vat}.name"),
                    FREEBSD_NAME,
                    format!(
                        "{at} #defines {n}: a name of your own is not one of FreeBSD's, since \
                         the header writes it as a #define beside FreeBSD's headers"
                    ),
                );
            }
            for (code, why) in sourced(vo, &["value", "name"]) {
                add(format!("{vat}.sources"), code, why);
            }
            members.push((value, n.to_string(), vat));
        }
        if o.get("from").is_none() && members.is_empty() {
            add(at.clone(), "bad-set", EMPTY_SET.into());
        }
        let mut by_value: BTreeMap<i64, &str> = BTreeMap::new();
        let mut by_name: BTreeMap<&str, i64> = BTreeMap::new();
        for (value, n, vat) in &members {
            if let Some(other) = by_value.insert(*value, n) {
                add(
                    vat.clone(),
                    "value-twice",
                    format!("{value} is named {other} and {n}"),
                );
            }
            if by_name.insert(n, *value).is_some() {
                add(vat.clone(), "name-twice", format!("{n} names two values"));
            }
        }
    }
    check_bindings(names, &seen_sets, declares_type, libc_params, &mut add);
    out
}

/// A person's value or binding needs a source backing it, of ps4-abi decision-18's kinds.
fn sourced(entry: &Map<String, Value>, parts: &[&str]) -> Vec<(&'static str, String)> {
    let list = entry.get("sources").and_then(Value::as_array);
    let Some(list) = list.filter(|l| !l.is_empty()) else {
        return vec![(
            "missing-source",
            format!("no source backs {}", parts.join(" and ")),
        )];
    };
    let mut out = Vec::new();
    for s in list {
        let kind = s["kind"].as_str().unwrap_or("");
        // ps4-abi decision-18: a measurement backs a type, never a name or a binding.
        if kind == "measurement" {
            out.push((
                "bad-source",
                "a measurement names nothing: cite what you read, ran or looked up".into(),
            ));
            continue;
        }
        let Some((_, keys)) = crate::names::SOURCE_KINDS.iter().find(|(k, _)| *k == kind) else {
            out.push((
                "bad-source",
                format!("{kind:?} is not a kind of source (decision-18)"),
            ));
            continue;
        };
        if let Some(k) = keys.iter().find(|k| s.get(**k).is_none()) {
            out.push(("bad-source", format!("a {kind} source needs {k}")));
        }
    }
    out
}

fn check_bindings(
    names: &Map<String, Value>,
    sets: &BTreeSet<String>,
    declares_type: &dyn Fn(&str) -> bool,
    libc_params: &dyn Fn(&str) -> Option<Vec<Option<String>>>,
    add: &mut dyn FnMut(String, &'static str, String),
) {
    let functions = items(names, "functions");
    let structures = items(names, "structures");
    let spelled: BTreeSet<String> = functions
        .iter()
        .flat_map(|f| f["params"].as_array().into_iter().flatten())
        .chain(
            structures
                .iter()
                .flat_map(|s| s["fields"].as_array().into_iter().flatten()),
        )
        .filter_map(|p| bare_type(p["type"].as_str()?))
        .collect();
    let mut targets = BTreeSet::new();
    for (i, b) in items(names, "bindings").iter().enumerate() {
        let at = format!("bindings[{i}]");
        let Some(o) = b.as_object() else {
            add(at, "bad-binding", "a binding is an object".into());
            continue;
        };
        for k in o.keys().filter(|k| !BINDING_KEYS.contains(&k.as_str())) {
            add(
                format!("{at}.{k}"),
                "unknown-key",
                format!("a binding has no key {k:?}"),
            );
        }
        let set = o.get("set").and_then(Value::as_str).unwrap_or("");
        if !sets.contains(set) {
            add(
                format!("{at}.set"),
                "unknown-set",
                format!("no set is named {set:?}"),
            );
        }
        for (code, why) in sourced(o, &["binding"]) {
            add(format!("{at}.sources"), code, why);
        }
        let target = match target_of(o) {
            Ok(t) => t,
            Err(e) => {
                add(at, "bad-binding", e);
                continue;
            }
        };
        let missing = match &target {
            Target::Type(t) => (!spelled.contains(t) && !declares_type(t)).then(|| {
                format!(
                    "no parameter or field of this file has the type {t}, and no pinned FreeBSD \
                     tree declares it"
                )
            }),
            Target::Param { function, param } => {
                let f = functions
                    .iter()
                    .find(|f| f["function"].as_str() == Some(function.as_str()));
                match f {
                    None => Some(format!("this file has no function {function}")),
                    Some(f) if f["params"].as_array().map_or(0, Vec::len) <= *param => {
                        Some(format!("{function} has no parameter {param}"))
                    }
                    Some(_) => None,
                }
            }
            Target::Returns { function } => {
                let named = functions
                    .iter()
                    .any(|f| f["function"].as_str() == Some(function.as_str()));
                (!named && libc_params(function).is_none()).then(|| {
                    format!(
                        "this file has no function {function}, and no pinned tree's page makes it \
                         libc's"
                    )
                })
            }
            Target::LibcParam { function, param } => match libc_params(function) {
                None => Some(format!(
                    "no pinned tree's page makes {function} libc's: a parameter of names/ is \
                     bound by its position"
                )),
                Some(params) if !params.iter().any(|p| p.as_deref() == Some(param)) => {
                    Some(format!("{function}'s page names no parameter {param}"))
                }
                Some(_) => None,
            },
            Target::Field { structure, offset } => {
                let s = structures
                    .iter()
                    .find(|s| s["structure"].as_str() == Some(structure.as_str()));
                match s {
                    None => Some(format!("this file has no structure {structure}")),
                    Some(s)
                        if !s["fields"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .any(|f| f["offset"].as_u64() == Some(*offset)) =>
                    {
                        Some(format!("{structure} has no field at offset {offset}"))
                    }
                    Some(_) => None,
                }
            }
        };
        if let Some(why) = missing {
            add(at.clone(), "binding-to-nothing", why);
        }
        if !targets.insert(target.clone()) {
            add(
                at,
                "bound-twice",
                format!("{} is bound twice: one set each", target.words()),
            );
        }
    }
}
