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
    /// The base names/ records for it (decision-24), where it records one: [`base_of`] reads one
    /// where it does not.
    pub base: Option<String>,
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

// --- the set as a type (decision-24) ------------------------------------------------------------

/// The code check refuses a set by that records no base, where none can be read from its
/// bindings and the header would write its typedef.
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

/// A set's base: the one names/ records, or the one its bindings' measured width reads, or why
/// there is none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Base {
    /// Recorded in names/: `base`.
    Given(String),
    /// Not recorded, and every binding measured at one width: that width, signed for an enum or
    /// a set naming a negative value, unsigned for flags; each binding it is read from, in words.
    Read { base: String, from: Vec<String> },
    /// Not recorded, and no binding measured, or the measured widths disagree: why, in words.
    Unread(String),
}

impl Base {
    /// The base's spelling, where there is one.
    pub fn spelling(&self) -> Option<&str> {
        match self {
            Base::Given(b) | Base::Read { base: b, .. } => Some(b),
            Base::Unread(_) => None,
        }
    }
}

/// A place a set is bound to and the width the measurement gives it there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    /// Where in names/ the place is held: `bindings[2]`, or for a spelling of the set's own type,
    /// `functions.sceFoo.params[0].type` or `functions.sceFoo.returns`.
    pub at: String,
    /// The place, in words: `sceFoo argument 0`, `what sceFoo returns`.
    pub words: String,
    pub bits: u64,
    /// Whether the place spells the set's own name rather than being a binding names/ holds.
    pub spelled: bool,
    /// Whether the place is a return.
    pub returns: bool,
}

/// Every place the set `set` of `names` is bound to that `measured` gives a width: a parameter
/// (the width its integer register is used at) and a return (the width it is established at),
/// by a binding names/ holds (a parameter's, a return's, a type's) or by spelling the set's own
/// name. A field is the structure's to hold, its type sized by the base; a libc function's
/// parameter is measured by no record of this file.
pub fn sites(names: &Map<String, Value>, measured: Option<&Value>, set: &str) -> Vec<Site> {
    let Some(measured) = measured.filter(|m| m["functions"].is_object()) else {
        return Vec::new();
    };
    let structures = crate::names::structures_by_size(names, measured);
    sites_over(names, measured, set, &structures)
}

/// [`sites`], the file's structures sized already.
fn sites_over(
    names: &Map<String, Value>,
    measured: &Value,
    set: &str,
    structures: &BTreeMap<String, u64>,
) -> Vec<Site> {
    let functions = items(names, "functions");
    // The positions a list's parameters are passed at: every set an integer, whatever its base.
    let mut positions = atlas_shared::types::Sizes {
        structures: structures.clone(),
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
    let return_bits = |r: &Value| match crate::measured::measured_return(r) {
        Some((crate::names::MeasuredReturn::Bits(b), _)) => Some(b),
        _ => None,
    };
    let entry_of = |name: &str| {
        functions
            .iter()
            .find(|f| f["function"].as_str() == Some(name))
    };
    let typed = |t: &str, at: Option<&str>, out: &mut Vec<Site>| {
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
                        at: at.map_or_else(
                            || format!("functions.{name}.params[{k}].type"),
                            str::to_string,
                        ),
                        words: format!("{name} argument {k}"),
                        bits,
                        spelled: at.is_none(),
                        returns: false,
                    });
                }
            }
            if let Some(bits) = returns.then(|| return_bits(r)).flatten() {
                out.push(Site {
                    at: at.map_or_else(|| format!("functions.{name}.returns"), str::to_string),
                    words: format!("what {name} returns"),
                    bits,
                    spelled: at.is_none(),
                    returns: true,
                });
            }
        }
    };
    let mut out = Vec::new();
    let mut own_bound = false;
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
                        spelled: false,
                        returns: false,
                    });
                }
            }
            Ok(Target::Returns { function }) => {
                if let Some(bits) = record(&function).and_then(return_bits) {
                    out.push(Site {
                        at,
                        words: format!("what {function} returns"),
                        bits,
                        spelled: false,
                        returns: true,
                    });
                }
            }
            Ok(Target::Type(t)) => {
                own_bound |= t == set;
                typed(&t, Some(&at), &mut out);
            }
            _ => {}
        }
    }
    if !own_bound {
        typed(set, None, &mut out);
    }
    out
}

