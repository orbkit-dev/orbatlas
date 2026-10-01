// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `names/<lib>.yaml`: read it, and refuse it when it contradicts a measurement. ABI-3, ported in
//! ABI-14. `docs/names-schema.md` is the specification, including the table of every refusal.
//!
//! A names file may **add names**; it may not change a fact. ⚠ A function's name is verified
//! against the binary, not against a list: the NID Sony's image exports is SHA-1 of the name with a
//! fixed suffix, so a name that hashes to a measured NID is the image's own. A misspelling cannot
//! pass.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use atlas_format::measured::{
    self as model, Access, Bounds, Function, FunctionRecord, Structure, StructureRecord,
};
use serde_json::{Map, Value};

use crate::entries::ChosenArity;

pub const SCHEMA: &str = "ps4-abi-names/1";

const TOP_KEYS: &[&str] = &[
    "schema",
    "library",
    "note",
    "functions",
    "structures",
    "labels",
    "constants",
    "bindings",
];
const FUNCTION_KEYS: &[&str] = &[
    "function",
    "when",
    "from",
    "returns",
    "params",
    "arity",
    "note",
    "unmeasured",
    "unsure",
    "variadic",
    "sources",
    "doc",
    "ready",
    "returns_doc",
    "errors",
    "see_also",
    "freebsd_page",
    "carry",
];
/// An error a function returns, as a person lists it for its manual page (decision-33).
const ERROR_KEYS: &[&str] = &["code", "text"];
/// One section carried from FreeBSD's page, and the paragraphs of it chosen (decision-40).
const CARRY_KEYS: &[&str] = &["section", "paragraphs"];
/// A person's exact integer arity, within the measured bounds, with its source (decision-39).
const ARITY_KEYS: &[&str] = &["value", "sources"];
/// The kinds of source a chosen arity may cite (decision-39): a FreeBSD page or `syscalls.master`
/// line, a console run, or a reading of the code at an address. Never a measurement: a measurement
/// that fixed the number would make it exact, and one that does not is what the choice is about.
pub const ARITY_KINDS: &[&str] = &["freebsd", "console-run", "reading"];
/// The most integer arguments the registers carry: what a chosen arity counts (decision-39), and the
/// last value offered where a bound is missing.
pub const MAX_INTEGER_ARITY: u64 = 6;
const PARAM_KEYS: &[&str] = &["name", "type", "note", "unsure", "sources", "doc"];
const STRUCTURE_KEYS: &[&str] = &[
    "structure",
    "when",
    "from",
    "measured",
    "fields",
    "note",
    "opaque",
    "unmeasured",
    "unsure",
    "sources",
    "ready",
];
const FIELD_KEYS: &[&str] = &["offset", "name", "type", "note", "unsure", "sources"];

// The widths of the spellings: atlas_shared::types (decision-3), one table with atlas-external.
use atlas_shared::types::{array, is_pointer, type_size};
use atlas_shared::types::{collapse, without_qualifiers, SIZES};
const FILLER_BASES: &[&str] = &["uint8_t", "char", "unsigned char"];

// --- the NID --------------------------------------------------------------------------------------

/// A symbol's NID (atlas_shared, decision-3).
use atlas_shared::nid;

// --- the file format --------------------------------------------------------------------------------

/// A line the reader does not recognise. It names the line: a hand-written file that a reader
/// half-understood would silently drop a name or a type, and nothing downstream could tell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatError {
    pub line: usize,
    pub text: String,
    pub why: String,
}

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            ":{}: cannot read {:?}: {}",
            self.line, self.text, self.why
        )
    }
}

impl std::error::Error for FormatError {}

fn pair(text: &str) -> Result<(String, Value), String> {
    let (key, value) = text
        .split_once(": ")
        .filter(|(_, v)| !v.is_empty())
        .ok_or("expected `key: <json value>`")?;
    let value = serde_json::from_str(value).map_err(|e| e.to_string())?;
    Ok((key.to_string(), value))
}

/// Where the reader is inside the file: the section, the item in it, and the key of the nested list
/// being filled, each only once it exists.
#[derive(Default)]
struct Cursor {
    section: Option<&'static str>,
    item: Option<usize>,
    sublist: Option<String>,
}

/// A names file, as `{schema, library, functions: [...], structures: [...]}`, and `labels: [...]`
/// where the file has that section.
///
/// The format is YAML whose scalars are written as JSON, one item per line, two levels of
/// indentation and no more (docs/names-schema.md). It is read by this reader and not by a YAML
/// library on purpose: it is strict, and a line it does not recognise is an error naming the line,
/// never a line quietly skipped.
pub fn read(text: &str) -> Result<Map<String, Value>, FormatError> {
    read_commented(text).map(|(doc, _)| doc)
}

/// As [`read`], with the comments in the body of the file, each kept with the line it precedes, so
/// that [`write_commented`] puts them back (ABI-98). The head of the file is [`preamble`]'s.
pub fn read_commented(text: &str) -> Result<(Map<String, Value>, Comments), FormatError> {
    let mut doc = Map::new();
    doc.insert("functions".into(), Value::Array(Vec::new()));
    doc.insert("structures".into(), Value::Array(Vec::new()));
    let mut at = Cursor::default();
    let mut comments = Comments::default();
    let mut pending: Vec<String> = Vec::new();
    let mut in_preamble = true;
    for (n, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            if !in_preamble {
                pending.push(line.to_string());
            }
            continue;
        }
        in_preamble = false;
        let error = |why: &str| FormatError {
            line: n + 1,
            text: line.to_string(),
            why: why.to_string(),
        };
        if let Some(section) = match line {
            "functions:" => Some("functions"),
            "structures:" => Some("structures"),
            "labels:" => Some("labels"),
            "constants:" => Some("constants"),
            "bindings:" => Some("bindings"),
            _ => None,
        } {
            doc.entry(section)
                .or_insert_with(|| Value::Array(Vec::new()));
            at = Cursor {
                section: Some(section),
                ..Cursor::default()
            };
        } else if let (Some(section @ ("labels" | "bindings")), Some(body)) =
            (at.section, line.strip_prefix("- "))
        {
            // A label is one JSON object on one line, as a parameter is (ABI-76); so is a binding
            // of a constant set (decision-41).
            let body = body.trim();
            if !body.starts_with('{') {
                return Err(error(
                    "a label or a binding is a JSON object: - {\"address\": ...}",
                ));
            }
            let value: Value = serde_json::from_str(body).map_err(|e| error(&e.to_string()))?;
            doc[section]
                .as_array_mut()
                .ok_or_else(|| error("no section"))?
                .push(value);
            at.item = None;
            at.sublist = None;
        } else if let Some(body) = line.strip_prefix("- ") {
            let section = at
                .section
                .ok_or_else(|| error("a list item outside functions: or structures:"))?;
            let (key, value) = pair(body).map_err(|e| error(&e))?;
            let list = doc[section]
                .as_array_mut()
                .ok_or_else(|| error("no section"))?;
            list.push(Value::Object(Map::from_iter([(key, value)])));
            at.item = Some(list.len() - 1);
            at.sublist = None;
        } else if let Some(body) = line.strip_prefix("  - ") {
            let (Some(section), Some(item), Some(key)) = (at.section, at.item, &at.sublist) else {
                return Err(error("a nested list item with no key above it"));
            };
            let body = body.trim();
            if !body.starts_with('{') {
                return Err(error(
                    "a nested list item is a JSON object: - {\"name\": ...}",
                ));
            }
            let value: Value = serde_json::from_str(body).map_err(|e| error(&e.to_string()))?;
            doc[section][item][key.as_str()]
                .as_array_mut()
                .ok_or_else(|| error("no list to add to"))?
                .push(value);
        } else if let Some(body) = line.strip_prefix("  ") {
            let (Some(section), Some(item)) = (at.section, at.item) else {
                return Err(error("an indented key outside a list item"));
            };
            if body.starts_with(' ') {
                return Err(error(
                    "only two levels of indentation are part of this format",
                ));
            }
            let entry = doc[section][item]
                .as_object_mut()
                .ok_or_else(|| error("no item"))?;
            if let Some(key) = body.strip_suffix(':') {
                entry.insert(key.to_string(), Value::Array(Vec::new()));
                at.sublist = Some(key.to_string());
            } else {
                let (key, value) = pair(body).map_err(|e| error(&e))?;
                entry.insert(key, value);
                at.sublist = None;
            }
        } else {
            let (key, value) = pair(line).map_err(|e| error(&e))?;
            doc.insert(key.clone(), value);
            at = Cursor::default();
            comments.attach(Anchor::Top(key), &mut pending);
            continue;
        }
        comments.attach(anchor_after(&doc, &at, line), &mut pending);
    }
    comments.end = group(&mut pending);
    Ok((doc, comments))
}

/// The line just read, as an anchor, from where the reader stands after it.
fn anchor_after(doc: &Map<String, Value>, at: &Cursor, line: &str) -> Anchor {
    let Some(section) = at.section else {
        return Anchor::End;
    };
    if !line.starts_with(' ') && !line.starts_with('-') {
        return Anchor::Section(section.to_string());
    }
    let list = items(doc, section);
    let (item, index) = match (section, at.item) {
        ("labels" | "bindings", _) => match list.last() {
            Some(label) => (identity(section, label), None),
            None => return Anchor::End,
        },
        (_, Some(i)) => match list.get(i) {
            Some(entry) => (identity(section, entry), Some(i)),
            None => return Anchor::End,
        },
        (_, None) => return Anchor::End,
    };
    let section = section.to_string();
    if line.starts_with("- ") {
        return Anchor::Item { section, item };
    }
    let key = match &at.sublist {
        Some(key) if line.starts_with("  - ") => key.clone(),
        _ => {
            let body = line.trim_start();
            let key = body.split(':').next().unwrap_or(body).to_string();
            return Anchor::Key { section, item, key };
        }
    };
    let nested = index
        .and_then(|i| list.get(i))
        .and_then(|entry| entry[key.as_str()].as_array())
        .map_or(&[][..], Vec::as_slice);
    Anchor::Nested {
        section,
        item,
        primary: nested
            .last()
            .map(|v| nested_identity(&key, v))
            .unwrap_or_default(),
        index: nested.len().saturating_sub(1),
        key,
    }
}

fn primary_key(section: &str) -> &'static str {
    match section {
        "functions" => "function",
        "structures" => "structure",
        "constants" | "bindings" => "set",
        _ => "address",
    }
}

/// What an item is known by: its primary key and value, `function="sceFoo"`.
fn identity(section: &str, item: &Value) -> String {
    let key = primary_key(section);
    format!("{key}={}", scalar(&item[key]))
}

/// What a nested item is known by: a parameter's name, a field's offset, a source's parts.
fn nested_identity(key: &str, v: &Value) -> String {
    let by = match key {
        "params" => "name",
        "errors" => "code",
        "carry" => "section",
        "fields" => "offset",
        "values" => "value",
        _ => "for",
    };
    scalar(&v[by])
}

/// The comment lines gathered, with the blank lines at either end dropped: the writer places the
/// blank lines of its own layout.
fn group(pending: &mut Vec<String>) -> Vec<String> {
    let lines = std::mem::take(pending);
    let first = lines.iter().position(|l| !l.trim().is_empty());
    let last = lines.iter().rposition(|l| !l.trim().is_empty());
    match (first, last) {
        (Some(a), Some(b)) => lines[a..=b].to_vec(),
        _ => Vec::new(),
    }
}

/// The line of a names file a comment precedes (ABI-98). An item is known by its primary key; a
/// nested item by its item, its list, and its own name, offset or parts (its index among equals).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Anchor {
    /// A top-level `key: value` line after the preamble.
    Top(String),
    /// A section's header, `functions:`.
    Section(String),
    /// A list item's first line.
    Item { section: String, item: String },
    /// A key line inside an item.
    Key {
        section: String,
        item: String,
        key: String,
    },
    /// A nested list item.
    Nested {
        section: String,
        item: String,
        key: String,
        primary: String,
        index: usize,
    },
    /// Nothing follows it.
    End,
}

/// The comments in the body of a names file, each group with the line it preceded (ABI-98). A group
/// whose line is gone when the file is written is kept at the end of the file, never dropped.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Comments {
    before: Vec<(Anchor, Vec<String>)>,
    end: Vec<String>,
}

/// The line above the comments a rewrite could not place, which says why they moved.
pub const MOVED: &str =
    "# ⚠ Kept by a rewrite: the comments below preceded a line no longer in this file.";

impl Comments {
    fn attach(&mut self, anchor: Anchor, pending: &mut Vec<String>) {
        let lines = group(pending);
        if !lines.is_empty() {
            self.before.push((anchor, lines));
        }
    }

    /// Whether the file had no comment in its body.
    pub fn is_empty(&self) -> bool {
        self.before.is_empty() && self.end.is_empty()
    }

    /// Every comment line kept, in the order read.
    pub fn lines(&self) -> Vec<&str> {
        self.before
            .iter()
            .flat_map(|(_, l)| l)
            .chain(&self.end)
            .map(String::as_str)
            .collect()
    }

    /// An item of `section` renamed from `old` to `new`, its primary values: its comments follow it.
    pub fn rename(&mut self, section: &str, old: &Value, new: &Value) {
        let key = primary_key(section);
        let old = format!("{key}={}", scalar(old));
        let new = format!("{key}={}", scalar(new));
        for (anchor, _) in &mut self.before {
            match anchor {
                Anchor::Item { section: s, item }
                | Anchor::Key {
                    section: s, item, ..
                }
                | Anchor::Nested {
                    section: s, item, ..
                } if s == section && *item == old => item.clone_from(&new),
                _ => {}
            }
        }
    }
}

/// The groups of `comments` not yet written, as the writer takes them.
struct Placing<'c> {
    left: Vec<Option<&'c (Anchor, Vec<String>)>>,
}

