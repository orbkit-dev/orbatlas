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

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};

use atlas_format::measured::FunctionRecord;
use serde_json::{Map, Value};

use atlas_external::constants::{one_constant, Families};

/// The kinds of set: one value at a time, or values OR'd together.
pub const KINDS: &[&str] = &["enum", "flags"];
pub const SET_KEYS: &[&str] = &["set", "kind", "base", "from", "values", "sources", "note"];
/// The bases a set may record (decision-24): a fixed-width integer, the type the header's typedef
/// of the set names.
pub const BASES: &[&str] = &[
    "int8_t", "uint8_t", "int16_t", "uint16_t", "int32_t", "uint32_t", "int64_t", "uint64_t",
];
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
    /// An authored value, with the person's or model's sources as names/ writes them.
    Person { sources: Value },
}

impl Origin {
    /// Whether a model chose this value, by what it read or by a console's run, or took its name from
    /// a constant of the system's files.
    pub fn is_model(&self) -> bool {
        matches!(self, Self::Person { sources } if sources.as_array().is_some_and(|sources| {
            sources.iter().any(|s| {
                s["kind"] == "model-reading"
                    || s["kind"] == crate::names::MODEL_RUN
                    || crate::names::is_name_source(s) && s["model"].is_string()
            })
        }))
    }

    /// The header's line, or the sources with their person or model attribution.
    pub fn words(&self) -> String {
        self.words_over(None)
    }