/// The base of the set `entry` of `names`: the one names/ records, else the width every place it
/// is bound to measures, where they agree (decision-24).
pub fn base_of(
    names: &Map<String, Value>,
    measured: Option<&Value>,
    entry: &Map<String, Value>,
) -> Base {
    base_over(names, measured, entry, &mut None)
}

/// [`base_of`], the file's structures sized once for every set (`structures`, filled the first
/// time a set's places are read).
fn base_over(
    names: &Map<String, Value>,
    measured: Option<&Value>,
    entry: &Map<String, Value>,
    structures: &mut Option<BTreeMap<String, u64>>,
) -> Base {
    if let Some(b) = entry.get("base").and_then(Value::as_str) {
        return Base::Given(b.to_string());
    }
    let set = entry.get("set").and_then(Value::as_str).unwrap_or("");
    let sites = match measured.filter(|m| m["functions"].is_object()) {
        Some(m) => {
            let sized =
                structures.get_or_insert_with(|| crate::names::structures_by_size(names, m));
            sites_over(names, m, set, sized)
        }
        None => Vec::new(),
    };
    let widths: BTreeSet<u64> = sites.iter().map(|s| s.bits).collect();
    match widths.iter().copied().collect::<Vec<_>>().as_slice() {
        [] => Base::Unread("no place it is bound to is measured".into()),
        [bits @ (8 | 16 | 32 | 64)] => {
            let negative = entry
                .get("values")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .any(|v| v["value"].as_i64().is_some_and(|v| v < 0));
            let signed = entry.get("kind").and_then(Value::as_str) != Some("flags") || negative;
            Base::Read {
                base: format!("{}int{bits}_t", if signed { "" } else { "u" }),
                from: sites.iter().map(|s| s.words.clone()).collect(),
            }
        }
        _ => Base::Unread(format!(
            "the places it is bound to are measured at different widths: {}",
            sites
                .iter()
                .map(|s| format!("{} {} bits", s.words, s.bits))
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

/// Every set of `names` by its name, with its base ([`base_of`]).
pub fn bases(names: &Map<String, Value>, measured: Option<&Value>) -> BTreeMap<String, Base> {
    bases_over(names, measured, None)
}

/// [`bases`], the file's structures sized already where `structures` gives them.
pub(crate) fn bases_over(
    names: &Map<String, Value>,
    measured: Option<&Value>,
    mut structures: Option<BTreeMap<String, u64>>,
) -> BTreeMap<String, Base> {
    items(names, "constants")
        .iter()
        .filter_map(|e| {
            let o = e.as_object()?;
            let name = o.get("set")?.as_str()?;
            Some((
                name.to_string(),
                base_over(names, measured, o, &mut structures),
            ))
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
    let all = with_own_types(names);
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
/// (decision-19: the header that writes it as a `#define` may include FreeBSD's). decision-24: a
/// base that is no fixed-width integer, a set with no base where none can be read from what
/// `measured` measures of its bindings and the header would write its typedef (no pinned FreeBSD
/// header declares its name), a binding measured at another width than the base, and a set named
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

/// A set as a type (decision-24): its name no type the file has already, its base a fixed-width
/// integer, recorded or read from its bindings where the header writes its typedef, and every
/// place it is bound to measured at the base's width.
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
    match base_of(names, measured, o) {
        Base::Given(base) => {
            let Some(bits) = base_bits(&base) else {
                return;
            };
            // A place spelling the set's name is held by its type's own rules, the type sized by
            // the base (`returns-not-the-measured-width`, `type-narrower-than-the-measured-width`).
            for s in sites(names, measured, name).iter().filter(|s| !s.spelled) {
                // A return's width is established; a parameter's is the width it is used at, which
                // its type may not be narrower than, as any parameter's type.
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
                            "{} is measured at {} bits and the set {name}'s base {base} is {bits}: \
                             a set bound to a place is held to its width (decision-24)",
                            s.words, s.bits
                        ),
                    );
                }
            }
        }
        Base::Read { .. } => {}
        Base::Unread(_) if declares_type(name) => {}
        Base::Unread(why) => add(
            at.to_string(),
            NO_BASE,
            format!(
                "{name} records no base, and {why}: give it its base, one of {} (decision-24), \
                 which the header's typedef of it names",
                BASES.join(", ")
            ),
        ),
    }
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