impl<'c> Placing<'c> {
    fn new(comments: &'c Comments) -> Placing<'c> {
        Placing {
            left: comments.before.iter().map(Some).collect(),
        }
    }

    /// Every group anchored where `matches` says, written to `out` and taken.
    fn put(&mut self, out: &mut String, matches: impl Fn(&Anchor) -> bool) {
        for slot in &mut self.left {
            if slot.is_some_and(|(a, _)| matches(a)) {
                if let Some((_, lines)) = slot.take() {
                    for line in lines {
                        out.push_str(line);
                        out.push('\n');
                    }
                }
            }
        }
    }

    fn rest(self) -> Vec<&'c Vec<String>> {
        self.left.into_iter().flatten().map(|(_, l)| l).collect()
    }
}

// --- types ------------------------------------------------------------------------------------------

/// Whether `s` is a C identifier, as every name in a names file must be.
pub fn is_c_identifier(s: &str) -> bool {
    is_ident(s)
}

fn is_ident(s: &str) -> bool {
    let mut chars = s.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// How the x86-64 System V ABI passes a parameter: in an integer register, in a vector register, or
/// as an aggregate, whose registers depend on its members' classes (ABI-97).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Passing {
    /// A pointer or an integer: one of rdi..r9, then one stack eightbyte.
    Integer,
    /// A `float` or a `double`: one of xmm0..xmm7, then one stack eightbyte.
    Vector,
    /// A structure or an array passed by value. ⚠ Nothing here classifies its members, so nothing can
    /// say which registers it takes.
    Aggregate,
}

/// How a parameter of this spelling is passed, or `None` for a type this tool cannot size.
pub fn passing(spelling: &str, structures: &BTreeMap<String, u64>) -> Option<Passing> {
    if is_pointer(spelling) {
        return Some(Passing::Integer);
    }
    let text = collapse(&without_qualifiers(spelling));
    if array(&text).is_some() {
        return type_size(&text, structures).map(|_| Passing::Aggregate);
    }
    if is_vector(&text) {
        return Some(Passing::Vector);
    }
    match SIZES.iter().find(|(name, _)| *name == text) {
        Some((_, None)) => None,
        Some(_) => Some(Passing::Integer),
        None => structures.get(&text).map(|_| Passing::Aggregate),
    }
}

/// Whether a spelling is passed in a vector register: a `float` or a `double`, not through a
/// pointer. The one rule for a names entry ([`passing`]) and for a FreeBSD page's parameters
/// (`freebsd_compare::integer_index`), so a float takes no integer position on either side.
pub fn is_vector(spelling: &str) -> bool {
    atlas_external::freebsd_compare::is_float(spelling)
}

/// Where [`passing`] puts a spelling, in the terms of the one integer-position rule
/// (`freebsd_compare::integer_index_of`, ABI-111): an aggregate or a type this tool cannot size has no
/// known place, and nothing after it has one either.
fn place(
    spelling: &str,
    structures: &BTreeMap<String, u64>,
) -> atlas_external::freebsd_compare::Place {
    use atlas_external::freebsd_compare::Place;
    match passing(spelling, structures) {
        Some(Passing::Integer) => Place::Integer,
        Some(Passing::Vector) => Place::Vector,
        Some(Passing::Aggregate) | None => Place::Unknown,
    }
}

/// The integer argument `position` is, as an index into `types`, a parameter list's types in order,
/// by the rule a FreeBSD page is read by too: the integer-class parameters counted alone, a vector
/// one taking no integer position, and none known from an aggregate on.
pub fn integer_index<'t>(
    types: impl IntoIterator<Item = &'t str>,
    position: usize,
    structures: &BTreeMap<String, u64>,
) -> Option<usize> {
    atlas_external::freebsd_compare::integer_index_of(
        types.into_iter().map(|t| place(t, structures)),
        position,
    )
}

/// A pending code of [`not_exact`] as a few words naming the bound it waits for, with the numbers
/// `record` holds: `no float ceiling`, `integer floor 2 ≠ ceiling 3`.
pub fn pending_phrase(code: &str, record: &impl FunctionRecord) -> String {
    let record = record.function();
    let record = record.as_ref();
    let value = |key: &str, bound: &str| {
        let v = match bound {
            "floor" => floor_of(record, key),
            _ => ceiling_of(record, key),
        };
        v.map_or_else(|| "none".to_string(), |v| v.to_string())
    };
    let open = |key: &str, what: &str| {
        let floor = floor_of(record, key);
        let corroborated = if key == "arity" {
            crate::measured::corroborated_floor(record)
        } else {
            floor
        };
        let uncorroborated = corroborated < floor;
        format!(
            "{what} floor {}{} ≠ ceiling {}",
            value(key, "floor"),
            if uncorroborated {
                format!(
                    " (uncorroborated, {} without FreeBSD's table)",
                    corroborated.map_or_else(|| "none".into(), |v| v.to_string())
                )
            } else {
                String::new()
            },
            value(key, "ceiling")
        )
    };
    match code {
        "no-arity-ceiling" => "no integer ceiling".into(),
        "no-float-ceiling" => "no float ceiling".into(),
        "no-stack-ceiling" => "no stack ceiling".into(),
        "arity-not-exact" => open("arity", "integer"),
        "float-arity-not-exact" => open("float_arity", "float"),
        "stack-arity-not-exact" => open("stack_arity", "stack"),
        "variadic-not-measured" => "no variadic verdict".into(),
        other => other.into(),
    }
}

/// Whether a code of [`not_exact`] says the measurement has not yet fixed a list, rather than that
/// it contradicts it: the entry is pending, waiting for exact arity (ABI-97, option D).
pub fn is_pending(code: &str) -> bool {
    matches!(
        code,
        "no-arity-ceiling"
            | "no-float-ceiling"
            | "no-stack-ceiling"
            | "arity-not-exact"
            | "float-arity-not-exact"
            | "stack-arity-not-exact"
            | "variadic-not-measured"
    )
}

/// The integer arity a person chose for a function entry (decision-39): its `arity.value`, whether
/// or not [`check`] accepts it.
pub fn chosen_arity(entry: &Value) -> Option<u64> {
    model::read::<ChosenArity>(&entry["arity"]).map(|a| a.value)
}

/// The bounds `record` measures of `key`: `arity`, `float_arity` or `stack_arity`.
pub fn bounds_of<'r>(record: &'r Function, key: &str) -> Option<&'r Bounds> {
    match key {
        "arity" => record.arity.as_ref(),
        "float_arity" => record.float_arity.as_ref(),
        "stack_arity" => record.stack_arity.as_ref(),
        _ => None,
    }
}

/// The floor `record` measures of `key` (decision-8).
fn floor_of(record: &Function, key: &str) -> Option<u64> {
    bounds_of(record, key)?.floor.as_ref().map(|f| f.value)
}

/// The ceiling `record` measures of `key`, as [`floor_of`] reads a floor: a separate fact, on its
/// own basis, never folded into the floor.
fn ceiling_of(record: &Function, key: &str) -> Option<u64> {
    bounds_of(record, key)?.ceiling.as_ref().map(|c| c.value)
}

/// The integer arities a person may choose for the function `record` measures (decision-39): its
/// floor to its ceiling, 0 where no floor was measured and [`MAX_INTEGER_ARITY`] where no ceiling
/// was. The raw floor, as `fewer-than-the-floor` reads it: the function was seen using that many.
pub fn arity_choices(record: &impl FunctionRecord) -> std::ops::RangeInclusive<u64> {
    let record = record.function();
    let floor = floor_of(&record, "arity").unwrap_or(0);
    let ceiling = ceiling_of(&record, "arity")
        .unwrap_or(MAX_INTEGER_ARITY)
        .min(MAX_INTEGER_ARITY);
    floor..=ceiling
}

/// The arity `entry` chose where it settles the list (decision-39): within [`arity_choices`] and
/// backed by a source of [`ARITY_KINDS`]. What progress counts as settled by a person.
pub fn settled_arity(entry: &Value, record: &impl FunctionRecord) -> Option<u64> {
    let n = chosen_arity(entry)?;
    (arity_choices(record).contains(&n) && backed_parts("arity", &entry["arity"]).contains("arity"))
        .then_some(n)
}

/// `floor 2 .. ceiling 3`, `no floor .. ceiling 3`: the integer bounds `record` measures, as the
/// header and a refusal say them.
pub fn bounds_phrase(record: &impl FunctionRecord) -> String {
    let record = record.function();
    let bound = |b: &str| {
        let v = match b {
            "floor" => floor_of(&record, "arity"),
            _ => ceiling_of(&record, "arity"),
        };
        v.map_or_else(|| format!("no {b}"), |v| format!("{b} {v}"))
    };
    format!("{} .. {}", bound("floor"), bound("ceiling"))
}

/// The integer register each parameter of `params` is passed in, by position in the list: the
/// `position` of `widths[]` and `classes[]`. `None` for a parameter passed otherwise, and for every
/// parameter from an aggregate on, by the rule of [`integer_index`] (ABI-111).
pub fn integer_positions(params: &[Value], structures: &BTreeMap<String, u64>) -> Vec<Option<u64>> {
    let types: Vec<&str> = params
        .iter()
        .map(|p| p["type"].as_str().unwrap_or(""))
        .collect();
    (0..params.len())
        .map(|i| {
            (0..params.len())
                .find(|&n| integer_index(types.iter().copied(), n, structures) == Some(i))
                .map(|n| n as u64)
        })
        .collect()
}

/// Every way a fixed parameter list — `params` of a function not declared variadic, `[]` for
/// `(void)` — claims more than `record` measures, as a code and a sentence; empty when the
/// measurement fixes it (decision-14's conditions, ABI-97). The integer floor, taken as FreeBSD's
/// syscall table corroborates it (decision-28), equals the ceiling or the ceiling is 0; the float and
/// the stack arguments are bounded the same way; the function is measured not to be variadic; and
/// every parameter's type is passed in the registers those counts are of. A parameter's type this
/// tool cannot size is `unknown-type`.
///
/// `chosen` is the integer arity a person chose within the measured bounds (decision-39,
/// [`chosen_arity`]): it settles what the integer floor and ceiling leave open, and a list of
/// another number of integer parameters contradicts it. The bounds still hold: a count outside them
/// is refused as before, and [`check`] refuses a chosen value outside them.
pub fn not_exact(
    params: &[Value],
    chosen: Option<u64>,
    record: &impl FunctionRecord,
    structures: &BTreeMap<String, u64>,
) -> Vec<(&'static str, String)> {
    let record = record.function();
    let record = record.as_ref();
    let mut out = Vec::new();
    let (mut ints, mut vectors) = (0u64, 0u64);
    for (i, p) in params.iter().enumerate() {
        let spelling = p["type"].as_str().unwrap_or("");
        match passing(spelling, structures) {
            Some(Passing::Integer) => ints += 1,
            Some(Passing::Vector) => vectors += 1,
            Some(Passing::Aggregate) => out.push((
                "by-value-aggregate",
                format!(
                    "parameter {i} is {spelling:?}, an aggregate passed by value: which registers \
                     it takes depends on its members' classes, which nothing here classifies, so \
                     no parameter after it has a known place. Pass it by pointer, or leave params \
                     out"
                ),
            )),
            None => out.push((
                "unknown-type",
                format!("parameter {i} is {spelling:?}, which this tool cannot size"),
            )),
        }
    }
    if record.variadic.is_none() {
        out.push((
            "variadic-not-measured",
            "nothing measured whether this function is variadic, so a fixed parameter list is a \
             claim nothing supports (ABI-6 reads the prologue)"
                .into(),
        ));
    }
    if let Some(n) = chosen.filter(|n| *n != ints) {
        out.push((
            "not-the-chosen-arity",
            format!(
                "{ints} integer parameter(s) listed where the arity chosen is {n}: the list has as \
                 many integer parameters as the arity a person chose (decision-39)"
            ),
        ));
    }
    let stack = ints.saturating_sub(6) + vectors.saturating_sub(8);
    let kinds = [
        ("arity", "integer", ints.min(6), true),
        ("float_arity", "float", vectors.min(8), false),
        ("stack_arity", "stack", stack, false),
    ];
    for (key, what, count, integer) in kinds {
        let floor = floor_of(record, key);
        let exact_floor = if integer {
            crate::measured::corroborated_floor(record)
        } else {
            floor
        };
        // A floor holds whether or not a ceiling was measured: a count below it contradicts.
        if let Some(floor) = floor.filter(|f| count < *f) {
            out.push((
                match what {
                    "integer" => "fewer-than-the-floor",
                    "float" => "fewer-floats-than-the-floor",
                    _ => "fewer-stack-than-the-floor",
                },
                format!(
                    "{count} {what} argument(s) declared where the measured {what} floor is \
                     {floor}: the function was seen using {floor}"
                ),
            ));
        }
        // decision-39: a chosen arity settles what the integer bounds leave open, never more.
        let settled = integer && chosen.is_some();
        let Some(ceiling) = ceiling_of(record, key) else {
            if settled {
                continue;
            }
            out.push((
                match what {
                    "integer" => "no-arity-ceiling",
                    "float" => "no-float-ceiling",
                    _ => "no-stack-ceiling",
                },
                format!(
                    "no {what} ceiling was measured, so nothing bounds how many {what} arguments \
                     this function takes, and a fixed parameter list would claim a number nothing measured. \
                     Until it is measured the header declares sceFoo(), which claims nothing"
                ),
            ));
            continue;
        };
        if count > ceiling {
            out.push((
                match what {
                    "integer" => "more-than-the-ceiling",
                    "float" => "more-floats-than-the-ceiling",
                    _ => "more-stack-than-the-ceiling",
                },
                format!(
                    "{count} {what} argument(s) declared where the measured {what} ceiling is \
                     {ceiling}: no caller was seen passing more"
                ),
            ));
        }
        if ceiling > 0 && exact_floor != Some(ceiling) && !settled {
            let floor_text = match (floor, exact_floor) {
                (None, _) => "no floor".to_string(),
                (Some(f), Some(e)) if e < f => format!(
                    "a floor of {f}, of which only {e} stands without FreeBSD's syscall table \
                     uncorroborated (decision-28),"
                ),
                (Some(f), _) => format!("a floor of {f}"),
            };
            out.push((
                match what {
                    "integer" => "arity-not-exact",
                    "float" => "float-arity-not-exact",
                    _ => "stack-arity-not-exact",
                },
                format!(
                    "{floor_text} and a ceiling of {ceiling} {what} argument(s): the number lies \
                     between them, and a fixed parameter list claims one of them"
                ),
            ));
        }
    }
    out
}