    /// [`Origin::words`], with what the library's runs say of a number by one (atl-107.119).
    pub fn words_over(&self, hardware: Option<&Value>) -> String {
        match self {
            Origin::Freebsd {
                tree, header, line, ..
            } => format!("{tree} {header}:{line}"),
            Origin::Person { sources } => {
                let said: Vec<String> = sources
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|s| crate::run_numbers::describe(s, hardware))
                    .collect();
                let who = if self.is_model() {
                    "a model's"
                } else {
                    "a person's"
                };
                format!("{who}: {}", said.join("; "))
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
    /// The base names/ records for it (decision-24), where it records one: a set of a person's own
    /// always does, and none is read from its bindings.
    pub base: Option<String>,
}

impl Set {
    /// The name of `value`, where the set names it: the first of its header, where that gives the
    /// number a second name. A flags set names a value only where it is one
    /// of its members; an OR of several is decomp's to spell.
    pub fn name_of(&self, value: i64) -> Option<&str> {
        self.members
            .iter()
            .find(|m| m.value == value)
            .map(|m| m.name.as_str())
    }

    /// The members a flags `value` is made of. One wider than the base is in no value, though a
    /// negative one has its bits.
    pub fn parts(&self, value: i64) -> impl Iterator<Item = &Member> {
        let base = self.integer();
        self.members.iter().filter(move |m| {
            let in_value = m.value != 0 && m.value & value == m.value;
            in_value && base.is_none_or(|b| b.holds(m.value))
        })
    }

    /// The integer its base is, where it records one.
    pub fn integer(&self) -> Option<Integer> {
        self.base.as_deref().and_then(Integer::of)
    }

    /// Where the set's values come from: the FreeBSD family, a person's or a model's names.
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
            .filter(|m| matches!(m.origin, Origin::Person { .. }) && !m.origin.is_model())
            .count();
        if own > 0 {
            parts.push(format!("{own} value(s) a person named"));
        }
        let model = self.members.iter().filter(|m| m.origin.is_model()).count();
        if model > 0 {
            parts.push(format!("{model} value(s) a model named"));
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
                    // A #define has the header's own type: `0x80000000` is unsigned there, and
                    // -0x80000000 in a set of `int32_t`. One wider than the base stays as it is, and
                    // names nothing that the base holds.
                    let base = entry["base"].as_str().and_then(Integer::of);
                    for (n, v, line) in family {
                        members.push(Member {
                            value: base.and_then(|b| b.held(v)).unwrap_or(v),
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
                base: entry
                    .get("base")
                    .and_then(Value::as_str)
                    .map(str::to_string),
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

/// The set bound to the parameter at `param` in the list of `function`, whose type is `ty`: its own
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

/// The set bound to what `function` returns, whose type is `ty`: the return's own binding (ps4-abi
/// ABI-165), else its type's, as a parameter's (decision-24).
pub fn bound_to_returns<'b>(
    bindings: &'b [Binding],
    function: &str,
    ty: Option<&str>,
) -> Option<&'b Binding> {
    let own = bindings.iter().find(|b| {
        b.target
            == Target::Returns {
                function: function.to_string(),
            }
    });
    own.or_else(|| {
        let t = bare_type(ty?)?;
        bindings
            .iter()
            .find(|b| b.target == Target::Type(t.clone()))
    })
}

/// Every binding of `names` whose target reads, as [`bindings`] gives them, and each set's own
/// type after them (decision-24): a set is a type, so a parameter, a field or a return that
/// spells its name takes its names, as a binding to that type would give them. A set bound to its
/// own name by names/ already is not given it twice. What decomp and an argument's values read; a
/// list of what names/ binds reads [`bindings`].
pub fn with_own_types(names: &Map<String, Value>) -> Vec<Binding> {
    let mut out = bindings(names);
    for entry in items(names, "constants") {
        let Some(name) = entry["set"].as_str() else {
            continue;
        };
        let own = Target::Type(name.to_string());
        if !out.iter().any(|b| b.target == own) {
            out.push(Binding {
                set: name.to_string(),
                target: own,
                sources: Value::Null,
            });
        }
    }
    out
}

/// A place names/ spells a set's name as its type at (decision-24: a set is a type), so its
/// names apply there with no binding names/ holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Spelled {
    /// What `function` returns.
    Returns { function: String },
    /// Parameter `param` (from 0) of `function`.
    Param { function: String, param: usize },
    /// The field `field` of the structure `structure`.
    Field { structure: String, field: String },
}

/// Every place of `names` whose type is the set `set` itself ([`bare_type`]: `const` allowed, no
/// pointer, no array): what a function returns, a parameter's type, a field's; in the file's
/// order, a function's return before its parameters.
pub fn spelled(names: &Map<String, Value>, set: &str) -> Vec<Spelled> {
    let spells = |ty: &Value| ty.as_str().and_then(bare_type).as_deref() == Some(set);
    let mut out = Vec::new();
    for f in items(names, "functions") {
        let Some(function) = f["function"].as_str() else {
            continue;
        };
        if spells(&f["returns"]) {
            out.push(Spelled::Returns {
                function: function.to_string(),
            });
        }
        for (param, p) in f["params"].as_array().into_iter().flatten().enumerate() {
            if spells(&p["type"]) {
                out.push(Spelled::Param {
                    function: function.to_string(),
                    param,
                });
            }
        }
    }
    for s in items(names, "structures") {
        let Some(structure) = s["structure"].as_str() else {
            continue;
        };
        for field in s["fields"].as_array().into_iter().flatten() {
            if spells(&field["type"]) {
                out.push(Spelled::Field {
                    structure: structure.to_string(),
                    field: field["name"].as_str().unwrap_or_default().to_string(),
                });
            }
        }
    }
    out
}

/// `ty`, a type as names/ spells one, with every identifier of it that is `from` spelled `to`:
/// `const A *` as `const B *`; `ty` as it is where it names no `from` (`AB` is not `A`).
pub fn respell(ty: &str, from: &str, to: &str) -> String {
    respell_many(ty, &[(from, to)])
}

/// Simultaneous identifier substitutions: a variant can exchange spellings with another type
/// without one replacement becoming input to the next.
pub fn respell_many(ty: &str, names: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(ty.len());
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        out.push_str(
            names
                .iter()
                .find(|(from, _)| word == from)
                .map_or(word.as_str(), |(_, to)| *to),
        );
        word.clear();
    };
    for c in ty.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            word.push(c);
        } else {
            flush(&mut word, &mut out);
            out.push(c);
        }
    }
    flush(&mut word, &mut out);
    out
}

/// Type references in either choices format. Evidence and image identities are never C types.
pub fn respell_references(value: &mut Value, names: &[(&str, &str)]) {
    match value {
        Value::Array(values) => {
            for value in values {
                respell_references(value, names);
            }
        }
        Value::Object(object) => {
            for (key, value) in object {
                if ["sources", "image"].contains(&key.as_str()) {
                    continue;
                }
                if ["type", "returns"].contains(&key.as_str()) {
                    if let Some(ty) = value.as_str() {
                        *value = Value::String(respell_many(ty, names));
                    }
                } else {
                    respell_references(value, names);
                }
            }
        }
        _ => {}
    }
}

/// `names` with the set `from` named `to` (decision-24: a set is a type, and a type renamed is
/// renamed wherever it is spelled): its entry, every binding of it, a binding to its type, and
/// every type names/ spells it in (what a function returns, a parameter's, a field's, a pointer
/// to it included, [`respell`]). The sources stay as they are: what they back (a value, a binding,
/// that a return is of the set) is the same after. Whether `to` may be a set's name is [`check`]'s
/// to say. Whether anything was renamed: `false` where `names` has no set `from`.
pub fn rename(names: &mut Map<String, Value>, from: &str, to: &str) -> bool {
    let has = items(names, "constants")
        .iter()
        .any(|e| e["set"].as_str() == Some(from));
    if !has {
        return false;
    }
    let list = |names: &mut Map<String, Value>, key: &str| -> Vec<Value> {
        names
            .get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let mut constants = list(names, "constants");
    for e in &mut constants {
        if e["set"].as_str() == Some(from) {
            e["set"] = Value::String(to.to_string());
        }
    }
    names.insert("constants".into(), Value::Array(constants));
    if names.contains_key("bindings") {
        let mut bindings = list(names, "bindings");
        for b in &mut bindings {
            let Some(o) = b.as_object_mut() else { continue };
            for key in ["set", "type"] {
                if o.get(key).and_then(Value::as_str) == Some(from) {
                    o.insert(key.into(), Value::String(to.to_string()));
                }
            }
        }
        names.insert("bindings".into(), Value::Array(bindings));
    }
    let respelled = |v: &mut Value| {
        if let Some(t) = v.as_str() {
            let r = respell(t, from, to);
            if r != t {
                *v = Value::String(r);
            }
        }
    };
    if names.contains_key("functions") {
        let mut functions = list(names, "functions");
        for f in &mut functions {
            if let Some(r) = f.get_mut("returns") {
                respelled(r);
            }
            for p in f
                .get_mut("params")
                .and_then(Value::as_array_mut)
                .into_iter()
                .flatten()
            {
                if let Some(t) = p.get_mut("type") {
                    respelled(t);
                }
            }
        }
        names.insert("functions".into(), Value::Array(functions));
    }
    if names.contains_key("structures") {
        let mut structures = list(names, "structures");
        for s in &mut structures {
            for field in s
                .get_mut("fields")
                .and_then(Value::as_array_mut)
                .into_iter()
                .flatten()
            {
                if let Some(t) = field.get_mut("type") {
                    respelled(t);
                }
            }
        }
        names.insert("structures".into(), Value::Array(structures));
    }
    true
}

// --- the set as a type (decision-24) ------------------------------------------------------------

/// The code check refuses a set by that records no base and whose name no pinned FreeBSD header
/// declares (a set of a person's own always records its base, owner 2026-10-14).
pub const NO_BASE: &str = "set-without-base";
/// The code check refuses a binding by whose measured width is not the set's base.
pub const NOT_THE_BASE: &str = "binding-not-the-base";
/// The code check refuses a set by whose name is a type already: a standard spelling, or a
/// structure of the file.
pub const NAME_TAKEN: &str = "set-name-taken";

/// The bits of a base of [`BASES`].
pub fn base_bits(base: &str) -> Option<u64> {
    BASES
        .contains(&base)
        .then(|| atlas_shared::types::type_size(base, &BTreeMap::new()))
        .flatten()
        .map(|b| b * 8)
}

/// A place a binding of a set reaches and the width the measurement gives it there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    /// Where in names/ the binding is held: `bindings[2]`.
    pub at: String,
    /// The place, in words: `sceFoo argument 0`, `what sceFoo returns`.
    pub words: String,
    pub bits: u64,
    /// Whether the place is a return.
    pub returns: bool,
    /// Whether a reading of the code gives the width, over a narrower measured write of rax
    /// ([`crate::names::return_by_reading`], atl-107.81).
    pub read: bool,
}

/// Every place a binding names/ holds of the set `set` reaches that `measured` gives a width (a
/// parameter's, a return's, a type's): a parameter (the width its integer register is used at) and
/// a return (the width it is established at, or a reading of the code gives over a mere write). A
/// place spelling the set's own name is held by its type's own rules, the type sized by the base; a
/// field is the structure's to hold; a libc function's parameter is measured by no record of this
/// file.
pub fn sites(names: &Map<String, Value>, measured: Option<&Value>, set: &str) -> Vec<Site> {
    let Some(measured) = measured.filter(|m| m["functions"].is_object()) else {
        return Vec::new();
    };
    let functions = items(names, "functions");
    // The positions a list's parameters are passed at: every set an integer, whatever its base.
    let mut positions = atlas_shared::types::Sizes {
        structures: crate::names::structures_by_size(names, measured),
        integers: BTreeMap::new(),
    };
    for entry in items(names, "constants") {
        if let Some(n) = entry["set"].as_str() {
            positions.integers.insert(n.to_string(), 8);
        }
    }
    let record = |f: &str| {
        crate::names::is_c_identifier(f)
            .then(|| measured["functions"].get(atlas_shared::nid(f)))
            .flatten()
            .filter(|r| r.is_object())
    };
    let param_bits = |f: &Value, k: usize, r: &Value| -> Option<u64> {
        let register = match f["params"].as_array() {
            Some(list) => crate::names::integer_positions(list, &positions)
                .get(k)
                .copied()
                .flatten()?,
            None => k as u64,
        };
        let record = r.function();
        let w = record
            .widths
            .iter()
            .flatten()
            .find(|w| w.position == register);
        w.map(|w| w.bits)
    };
    let sizes = crate::names::structure_sizes(names, measured);
    // The width a return is held to, and whether a reading gives it ([`Site::read`]).
    let return_bits = |f: Option<&Value>, r: &Value| -> Option<(u64, bool)> {
        use crate::names::{MeasuredReturn, ReadReturn};
        let read = f.and_then(|f| crate::names::return_by_reading(f, r, &sizes));
        if let Some(ReadReturn::Wider { bits, .. }) = read.map(|r| r.claim) {
            return Some((bits, true));
        }
        match crate::measured::measured_return(r) {
            Some((MeasuredReturn::Bits(b), _)) => Some((b, false)),
            _ => None,
        }
    };
    let entry_of = |name: &str| {
        functions
            .iter()
            .find(|f| f["function"].as_str() == Some(name))
    };
    // A binding to a type reaches every parameter and every return spelling it.
    let typed = |t: &str, at: &str, out: &mut Vec<Site>| {
        for f in functions {
            let Some(name) = f["function"].as_str() else {
                continue;
            };
            let spells = |ty: &Value| ty.as_str().and_then(bare_type).as_deref() == Some(t);
            let returns = spells(&f["returns"]);
            let params: Vec<usize> = f["params"]
                .as_array()
                .into_iter()
                .flatten()
                .enumerate()
                .filter(|(_, p)| spells(&p["type"]))
                .map(|(k, _)| k)
                .collect();
            if !returns && params.is_empty() {
                continue;
            }
            let Some(r) = record(name) else {
                continue;
            };
            for k in params {
                if let Some(bits) = param_bits(f, k, r) {
                    out.push(Site {
                        at: at.to_string(),
                        words: format!("{name} argument {k}"),
                        bits,
                        returns: false,
                        read: false,
                    });
                }
            }
            if let Some((bits, read)) = returns.then(|| return_bits(Some(f), r)).flatten() {
                out.push(Site {
                    at: at.to_string(),
                    words: format!("what {name} returns"),
                    bits,
                    returns: true,
                    read,
                });
            }
        }
    };
    let mut out = Vec::new();
    for (j, b) in items(names, "bindings").iter().enumerate() {
        let Some(o) = b.as_object().filter(|o| o["set"].as_str() == Some(set)) else {
            continue;
        };
        let at = format!("bindings[{j}]");
        match target_of(o) {
            Ok(Target::Param { function, param }) => {
                let bits = entry_of(&function)
                    .zip(record(&function))
                    .and_then(|(f, r)| param_bits(f, param, r));
                if let Some(bits) = bits {
                    out.push(Site {
                        at,
                        words: format!("{function} argument {param}"),
                        bits,
                        returns: false,
                        read: false,
                    });
                }
            }
            Ok(Target::Returns { function }) => {
                let held = record(&function).and_then(|r| return_bits(entry_of(&function), r));
                if let Some((bits, read)) = held {
                    out.push(Site {
                        at,
                        words: format!("what {function} returns"),
                        bits,
                        returns: true,
                        read,
                    });
                }
            }
            Ok(Target::Type(t)) => typed(&t, &at, &mut out),
            _ => {}
        }
    }
    out
}

/// The base names/ records for the set `entry` (decision-24), where it records one of [`BASES`].
/// A set of a person's own always records its base (owner, 2026-10-14): none is read from the
/// places it is bound to, which are held to it ([`check`], `binding-not-the-base`).
pub fn base_of(entry: &Map<String, Value>) -> Option<&str> {
    entry
        .get("base")
        .and_then(Value::as_str)
        .filter(|b| BASES.contains(b))
}

/// Every set of `names` that records a base ([`base_of`]), by its name.
pub fn bases(names: &Map<String, Value>) -> BTreeMap<String, String> {
    items(names, "constants")
        .iter()
        .filter_map(|e| {
            let o = e.as_object()?;
            Some((o.get("set")?.as_str()?.to_string(), base_of(o)?.to_string()))
        })
        .collect()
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

/// The base of `bits` for a set that stands for the type `ty`: of its sign, signed where `ty` is no
/// integer known here.
pub fn base_like(bits: u64, ty: Option<&str>) -> Option<String> {
    let unsigned = ty.and_then(Integer::of).is_some_and(|i| !i.signed);
    let base = format!("{}int{bits}_t", if unsigned { "u" } else { "" });
    BASES.contains(&base.as_str()).then_some(base)
}

/// The integer a type of C reads a register as: its low `bits`, with a sign or without one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Integer {
    pub bits: u32,
    pub signed: bool,
}

impl Integer {
    /// The integer `spelling` is, a base of [`BASES`] or another standard type; `None` for any
    /// other type (a FreeBSD typedef's sign is not known here).
    pub fn of(spelling: &str) -> Option<Integer> {
        let t = bare_type(spelling)?;
        let signed = match t.as_str() {
            "void" | "float" | "double" => return None,
            "bool" | "char16_t" | "size_t" | "uintptr_t" => false,
            t => !t.starts_with('u'),
        };
        let bytes = atlas_shared::types::type_size(&t, &BTreeMap::new())?;
        Some(Integer {
            bits: bytes as u32 * 8,
            signed,
        })
    }