/// A measured return, as far as it fixes the return type: an address, or a width in bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeasuredReturn {
    Address,
    Bits(u64),
}

/// Why the return type `spelling` contradicts the return `record` establishes (decision-14's rule,
/// the one the generator declares from the measurement alone by), or `None` where it agrees or
/// nothing establishes one (ABI-97).
pub fn return_disagreement(
    spelling: &str,
    record: &impl FunctionRecord,
    structures: &BTreeMap<String, u64>,
) -> Option<String> {
    let (measured, basis) = crate::measured::measured_return(record)?;
    let size = type_size(spelling, structures);
    match measured {
        MeasuredReturn::Address if is_pointer(spelling) => None,
        MeasuredReturn::Address => Some(format!("{spelling:?} is not a pointer, and {basis}")),
        MeasuredReturn::Bits(bits) if size.and_then(|s| s.checked_mul(8)) == Some(bits) => None,
        MeasuredReturn::Bits(bits) => Some(format!(
            "{spelling:?} is {} and the measured return is {bits} bits: {basis}",
            match size {
                Some(s) => format!("{} bits", s.saturating_mul(8)),
                None => "no width".to_string(),
            }
        )),
    }
}

/// Whether `name` is Sony's own API, which the headers declare: a name with the `sce` prefix.
/// Every other export is declared by libc and only linked and checked here (decision-17).
pub fn is_sony_api(name: &str) -> bool {
    name.starts_with("sce")
}

/// The runs a function entry's `console-run` sources for its `function` cite: what lets names/ declare
/// a Sony export without the sce prefix (decision-19). Empty when none does.
pub fn console_runs(entry: &Map<String, Value>) -> Vec<&str> {
    entry
        .get("sources")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|s| s["kind"] == "console-run")
        .filter(|s| {
            s["for"]
                .as_array()
                .is_some_and(|p| p.iter().any(|p| p == "function"))
        })
        .filter_map(|s| s["run"].as_str())
        .filter(|r| !r.trim().is_empty())
        .collect()
}

/// `uint8_t[N]` and its two spellings: honest filler for bytes nobody measured, never a type.
pub fn is_filler(spelling: &str) -> bool {
    let text = collapse(spelling);
    array(&text).is_some_and(|(base, _)| FILLER_BASES.contains(&base.trim()))
}

/// A measured access that is a clear: a store of zero wider than 8 bytes. It is the evidence of an
/// extent, and a named field may not begin at it on its account alone (decision-21).
pub fn is_wide_clear(access: &Value) -> bool {
    model::read::<Access>(access).is_some_and(|a| a.is_wide_clear())
}

/// A `freebsd` source that cites a pinned header: its `at` is `<path>.h:<line>`, as ABI-61's layout
/// proposal writes it. `syscalls.master` and a manual page (`.2`, `.3`, ...) are not headers. A
/// field whose name such a source backs may begin at the header's member boundary where no access
/// began (decision-21's amendment).
pub fn is_freebsd_header_source(source: &Value) -> bool {
    let backs_name = source["for"]
        .as_array()
        .is_some_and(|parts| parts.iter().any(|p| p == "name"));
    let header_line = source["at"].as_str().and_then(|at| at.rsplit_once(':'));
    source["kind"] == "freebsd"
        && backs_name
        && header_line.is_some_and(|(path, line)| {
            path.ends_with(".h") && !line.is_empty() && line.chars().all(|c| c.is_ascii_digit())
        })
}

/// One member of a structure a pinned FreeBSD header declares, as the pinned clang lays it out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeaderMember {
    pub name: String,
    pub offset: u64,
    pub size: u64,
}

/// What a `freebsd` header source cites, looked up in the pinned tree (decision-21's amendment,
/// ABI-97): the source's shape alone lets any commit and any `x.h:N` through.
pub trait HeaderMembers {
    /// The member declared at `at`, `<path>.h:<line>`, in the FreeBSD tree pinned at `commit`, or why
    /// there is none: an unpinned commit, a file or line the tree lacks, a line no member is on.
    fn member(&self, commit: &str, at: &str) -> Result<HeaderMember, String>;

    /// The `#define`s of `header` in the tree named `tree` whose names begin with `prefix`, for a
    /// constant set's family (decision-41). None where no pinned headers are given.
    fn family(
        &self,
        _tree: &str,
        _header: &str,
        _prefix: &str,
    ) -> Result<atlas_external::constants::Family, String> {
        Err("no pinned FreeBSD headers were given".into())
    }

    /// Whether a pinned tree's headers declare the type `name`, as a binding of a constant set to
    /// it asks (decision-41). False where no pinned headers are given.
    fn declares_type(&self, _name: &str) -> bool {
        false
    }

    /// The parameter names the pinned page of the libc function `function` gives, where a pinned
    /// tree has one ([`crate::libc::libc_page`]), as a binding to a libc function asks
    /// (ABI-165). None where no pinned pages are given.
    fn libc_params(&self, _function: &str) -> Option<Vec<Option<String>>> {
        None
    }
}

/// A names check's [`HeaderMembers`] as the families a constant set reads (decision-41): the one
/// lookup both use.
pub struct FamiliesOf<'h>(pub &'h dyn HeaderMembers);

impl atlas_external::constants::Families for FamiliesOf<'_> {
    fn family(
        &self,
        tree: &str,
        header: &str,
        prefix: &str,
    ) -> Result<atlas_external::constants::Family, String> {
        self.0.family(tree, header, prefix)
    }
}

/// Why no `freebsd` header source among `sources` puts a member named `name` of `size` bytes at
/// `offset` in its pinned tree, or `None` where one does.
fn header_boundary(
    sources: &[Value],
    name: &str,
    offset: u64,
    size: u64,
    headers: &dyn HeaderMembers,
) -> Option<String> {
    let mut why = Vec::new();
    for source in sources.iter().filter(|s| is_freebsd_header_source(s)) {
        let commit = source["commit"].as_str().unwrap_or("");
        let at = source["at"].as_str().unwrap_or("");
        match headers.member(commit, at) {
            Ok(m) if m.name == name && m.offset == offset && m.size == size => return None,
            Ok(m) => why.push(format!(
                "{at} at {commit:.12} declares {} at +{} of {} bytes",
                m.name, m.offset, m.size
            )),
            Err(e) => why.push(format!("{at} at {commit:.12}: {e}")),
        }
    }
    Some(why.join("; "))
}

// --- a structure bound to several layouts (decision-22) -------------------------------------------

/// The measured keys a structure entry is bound to: `measured` is one key or a list of them. Empty
/// when it is neither, which [`check`] refuses.
pub fn bound_keys(entry: &Value) -> Vec<&str> {
    keys_of(entry.get("measured"))
}

fn keys_of(measured: Option<&Value>) -> Vec<&str> {
    match measured {
        Some(Value::String(key)) => vec![key.as_str()],
        Some(Value::Array(list)) => list.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    }
}

/// The write extent of a layout when it may give a structure's size (ABI-151): a console's exact
/// one (decision-9), or the image's where the function wrote as far as any access reached. A read
/// past the writes leaves the write extent an output's reach, not the object's, and the access
/// extent only a lower bound, which is never the size.
pub fn sizing_extent(record: &impl StructureRecord) -> Option<u64> {
    let record = record.structure();
    let write = record.write_extent.as_ref()?;
    let (write, console) = (write.bytes, write.console.is_some());
    match access_extent(record.as_ref()) {
        Some(reach) if reach > write && !console => None,
        _ => Some(write),
    }
}

/// How far any access through a layout reached, reads included (ABI-151): a lower bound of the size.
pub fn access_extent(record: &impl StructureRecord) -> Option<u64> {
    record.structure().access_extent.as_ref().map(|e| e.bytes)
}

/// The size of a structure bound to `records` (decision-22), with the key that gives it, or `None`
/// when no bound layout has an extent that may give it ([`sizing_extent`]). An extent measured from
/// writes is a lower bound, so the size is the largest; a console's exact size (decision-9), where
/// one is measured, is the size. Every other write extent must fit inside it: each that does not is
/// returned as a contradiction.
pub fn bound_size(records: &[(&str, &Structure)]) -> Result<Option<(u64, String)>, Vec<String>> {
    let console = |r: &Structure| r.write_extent.as_ref().is_some_and(|e| e.console.is_some());
    let extents: Vec<(&str, u64, bool)> = records
        .iter()
        .filter_map(|(key, r)| {
            let bytes = sizing_extent(*r)?;
            Some((*key, bytes, console(r)))
        })
        .collect();
    let consoles: Vec<&(&str, u64, bool)> = extents.iter().filter(|e| e.2).collect();
    let chosen =
        match consoles.first() {
            Some(first) => {
                let wrong: Vec<String> = consoles
                    .iter()
                    .filter(|c| c.1 != first.1)
                    .map(|c| {
                        format!(
                            "a console measured {} exactly {} bytes and {} exactly {} bytes",
                            first.0, first.1, c.0, c.1
                        )
                    })
                    .collect();
                if !wrong.is_empty() {
                    return Err(wrong);
                }
                Some(**first)
            }
            // The first of the largest, in the order the entry binds them.
            None => extents
                .iter()
                .copied()
                .fold(None, |best: Option<(&str, u64, bool)>, e| match best {
                    Some(b) if b.1 >= e.1 => Some(b),
                    _ => Some(e),
                }),
        };
    let Some((key, size, console)) = chosen else {
        return Ok(None);
    };
    // Every write extent, one that may not give the size included. An access past the size is the
    // names check's own refusal, access by access (`access-past-the-size`).
    let past: Vec<String> = records
        .iter()
        .filter_map(|(k, r)| Some((*k, r.write_extent.as_ref()?.bytes)))
        .filter(|e| e.1 > size)
        .map(|e| {
            format!(
                "the extent measured at {} is {} bytes, past the {size} bytes {} gives{}",
                e.0,
                e.1,
                key,
                if console { " exactly on a console" } else { "" }
            )
        })
        .collect();
    if past.is_empty() {
        Ok(Some((size, key.to_string())))
    } else {
        Err(past)
    }
}

/// The size of the structure `entry` declares over `measured`, by [`bound_size`]'s rule, when every
/// key it binds is measured and the extents agree.
pub fn structure_size(entry: &Value, measured: &Value) -> Option<u64> {
    let records: Vec<(&str, Structure)> = bound_keys(entry)
        .into_iter()
        .map(|k| Some((k, measured["structures"].get(k)?.structure().into_owned())))
        .collect::<Option<_>>()?;
    let records: Vec<(&str, &Structure)> = records.iter().map(|(k, r)| (*k, r)).collect();
    bound_size(&records).ok()?.map(|(size, _)| size)
}

// --- the check ------------------------------------------------------------------------------------

/// One contradiction: where in the names document, a stable code, and a sentence.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Fault {
    pub at: String,
    pub code: &'static str,
    pub message: String,
}

/// What a check found: its contradictions, and what waits for a measurement. The names check's and
/// the annotations check's, one collector.
#[derive(Default)]
pub(crate) struct Faults(pub(crate) Vec<Fault>, pub(crate) Vec<Fault>);

impl Faults {
    /// An entry waiting for a measurement, not a contradiction (ABI-97, option D).
    fn wait(&mut self, at: impl Into<String>, code: &'static str, message: impl Into<String>) {
        self.1.push(Fault {
            at: at.into(),
            code,
            message: message.into(),
        });
    }

    fn report(self) -> Report {
        Report {
            faults: self.0,
            pending: self.1,
            missing: Vec::new(),
            differs: Vec::new(),
        }
    }

    pub(crate) fn add(
        &mut self,
        at: impl Into<String>,
        code: &'static str,
        message: impl Into<String>,
    ) {
        self.0.push(Fault {
            at: at.into(),
            code,
            message: message.into(),
        });
    }

    pub(crate) fn unknown_keys(
        &mut self,
        at: &str,
        entry: &Map<String, Value>,
        known: &[&str],
        what: &str,
    ) {
        for key in entry.keys().filter(|k| !known.contains(&k.as_str())) {
            self.add(
                format!("{at}.{key}"),
                "unknown-key",
                format!("{what} has no key {key:?}"),
            );
        }
    }
}

fn items<'v>(doc: &'v Map<String, Value>, key: &str) -> &'v [Value] {
    doc.get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// Every contradiction between a names document and the measurements: the image's (`measured`), a
/// console's (`hardware`, decision-9) and every caller corpus beyond the system modules (`corpora`,
/// decision-10), with `headers` to look a `freebsd` header source up in. Empty means consistent.
/// Where two measurements of one thing disagree, that is reported and neither is chosen.
pub fn check_all(
    names: &Map<String, Value>,
    measured: Option<&Value>,
    hardware: Option<&Value>,
    corpora: &[Value],
    headers: &dyn HeaderMembers,
) -> Vec<Fault> {
    report_all(names, measured, hardware, corpora, headers, &NotAssessed).faults
}