    /// The least and the greatest number it holds.
    pub fn range(self) -> (i128, i128) {
        if self.signed {
            let top = 1i128 << (self.bits - 1);
            (-top, top - 1)
        } else {
            (0, (1i128 << self.bits) - 1)
        }
    }

    /// `value` as this integer holds it: itself, or, written as the bit pattern of a number of the
    /// other sign (`0xffffffff` of an `int32_t`), that number. `None` where it holds neither.
    pub fn held(self, value: i64) -> Option<i64> {
        if self.bits >= 64 || self.holds(value) {
            return Some(value);
        }
        let other = Integer {
            signed: !self.signed,
            ..self
        };
        other.holds(value).then(|| self.read(value as u64))?
    }

    fn holds(self, value: i64) -> bool {
        let (least, greatest) = self.range();
        (least..=greatest).contains(&i128::from(value))
    }

    /// What `register` is as this integer. `None` for an unsigned one above `i64::MAX`, which
    /// names/ records no value for.
    pub fn read(self, register: u64) -> Option<i64> {
        let shift = 64 - self.bits;
        let high = register << shift;
        if self.signed {
            Some(high as i64 >> shift)
        } else {
            i64::try_from(high >> shift).ok()
        }
    }
}

/// A constant callers pass an argument, as `call_constants` records it: the register's 64 bits at
/// the call, which no type reads yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Passed {
    pub register: u64,
    /// Whether every site loads it with a 32-bit instruction, which clears the upper half.
    pub narrow: bool,
    /// How many sites pass it.
    pub sites: usize,
}