/// What `ps4-abi check` says of a names document: its contradictions, and what waits for a
/// measurement (ABI-97, option D).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    /// Contradictions: a names document with any is refused.
    pub faults: Vec<Fault>,
    /// Entries waiting for exact arity: a fixed parameter list the measurement does not yet fix,
    /// one per missing bound. Not a failure: the generator declares such an entry `sceFoo()`.
    pub pending: Vec<Fault>,
    /// What an entry marked `ready: true` still misses (ABI-104), one per element, with the methods
    /// that could still establish it. Not a failure: marking ready is the person's call.
    pub missing: Vec<Fault>,
    /// What an older firmware or an older SDK arm contradicts of an unscoped entry, and the declared
    /// version does not: `differs-in-older-version`, pending (decision-29 §2, ABI-117).
    pub differs: Vec<Fault>,
}

/// As [`check_all`], with what is pending beside the contradictions, and what an entry marked ready
/// still misses as `readiness` assesses it. `names` is taken as it
/// applies to `measured`'s firmware, and every SDK arm of its gated functions is checked too
/// (decision-29 §2, [`crate::scopes::report_versions`] with no older root).
pub fn report_all(
    names: &Map<String, Value>,
    measured: Option<&Value>,
    hardware: Option<&Value>,
    corpora: &[Value],
    headers: &dyn HeaderMembers,
    readiness: &dyn Readiness,
) -> Report {
    crate::scopes::report_versions(names, measured, hardware, corpora, &[], headers, readiness)
}

/// The check of a names document whose entries are unscoped, as [`crate::scopes::resolve`] leaves
/// it, against one version's measurement: what [`report_all`] runs for each version.
pub fn report_plain(
    names: &Map<String, Value>,
    measured: Option<&Value>,
    hardware: Option<&Value>,
    corpora: &[Value],
    headers: &dyn HeaderMembers,
    readiness: &dyn Readiness,
) -> Report {
    let mut f = Faults::default();
    let with_corpora = measured.map(|m| {
        for corpus in corpora {
            for (at, code, why) in crate::measured::corpus_contradictions(m, corpus) {
                f.add(at, code, format!("{why}. Neither is taken over the other"));
            }
        }
        crate::measured::corpus_overlay(m, corpora)
    });
    let measured = with_corpora.as_ref();
    if let (Some(m), Some(h)) = (measured, hardware) {
        for (key, why) in crate::measured::hardware_contradictions(m, h) {
            f.add(
                format!("measured.{key}"),
                "hardware-contradicts-measured",
                format!("{why}. Neither is taken over the other: re-measure, or fix the tool"),
            );
        }
    }
    let merged = crate::measured::hardware_overlay(measured, hardware);
    let measured = &merged;
    let schema = names.get("schema");
    if schema.and_then(Value::as_str) != Some(SCHEMA) {
        f.add(
            "schema",
            "bad-schema-version",
            format!(
                "{} is not a version this tool knows ({SCHEMA})",
                schema.map_or_else(|| "nothing".into(), Value::to_string)
            ),
        );
        return f.report();
    }
    for key in names.keys().filter(|k| !TOP_KEYS.contains(&k.as_str())) {
        f.add(
            key.as_str(),
            "unknown-key",
            format!("a names file has no top-level key {key:?}"),
        );
    }
    if names.get("library") != measured.get("library") {
        f.add(
            "library",
            "wrong-library",
            format!(
                "this file names {} and the measurements are of {}",
                names.get("library").unwrap_or(&Value::Null),
                measured.get("library").unwrap_or(&Value::Null)
            ),
        );
    }
    if let Some(h) = hardware.filter(|h| names.get("library") != h.get("library")) {
        f.add(
            "library",
            "wrong-library",
            format!(
                "this file names {} and the console's measurements are of {}",
                names.get("library").unwrap_or(&Value::Null),
                h.get("library").unwrap_or(&Value::Null)
            ),
        );
    }
    let sizes = structure_sizes(names, measured);
    check_functions(&mut f, names, measured, &sizes);
    check_structures(&mut f, names, measured, headers);
    for (at, code, why) in crate::constant_sets::check(
        names,
        &FamiliesOf(headers),
        &|t| headers.declares_type(t),
        &|f| headers.libc_params(f),
    ) {
        f.add(at, code, why);
    }
    check_labels(&mut f, names);
    check_provenance(&mut f, names);
    let mut report = f.report();
    check_ready(&mut report, names, measured, corpora, hardware, readiness);
    report
}

/// What an entry is held to beside its own fields, for [`contradicts`]: a function by its NID, a
/// layout by its measured key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Function,
    Structure,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::Function => "function",
            Kind::Structure => "structure",
        }
    }
}

/// Whether a fault at `at` is about the entry at `prefix`: the entry itself or one of its parts.
pub fn is_under(at: &str, prefix: &str) -> bool {
    at.strip_prefix(prefix)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '[', ':']))
}

/// The one rule of which faults contradict an entry (ABI-111), for check's `ready` and for the
/// progress groups alike: a fault about the names entry itself, at one of `prefixes`, or about what
/// the entry is held to, one of `subjects` — a corpus that disagrees with a function's measurement
/// (`callers/<id>.functions.<nid>`), or a console run with a layout's (`measured.<key>`).
pub fn contradicts(at: &str, prefixes: &[String], subjects: &[(Kind, &str)]) -> bool {
    prefixes.iter().any(|p| is_under(at, p))
        || subjects.iter().any(|(kind, key)| match kind {
            _ if key.is_empty() => false,
            Kind::Function => at
                .strip_prefix("callers/")
                .and_then(|rest| rest.split_once('.'))
                .is_some_and(|(_, rest)| is_under(rest, &format!("functions.{key}"))),
            Kind::Structure => is_under(at, &format!("measured.{key}")),
        })
}

/// What the check has read when it asks what a consistent entry marked ready still misses: the
/// names document, the measurement with every corpus and the console's run laid over it, the
/// corpora and the console's run themselves.
pub struct ReadyFacts<'a> {
    pub names: &'a Map<String, Value>,
    pub measured: &'a Value,
    pub corpora: &'a [Value],
    pub hardware: Option<&'a Value>,
}

/// What a consistent entry marked `ready: true` still misses (ABI-104), each element as a line,
/// `<prefix><what>: <methods>`: the progress checklist's, which lives with the workbench above
/// this crate. Never a fault: marking ready is the person's call.
pub trait Readiness {
    fn missing(&self, facts: &ReadyFacts, section: &str, entry: &Value) -> Vec<String>;
}

/// No checklist: nothing is reported missing. What [`check_all`] uses, whose faults do not depend
/// on it.
pub struct NotAssessed;

impl Readiness for NotAssessed {
    fn missing(&self, _: &ReadyFacts, _: &str, _: &Value) -> Vec<String> {
        Vec::new()
    }
}

/// `ready: true` (ABI-104): `true` or absent; refused on an entry any fault is about; and on a
/// consistent entry, every element it still misses, reported and not failed.
fn check_ready(
    report: &mut Report,
    names: &Map<String, Value>,
    measured: &Value,
    corpora: &[Value],
    hardware: Option<&Value>,
    readiness: &dyn Readiness,
) {
    let facts = ReadyFacts {
        names,
        measured,
        corpora,
        hardware,
    };
    for (section, key) in [("functions", "function"), ("structures", "structure")] {
        for (i, entry) in items(names, section).iter().enumerate() {
            let Some(ready) = entry.get("ready") else {
                continue;
            };
            let name = entry[key].as_str().unwrap_or("?");
            let at = format!("{section}.{name}");
            if ready != &Value::Bool(true) {
                report.faults.push(Fault {
                    at: format!("{at}.ready"),
                    code: "bad-ready",
                    message: format!(
                        "{ready} is not `true`: an entry not ready leaves the key out"
                    ),
                });
                continue;
            }
            let prefixes = [at.clone(), format!("{section}[{i}]")];
            let nid = entry["function"].as_str().map(nid);
            let subjects: Vec<(Kind, &str)> = if section == "functions" {
                nid.iter().map(|n| (Kind::Function, n.as_str())).collect()
            } else {
                bound_keys(entry)
                    .into_iter()
                    .map(|k| (Kind::Structure, k))
                    .collect()
            };
            let against: Vec<String> = report
                .faults
                .iter()
                .filter(|f| contradicts(&f.at, &prefixes, &subjects))
                .map(|f| format!("{}: {}", f.at, f.code))
                .collect();
            if !against.is_empty() {
                report.faults.push(Fault {
                    at: format!("{at}.ready"),
                    code: "ready-with-a-contradiction",
                    message: format!(
                        "marked ready, and the entry contradicts the measurement ({}). Ready is a \
                         judgement on a consistent entry; fix the entry first",
                        against.join("; ")
                    ),
                });
                continue;
            }
            for message in readiness.missing(&facts, section, entry) {
                report.missing.push(Fault {
                    at: format!("{at}.ready"),
                    code: "ready-but-missing",
                    message,
                });
            }
        }
    }
}

// --- labels (ABI-76) --------------------------------------------------------------------------------

/// An address as a names file or a measured file writes it: `0x` and hex digits.
pub fn parse_address(text: &str) -> Option<u64> {
    let hex = text.strip_prefix("0x")?;
    if hex.is_empty() || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u64::from_str_radix(hex, 16).ok()
}

/// What [`report_plain`] finds in `names` by the rules that read no more of `measured` than where its
/// exports are: every label left in names/, and every source, doc and manual field (decision-18,
/// -24, -33). The same functions check runs, cheap enough to run at every edit, which is what
/// abi-session holds an edit to at the moment it is made (decision-35).
pub fn document_faults(names: &Map<String, Value>, _measured: &Value) -> Vec<Fault> {
    let mut f = Faults::default();
    check_labels(&mut f, names);
    check_provenance(&mut f, names);
    f.0
}

/// A label names an unexported function for a person reading the code: it lives in annotations/,
/// with the image its address holds for (decision-38, ABI-153), and names/ holds none.
fn check_labels(f: &mut Faults, names: &Map<String, Value>) {
    for (i, _) in items(names, "labels").iter().enumerate() {
        f.add(
            format!("labels[{i}]"),
            "label-in-names",
            "an unexported function's name lives in annotations/<platform>/<firmware>/<library>.yaml, \
             keyed to the image its address holds for (decision-38): move it there",
        );
    }
}

/// Every source on `entry` held to decision-18's rules, as names/ holds its own, and every name
/// and type in it backed by one: what annotations/ reuses for its entries (decision-38). `what` is
/// the kind of entry, which decides the parts a source must back (`label`, `local`, `field`,
/// `structure`).
pub fn source_faults(at: &str, what: &str, entry: &Map<String, Value>) -> Vec<Fault> {
    let mut f = Faults::default();
    check_entry_sources(&mut f, at, what, entry);
    f.0
}

// --- sources (decision-18) ------------------------------------------------------------------------

/// The kinds of clean source decision-18 lists, each with the keys it requires. The list is closed:
/// a kind is added by a decision, never by writing it here.
pub const SOURCE_KINDS: &[(&str, &[&str])] = &[
    ("measurement", &["fact"]),
    ("sony-string", &["image", "at", "text"]),
    ("freebsd", &["commit", "at"]),
    ("console-run", &["run"]),
    ("call-site", &["image", "at"]),
    ("argument-flow", &["chain"]),
    ("reading", &["image", "at"]),
];
/// The kinds of source a `doc` may cite (decision-24): a console run is the one expected. Never a
/// measurement, which shows no behaviour a sentence could describe.
pub const DOC_KINDS: &[&str] = &["console-run", "reading", "freebsd", "sony-string"];
/// The parts of an entry that are a person's prose, each backed by a source of [`DOC_KINDS`]: the
/// `doc` (decision-24), the manual page's `returns_doc` and `errors` (decision-33), and a person's
/// match of a FreeBSD page, `freebsd_page` (decision-40).
pub const PROSE_PARTS: &[&str] = &["doc", "returns_doc", "errors", "freebsd_page"];
const SOURCE_KEYS: &[&str] = &[
    "for", "key", "kind", "fact", "image", "at", "text", "commit", "run", "chain", "note",
];

/// Each source on `entry` as a line a header's reader can follow: what it backs, its kind, and where
/// to look (decision-18). A person's `freebsd_page` is among them: it chooses the header's `.Nd`
/// block (decision-40's amendment).
pub fn describe_sources(entry: &Value) -> Vec<String> {
    entry["sources"]
        .as_array()
        .into_iter()
        .flatten()
        .map(describe_source)
        .collect()
}

/// One source as [`describe_sources`] writes it: what it backs, then every key its kind requires,
/// whole.
pub fn describe_source(s: &Value) -> String {
    let parts: Vec<&str> = s["for"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let kind = s["kind"].as_str().unwrap_or("?");
    let keys = SOURCE_KINDS
        .iter()
        .find(|(k, _)| *k == kind)
        .map_or(&[][..], |(_, keys)| *keys);
    let detail: Vec<String> = keys
        .iter()
        .filter_map(|k| s[*k].as_str())
        .map(str::to_string)
        .collect();
    // A binding says which layout it binds (decision-22).
    let of = s["key"]
        .as_str()
        .map_or_else(String::new, |k| format!(" of {k}"));
    format!("{}{of}: {kind} {}", parts.join(" and "), detail.join(" "))
}

/// A source as a person types it, backing `parts`: the kind, then its keys in [`SOURCE_KINDS`]'
/// order, the last taking the rest of the line (`sony-string libc.sprx 0x1f20 open failed: %s`).
pub fn parse_source(parts: &[&str], text: &str) -> Result<Value, String> {
    let text = text.trim();
    let (kind, mut rest) = text.split_once(' ').unwrap_or((text, ""));
    let kinds: Vec<&str> = SOURCE_KINDS.iter().map(|(k, _)| *k).collect();
    let Some((kind, keys)) = SOURCE_KINDS.iter().find(|(k, _)| *k == kind) else {
        return Err(format!(
            "{kind:?} is not a kind of clean source; one of {}",
            kinds.join(", ")
        ));
    };
    let mut out = Map::new();
    out.insert("for".into(), Value::from(parts.to_vec()));
    out.insert("kind".into(), Value::from(*kind));
    for (i, key) in keys.iter().enumerate() {
        rest = rest.trim_start();
        let value = if i + 1 == keys.len() {
            std::mem::take(&mut rest)
        } else {
            let (word, tail) = rest.split_once(' ').unwrap_or((rest, ""));
            rest = tail;
            word
        };
        if value.trim().is_empty() {
            return Err(format!("a {kind} source is: {kind} {}", keys.join(" ")));
        }
        out.insert((*key).into(), Value::from(value.trim()));
    }
    Ok(Value::Object(out))
}

/// Whether `entry` is a field named by its offset alone: `field<offset>`, or `unmeasured<offset>`
/// over filler.
fn is_mechanical(entry: &Map<String, Value>) -> bool {
    let (Some(offset), Some(name)) = (
        entry.get("offset").and_then(Value::as_u64),
        entry.get("name").and_then(Value::as_str),
    ) else {
        return false;
    };
    is_mechanical_name(name, offset)
}

/// Whether `name` is the one a field at `offset` gets from its offset alone, `field8` or
/// `unmeasured8`: the measurement's, not a person's choice.
pub fn is_mechanical_name(name: &str, offset: u64) -> bool {
    name == format!("field{offset}") || name == format!("unmeasured{offset}")
}

/// decision-21's refusal: a named field where no access began.
pub const FIELD_NOT_AT_AN_ACCESS_START: &str = "field-not-at-an-access-start";

/// Why a field at `offset` is refused where no access began there (decision-21).
pub fn not_at_an_access_start(offset: u64) -> String {
    format!(
        "no access began at byte {offset}. A named field begins where an access began, and a store \
         of zero wider than 8 bytes is a clear, not a boundary (decision-21)"
    )
}

/// The offset and width of `access` where it crosses a boundary of the field `[start, end)`: it
/// overlaps the field and does not lie inside it. A wide clear crosses none (decision-21).
pub fn crosses_field(start: u64, end: u64, access: &Access) -> Option<(u64, u64)> {
    let (o, w) = (u64::try_from(access.offset).ok()?, access.width);
    let overlaps = o < end && start < o.saturating_add(w);
    let inside = start <= o && o.saturating_add(w) <= end;
    (overlaps && !inside && !access.is_wide_clear()).then_some((o, w))
}

/// Every offset of `accesses`, a measured layout's, where an access began, with the first access
/// that began there: the offsets a field may begin at (decision-21). A wide clear begins none.
pub fn access_starts(accesses: &[Access]) -> Vec<(u64, &Access)> {
    let mut out: Vec<(u64, &Access)> = Vec::new();
    for access in accesses {
        if let Some(offset) = u64::try_from(access.offset)
            .ok()
            .filter(|_| !access.is_wide_clear())
        {
            if !out.iter().any(|(o, _)| *o == offset) {
                out.push((offset, access));
            }
        }
    }
    out
}

/// The parts of `entry` a source must back, by what the entry is: every name and type in it.
fn parts_to_source(what: &str, entry: &Map<String, Value>) -> Vec<&'static str> {
    let has = |k: &str| entry.contains_key(k);
    match what {
        // A measured function's name is backed by its hash (decision-8); an unmeasured one's is not.
        "function" => [
            ("returns", has("returns")),
            (
                "function",
                entry.get("unmeasured") == Some(&Value::Bool(true)),
            ),
            ("doc", has("doc")),
            ("returns_doc", has("returns_doc")),
            ("errors", has("errors")),
            ("freebsd_page", has("freebsd_page")),
        ]
        .into_iter()
        .filter_map(|(p, needed)| needed.then_some(p))
        .collect(),
        "structure" => vec!["structure"],
        "arity" => vec!["arity"],
        "param" => [
            ("name", has("name")),
            ("type", has("type")),
            ("doc", has("doc")),
        ]
        .into_iter()
        .filter_map(|(p, needed)| needed.then_some(p))
        .collect(),
        _ => [("name", has("name")), ("type", has("type"))]
            .into_iter()
            .filter_map(|(p, needed)| needed.then_some(p))
            .collect(),
    }
}

/// The parts of `entry` (`name`, `type`, `returns`, ...) a source on it backs, as [`check`] counts
/// them: a part missing here is one [`check`] reports as `missing-source` where the part is required.
pub fn backed_parts(what: &str, entry: &Value) -> BTreeSet<String> {
    match entry.as_object() {
        Some(entry) => check_entry_sources(&mut Faults::default(), "", what, entry),
        None => BTreeSet::new(),
    }
}

/// Every source on one entry checked against [`SOURCE_KINDS`], and every name and type in the entry
/// backed by one (decision-18). Returns the parts its sources back.
fn check_entry_sources(
    f: &mut Faults,
    at: &str,
    what: &str,
    entry: &Map<String, Value>,
) -> BTreeSet<String> {
    let mut backed: BTreeSet<String> = BTreeSet::new();
    let sources = match entry.get("sources") {
        None => &[][..],
        Some(Value::Array(list)) => list.as_slice(),
        Some(_) => {
            f.add(
                format!("{at}.sources"),
                "bad-source",
                "sources is a list of {\"for\": [...], \"kind\": ...}",
            );
            &[][..]
        }
    };
    for (i, source) in sources.iter().enumerate() {
        let here = format!("{at}.sources[{i}]");
        let Some(source) = source.as_object() else {
            f.add(&here, "bad-source", "a source is a JSON object");
            continue;
        };
        f.unknown_keys(&here, source, SOURCE_KEYS, "a source");
        let kind = source.get("kind").and_then(Value::as_str).unwrap_or("");
        let Some((_, required)) = SOURCE_KINDS.iter().find(|(k, _)| *k == kind) else {
            let kinds: Vec<&str> = SOURCE_KINDS.iter().map(|(k, _)| *k).collect();
            f.add(
                &here,
                "bad-source",
                format!(
                    "{kind:?} is not a kind of clean source; decision-18 lists {}",
                    kinds.join(", ")
                ),
            );
            continue;
        };
        for key in *required {
            if source
                .get(*key)
                .and_then(Value::as_str)
                .is_none_or(|v| v.trim().is_empty())
            {
                f.add(
                    &here,
                    "bad-source",
                    format!("a {kind} source names its {key}"),
                );
            }
        }
        if let Some(address) = source.get("at").and_then(Value::as_str) {
            let hex = address.strip_prefix("0x").unwrap_or("");
            if kind != "freebsd" && (hex.is_empty() || !hex.chars().all(|c| c.is_ascii_hexdigit()))
            {
                f.add(
                    &here,
                    "bad-source",
                    format!("{address:?} is not an address: 0x followed by hex digits"),
                );
            }
        }
        if let Some(commit) = source.get("commit").and_then(Value::as_str) {
            if commit.len() < 12 || !commit.chars().all(|c| c.is_ascii_hexdigit()) {
                f.add(
                    &here,
                    "bad-source",
                    format!("{commit:?} is not a commit: at least 12 hex digits"),
                );
            }
        }
        let parts: Vec<&str> = match source.get("for") {
            Some(Value::Array(list)) => list.iter().filter_map(Value::as_str).collect(),
            _ => Vec::new(),
        };
        if parts.is_empty() {
            f.add(
                &here,
                "bad-source",
                "a source says what it backs: \"for\": [\"name\"], [\"type\"], ...",
            );
        }
        // decision-22: a source that binds a layout names the key it binds, and only such a source
        // names a key.
        let binds = parts.contains(&"binding");
        let key = source.get("key").and_then(Value::as_str);
        if binds
            && (what != "structure"
                || key.is_none_or(|k| !keys_of(entry.get("measured")).contains(&k)))
        {
            f.add(
                &here,
                "bad-source",
                "a binding source is on a structure and names, as `key`, a key its `measured` binds",
            );
        } else if !binds && source.contains_key("key") {
            f.add(
                &here,
                "bad-source",
                "only a source that backs a `binding` names a `key`",
            );
        }
        for part in parts {
            // decision-24: a doc says what a function does, which no measurement shows; it cites a
            // run, a reading, a FreeBSD page or a Sony string.
            // decision-33: so does what a manual page says of the return value and the errors.
            if PROSE_PARTS.contains(&part) && !DOC_KINDS.contains(&kind) {
                f.add(
                    &here,
                    "bad-source",
                    format!(
                        "a {kind} source backs no {part}: a {part} cites one of {} (decision-24, \
                         decision-33)",
                        DOC_KINDS.join(", ")
                    ),
                );
                continue;
            }
            // decision-39: a chosen arity cites a FreeBSD line, a run or a reading, and only the
            // arity's own sources back it.
            if part == "arity" && (what != "arity" || !ARITY_KINDS.contains(&kind)) {
                f.add(
                    &here,
                    "bad-source",
                    if what == "arity" {
                        format!(
                            "a {kind} source backs no arity: a chosen arity cites one of {} \
                             (decision-39)",
                            ARITY_KINDS.join(", ")
                        )
                    } else {
                        "an arity is backed by the sources inside `arity`, never by the entry's \
                         (decision-39)"
                            .to_string()
                    },
                );
                continue;
            }
            // ⚠ A measurement gives a width, a class, an extent; never a name, except a field's
            // mechanical one, which is its measured offset and claims nothing else. Nor a binding:
            // two layouts that do not contradict each other may still be two structures.
            if kind == "measurement" && part == "binding" {
                f.add(
                    &here,
                    "bad-source",
                    "a measurement binds no layout: a layout that agrees with the fields is a \
                     filter, not evidence that it is this structure (decision-22)",
                );
                continue;
            }
            if kind == "measurement"
                && matches!(part, "name" | "function" | "structure")
                && !(part == "name" && is_mechanical(entry))
            {
                f.add(
                    &here,
                    "bad-source",
                    format!(
                        "a measurement backs no {part}: nothing measured gives a name. A name \
                         cites an address, a run or a commit, or writes out a chain: one of {}",
                        SOURCE_KINDS
                            .iter()
                            .map(|(k, _)| *k)
                            .filter(|k| *k != "measurement")
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                );
                continue;
            }
            backed.insert(part.to_string());
        }
    }
    for part in parts_to_source(what, entry) {
        if !backed.contains(part) {
            f.add(
                format!("{at}.sources"),
                "missing-source",
                format!(
                    "no source backs the {part}: every name and type carries a clean source \
                     (decision-18)"
                ),
            );
        }
    }
    backed
}

/// A `doc` is text, and nothing more can be checked of it (decision-24): one line of it, which ends no
/// C comment. Its source is [`check_entry_sources`]'.
fn check_doc(f: &mut Faults, at: &str, entry: &Map<String, Value>) {
    let Some(doc) = entry.get("doc") else {
        return;
    };
    let why = match doc.as_str() {
        None => "a doc is a string",
        Some(s) if s.trim().is_empty() => "a doc says something: an empty one is no doc",
        Some(s) if s.chars().any(char::is_control) => "a doc is one line of text",
        Some(s) if s.contains("*/") => {
            "a doc cannot hold `*/`, which would end the header's comment"
        }
        Some(_) => return,
    };
    f.add(format!("{at}.doc"), "bad-doc", why);
}

/// Why `text` is no line of prose, or `None`: a string, not empty, one line.
fn prose_fault(text: &Value) -> Option<&'static str> {
    match text.as_str() {
        None => Some("a string"),
        Some(s) if s.trim().is_empty() => Some("not empty"),
        Some(s) if s.chars().any(char::is_control) => Some("one line of text"),
        Some(_) => None,
    }
}

/// Whether `code` can name an error: an identifier (`EINVAL`, `SCE_KERNEL_ERROR_EINVAL`) or a hex
/// value (`0x80020016`).
pub fn is_error_code(code: &str) -> bool {
    let identifier = code.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && code.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    let hex = code
        .strip_prefix("0x")
        .is_some_and(|h| !h.is_empty() && h.chars().all(|c| c.is_ascii_hexdigit()));
    identifier || hex
}

/// decision-33: a function's manual fields as far as the file alone can check them. `returns_doc` is a
/// line of prose; `errors` a list of `{code, text}`, each code once; `see_also` a list of
/// `name(section)`, each once. Whether a `see_also` names a declared function or a FreeBSD page in a
/// pinned tree is `ps4-abi check`'s, which reads those ([`crate::see_also::see_also_faults`]).
fn check_manual(f: &mut Faults, at: &str, entry: &Map<String, Value>) {
    check_carry(f, at, entry);
    if let Some(why) = entry.get("returns_doc").and_then(prose_fault) {
        f.add(
            format!("{at}.returns_doc"),
            "bad-doc",
            format!("a returns_doc is {why}"),
        );
    }
    if let Some(errors) = entry.get("errors") {
        let Some(list) = errors.as_array().filter(|l| !l.is_empty()) else {
            f.add(
                format!("{at}.errors"),
                "bad-doc",
                "errors is a list of {\"code\": ..., \"text\": ...}, not empty",
            );
            return;
        };
        let mut seen = BTreeSet::new();
        for (i, e) in list.iter().enumerate() {
            let here = format!("{at}.errors[{i}]");
            let Some(e) = e.as_object() else {
                f.add(&here, "bad-doc", "an error is a JSON object");
                continue;
            };
            f.unknown_keys(&here, e, ERROR_KEYS, "an error");
            match e.get("code").and_then(Value::as_str) {
                Some(code) if is_error_code(code) => {
                    if !seen.insert(code.to_string()) {
                        f.add(&here, "bad-doc", format!("{code} is listed twice"));
                    }
                }
                _ => f.add(
                    &here,
                    "bad-doc",
                    "an error's code is an identifier (EINVAL) or a hex value (0x80020016)",
                ),
            }
            if let Some(why) = prose_fault(e.get("text").unwrap_or(&Value::Null)) {
                f.add(&here, "bad-doc", format!("an error's text is {why}"));
            }
        }
    }
    if let Some(see) = entry.get("see_also") {
        let Some(list) = see.as_array().filter(|l| !l.is_empty()) else {
            f.add(
                format!("{at}.see_also"),
                "bad-see-also",
                "see_also is a list of \"name(section)\", not empty",
            );
            return;
        };
        let mut seen = BTreeSet::new();
        for (i, s) in list.iter().enumerate() {
            let here = format!("{at}.see_also[{i}]");
            match s.as_str().and_then(atlas_external::page_ref) {
                Some(_) => {
                    if !seen.insert(s.as_str().unwrap_or_default()) {
                        f.add(&here, "bad-see-also", format!("{s} is listed twice"));
                    }
                }
                None => f.add(
                    &here,
                    "bad-see-also",
                    format!("{s} is not \"name(section)\": sceKernelNanosleep(3), nanosleep(2)"),
                ),
            }
        }
    }
}