/// The constants measured at the call sites of argument `position` (`call_constants`, ps4-abi
/// ABI-160). What number each is, the type says: [`read`].
pub fn passed(record: &impl FunctionRecord, position: usize) -> Vec<Passed> {
    let mut out = Vec::new();
    let record = record.function();
    let arguments = record.call_constants.iter().flat_map(|c| &c.arguments);
    for a in arguments.filter(|a| a.position == position as u64) {
        for v in &a.values {
            let Some(register) = v
                .value
                .strip_prefix("0x")
                .and_then(|h| u64::from_str_radix(h, 16).ok())
            else {
                continue;
            };
            out.push(Passed {
                register,
                narrow: v.sites.iter().all(|s| s.bits == Some(32)),
                sites: v.sites.len(),
            });
        }
    }
    out
}

/// The numbers a set without a base may name `register` by, in the order they are tried: its 64
/// bits, and where it fits in 32, those with their sign.
pub fn readings(register: u64) -> Vec<i64> {
    let mut out = vec![register as i64];
    if let Ok(narrow) = u32::try_from(register) {
        let signed = i64::from(narrow as i32);
        if signed != register as i64 {
            out.push(signed);
        }
    }
    out
}

/// The number `p` is: as the base of `set` reads it, `None` where that is a number no set records. A
/// set without a base names it by any of its [`readings`], as the C does. Otherwise `integer` reads
/// it; where none is known, a 32-bit load is read with its sign, so `mov $-1, %edi` is -1.
fn number(p: &Passed, set: Option<&Set>, integer: Option<Integer>) -> Option<i64> {
    if let Some(base) = set.and_then(Set::integer) {
        return base.read(p.register);
    }
    let mut readings = readings(p.register).into_iter();
    if let Some(v) = readings.find(|v| set.is_some_and(|s| names_value(s, *v))) {
        return Some(v);
    }
    match integer {
        Some(integer) => integer.read(p.register),
        None if p.narrow => Some(i64::from(p.register as u32 as i32)),
        None => Some(p.register as i64),
    }
}