/// decision-40: `freebsd_page` and `carry` as far as the file alone can check them. `freebsd_page` is
/// `name(section)` or `none`; `carry` a list of the sections [`atlas_external::freebsd_carry::SECTIONS`], each
/// once. Whether the page exists, what is matched and what the measurement contradicts is
/// [`atlas_external::freebsd_carry::faults`]'.
fn check_carry(f: &mut Faults, at: &str, entry: &Map<String, Value>) {
    if let Some(page) = entry.get("freebsd_page") {
        let ok = page.as_str().is_some_and(|p| {
            p == atlas_external::freebsd_carry::NONE || atlas_external::page_ref(p).is_some()
        });
        if !ok {
            f.add(
                format!("{at}.freebsd_page"),
                "bad-freebsd-page",
                format!("{page} is neither \"name(section)\", unlink(2), nor \"none\""),
            );
        }
    }
    let Some(carry) = entry.get("carry") else {
        return;
    };
    let sections = atlas_external::freebsd_carry::SECTIONS.join(", ");
    let Some(list) = carry.as_array().filter(|l| !l.is_empty()) else {
        f.add(
            format!("{at}.carry"),
            "bad-carry",
            format!(
                "carry is a list of {{\"section\": ..., \"paragraphs\": [...]}}, a section one of \
                 {sections}, not empty"
            ),
        );
        return;
    };
    let mut seen = BTreeSet::new();
    for (i, c) in list.iter().enumerate() {
        let here = format!("{at}.carry[{i}]");
        let Some(c) = c.as_object() else {
            f.add(&here, "bad-carry", "a carried section is a JSON object");
            continue;
        };
        f.unknown_keys(&here, c, CARRY_KEYS, "a carried section");
        match c
            .get("section")
            .and_then(Value::as_str)
            .filter(|s| atlas_external::freebsd_carry::SECTIONS.contains(s))
        {
            Some(s) if !seen.insert(s) => f.add(&here, "bad-carry", format!("{s} is listed twice")),
            Some(_) => {}
            None => f.add(
                &here,
                "bad-carry",
                format!("a carried section is one of {sections}"),
            ),
        }
        let ids: Vec<&str> = c
            .get("paragraphs")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let count = c
            .get("paragraphs")
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        let shaped = ids
            .iter()
            .all(|p| atlas_external::freebsd_carry::is_paragraph_id(p));
        let once = ids.iter().collect::<BTreeSet<_>>().len() == ids.len();
        if ids.is_empty() || ids.len() != count || !shaped || !once {
            f.add(
                &here,
                "bad-carry",
                "paragraphs is a list of the chosen paragraphs' ids, 8 hex digits each, each once, \
                 not empty",
            );
        }
    }
}

/// decision-18 over the whole file: every function, parameter, structure and field.
fn check_provenance(f: &mut Faults, names: &Map<String, Value>) {
    for entry in items(names, "functions")
        .iter()
        .filter_map(Value::as_object)
    {
        let name = entry.get("function").and_then(Value::as_str).unwrap_or("?");
        let at = format!("functions.{name}");
        check_entry_sources(f, &at, "function", entry);
        if let Some(arity) = entry.get("arity").and_then(Value::as_object) {
            check_entry_sources(f, &format!("{at}.arity"), "arity", arity);
        }
        check_doc(f, &at, entry);
        check_manual(f, &at, entry);
        for (i, p) in items(entry, "params").iter().enumerate() {
            if let Some(p) = p.as_object() {
                let at = format!("{at}.params[{i}]");
                check_entry_sources(f, &at, "param", p);
                check_doc(f, &at, p);
                if p.contains_key("doc") && !p.contains_key("name") {
                    f.add(
                        format!("{at}.doc"),
                        "bad-doc",
                        "a parameter's doc describes a named parameter: `@param` needs its name",
                    );
                }
            }
        }
    }
    for entry in items(names, "structures")
        .iter()
        .filter_map(Value::as_object)
    {
        let name = entry
            .get("structure")
            .and_then(Value::as_str)
            .unwrap_or("?");
        let at = format!("structures.{name}");
        check_entry_sources(f, &at, "structure", entry);
        // decision-22: every key after the first is bound by a source of its own.
        let keys = keys_of(entry.get("measured"));
        for key in keys.iter().skip(1) {
            let backed = items(entry, "sources").iter().any(|s| {
                s["key"] == **key
                    && s["kind"] != "measurement"
                    && s["for"]
                        .as_array()
                        .is_some_and(|p| p.iter().any(|p| p == "binding"))
            });
            if !backed {
                f.add(
                    format!("{at}.sources"),
                    "missing-source",
                    format!(
                        "no source binds {key} to {name}: binding a second layout to a structure \
                         is a choice, and needs a source (decision-22, decision-18)"
                    ),
                );
            }
        }
        for (i, field) in items(entry, "fields").iter().enumerate() {
            if let Some(field) = field.as_object() {
                check_entry_sources(f, &format!("{at}.fields[{i}]"), "field", field);
            }
        }
    }
}

/// Type name → measured size, for the structures this file binds, so a parameter typed with a
/// structure by value can be sized.
pub fn structure_sizes(names: &Map<String, Value>, measured: &Value) -> BTreeMap<String, u64> {
    items(names, "structures")
        .iter()
        .filter_map(|s| {
            let size = structure_size(s, measured)?;
            Some((s.get("structure")?.as_str()?.to_string(), size))
        })
        .collect()
}

fn check_functions(
    f: &mut Faults,
    names: &Map<String, Value>,
    measured: &Value,
    sizes: &BTreeMap<String, u64>,
) {
    let mut seen = BTreeSet::new();
    for (i, entry) in items(names, "functions").iter().enumerate() {
        let (Some(entry), Some(name)) = (
            entry.as_object(),
            entry.get("function").and_then(Value::as_str),
        ) else {
            f.add(
                format!("functions[{i}]"),
                "bad-entry",
                "a function entry begins `- function: \"<name>\"`",
            );
            continue;
        };
        let at = format!("functions.{name}");
        f.unknown_keys(&at, entry, FUNCTION_KEYS, "a function entry");
        if !seen.insert(name) {
            f.add(&at, "duplicate", format!("{name} is named twice"));
        }
        if !is_ident(name) {
            f.add(&at, "bad-name", format!("{name:?} is not a C identifier"));
        }
        if !is_sony_api(name) && console_runs(entry).is_empty() {
            f.add(
                &at,
                "not-sce",
                format!(
                    "{name} has no sce prefix: a name FreeBSD's libc declares is declared by libc, \
                     not here (decision-17), and Sony's own is declared only after a console run, \
                     a console-run source for the function (decision-19)"
                ),
            );
        }
        match entry.get("returns").and_then(Value::as_str) {
            Some(r) if !r.trim().is_empty() => {
                if type_size(r, sizes).is_none() && r.trim() != "void" {
                    f.add(
                        format!("{at}.returns"),
                        "unknown-type",
                        format!("{r:?} is not a type this tool can size, so nothing can check it"),
                    );
                }
            }
            _ => f.add(
                format!("{at}.returns"),
                "missing-returns",
                "a return type is required. ⚠ Nothing here measures it, so it is a choice and the \
                 generated header says so; leaving it out would make the generator choose instead",
            ),
        }

        // ⚠ The link between a name and a measurement is a hash, not a lookup. This is also what
        // makes `unmeasured: true` honest: it says "this NID is not in the measurements", not "I
        // could not find it".
        let nid = is_ident(name).then(|| nid(name));
        let record = nid
            .as_deref()
            .and_then(|n| measured["functions"].get(n))
            .filter(|r| r.is_object())
            .map(|r| r.function().into_owned());
        let shown = nid.as_deref().unwrap_or("no NID");
        if entry.get("unmeasured") == Some(&Value::Bool(true)) {
            if record.is_some() {
                f.add(
                    &at,
                    "unmeasured-but-measured",
                    format!(
                        "marked unmeasured, but {shown} is in the measurements: remove the mark, or \
                         the header will make no claim about a function that was in fact measured"
                    ),
                );
            }
            if entry.contains_key("params") {
                f.add(
                    format!("{at}.params"),
                    "params-without-arity",
                    "an unmeasured function may not carry parameters: the generated prototype is \
                     sceFoo(), which makes no claim about arguments at all",
                );
            }
            check_arity(f, &at, entry, None);
            continue;
        }
        let Some(record) = record else {
            f.add(
                &at,
                "not-measured",
                format!(
                    "nothing in the measurements is {shown}, the NID of this name. Either the name \
                     is misspelled, or it belongs to another library, or it is genuinely \
                     unmeasured and must say so with `unmeasured: true`"
                ),
            );
            continue;
        };
        // ABI-97: a return type is a choice only where nothing measured its width (decision-14).
        if let Some(r) = entry
            .get("returns")
            .and_then(Value::as_str)
            .filter(|r| !r.trim().is_empty())
        {
            if let Some(why) = return_disagreement(r, &record, sizes) {
                f.add(
                    format!("{at}.returns"),
                    "returns-not-the-measured-width",
                    format!(
                        "{why}. A return type whose width the measurement establishes is held to \
                         it, as a declaration from the measurement alone is (decision-14)"
                    ),
                );
            }
        }
        check_arity(f, &at, entry, Some(&record));
        check_params(f, &at, entry, &record, sizes);
    }
}

/// A chosen arity (decision-39): `{value, sources}`, the value within what `record` measures, on a
/// fixed list. Its sources are [`check_provenance`]'s, and the list's length [`not_exact`]'s.
fn check_arity(f: &mut Faults, at: &str, entry: &Map<String, Value>, record: Option<&Function>) {
    let Some(arity) = entry.get("arity") else {
        return;
    };
    let here = format!("{at}.arity");
    let Some(obj) = arity.as_object() else {
        f.add(
            &here,
            "bad-arity",
            "arity is {\"value\": N, \"sources\": [...]}: a number a person chose, with its \
             source (decision-39)",
        );
        return;
    };
    f.unknown_keys(&here, obj, ARITY_KEYS, "a chosen arity");
    let Some(n) = obj.get("value").and_then(Value::as_u64) else {
        f.add(
            &here,
            "bad-arity",
            "arity's value is a whole number of integer arguments (decision-39)",
        );
        return;
    };
    if entry.get("variadic") == Some(&Value::Bool(true)) {
        f.add(
            &here,
            "arity-of-a-variadic",
            "a chosen arity fixes a list, and a variadic function's has no fixed number: its \
             ceiling counts the variable arguments too",
        );
    }
    if !entry.contains_key("params") {
        f.add(
            &here,
            "arity-without-params",
            format!(
                "the arity {n} declares the list names/ gives, and this entry gives none: list \
                 its {n} parameter(s), or leave the arity out"
            ),
        );
    }
    let Some(record) = record else {
        f.add(
            &here,
            "arity-unmeasured",
            "nothing measured this function, so nothing bounds an arity chosen for it: a choice \
             is made within what is measured (decision-39)",
        );
        return;
    };
    let choices = arity_choices(record);
    if !choices.contains(&n) {
        f.add(
            &here,
            "arity-outside-the-bounds",
            format!(
                "{n} lies outside what is measured, {} (at most {MAX_INTEGER_ARITY} in \
                 registers): a bound believed wrong is a measurement to fix, not a choice to \
                 override (decision-39)",
                bounds_phrase(record)
            ),
        );
    }
}

fn check_params(
    f: &mut Faults,
    at: &str,
    entry: &Map<String, Value>,
    record: &Function,
    sizes: &BTreeMap<String, u64>,
) {
    let measured_variadic = record.variadic.as_ref().map(|v| v.value);
    let declared_variadic = entry.get("variadic") == Some(&Value::Bool(true));
    let has_params = entry.contains_key("params");
    // ⚠ A variadic function declared as fixed, or the reverse, is an ABI mismatch no compiler
    // warning catches: the caller sets %al for one and not the other.
    if measured_variadic == Some(true) && has_params && !declared_variadic {
        f.add(
            format!("{at}.variadic"),
            "measured-variadic-declared-fixed",
            "the prologue spills all eight of xmm0..xmm7 behind a test of %al, so this function is \
             variadic. A fixed parameter list for it is an ABI mismatch nothing warns about; \
             declare `variadic: true` and the generator emits the ellipsis",
        );
    }
    if declared_variadic && measured_variadic == Some(false) {
        f.add(
            format!("{at}.variadic"),
            "declared-variadic-measured-fixed",
            "the prologue does not spill all eight of xmm0..xmm7 behind a test of %al, so nothing \
             measured says this function is variadic",
        );
    }
    if declared_variadic && !has_params {
        f.add(
            format!("{at}.variadic"),
            "variadic-without-params",
            "`variadic: true` says where the ellipsis goes, which needs the fixed parameters \
             before it. Without params the declaration is sceFoo(), which already claims nothing",
        );
    }
    if declared_variadic && measured_variadic.is_none() {
        f.add(
            format!("{at}.variadic"),
            "declared-variadic-unmeasured",
            "no verdict on variadic was measured for this function, so declaring the ellipsis is a \
             claim nothing supports. ABI-6 reads the prologue",
        );
    }
    let floor = floor_of(record, "arity");
    let ceiling = ceiling_of(record, "arity");
    let Some(params) = entry.get("params") else {
        return;
    };
    let Some(params) = params.as_array() else {
        f.add(
            format!("{at}.params"),
            "bad-entry",
            "params is a list of {name, type}",
        );
        return;
    };
    if floor.is_none() && ceiling.is_none() && declared_variadic {
        f.add(
            format!("{at}.params"),
            "params-without-arity",
            "this function's record establishes no arity in either direction, so any parameter \
             list is a claim nothing measured. Leave params out and the header declares sceFoo(), \
             which claims nothing",
        );
        return;
    }
    if declared_variadic {
        // ⚠ For a variadic function the callee-side floor counts the register save area, which
        // stores rsi..r9 whether they carry arguments or not, so it bounds nothing about the fixed
        // parameters, and its ceiling counts the variable arguments too: only the ceiling holds.
        let count = integer_positions(params, sizes).iter().flatten().count() as u64;
        if let Some(ceiling) = ceiling.filter(|c| count > *c) {
            f.add(
                format!("{at}.params"),
                "more-than-the-ceiling",
                format!(
                    "{count} integer parameters named where the measured ceiling is {ceiling}: no \
                     caller was seen passing more"
                ),
            );
        }
    } else {
        // ABI-97: a fixed list is emitted only where the measurement fixes it (decision-14). A type
        // this tool cannot size is reported below, beside the parameter.
        // Option D: a bound not yet measured leaves the entry pending, declared sceFoo(); a count
        // outside a measured bound is a contradiction.
        let chosen = entry
            .get("arity")
            .and_then(model::read::<ChosenArity>)
            .map(|a| a.value);
        for (code, why) in not_exact(params, chosen, record, sizes) {
            if is_pending(code) {
                f.wait(format!("{at}.params"), code, why);
            } else if code != "unknown-type" {
                f.add(format!("{at}.params"), code, why);
            }
        }
    }
    let widths: BTreeMap<u64, u64> = record
        .widths
        .iter()
        .flatten()
        .map(|w| (w.position, w.bits))
        .collect();
    let classes: BTreeMap<u64, &str> = record
        .classes
        .iter()
        .flatten()
        .map(|c| (c.position, c.class.as_str()))
        .collect();
    // `position` in widths[] and classes[] is the integer register, which a float parameter before
    // it does not take (ABI-97).
    let registers = integer_positions(params, sizes);
    for (position, param) in params.iter().enumerate() {
        let here = format!("{at}.params[{position}]");
        let Some(param) = param.as_object() else {
            f.add(
                &here,
                "bad-entry",
                "a parameter is {\"name\": ..., \"type\": ...}",
            );
            continue;
        };
        f.unknown_keys(&here, param, PARAM_KEYS, "a parameter");
        // A parameter may go unnamed: C needs its type, not its name, and a name without a clean
        // source is left out rather than invented (decision-18).
        if let Some(name) = param
            .get("name")
            .filter(|n| !n.as_str().is_some_and(is_ident))
        {
            f.add(&here, "bad-name", format!("{name} is not a C identifier"));
        }
        let Some(spelling) = param
            .get("type")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
        else {
            f.add(&here, "missing-type", "a parameter needs a type");
            continue;
        };
        let Some(size) = type_size(spelling, sizes) else {
            f.add(
                format!("{here}.type"),
                "unknown-type",
                format!(
                    "{spelling:?} is not a type this tool can size, so it cannot be checked against \
                     the measured width. Spell it as a pointer, a standard type, or a structure \
                     this file declares"
                ),
            );
            continue;
        };
        let Some(register) = registers.get(position).copied().flatten() else {
            continue;
        };
        if let Some(&bits) = widths.get(&register) {
            if size.saturating_mul(8) < bits {
                f.add(
                    format!("{here}.type"),
                    "type-narrower-than-the-measured-width",
                    format!(
                        "{spelling:?} is {size} byte(s) and the measurement saw {bits} bits of this \
                         argument used. A use cannot be wider than the object it reads"
                    ),
                );
            }
        }
        match classes.get(&register).copied() {
            Some("pointer") if !is_pointer(spelling) => f.add(
                format!("{here}.type"),
                "type-not-a-pointer",
                format!(
                    "the measurement saw this argument used as an address, and {spelling:?} is not \
                     a pointer"
                ),
            ),
            Some("int") if is_pointer(spelling) => f.add(
                format!("{here}.type"),
                "type-is-a-pointer",
                format!(
                    "the measurement saw this argument used at a width narrower than its \
                     register, not as an address, and {spelling:?} is a pointer"
                ),
            ),
            _ => {}
        }
    }
}

fn check_structures(
    f: &mut Faults,
    names: &Map<String, Value>,
    measured: &Value,
    headers: &dyn HeaderMembers,
) {
    let mut seen = BTreeSet::new();
    // A layout is one structure: the entry that bound each key first.
    let mut bound: BTreeMap<&str, &str> = BTreeMap::new();
    for (i, entry) in items(names, "structures").iter().enumerate() {
        let name = entry["structure"].as_str().unwrap_or("?");
        for key in bound_keys(entry).into_iter().collect::<BTreeSet<_>>() {
            if let Some(first) = bound.insert(key, name) {
                f.add(
                    format!("structures[{i}].measured"),
                    "layout-bound-twice",
                    format!(
                        "{key} is bound to {first} and to {name}: a layout is one structure. \
                         Bind both keys to one entry (decision-22)"
                    ),
                );
            }
        }
    }
    for (i, entry) in items(names, "structures").iter().enumerate() {
        let (Some(entry), Some(name)) = (
            entry.as_object(),
            entry.get("structure").and_then(Value::as_str),
        ) else {
            f.add(
                format!("structures[{i}]"),
                "bad-entry",
                "a structure entry begins `- structure: \"<name>\"`",
            );
            continue;
        };
        let at = format!("structures.{name}");
        f.unknown_keys(&at, entry, STRUCTURE_KEYS, "a structure entry");
        if !seen.insert(name) {
            f.add(&at, "duplicate", format!("{name} is named twice"));
        }
        if !is_ident(name) {
            f.add(&at, "bad-name", format!("{name:?} is not a C identifier"));
        }
        if entry.get("opaque") == Some(&Value::Bool(true)) {
            // The honest output for a layout nobody measured: a forward declaration.
            if entry.contains_key("fields") {
                f.add(
                    format!("{at}.fields"),
                    "opaque-with-fields",
                    "an opaque structure has no fields: that is what makes it opaque",
                );
            }
            continue;
        }
        if entry.get("unmeasured") == Some(&Value::Bool(true)) {
            f.add(
                &at,
                "unmeasured-structure",
                "a structure is not `unmeasured: true`. A layout nobody measured is `opaque: \
                 true`, which generates a forward declaration, because a struct emitted as \
                 complete with invented fields is the one mistake that corrupts a consumer's memory",
            );
            continue;
        }
        // decision-22: one key, or a list of distinct keys, every one of them measured.
        let keys = keys_of(entry.get("measured"));
        let shaped = match entry.get("measured") {
            Some(Value::String(_)) => true,
            Some(Value::Array(list)) => {
                !list.is_empty()
                    && list.len() == keys.len()
                    && keys.iter().collect::<BTreeSet<_>>().len() == keys.len()
            }
            _ => false,
        };
        if !shaped {
            f.add(
                format!("{at}.measured"),
                "bad-measured",
                format!(
                    "{} is neither a measured key nor a list of distinct ones (decision-22)",
                    entry.get("measured").unwrap_or(&Value::Null)
                ),
            );
            continue;
        }
        let mut records = Vec::new();
        for key in keys {
            let Some(record) = measured["structures"]
                .get(key)
                .filter(|r| r.is_object())
                .map(|r| r.structure().into_owned())
            else {
                f.add(
                    format!("{at}.measured"),
                    "unknown-measured-key",
                    format!(
                        "{key:?} is in no measured structure of this library. The key is where a \
                         layout was observed, `<library>:<nid>:arg<N>`; a name has no place in it"
                    ),
                );
                continue;
            };
            // ABI-17: what a pointer accessed below itself points to does not begin at the
            // pointer. A layout declared over it compiles and means nothing.
            if record.kind.as_deref() == Some("below_pointer") {
                f.add(
                    format!("{at}.measured"),
                    "below-pointer-record",
                    format!(
                        "{key}: this argument was accessed below the pointer, so what it points to \
                         does not begin there: a stack top or an interior pointer. No structure \
                         may be declared over it; an opaque declaration is the honest one"
                    ),
                );
                continue;
            }
            records.push((key, record));
        }
        if records.len() == keys_of(entry.get("measured")).len() {
            let records: Vec<(&str, &Structure)> = records.iter().map(|(k, r)| (*k, r)).collect();
            check_fields(f, &at, entry, &records, headers);
        }
    }
}

fn check_fields(
    f: &mut Faults,
    at: &str,
    entry: &Map<String, Value>,
    records: &[(&str, &Structure)],
    headers: &dyn HeaderMembers,
) {
    let Some(fields) = entry
        .get("fields")
        .and_then(Value::as_array)
        .filter(|v| !v.is_empty())
    else {
        f.add(
            format!("{at}.fields"),
            "bad-entry",
            "a structure that is not opaque has fields. If nothing is known, say `opaque: true`",
        );
        return;
    };
    // decision-22: the size is the largest extent measured, or a console's exact size, and every
    // other extent lies within it.
    let measured_size = match bound_size(records) {
        Ok(Some((size, _))) => size,
        Ok(None) => {
            f.add(
                at,
                "no-measured-size",
                "the measurement of this layout has no extent, so a complete structure cannot be \
                 checked against it. `opaque: true` is the honest declaration until ABI-8 or ABI-9 \
                 measures one",
            );
            return;
        }
        Err(wrong) => {
            for why in wrong {
                f.add(
                    format!("{at}.measured"),
                    "bound-extents-disagree",
                    format!("{why}: the layouts bound here are not one structure (decision-22)"),
                );
            }
            return;
        }
    };
    let mut touched = vec![false; usize::try_from(measured_size).unwrap_or(0)];
    // Where a named field may begin (decision-21): the first byte of an access, except a store of
    // zero wider than 8 bytes, which is a clear and the evidence of an extent only. Every bound
    // layout's accesses count, and every one is held to the fields (decision-22).
    let mut starts = BTreeSet::new();
    let accesses: Vec<(&str, &Access)> = records
        .iter()
        .flat_map(|(key, r)| r.accesses.iter().map(move |a| (*key, a)))
        .collect();
    for (key, access) in &accesses {
        let (Ok(offset), width) = (u64::try_from(access.offset), access.width) else {
            continue;
        };
        if !access.is_wide_clear() {
            starts.insert(offset);
        }
        if offset.checked_add(width).is_none_or(|e| e > measured_size) {
            f.add(
                format!("{at}.measured"),
                "access-past-the-size",
                format!(
                    "the {width}-byte {} at +{offset} of {key} ends past the structure's \
                     {measured_size} bytes: that layout is not this structure (decision-22)",
                    access.access
                ),
            );
        }
        for byte in offset..offset.saturating_add(width).min(measured_size) {
            if let Some(t) = touched.get_mut(byte as usize) {
                *t = true;
            }
        }
    }
    // A byte a console run saw written is touched too (decision-9), and a written run begins where
    // a write began. Its values are the call's, not a width, so it is never taken for a clear.
    for (_, record) in records {
        for &[start, end] in record.console_written.iter().flatten() {
            starts.insert(start);
            for byte in start..end.min(measured_size) {
                if let Some(t) = touched.get_mut(byte as usize) {
                    *t = true;
                }
            }
        }
    }
    let none = BTreeMap::new();
    let mut end = 0u64;
    for (i, field) in fields.iter().enumerate() {
        let here = format!("{at}.fields[{i}]");
        let Some(field) = field.as_object() else {
            f.add(
                &here,
                "bad-entry",
                "a field is {\"offset\": ..., \"name\": ..., \"type\": ...}",
            );
            continue;
        };
        f.unknown_keys(&here, field, FIELD_KEYS, "a field");
        let Some(offset) = field.get("offset").and_then(Value::as_u64) else {
            f.add(
                &here,
                "bad-offset",
                format!(
                    "{} is not an offset",
                    field.get("offset").unwrap_or(&Value::Null)
                ),
            );
            continue;
        };
        let name = field.get("name");
        if !name.and_then(Value::as_str).is_some_and(is_ident) {
            f.add(
                &here,
                "bad-name",
                format!("{} is not a C identifier", name.unwrap_or(&Value::Null)),
            );
        }
        let spelling = field.get("type").and_then(Value::as_str);
        let Some((spelling, size)) = spelling.and_then(|s| Some((s, type_size(s, &none)?))) else {
            f.add(
                format!("{here}.type"),
                "unknown-type",
                format!(
                    "{} is not a type this tool can size; an unmeasured run of bytes is uint8_t[N]",
                    field.get("type").unwrap_or(&Value::Null)
                ),
            );
            continue;
        };
        let named = format!("{here} ({})", name.and_then(Value::as_str).unwrap_or("?"));
        match offset.cmp(&end) {
            std::cmp::Ordering::Less => f.add(
                &named,
                "fields-overlap",
                format!("this field begins at {offset} and the one before it ends at {end}"),
            ),
            // ⚠ A gap between two fields is not expressible in C: the compiler puts the next
            // member straight after the one before, and the offsets declared here would be wrong.
            std::cmp::Ordering::Greater => f.add(
                &named,
                "fields-leave-a-gap",
                format!(
                    "this field begins at {offset} and the one before it ends at {end}. A C \
                     structure has no gaps: declare the {} byte(s) between them as uint8_t[N] \
                     filler, which is what they are",
                    offset - end
                ),
            ),
            std::cmp::Ordering::Equal => {}
        }
        let Some(field_end) = offset.checked_add(size).filter(|e| *e <= measured_size) else {
            f.add(
                &named,
                "past-the-measured-extent",
                format!(
                    "this field of {size} bytes begins at {offset}, past the end of the measured \
                     extent of {measured_size} bytes"
                ),
            );
            end = offset.saturating_add(size);
            continue;
        };
        end = field_end;
        // Two rules for a named field: it BEGINS where an access began (decision-21), and every
        // byte of it was TOUCHED by some access. Filler may begin anywhere.
        if !is_filler(spelling) {
            // decision-21's amendment: a field named from a pinned FreeBSD header begins at the
            // header's member boundary. A wide clear may cross it; every other access lies inside
            // it. The header is looked up in the pinned tree wherever a field cites one, an access
            // having begun there or not: the citation is a claim of its own (ABI-111).
            let sources = field
                .get("sources")
                .and_then(Value::as_array)
                .map_or(&[][..], Vec::as_slice);
            let cited = sources.iter().any(is_freebsd_header_source);
            let at_access = starts.contains(&offset);
            let unverified = cited
                .then(|| {
                    header_boundary(
                        sources,
                        name.and_then(Value::as_str).unwrap_or(""),
                        offset,
                        size,
                        headers,
                    )
                })
                .flatten();
            let from_header = cited && unverified.is_none();
            if let Some(why) = &unverified {
                let field_name = name.and_then(Value::as_str).unwrap_or("?");
                if at_access {
                    f.add(
                        &named,
                        "header-source-not-in-the-header",
                        format!(
                            "the FreeBSD header this field cites puts no member {field_name} of \
                             {size} bytes at byte {offset} in the pinned tree: {why}. An access \
                             began there, so the field may be named; its source may not say the \
                             pinned header gives it"
                        ),
                    );
                } else {
                    f.add(
                        &named,
                        "field-not-at-a-header-member",
                        format!(
                            "no access began at byte {offset}, and the FreeBSD header this field \
                             cites puts no member {field_name} of {size} bytes there in the pinned \
                             tree: {why}. A field from a header begins at a member boundary the \
                             pinned header gives (decision-21's amendment); else where an access \
                             began"
                        ),
                    );
                }
            }
            if from_header {
                for (key, access) in &accesses {
                    if let Some((o, w)) = crosses_field(offset, end, access) {
                        let of = if records.len() > 1 {
                            format!(" of {key}")
                        } else {
                            String::new()
                        };
                        f.add(
                            &named,
                            "access-across-a-header-field",
                            format!(
                                "the {w}-byte {} at +{o}{of} crosses a boundary of this field, \
                                 which begins at {offset} and ends at {end}. A field named from a \
                                 FreeBSD header may begin where no access began, but only a store \
                                 of zero wider than 8 bytes may cross it (decision-21)",
                                access.access
                            ),
                        );
                    }
                }
            } else if unverified.is_none() && !starts.contains(&offset) {
                f.add(
                    &named,
                    FIELD_NOT_AT_AN_ACCESS_START,
                    format!(
                        "{}: what lies here is uint8_t[N] filler until another access begins at \
                         it",
                        not_at_an_access_start(offset)
                    ),
                );
            }
            let untouched: Vec<u64> = (offset..end).filter(|b| !touched[*b as usize]).collect();
            if let (Some(first), Some(last)) = (untouched.first(), untouched.last()) {
                f.add(
                    &named,
                    "field-at-an-unmeasured-offset",
                    format!(
                        "no access reached byte(s) {first}..{last} of this field. A run of bytes \
                         nobody measured is uint8_t[N] filler, never a named type: a wrong type \
                         compiles and fails somewhere else"
                    ),
                );
            }
        }
    }
    if end != measured_size {
        f.add(
            format!("{at}.fields"),
            "size-differs-from-the-measured-extent",
            format!(
                "the fields declared here cover {end} bytes and the measured extent is \
                 {measured_size}"
            ),
        );
    }
}