/// What callers pass, each a number with how many sites pass it, one number once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Numbers {
    pub values: Vec<(i64, usize)>,
    /// Those above what names/ can record a value for (`i64::MAX`).
    pub beyond: Vec<(u64, usize)>,
}

/// `passed` in the width and the sign of what reads it, the one rule for every view of a passed
/// value: the base of the set bound to the argument, else `integer`, what its parameter's type is
/// or what a set made for it is proposed as.
pub fn read(passed: &[Passed], set: Option<&Set>, integer: Option<Integer>) -> Numbers {
    let mut out = Numbers::default();
    for p in passed {
        match number(p, set, integer) {
            Some(v) => match out.values.iter_mut().find(|(x, _)| *x == v) {
                Some((_, sites)) => *sites += p.sites,
                None => out.values.push((v, p.sites)),
            },
            None => out.beyond.push((p.register, p.sites)),
        }
    }
    out
}

/// How many of the values callers pass `set` names, each read as [`read`] reads it for that set.
pub fn covers(set: &Set, passed: &[Passed], integer: Option<Integer>) -> usize {
    let numbers = read(passed, Some(set), integer);
    numbers.values.len() - gaps(set, &numbers.values).len()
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
    let covered = set.parts(value).fold(0i64, |acc, m| acc | m.value);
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
    /// What callers pass that no set can record ([`Numbers::beyond`]).
    pub beyond: Vec<(u64, usize)>,
    /// Why the set's FreeBSD family could not be read, where it could not.
    pub unread: Option<String>,
}