// --- writing the file -----------------------------------------------------------------------------

/// The comment lines (and blank lines among them) at the head of a names file. `read` drops them;
/// `write` puts them back, so a file a tool rewrites keeps what its author said at the top.
pub fn preamble(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            out.push_str(line);
            out.push('\n');
        } else {
            break;
        }
    }
    out
}

/// The order keys are written in, primary key first. A key not listed follows, alphabetically, so
/// nothing is lost — though `check` refuses any such key.
const FUNCTION_ORDER: &[&str] = &[
    "function",
    "when",
    "from",
    "ready",
    "returns",
    "unmeasured",
    "variadic",
    "unsure",
    "doc",
    "params",
    "arity",
    "returns_doc",
    "errors",
    "see_also",
    "freebsd_page",
    "carry",
    "sources",
    "note",
];
const ARITY_ORDER: &[&str] = &["value", "sources"];
const ERROR_ORDER: &[&str] = &["code", "text"];
const CARRY_ORDER: &[&str] = &["section", "paragraphs"];
const STRUCTURE_ORDER: &[&str] = &[
    "structure",
    "when",
    "from",
    "ready",
    "measured",
    "opaque",
    "unsure",
    "fields",
    "sources",
    "note",
];
const PARAM_ORDER: &[&str] = &["name", "type", "unsure", "doc", "sources", "note"];
const FIELD_ORDER: &[&str] = &["offset", "name", "type", "unsure", "sources", "note"];
const LABEL_ORDER: &[&str] = &["address", "name", "sources", "note"];
/// A constant set, its FreeBSD family and its values, and a binding of one (decision-41).
const CONSTANT_ORDER: &[&str] = &["set", "kind", "from", "values", "sources", "note"];
const FAMILY_ORDER: &[&str] = &["tree", "header", "prefix"];
const VALUE_ORDER: &[&str] = &["value", "name", "sources", "note"];
const BINDING_ORDER: &[&str] = &[
    "set",
    "type",
    "function",
    "param",
    "structure",
    "field",
    "sources",
    "note",
];
const SOURCE_ORDER: &[&str] = &[
    "for", "key", "kind", "fact", "commit", "image", "at", "text", "run", "chain", "note",
];

fn ordered<'m>(map: &'m Map<String, Value>, order: &[&str]) -> Vec<(&'m String, &'m Value)> {
    let rank = |k: &str| order.iter().position(|o| *o == k).unwrap_or(order.len());
    let mut pairs: Vec<(&String, &Value)> = map.iter().collect();
    pairs.sort_by(|a, b| (rank(a.0), a.0).cmp(&(rank(b.0), b.0)));
    pairs
}

fn scalar(v: &Value) -> String {
    serde_json::to_string(v).unwrap_or_else(|_| "null".into())
}

/// A nested item on one line, spelled the way a person writes it: `{"name": "x", "type": "y"}`.
fn inline(v: &Value, order: &[&str]) -> String {
    match v.as_object() {
        Some(map) => {
            let parts: Vec<String> = ordered(map, order)
                .into_iter()
                .map(|(k, v)| {
                    let value = match v {
                        // A source list inside a nested item, each source in its own order.
                        Value::Array(list) if k == "sources" => format!(
                            "[{}]",
                            list.iter()
                                .map(|s| inline(s, SOURCE_ORDER))
                                .collect::<Vec<_>>()
                                .join(", ")
                        ),
                        // A list of scalars as a person writes it: `["name", "type"]`.
                        Value::Array(list) => format!(
                            "[{}]",
                            list.iter().map(scalar).collect::<Vec<_>>().join(", ")
                        ),
                        _ => scalar(v),
                    };
                    format!("{}: {value}", scalar(&Value::String(k.clone())))
                })
                .collect();
            format!("{{{}}}", parts.join(", "))
        }
        None => scalar(v),
    }
}

/// One source as the names file writes it inside an entry's `sources`: `{"for": ["doc"], "kind": ...}`.
pub fn source_line(source: &Value) -> String {
    inline(source, SOURCE_ORDER)
}

/// A names document in the file's own format, under `preamble`. `read(write(d))` gives `d` back,
/// and rewriting the committed file changes no byte of it.
pub fn write(doc: &Map<String, Value>, preamble: &str) -> String {
    write_commented(doc, preamble, &Comments::default())
}

/// As [`write`], with the body's `comments` back before the lines they preceded (ABI-98). A comment
/// whose line is gone is written at the end under [`MOVED`]: a rewrite never drops one.
pub fn write_commented(doc: &Map<String, Value>, preamble: &str, comments: &Comments) -> String {
    let mut out = String::from(preamble);
    let mut place = Placing::new(comments);
    let top = |out: &mut String, place: &mut Placing, key: &str, value: &Value| {
        place.put(out, |a| matches!(a, Anchor::Top(k) if k == key));
        out.push_str(&format!("{key}: {}\n", scalar(value)));
    };
    for key in ["schema", "library", "note"] {
        if let Some(value) = doc.get(key) {
            top(&mut out, &mut place, key, value);
        }
    }
    for (key, value) in doc {
        if ![
            "schema",
            "library",
            "note",
            "functions",
            "structures",
            "labels",
            "constants",
            "bindings",
        ]
        .contains(&key.as_str())
        {
            top(&mut out, &mut place, key, value);
        }
    }
    for (section, order, nested) in [
        ("functions", FUNCTION_ORDER, PARAM_ORDER),
        ("structures", STRUCTURE_ORDER, FIELD_ORDER),
        ("constants", CONSTANT_ORDER, VALUE_ORDER),
    ] {
        let entries = items(doc, section);
        if entries.is_empty() {
            continue;
        }
        out.push('\n');
        place.put(
            &mut out,
            |a| matches!(a, Anchor::Section(s) if s == section),
        );
        out.push_str(&format!("{section}:\n"));
        for entry in entries {
            let Some(map) = entry.as_object() else {
                continue;
            };
            let id = identity(section, entry);
            let here = |a: &Anchor| -> bool {
                match a {
                    Anchor::Item { section: s, item } => s == section && *item == id,
                    _ => false,
                }
            };
            for (i, (key, value)) in ordered(map, order).into_iter().enumerate() {
                if i == 0 {
                    place.put(&mut out, here);
                } else {
                    place.put(&mut out, |a| {
                        matches!(a, Anchor::Key { section: s, item, key: k }
                            if s == section && *item == id && k == key)
                    });
                }
                let lead = if i == 0 { "- " } else { "  " };
                match value {
                    // Several measured keys are a list of scalars, on one line (decision-22).
                    Value::Array(list) if key == "measured" || key == "see_also" => {
                        let keys: Vec<String> = list.iter().map(scalar).collect();
                        out.push_str(&format!("{lead}{key}: [{}]\n", keys.join(", ")));
                    }
                    Value::Array(list) => {
                        out.push_str(&format!("{lead}{key}:\n"));
                        let nested = match key.as_str() {
                            "sources" => SOURCE_ORDER,
                            "errors" => ERROR_ORDER,
                            "carry" => CARRY_ORDER,
                            _ => nested,
                        };
                        let primaries: Vec<String> =
                            list.iter().map(|v| nested_identity(key, v)).collect();
                        for (j, item) in list.iter().enumerate() {
                            let p = &primaries[j];
                            let unique = primaries.iter().filter(|q| *q == p).count() == 1;
                            place.put(&mut out, |a| match a {
                                Anchor::Nested {
                                    section: s,
                                    item: it,
                                    key: k,
                                    primary,
                                    index,
                                } if s == section && *it == id && k == key => {
                                    primary == p && (*index == j || unique)
                                }
                                _ => false,
                            });
                            out.push_str(&format!("  - {}\n", inline(item, nested)));
                        }
                    }
                    // A chosen arity on one line, its sources each in their order (decision-39).
                    Value::Object(_) if key == "arity" => {
                        out.push_str(&format!("{lead}{key}: {}\n", inline(value, ARITY_ORDER)));
                    }
                    // A constant set's FreeBSD family on one line (decision-41).
                    Value::Object(_) if key == "from" => {
                        out.push_str(&format!("{lead}{key}: {}\n", inline(value, FAMILY_ORDER)));
                    }
                    other => out.push_str(&format!("{lead}{key}: {}\n", scalar(other))),
                }
            }
        }
    }
    // A label on one line, as a parameter is (ABI-76), and a binding (decision-41).
    for (section, order) in [("bindings", BINDING_ORDER), ("labels", LABEL_ORDER)] {
        let list = items(doc, section);
        if list.is_empty() {
            continue;
        }
        out.push('\n');
        place.put(
            &mut out,
            |a| matches!(a, Anchor::Section(s) if s == section),
        );
        out.push_str(&format!("{section}:\n"));
        for entry in list {
            let id = identity(section, entry);
            place.put(
                &mut out,
                |a| matches!(a, Anchor::Item { section: s, item } if s == section && *item == id),
            );
            out.push_str(&format!("- {}\n", inline(entry, order)));
        }
    }
    let moved = place.rest();
    if !moved.is_empty() {
        out.push('\n');
        out.push_str(MOVED);
        out.push('\n');
        for lines in moved {
            for line in lines {
                out.push_str(line);
                out.push('\n');
            }
        }
    }
    if !comments.end.is_empty() {
        if ends_in_body(&out) {
            out.push('\n');
        }
        for line in &comments.end {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// Whether the file so far ends in a line that is not a comment, so a trailing comment is set off
/// from it by a blank line.
fn ends_in_body(out: &str) -> bool {
    out.lines()
        .last()
        .is_some_and(|l| !l.trim_start().starts_with('#'))
}