/// The values of the parameter at `param` in the list of `function` (named as names/ names it),
/// whose type is `ty` and which is integer argument `position`: the set bound to it, if any, with
/// what `record`'s callers pass and what the set does not name.
pub fn argument_values(
    names: &Map<String, Value>,
    families: &dyn Families,
    function: &str,
    param: usize,
    position: usize,
    ty: Option<&str>,
    record: &impl FunctionRecord,
) -> Option<ArgValues> {
    let all = with_own_types(names);
    let binding = bound_to_param(&all, function, param, ty)?.clone();
    let (set, unread) = sets(names, families)
        .into_iter()
        .find(|(s, _)| s.name == binding.set)?;
    let integer = ty.and_then(Integer::of);
    let numbers = read(&passed(record, position), Some(&set), integer);
    let gaps = gaps(&set, &numbers.values);
    Some(ArgValues {
        set,
        binding,
        passed: numbers.values,
        gaps,
        beyond: numbers.beyond,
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
/// (decision-19: the header that writes it as a `#define` may include FreeBSD's). decision-24: a
/// base that is no fixed-width integer, a set with no base whose name no pinned FreeBSD header
/// declares, a binding measured at another width than the base, and a set named
/// as a type the file has already.
pub fn check(
    names: &Map<String, Value>,
    measured: Option<&Value>,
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
        check_base(names, measured, o, &at, declares_type, &mut add);
        let mut members: Vec<(i64, String, String)> = Vec::new();
        // The family's header, how many of `members` are its, and their second names.
        let mut taken = ("", 0, BTreeMap::new());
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
                        Ok((_, _, family)) => {
                            let second = families.second_names(tree, header, prefix);
                            taken = (header, family.len(), second);
                            members.extend(
                                family
                                    .into_iter()
                                    .map(|(n, v, _)| (v, n, format!("{at}.from"))),
                            );
                        }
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
            let named = crate::names::name_source_faults(vo);
            for (code, why) in sourced(vo, &["value", "name"]).into_iter().chain(named) {
                add(format!("{vat}.sources"), code, why);
            }
            members.push((value, n.to_string(), vat));
        }
        if o.get("from").is_none() && members.is_empty() {
            add(at.clone(), "bad-set", EMPTY_SET.into());
        }
        let mut by_value: BTreeMap<i64, &str> = BTreeMap::new();
        let mut by_name: BTreeMap<&str, i64> = BTreeMap::new();
        let (header, family, second) = taken;
        for (j, (value, n, vat)) in members.iter().enumerate() {
            let other = match by_value.entry(*value) {
                Entry::Vacant(first) => {
                    first.insert(n);
                    None
                }
                Entry::Occupied(first) => Some(*first.get()),
            };
            // A second name that the family's header gives a value of it is the same constant.
            let own = j >= family;
            if let Some(other) = other.filter(|o| own || !one_constant(&second, o, n)) {
                let mut why = format!("{value} is named {other} and {n}");
                if !own {
                    why.push_str(&format!(
                        ", and {header} does not say that they are one constant: the prefix may \
                         hold two families. If a longer prefix has every value of the one you need \
                         and none of the other, take it. If not, make a set of your own values, \
                         with names that are not FreeBSD's"
                    ));
                }
                add(vat.clone(), "value-twice", why);
            }
            if by_name.insert(n, *value).is_some() {
                add(vat.clone(), "name-twice", format!("{n} names two values"));
            }
        }
    }
    check_bindings(names, &seen_sets, declares_type, libc_params, &mut add);
    out
}

/// A set as a type (decision-24): its name no type the file has already, its base a fixed-width
/// integer it records where the header writes its typedef, and every place a binding of it
/// reaches measured at the base's width.
fn check_base(
    names: &Map<String, Value>,
    measured: Option<&Value>,
    o: &Map<String, Value>,
    at: &str,
    declares_type: &dyn Fn(&str) -> bool,
    add: &mut dyn FnMut(String, &'static str, String),
) {
    let name = o.get("set").and_then(Value::as_str).unwrap_or("");
    let standard = atlas_shared::types::SIZES.iter().any(|(n, _)| *n == name);
    let structure = items(names, "structures")
        .iter()
        .any(|s| s["structure"].as_str() == Some(name));
    if standard || structure {
        add(
            format!("{at}.set"),
            NAME_TAKEN,
            format!(
                "{name} is {} already: a set is a type of its name (decision-24), and the header \
                 cannot declare one name twice",
                if standard {
                    "a standard type"
                } else {
                    "a structure of this file"
                }
            ),
        );
    }
    match o.get("base") {
        None => {}
        Some(Value::String(b)) if BASES.contains(&b.as_str()) => {}
        Some(_) => {
            add(
                format!("{at}.base"),
                "bad-set",
                format!(
                    "a base is a fixed-width integer, one of {}",
                    BASES.join(", ")
                ),
            );
            return;
        }
    }
    let Some(base) = base_of(o) else {
        // A set of a person's own always records its base (owner, 2026-10-14); a name a pinned
        // FreeBSD header declares is that header's type, with no base of ours.
        if !crate::names::is_c_identifier(name) || !declares_type(name) {
            add(
                format!("{at}.base"),
                NO_BASE,
                format!(
                    "{} records no base: a set of one's own records its base, one of {} \
                     (decision-24), which the header's typedef of it names",
                    name.escape_debug(),
                    BASES.join(", ")
                ),
            );
        }
        return;
    };
    let Some(bits) = base_bits(base) else {
        return;
    };
    for s in sites(names, measured, name) {
        // A return's width is established; a parameter's is the width it is used at, which its
        // type may not be narrower than, as any parameter's type.
        let differs = if s.returns {
            s.bits != bits
        } else {
            bits < s.bits
        };
        if differs {
            add(
                s.at.clone(),
                NOT_THE_BASE,
                format!(
                    "{} is {} at {} bits and the set {name}'s base {base} is {bits}: a set \
                     bound to a place is held to its width (decision-24)",
                    s.words,
                    if s.read {
                        "read in the code"
                    } else {
                        "measured"
                    },
                    s.bits
                ),
            );
        }
    }
}

/// Whether `source` shows the number of a value of a set: native code that was read, or a console's
/// run whose record has the number beside what a person did or saw (atl-107.119).
fn reads_the_number(source: &Value) -> bool {
    let parts = source["for"].as_array();
    matches!(
        source["kind"].as_str(),
        Some("reading" | "model-reading" | crate::names::MODEL_RUN)
    ) && parts.is_some_and(|parts| parts.iter().any(|p| p == "value"))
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
    let named = list.iter().filter(|s| crate::names::is_name_source(s));
    let of_value = parts.contains(&"value");
    match named.count() {
        0 => {}
        _ if !of_value => out.push((
            "bad-source",
            format!(
                "a {} source backs the name of a value alone, not {}",
                crate::names::SONY_CONSTANT,
                parts.join(" and ")
            ),
        )),
        _ if !list.iter().any(reads_the_number) => out.push((
            "missing-source",
            "the number has no source of its own: a constant in a file of the system gives a name, \
             and the number is what native code shows, by a reading or a model-reading for the \
             value, or what a console's run shows, by a model-run"
                .to_string(),
        )),
        _ => {}
    }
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
        let mut faults = crate::names::Faults::default();
        if let Some(source) = s.as_object() {
            let kind = crate::names::check_source_fields(&mut faults, "", source);
            // atl-107.119: a run shows a number, which `run_numbers` holds it to, and no name.
            if kind == Some(crate::names::MODEL_RUN) && s["for"] != serde_json::json!(["value"]) {
                faults.add(
                    "",
                    "bad-source",
                    "a run shows a model the number of a value of a set, for: [value], and \
                     neither its name nor what the set is bound to",
                );
            }
        } else {
            faults.add("", "bad-source", "a source is a JSON object");
        }
        out.extend(faults.0.into_iter().map(|f| (f.code, f.message)));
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
        // decision-24: a binding to a type reaches what a function returns, and a set is a type.
        .chain(
            functions
                .iter()
                .filter_map(|f| bare_type(f["returns"].as_str()?)),
        )
        .chain(sets.iter().cloned())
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
            Target::Type(t) if crate::names::spelling_fault(t).is_some() => {
                crate::names::spelling_fault(t).map(|why| format!("{t:?}: {why}"))
            }
            Target::Type(t) => (!spelled.contains(t) && !declares_type(t)).then(|| {
                format!(
                    "no parameter, field or return of this file has the type {t}, no set is named \
                     so, and no pinned FreeBSD tree declares it"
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

#[cfg(test)]
mod respelling_tests {
    use super::*;

    #[test]
    fn simultaneous_type_respelling_does_not_cascade_with_sequential_control() {
        let ty = "void (*)(Alpha *, Beta *, AlphaExtra *)";
        let simultaneous = respell_many(ty, &[("Alpha", "Beta"), ("Beta", "Alpha")]);
        assert_eq!(simultaneous, "void (*)(Beta *, Alpha *, AlphaExtra *)");
        let sequential = respell(&respell(ty, "Alpha", "Beta"), "Beta", "Alpha");
        assert_ne!(simultaneous, sequential);
    }
}
