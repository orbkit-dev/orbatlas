// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What a person working through the libraries has in front of them, with no terminal and no HTTP
//! (ABI-139, decision-36): the session, the entry selected in each list, what narrows the lists (the
//! view, the search, a set, the progress groups folded), the places jumped from, the version
//! compared, and the code and cross-references of the function selected. Every action a front end
//! offers is a method here that returns what happened in a sentence, or why it was refused; the
//! caches (the marks, the layout list, FreeBSD's layouts) are built once per revision, never per
//! request.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;

use atlas_choices::annotations::Storage;
use atlas_external::Tree;
use atlas_generate::progress::Group;
use serde::Serialize;
use serde_json::Value;

use crate::cite::Cited;
use crate::code::{Code, Pseudo};
use crate::compare::Compare;
use crate::findings::Finding;
use crate::layouts::{self, Go, LayoutView, Layouts, Model, Named, Proposal};
use crate::marks::{Marks, Place as FaultPlace, View};
use crate::xrefs::{Sites, Xrefs};
use crate::{Part, Session, Sourced};

/// Which list the selection is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Tab {
    Functions,
    Structures,
}

impl Tab {
    fn index(self) -> usize {
        match self {
            Tab::Functions => 0,
            Tab::Structures => 1,
        }
    }
}

/// One row of the function list: a library's heading when several are open, a progress group's
/// heading (ABI-105), or a function, by its index in the library's [`Marks::rows`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Entry {
    Library { library: String },
    Group { library: String, group: Group },
    Row { library: String, row: usize },
}

/// `rows`, indexes of a list, grouped by progress in [`Group::ALL`]'s order: in progress by
/// percentage, highest first, every other group in list order (ABI-105).
pub fn grouped(
    rows: impl IntoIterator<Item = usize>,
    of: impl Fn(usize) -> (Group, u32),
) -> Vec<usize> {
    let mut out: Vec<usize> = rows.into_iter().collect();
    out.sort_by_key(|i| {
        let (group, permille) = of(*i);
        let order = Group::ALL.iter().position(|g| *g == group).unwrap_or(0);
        let rank = if group == Group::InProgress {
            u32::MAX - permille
        } else {
            0
        };
        (order, rank, *i)
    });
    out
}

/// A set's functions (ABI-129), by library and NID, and whether the lists show only them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SetFilter {
    pub name: String,
    pub members: BTreeSet<(String, String)>,
    pub on: bool,
}

impl SetFilter {
    /// Whether the list shows row `nid` of `library`.
    pub fn admits(&self, library: &str, nid: &str) -> bool {
        !self.on
            || self
                .members
                .contains(&(library.to_string(), nid.to_string()))
    }
}

/// What a line typed by a person will set when it is committed. A front end sends back the target a
/// [`Committed`] asked for, as it was serialised (ABI-136.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Target {
    FunctionName,
    Returns,
    Param {
        index: usize,
        part: Part,
    },
    StructureName,
    Field {
        index: usize,
        part: Part,
    },
    /// The source of what was just typed: the entry, and the part it backs (decision-18), one of
    /// [`SOURCE_PARTS`].
    Source {
        what: Sourced,
        part: &'static str,
    },
    /// The doc of the function (`None`) or of its parameter (decision-24).
    Doc {
        param: Option<usize>,
    },
    /// What the manual page says of the return value (decision-33).
    ReturnsDoc,
    /// One error of the manual page, `<code> <text>` (decision-33).
    Error,
    /// One `see_also` of the manual page, added or removed (decision-33).
    SeeAlso,
    /// The integer arity a person chooses within the measured bounds (decision-39).
    Arity,
    /// A person's match of the function to a FreeBSD page, `name(section)` or `none` (decision-40).
    FreebsdPage,
    /// A label for the unexported function start at the address (ABI-76).
    Label {
        address: u64,
    },
    /// The source of the label just typed.
    LabelSource {
        address: u64,
    },
    /// The name or the type of the local at `storage` of the function at `function`, in the
    /// annotations of the image shown (decision-38, ABI-153).
    Local {
        function: u64,
        storage: Storage,
        part: Part,
    },
    /// The source of the local's name or type just typed.
    LocalSource {
        function: u64,
        storage: Storage,
        part: Part,
    },
    /// The name of the structure a person lays over `[at, at + size)` of the image's data, in
    /// the annotations of the image shown (decision-38, ABI-153); typed again, it renames it and
    /// sets its range.
    Global {
        at: u64,
        size: u64,
    },
    /// A plain scalar global over `[at, at + size)` (ABI-136.9): one value, no fields; its name,
    /// or its type (`part`). Typed again it renames or retypes it; an empty name removes it.
    GlobalScalar {
        at: u64,
        size: u64,
        part: Part,
    },
    /// The source of the scalar's name or type just typed.
    GlobalScalarSource {
        at: u64,
        part: Part,
    },
    /// The source of the structure's name just typed.
    GlobalSource {
        at: u64,
    },
    /// A structure of the image shown, `size` bytes, a type a local may take (ABI-166): its name.
    Structure {
        size: u64,
    },
    /// The source of the image structure's name just typed.
    StructureSource,
    /// The name or the type of the field at `offset`, `size` bytes, of the structure at `at`.
    GlobalField {
        at: u64,
        offset: u64,
        size: u64,
        part: Part,
    },
    /// The source of the field's name or type just typed.
    GlobalFieldSource {
        at: u64,
        offset: u64,
        part: Part,
    },
}

/// Every part a source backs, as [`Target::Source`] names it.
pub const SOURCE_PARTS: &[&str] = &[
    "name",
    "type",
    "doc",
    "returns",
    "returns_doc",
    "errors",
    "structure",
    "arity",
    "freebsd_page",
];

/// A target read as a front end sends it, a source's part held to [`SOURCE_PARTS`].
impl<'de> serde::Deserialize<'de> for Target {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Target, D::Error> {
        let line = TargetLine::deserialize(d)?;
        Target::try_from(line).map_err(serde::de::Error::custom)
    }
}

/// [`Target`] as a front end sends it: the same, with a source's part a string.
#[derive(serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum TargetLine {
    FunctionName,
    Returns,
    Param {
        index: usize,
        part: Part,
    },
    StructureName,
    Field {
        index: usize,
        part: Part,
    },
    Source {
        what: Sourced,
        part: String,
    },
    Doc {
        param: Option<usize>,
    },
    ReturnsDoc,
    Error,
    SeeAlso,
    Arity,
    FreebsdPage,
    Label {
        address: u64,
    },
    LabelSource {
        address: u64,
    },
    Local {
        function: u64,
        storage: Storage,
        part: Part,
    },
    LocalSource {
        function: u64,
        storage: Storage,
        part: Part,
    },
    Global {
        at: u64,
        size: u64,
    },
    GlobalScalar {
        at: u64,
        size: u64,
        part: Part,
    },
    GlobalScalarSource {
        at: u64,
        part: Part,
    },
    GlobalSource {
        at: u64,
    },
    Structure {
        size: u64,
    },
    StructureSource,
    GlobalField {
        at: u64,
        offset: u64,
        size: u64,
        part: Part,
    },
    GlobalFieldSource {
        at: u64,
        offset: u64,
        part: Part,
    },
}

impl TryFrom<TargetLine> for Target {
    type Error = String;

    fn try_from(line: TargetLine) -> Result<Target, String> {
        Ok(match line {
            TargetLine::FunctionName => Target::FunctionName,
            TargetLine::Returns => Target::Returns,
            TargetLine::Param { index, part } => Target::Param { index, part },
            TargetLine::StructureName => Target::StructureName,
            TargetLine::Field { index, part } => Target::Field { index, part },
            TargetLine::Source { what, part } => Target::Source {
                what,
                part: SOURCE_PARTS
                    .iter()
                    .find(|p| **p == part)
                    .ok_or_else(|| format!("{part:?} is no part a source backs"))?,
            },
            TargetLine::Doc { param } => Target::Doc { param },
            TargetLine::ReturnsDoc => Target::ReturnsDoc,
            TargetLine::Error => Target::Error,
            TargetLine::SeeAlso => Target::SeeAlso,
            TargetLine::Arity => Target::Arity,
            TargetLine::FreebsdPage => Target::FreebsdPage,
            TargetLine::Label { address } => Target::Label { address },
            TargetLine::LabelSource { address } => Target::LabelSource { address },
            TargetLine::Local {
                function,
                storage,
                part,
            } => Target::Local {
                function,
                storage,
                part,
            },
            TargetLine::LocalSource {
                function,
                storage,
                part,
            } => Target::LocalSource {
                function,
                storage,
                part,
            },
            TargetLine::Global { at, size } => Target::Global { at, size },
            TargetLine::GlobalScalar { at, size, part } => Target::GlobalScalar { at, size, part },
            TargetLine::GlobalScalarSource { at, part } => Target::GlobalScalarSource { at, part },
            TargetLine::GlobalSource { at } => Target::GlobalSource { at },
            TargetLine::Structure { size } => Target::Structure { size },
            TargetLine::StructureSource => Target::StructureSource,
            TargetLine::GlobalField {
                at,
                offset,
                size,
                part,
            } => Target::GlobalField {
                at,
                offset,
                size,
                part,
            },
            TargetLine::GlobalFieldSource { at, offset, part } => {
                Target::GlobalFieldSource { at, offset, part }
            }
        })
    }
}

/// What a person types for a source, one kind per clause.
pub const SOURCE_FORMS: &str = "reading <image> <0xaddr> · call-site <image> <0xaddr> · \
    sony-string <image> <0xaddr> <text> · console-run <run> · freebsd <commit> <page:line> · \
    argument-flow <chain> · \
    measurement <fact> (types only)";

/// What a person types for a doc's source (decision-24): a console run is the one expected.
pub const DOC_SOURCE_FORMS: &str = "console-run <run> · reading <image> <0xaddr> · \
    sony-string <image> <0xaddr> <text> · freebsd <commit> <page:line>";

/// What a person types for a chosen arity's source (decision-39).
pub const ARITY_SOURCE_FORMS: &str =
    "freebsd <commit> <page:line> · console-run <run> · reading <image> <0xaddr>";

/// What a person types for an error (decision-33).
pub const ERROR_FORMS: &str = "<code> <text>: sets that error · <code> alone: removes it";

/// What a person types for a see_also (decision-33).
pub const SEE_ALSO_FORMS: &str =
    "name(section): a declared function or a FreeBSD page; again where it is listed removes it";

/// The source a typed value needs, and which entry carries it; `None` for a function's name, which
/// its hash backs, and a field's offset, which is measured.
pub fn source_after(target: Target) -> Option<(Sourced, &'static str)> {
    let part = |p: Part| match p {
        Part::Name => Some("name"),
        Part::Type => Some("type"),
        Part::Offset => None,
    };
    match target {
        Target::FunctionName
        | Target::Source { .. }
        | Target::Label { .. }
        | Target::LabelSource { .. }
        | Target::Local { .. }
        | Target::LocalSource { .. }
        | Target::Global { .. }
        | Target::GlobalScalar { .. }
        | Target::GlobalScalarSource { .. }
        | Target::GlobalSource { .. }
        | Target::Structure { .. }
        | Target::StructureSource
        | Target::GlobalField { .. }
        | Target::GlobalFieldSource { .. }
        | Target::SeeAlso => None,
        Target::ReturnsDoc => Some((Sourced::Function, "returns_doc")),
        Target::Arity => Some((Sourced::Arity, "arity")),
        Target::FreebsdPage => Some((Sourced::Function, "freebsd_page")),
        Target::Error => Some((Sourced::Function, "errors")),
        Target::Returns => Some((Sourced::Function, "returns")),
        Target::Param { index, part: p } => part(p).map(|p| (Sourced::Param(index), p)),
        Target::StructureName => Some((Sourced::Structure, "structure")),
        Target::Field { index, part: p } => part(p).map(|p| (Sourced::Field(index), p)),
        Target::Doc { param: None } => Some((Sourced::Function, "doc")),
        Target::Doc { param: Some(i) } => Some((Sourced::Param(i), "doc")),
    }
}

/// What a committed line did: a sentence, and the line to type next with what it is filled with,
/// where the value needs its source (decision-18).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Committed {
    pub message: String,
    pub then: Option<(Target, String)>,
}

impl Committed {
    fn done(message: impl Into<String>) -> Committed {
        Committed {
            message: message.into(),
            then: None,
        }
    }
}

/// How an edit of annotations/ from the code view is sourced (owner, 2026-09-30): the name is read
/// off the code shown, so by default its source is that reading, written with it.
#[derive(Debug, Clone, PartialEq)]
pub enum SourceWith {
    /// The source asked next, as `then`.
    Ask,
    /// The reading of the image shown at the line's address ([`Workbench::reading_pick`]).
    Read,
    /// A pick of the one source form.
    Pick(serde_json::Map<String, Value>),
}

/// An edit of annotations/ and the source line written with it, where one was, with its citation.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AnnotationCommitted {
    #[serde(flatten)]
    pub committed: Committed,
    pub sourced: Option<SourceLine>,
}

/// The source line an edit wrote with it: which line, and its citation.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SourceLine {
    pub target: Target,
    pub cited: Cited,
}

/// Where following a line of the code leads (ABI-136.15): a place, answered and never gone to.
/// The front end goes there, and the browser's history is the only way back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Followed {
    /// A branch: the line of its target in the same listing.
    Line { line: usize },
    /// A function: its library, and its NID, or `fn_<address>` for a function start the image does
    /// not export (ABI-74); the message says which.
    Place {
        library: String,
        function: String,
        message: String,
    },
}

/// A function of a library nothing measures, shown read-only (ABI-136.22): its image as the store
/// holds it for the firmware shown, found by the image's own export table or `.eh_frame`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Unmeasured {
    pub library: String,
    /// Its NID, or `fn_<address>` for a function start the image does not export.
    pub function: String,
    /// ps4libdoc's name for it, hashed to its NID (decision-8), else the function as given.
    pub name: String,
    pub firmware: String,
    /// The console path of the image in the store, and its sha256.
    pub source_path: String,
    pub sha256: String,
    /// Why the library is not measured, and what that leaves of it: the banner above its code.
    pub banner: String,
    #[serde(skip)]
    image: Value,
    #[serde(skip)]
    start: u64,
    /// Where an unexported function ends; `None` for an export, listed to its end.
    #[serde(skip)]
    end: Option<u64>,
}

/// Which call a card is of: the one line `n` of the listing makes, or call `call` of line `line`
/// of the C.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardFrom {
    Listing(usize),
    C { line: usize, call: usize },
}

/// A call's card (ABI-136.23): the callee's declaration as decomp is told it, and what it rests on.
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    /// The callee's library, and its NID or `fn_<address>`.
    pub library: String,
    pub function: String,
    pub name: String,
    /// `declared`, `pending`, `measured, not named`, `declared by libc`, `a proven thin wrapper`,
    /// `not measured`, `not exported` or `Ghidra's guess`.
    pub state: String,
    /// What the prototype rests on: its kind, mark and words, as the C marks it.
    pub said: crate::code::Said,
    /// The return and parameters; `None` where decomp was told nothing.
    pub signature: Option<atlas_decomp::ghidra_facts::Signature>,
    /// Its one line: the names/ doc, else FreeBSD's `.Nd` of its page.
    pub doc: Option<String>,
    /// Where the prototype came from, as its chip reads: `names/libSceTiny.yaml`,
    /// `FreeBSD 11 @ … · lib/libc/string/memcpy.3:46`.
    pub from: String,
    /// What following it says, or why it leads nowhere.
    pub follow: String,
    pub followable: bool,
}

/// A trial's key: the revision, the local's function and storage, and the parts tried.
type Trial = (u64, u64, String, String);

/// Which view of the code a token is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeView {
    Listing,
    C,
}

/// What a token of the code offers (ABI-136.24): `local`, `call`, `global`, `constant` or `none`,
/// a heading, and each thing it offers with its key. Only what applies is listed.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TokenMenu {
    pub kind: String,
    pub head: String,
    pub items: Vec<MenuItem>,
    /// For a local: what Customize variable shows.
    pub local: Option<LocalInfo>,
}

/// One thing a token offers: what the page does for it (`customize`, `value`, `uses`, `copy`,
/// `card`, `follow`, `name`, `global`), its label, a detail and its key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MenuItem {
    pub action: String,
    pub label: String,
    pub detail: String,
    pub key: String,
}

/// A local as Customize variable shows it: its storage (decomp's, not edited), its name and type
/// as the C declares them, the types it may be given from a list, the lines using it, and why an
/// array is not offered yet.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LocalInfo {
    pub name: String,
    pub storage: Storage,
    pub storage_words: String,
    pub ty: Option<String>,
    pub types: Vec<String>,
    pub uses: Vec<usize>,
    pub array: String,
    /// The source Apply writes with the name and type unless another is picked: the reading of
    /// the image at the local's line (owner, 2026-09-30); `None` where no address is known.
    pub source: Option<SourceLine>,
}

/// The type the C's declaration of the local `name` gives it: its declaration line's text before
/// the name, as decomp prints it.
fn declared_type(c: &Pseudo, name: &str) -> Option<String> {
    c.lines.iter().find_map(|l| {
        let text = l.text();
        let t = text.trim();
        let rest = t.strip_suffix(';')?;
        let at = rest.find(name)?;
        let after = rest[at + name.len()..].trim();
        let before = rest[..at].trim();
        (!before.is_empty()
            && (after.is_empty() || after.starts_with('['))
            && !before.contains(['=', '(', ')']))
        .then(|| {
            format!(
                "{before}{}",
                if after.is_empty() {
                    String::new()
                } else {
                    format!(" {after}")
                }
            )
        })
    })
}

/// Why `library` is not measured, and what that leaves of it (ABI-136.22).
pub fn unmeasured_banner(library: &str) -> String {
    let why = if atlas_generate::libc_report::LIBC_LIBRARIES.contains(&library) {
        "libc is FreeBSD's in orbsdk, built over libkernel, so ps4-abi measures and declares none \
         of it (decision-37)"
            .to_string()
    } else {
        format!(
            "measured/ holds no {library}.json; ps4-abi measures the Sony APIs open source cannot replace \
             (decision-37), and this library is not among those measured"
        )
    };
    format!(
        "{library} is not measured: {why}. Its code is read from your own image in the store, read \
         only: no steps, nothing of names/ or annotations/; its calls can be followed"
    )
}

/// Where a contradiction is, as a selection: its function and the parameter it names, or its
/// structure and the field it names, and what it says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FaultAt {
    pub tab: Tab,
    /// The parameter or the field it names.
    pub member: Option<usize>,
    pub message: String,
}

/// What a save did: each file, saved or refused, and the files it refused because they changed on
/// disk since they were read (ABI-98), which only a save confirming them overwrites.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Saved {
    pub results: Vec<(PathBuf, Result<(), String>)>,
    pub changed_on_disk: Vec<PathBuf>,
    pub message: String,
    /// Every contradiction that refused the current library's file, each with the step it is
    /// fixed in (ABI-136.19).
    pub faults: Vec<SaveFault>,
}

/// A contradiction a save was refused for, and where it is fixed: the function and its step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SaveFault {
    pub library: String,
    /// The function's NID, where the contradiction is in a function's entry.
    pub nid: Option<String>,
    /// `sceKernelUnlink · doc`.
    pub label: String,
    pub step: Option<crate::steps::Kind>,
    pub position: Option<usize>,
    pub code: String,
    pub message: String,
}

/// What a discard did: the names files whose unsaved edits were dropped, and a sentence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Discarded {
    pub files: Vec<PathBuf>,
    pub message: String,
}

/// Where the next address of a finding took the code, or the sample call a usage line names.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Pointed {
    Line { line: usize },
    Sample { sites: Sites, row: Option<usize> },
}

/// The name, the return type and the manual page's fields of a function's entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Head {
    pub name: Option<String>,
    /// Marked ready in names/ (ABI-104).
    pub ready: bool,
    pub unsure: bool,
    pub variadic: bool,
    pub doc: Option<String>,
    /// The manual page's errors, each `{code, text}` as names/ holds it (decision-33).
    pub errors: Vec<Value>,
    pub see_also: Vec<String>,
    pub returns: Option<String>,
    /// Whether a source backs the return type; `None` where none is written.
    pub returns_sourced: Option<bool>,
    pub returns_doc: Option<String>,
    /// What the manual page's RETURN VALUES says from the measurement, before `returns_doc`: lines
    /// nobody edits ([`atlas_generate::manuals::return_facts`]).
    pub returns_measured: Vec<String>,
    /// Every source of the entry, labelled ([`crate::cite::cite`]); each part a source backs, with
    /// that source; and the parts written with no source backing them (decision-18, decision-33).
    pub cited: Vec<Cited>,
    pub sourced: BTreeMap<String, Cited>,
    pub unsourced: Vec<String>,
}

/// Each part a source of `cited` backs, and that source.
pub fn sourced(cited: &[Cited]) -> BTreeMap<String, Cited> {
    let mut out = BTreeMap::new();
    for c in cited {
        for part in &c.parts {
            out.insert(part.clone(), c.clone());
        }
    }
    out
}

/// One parameter, declared or only measured, with its measurement and its suggestions.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Param {
    pub position: usize,
    /// The names entry, `None` for a position measured and not declared yet.
    pub declared: Option<Value>,
    /// The kinds of source on it, and the parts (name, type, doc) none backs (decision-18).
    pub sources: Vec<String>,
    pub unsourced: Vec<String>,
    /// Every source of the parameter, labelled, and each part a source backs, with that source.
    pub cited: Vec<Cited>,
    pub sourced: BTreeMap<String, Cited>,
    /// What was measured at the position.
    pub measure: String,
    pub suggestions: Vec<crate::Suggestion>,
    /// Where the argument reaches after arithmetic, and the ioctl structure it was stored into
    /// (ABI-144): context, weaker than a suggestion.
    pub derived: Vec<String>,
}

/// The parts of a function's own entry a person writes prose or a type for, each needing a source.
const HEAD_PARTS: &[&str] = &["returns", "doc", "returns_doc", "errors", "freebsd_page"];

fn head(entry: Option<&Value>, record: Option<&Value>, trees: &[Tree]) -> Head {
    let e = entry.cloned().unwrap_or(Value::Null);
    let cited = crate::cite::cited(&e, trees);
    let strings = |v: &Value, f: &dyn Fn(&Value) -> Option<&str>| -> Vec<String> {
        v.as_array()
            .into_iter()
            .flatten()
            .filter_map(f)
            .map(str::to_string)
            .collect()
    };
    let returns_sourced = e.get("returns").map(|_| {
        e["sources"].as_array().into_iter().flatten().any(|s| {
            s["for"]
                .as_array()
                .is_some_and(|f| f.contains(&"returns".into()))
        })
    });
    Head {
        name: e["function"].as_str().map(str::to_string),
        ready: e["ready"] == true,
        unsure: e["unsure"] == true,
        variadic: e["variadic"] == true,
        doc: e["doc"].as_str().map(str::to_string),
        errors: e["errors"].as_array().cloned().unwrap_or_default(),
        see_also: strings(&e["see_also"], &Value::as_str),
        returns: e["returns"].as_str().map(str::to_string),
        returns_sourced,
        returns_doc: e["returns_doc"].as_str().map(str::to_string),
        returns_measured: atlas_generate::manuals::return_facts(record),
        sourced: sourced(&cited),
        cited,
        unsourced: unbacked(&e, HEAD_PARTS),
    }
}

/// The parts of `parts` that `v` writes and none of its sources backs.
fn unbacked(v: &Value, parts: &[&str]) -> Vec<String> {
    let backed: Vec<&str> = v["sources"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|s| s["for"].as_array().into_iter().flatten())
        .filter_map(|p| p.as_str())
        .collect();
    parts
        .iter()
        .filter(|p| v.get(**p).is_some() && !backed.contains(p))
        .map(|p| p.to_string())
        .collect()
}

/// The kinds of source on a parameter or field, and the parts none backs (decision-18,
/// decision-24).
pub fn sources(v: &Value) -> (Vec<String>, Vec<String>) {
    let list = v["sources"].as_array().cloned().unwrap_or_default();
    let missing = unbacked(v, &["name", "type", "doc"]);
    let kinds = list
        .iter()
        .filter_map(|s| s["kind"].as_str().map(str::to_string))
        .collect();
    (kinds, missing)
}

/// The workbench: a session and everything a front end shows of it.
pub struct Workbench {
    /// Every library opened; the current one is what every action works on (doc-5 §3.6).
    pub session: Session,
    pub tab: Tab,
    /// The selected row of each list.
    pub selected: [usize; 2],
    /// The line of the code the cursor is on.
    pub code_cursor: usize,
    /// The function `[start, end)` of the current library the code shows in place of the selected
    /// one: an unexported function a call was followed into (ABI-74).
    pub unexported: Option<(u64, u64)>,
    /// A function of a library nothing measures the code shows in place of the selected one, read
    /// only (ABI-136.22): the current library and its selection stay as they were.
    pub unmeasured: Option<Unmeasured>,
    /// The image structure last named, whose source the next line asks (ABI-166).
    structure_named: Option<String>,
    /// Customize variable's C after, per pending value and the revision it was tried over
    /// (ABI-136.24).
    trials: RefCell<BTreeMap<Trial, Result<Arc<Pseudo>, String>>>,
    /// What narrows the function list: the search, the view and a set (ABI-129).
    pub search: String,
    pub view: View,
    pub set: Option<SetFilter>,
    /// A function a jump went to that the view, the search or the set hides, `(library, nid)`:
    /// listed while it is selected, the filters left as they were (ABI-137).
    pub followed: Option<(String, String)>,
    /// What narrows the layout list, and a layout a jump went to that it hides.
    pub layout_search: String,
    pub layout_view: LayoutView,
    pub layout_followed: Option<usize>,
    /// The progress groups folded in each list (ABI-105).
    pub collapsed: [BTreeSet<Group>; 2],
    /// The code (ABI-46), when an image was looked for.
    pub code: Option<Code>,
    /// The cross-references (ABI-65), when an index can be built.
    pub xrefs: Option<Xrefs>,
    /// The version selected beside a second one (ABI-120).
    pub compare: Option<Compare>,
    /// Each library's selected rows when it was left, restored when it is opened again.
    positions: BTreeMap<String, [usize; 2]>,
    /// The list's marks and the contradictions, per library, for one revision of each.
    marks: RefCell<BTreeMap<String, Arc<Marks>>>,
    /// How many times the marks were built: once per change, never per request.
    pub marks_built: Cell<usize>,
    layouts: RefCell<Option<Arc<Layouts>>>,
    /// How many times the layout list was built: once per change.
    pub layouts_built: Cell<usize>,
    /// FreeBSD's layout per library and key: reading one compiles a header.
    proposals: RefCell<BTreeMap<(String, String), Arc<Proposal>>>,
    /// The pinned mandoc a manual page is rendered by; `None` takes the settings'.
    mandoc: Option<PathBuf>,
}

impl Workbench {
    pub fn new(session: Session) -> Workbench {
        Workbench {
            session,
            tab: Tab::Functions,
            selected: [0, 0],
            code_cursor: 0,
            unexported: None,
            unmeasured: None,
            structure_named: None,
            trials: RefCell::new(BTreeMap::new()),
            search: String::new(),
            view: View::All,
            set: None,
            followed: None,
            layout_search: String::new(),
            layout_view: LayoutView::All,
            layout_followed: None,
            collapsed: Default::default(),
            code: None,
            xrefs: None,
            compare: None,
            positions: Default::default(),
            marks: RefCell::new(Default::default()),
            marks_built: Cell::new(0),
            layouts: RefCell::new(None),
            layouts_built: Cell::new(0),
            proposals: RefCell::new(Default::default()),
            mandoc: None,
        }
    }

    /// The same, rendering manual pages with the mandoc at `mandoc` rather than the settings'.
    pub fn with_mandoc(mut self, mandoc: &std::path::Path) -> Workbench {
        self.mandoc = Some(mandoc.to_path_buf());
        self
    }

    /// The same, with the code of the image each library was measured from.
    pub fn with_code(mut self, code: Code) -> Workbench {
        self.code = Some(code);
        self
    }

    /// The same, with the cross-references.
    pub fn with_xrefs(mut self, xrefs: Xrefs) -> Workbench {
        self.xrefs = Some(xrefs);
        self
    }

    /// The lists narrowed to `name`'s members, `(library, nid)` (ABI-129); [`Self::toggle_set`]
    /// widens them again.
    pub fn with_set(mut self, name: &str, members: BTreeSet<(String, String)>) -> Workbench {
        self.set = Some(SetFilter {
            name: name.to_string(),
            members,
            on: true,
        });
        self.settle();
        self.settle_layouts();
        self
    }

    // --- the function list (doc-5 §3.1) ----------------------------------------------------------

    /// Whether row `i` of `library`'s marks is the followed function, still selected (ABI-137).
    pub fn is_followed(&self, library: &str, i: usize, nid: &str) -> bool {
        library == self.session.library()
            && i == self.selected[0]
            && self
                .followed
                .as_ref()
                .is_some_and(|(l, n)| l == library && n == nid)
    }

    /// Whether the set is on and leaves function `nid` of `library` out.
    pub fn outside_set(&self, library: &str, nid: &str) -> bool {
        self.set
            .as_ref()
            .is_some_and(|s| s.on && !s.admits(library, nid))
    }

    /// The function list's rows and the contradictions, built again only when the current library
    /// changed or was edited since they were built.
    pub fn marks(&self) -> Arc<Marks> {
        if let Some(m) = self.marks.borrow().get(self.session.library()) {
            if m.is_for(&self.session) {
                return Arc::clone(m);
            }
        }
        let built = Arc::new(Marks::build(&self.session));
        self.marks_built.set(self.marks_built.get() + 1);
        self.marks
            .borrow_mut()
            .insert(self.session.library().to_string(), Arc::clone(&built));
        built
    }

    /// The marks of `library`, open in this session: the current one's built again when stale,
    /// another's as built for its revision, or `None` until [`Self::prepare_marks`] builds them.
    pub fn library_marks(&self, library: &str) -> Option<Arc<Marks>> {
        if library == self.session.library() {
            return Some(self.marks());
        }
        let m = self.marks.borrow().get(library).cloned()?;
        (Some(m.revision) == self.session.revision_of(library)).then_some(m)
    }

    /// Build the marks of every open library that has none for its revision, each while it is
    /// current (doc-5 §3.1). A library opened by a flow proposal is listed once this runs.
    pub fn prepare_marks(&mut self) -> Result<(), String> {
        let current = self.session.library().to_string();
        for library in self.session.libraries() {
            if library == current || self.library_marks(&library).is_some() {
                continue;
            }
            if self.session.switch_to(&library).is_ok() {
                self.marks();
                // The library left is open, so going back to it cannot fail.
                self.session.switch_to(&current)?;
            }
        }
        Ok(())
    }

    /// The rows of `marks` the filters admit, as indexes of every row, grouped by progress
    /// (ABI-105); a folded group's rows are left out.
    fn visible_in(&self, marks: &Marks) -> Vec<usize> {
        grouped(
            self.admitted(marks)
                .into_iter()
                .filter(|i| !self.collapsed[0].contains(&marks.rows[*i].group)),
            |i| (marks.rows[i].group, marks.rows[i].permille),
        )
    }

    /// The rows of `marks` the view, the search, the set and the compare admit, folded or not, in
    /// list order.
    pub fn admitted(&self, marks: &Marks) -> Vec<usize> {
        marks
            .rows
            .iter()
            .enumerate()
            .filter(|(i, r)| {
                // ABI-137: a function followed to is listed whatever hides it, while selected.
                self.is_followed(&marks.library, *i, &r.nid)
                    || (self.view.admits(r)
                        && (self.search.is_empty() || r.matches(&self.search))
                        // ABI-129: with a set on, only its functions.
                        && self
                            .set
                            .as_ref()
                            .is_none_or(|s| s.admits(&marks.library, &r.nid))
                        // ABI-120: in a compare, maybe only the functions that differ.
                        && self.compare.as_ref().is_none_or(|c| c.admits(&r.nid)))
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// Each group's heading and its rows shown, for one library's marks.
    fn grouped_entries(&self, library: &str, marks: &Marks) -> Vec<Entry> {
        let rows = self.visible_in(marks);
        let mut out = Vec::new();
        for group in Group::ALL {
            out.push(Entry::Group {
                library: library.to_string(),
                group,
            });
            out.extend(
                rows.iter()
                    .filter(|i| marks.rows[**i].group == group)
                    .map(|i| Entry::Row {
                        library: library.to_string(),
                        row: *i,
                    }),
            );
        }
        out
    }

    /// The library's progress in one line (ABI-105): ready / exhausted / total and the mean.
    pub fn progress_line(&self) -> String {
        self.marks().progress_line()
    }

    /// The rows of the function list the filters admit, as indexes of every row.
    pub fn visible(&self) -> Vec<usize> {
        self.visible_in(&self.marks())
    }

    /// The function list: with several libraries open, each under its heading, in name order, with
    /// the rows the filters admit (doc-5 §3.1); with one, its rows. Each library's rows under the
    /// heading of their progress group (ABI-105).
    pub fn entries(&self) -> Vec<Entry> {
        let libraries = self.session.libraries();
        if libraries.len() < 2 {
            let library = self.session.library().to_string();
            return self.grouped_entries(&library, &self.marks());
        }
        let mut out = Vec::new();
        for library in libraries {
            out.push(Entry::Library {
                library: library.clone(),
            });
            if let Some(m) = self.library_marks(&library) {
                out.extend(self.grouped_entries(&library, &m));
            }
        }
        out
    }

    /// How many of `library`'s rows in `group` the filters admit, folded or not.
    pub fn group_count(&self, library: &str, group: Group) -> usize {
        self.library_marks(library)
            .map(|m| {
                self.admitted(&m)
                    .into_iter()
                    .filter(|i| m.rows[*i].group == group)
                    .count()
            })
            .unwrap_or(0)
    }

    /// After the version looked at changed: the code starts again at the top.
    fn selection_changed(&mut self) {
        self.code_cursor = 0;
        self.unexported = None;
    }

    /// Keep the selection on a row the list shows: the first one when the selected is hidden.
    fn settle(&mut self) {
        let visible = self.visible();
        if !visible.contains(&self.selected[0]) {
            if let Some(first) = visible.first() {
                self.selected[0] = *first;
                self.selection_changed();
            }
        }
    }

    /// What decides which rows the lists show; a change of it, or of the selection, ends a followed
    /// row's exception (ABI-137).
    fn filters(&self) -> impl PartialEq {
        (
            self.session.library().to_string(),
            self.selected,
            self.view,
            self.search.clone(),
            self.set.as_ref().map(|s| s.on),
            self.layout_view,
            self.layout_search.clone(),
        )
    }

    /// `f` applied, and a followed row's exception ended where `f` changed the filters or the
    /// selection and did not itself follow somewhere (ABI-137).
    fn changing<R>(&mut self, f: impl FnOnce(&mut Workbench) -> R) -> R {
        let followed = (self.followed.clone(), self.layout_followed);
        let before = self.filters();
        let out = f(self);
        let now = (self.followed.clone(), self.layout_followed);
        if now != (None, None) && now == followed && self.filters() != before {
            self.followed = None;
            self.layout_followed = None;
            self.settle();
            self.settle_layouts();
        }
        out
    }

    /// Narrow the function list to the rows `search` is part of; empty for every row.
    pub fn set_search(&mut self, search: &str) {
        self.changing(|w| {
            w.search = search.to_string();
            w.settle();
        });
    }

    /// Narrow the function list to `view`.
    pub fn set_view(&mut self, view: View) -> String {
        self.changing(|w| {
            w.view = view;
            w.settle();
        });
        format!("view: {}", view.word())
    }

    /// Show only the set's functions and layouts, or every one again.
    pub fn toggle_set(&mut self) -> Result<String, String> {
        let tab = self.tab;
        self.changing(|w| {
            let Some(s) = w.set.as_mut() else {
                return Err("no set: open the workbench with a set".to_string());
            };
            s.on = !s.on;
            let what = match tab {
                Tab::Functions => ["only its functions", "every function"],
                Tab::Structures => ["only the layouts its functions reach", "every layout"],
            };
            let message = format!("set {}: {}", s.name, what[usize::from(!s.on)]);
            w.settle();
            w.settle_layouts();
            Ok(message)
        })
    }

    /// Fold or unfold `group` in `tab`'s list.
    pub fn toggle_group(&mut self, tab: Tab, group: Group) -> String {
        let t = tab.index();
        if !self.collapsed[t].remove(&group) {
            self.collapsed[t].insert(group);
        }
        let folded = self.collapsed[t].contains(&group);
        match tab {
            Tab::Functions => self.settle(),
            Tab::Structures => self.settle_layouts(),
        }
        format!(
            "{} {}",
            group.word(),
            if folded { "folded" } else { "unfolded" }
        )
    }

    /// Select function row `i` of the current library.
    pub fn select(&mut self, i: usize) {
        self.changing(|w| {
            w.tab = Tab::Functions;
            if i != w.selected[0] {
                w.selected[0] = i;
                w.selection_changed();
            }
        });
    }

    /// Move the selection `delta` rows among those the function list shows, across every library
    /// open: the filters skip the others, and a heading is no row.
    pub fn move_by(&mut self, delta: isize) -> Result<(), String> {
        self.changing(|w| {
            let rows: Vec<(String, usize)> = w
                .entries()
                .into_iter()
                .filter_map(|e| match e {
                    Entry::Row { library, row } => Some((library, row)),
                    Entry::Library { .. } | Entry::Group { .. } => None,
                })
                .collect();
            let library = w.session.library().to_string();
            // The rows are grouped, not in index order (ABI-105): the selected row itself.
            let at = rows
                .iter()
                .position(|(l, i)| *l == library && *i == w.selected[0])
                .or_else(|| rows.iter().position(|(l, _)| *l == library))
                .unwrap_or(0);
            let to = at
                .saturating_add_signed(delta)
                .min(rows.len().saturating_sub(1));
            let Some((to, i)) = rows.get(to).cloned() else {
                return Ok(());
            };
            if to != library {
                w.session.switch_to(&to)?;
                w.selected[0] = usize::MAX;
            }
            if i != w.selected[0] {
                w.selected[0] = i;
                w.selection_changed();
            }
            Ok(())
        })
    }

    /// The first row of the next or the previous group that shows one, in `tab`'s list.
    pub fn jump_group(&mut self, tab: Tab, forward: bool) -> Result<String, String> {
        let (rows, group_of): (Vec<usize>, Box<dyn Fn(usize) -> Group>) = match tab {
            Tab::Functions => {
                let m = self.marks();
                (self.visible(), Box::new(move |i| m.rows[i].group))
            }
            Tab::Structures => {
                let l = self.layouts();
                (self.layout_rows(), Box::new(move |i| l.rows[i].group))
            }
        };
        let current = self.selected[tab.index()];
        let here = rows.contains(&current).then(|| group_of(current));
        let order = |g: Group| Group::ALL.iter().position(|x| *x == g).unwrap_or(0);
        let firsts: Vec<(Group, usize)> = Group::ALL
            .into_iter()
            .filter_map(|g| rows.iter().find(|i| group_of(**i) == g).map(|i| (g, *i)))
            .collect();
        let pick = match here {
            Some(g) if forward => firsts.iter().find(|(x, _)| order(*x) > order(g)),
            Some(g) => firsts.iter().rev().find(|(x, _)| order(*x) < order(g)),
            None => firsts.first(),
        }
        .or(if forward {
            firsts.first()
        } else {
            firsts.last()
        });
        let Some((group, i)) = pick.copied() else {
            return Err("no group shows a row".into());
        };
        match tab {
            Tab::Functions => self.select(i),
            Tab::Structures => self.select_layout(i),
        }
        Ok(format!("group: {}", group.word()))
    }

    /// The NID of the selected function.
    pub fn selected_nid(&self) -> Option<String> {
        self.marks()
            .rows
            .get(self.selected[0])
            .map(|r| r.nid.clone())
    }

    /// The measured key of the selected structure; empty for an opaque one bound to none.
    pub fn selected_key(&self) -> Option<String> {
        self.session
            .structures()
            .get(self.selected[1])
            .map(|r| r.key.clone())
    }

    /// The parameters of the selected function, or the fields of the selected structure, as they
    /// stand, by the tab selected.
    pub fn members(&self) -> Vec<Value> {
        let (section, index, key) = match self.tab {
            Tab::Functions => (
                "functions",
                self.selected_nid()
                    .and_then(|n| self.session.function_entry(&n)),
                "params",
            ),
            Tab::Structures => (
                "structures",
                self.selected_key()
                    .and_then(|k| self.session.structure_entry(&k)),
                "fields",
            ),
        };
        index
            .and_then(|i| self.session.names()[section][i][key].as_array().cloned())
            .unwrap_or_default()
    }

    // --- jumps (doc-5 §3.6, ABI-137); the way back is the front end's (ABI-136.15) -----------------

    /// Make `library` current; its list starts where the person left it, else at the top.
    pub fn open_library(&mut self, library: &str) -> Result<String, String> {
        let (left, at) = (self.session.library().to_string(), self.selected);
        self.session.switch_to(library)?;
        self.positions.insert(left, at);
        self.unmeasured = None;
        self.tab = Tab::Functions;
        self.selected = self.positions.get(library).copied().unwrap_or([0, 0]);
        self.selection_changed();
        self.settle();
        self.settle_layouts();
        self.prepare_marks()?;
        Ok(format!("{library} opened"))
    }

    /// The next library open, by name.
    pub fn next_library(&mut self) -> Result<String, String> {
        let all = self.session.libraries();
        if all.len() < 2 {
            return Err("one library open: a jump into another opens it".into());
        }
        let at = all
            .iter()
            .position(|l| l == self.session.library())
            .unwrap_or(0);
        let next = all[(at + 1) % all.len()].clone();
        self.open_library(&next)
    }

    /// Show function row `i` even where the filters hide it, without changing them: it is listed
    /// while it is selected (ABI-137).
    fn reveal(&mut self, i: usize) {
        self.followed = None;
        if !self.visible().contains(&i) {
            let nid = self.marks().rows.get(i).map(|r| r.nid.clone());
            self.followed = nid.map(|n| (self.session.library().to_string(), n));
        }
    }

    /// Open `library` at the function `nid`. A NID the library does not export is refused, and the
    /// person stays where they were.
    pub fn jump_to(&mut self, library: &str, nid: &str) -> Result<String, String> {
        let left = self.session.library().to_string();
        self.session.switch_to(library)?;
        let Some(i) = self.session.functions().iter().position(|r| r.nid == nid) else {
            // The library left is open, so going back to it cannot fail.
            self.session.switch_to(&left)?;
            return Err(format!("{library} measures no function {nid}"));
        };
        self.unexported = None;
        self.unmeasured = None;
        self.tab = Tab::Functions;
        self.selected[0] = i;
        self.selected[1] = 0;
        self.selection_changed();
        self.reveal(i);
        self.settle_layouts();
        let name = self.session.functions()[i]
            .name
            .clone()
            .or_else(|| self.session.known_name(nid).map(|k| k.name.clone()))
            .unwrap_or_else(|| nid.to_string());
        self.prepare_marks()?;
        Ok(format!("{library}: {name}"))
    }

    /// Where a call leads, never gone to (ABI-136.15): an export of this library, an import by the
    /// library it names, which must measure it, or a function start the image does not export.
    pub fn place_of(&self, jump: &atlas_decomp::listing::Jump) -> Result<Followed, String> {
        use atlas_decomp::listing::Jump;
        let shown_unmeasured = self.unmeasured.as_ref();
        let here = shown_unmeasured
            .map_or_else(|| self.session.library().to_string(), |u| u.library.clone());
        match jump {
            Jump::Local(to) => Err(format!("{to:#x} is a branch, not a function")),
            Jump::Address(to) => Err(format!(
                "{to:#x} is no export and no function start .eh_frame lists: nowhere to go"
            )),
            Jump::Function {
                address, callers, ..
            } => {
                // A label is a person's name for the current library's image, and no other's.
                let label = shown_unmeasured
                    .is_none()
                    .then(|| self.session.label(*address))
                    .flatten();
                let shown = label.map_or_else(
                    || format!("fn_{address:x}"),
                    |l| format!("{l} (fn_{address:x})"),
                );
                Ok(Followed::Place {
                    library: here.clone(),
                    function: format!("fn_{address:x}"),
                    message: format!(
                        "{here}: {shown}, not exported, {callers} site(s) of the image call it"
                    ),
                })
            }
            Jump::Export { nids, .. } if shown_unmeasured.is_some() => {
                let nid = nids.first().ok_or("an export with no NID")?;
                self.unmeasured_place(&here, nid)
                    .map(Self::unmeasured_followed)
            }
            Jump::Export { nids, .. } => {
                let measured = &self.session.measured()["functions"];
                let nid = nids
                    .iter()
                    .find(|n| measured.get(n.as_str()).is_some())
                    .ok_or_else(|| format!("{here} measures none of {}", nids.join(", ")))?;
                let name = self
                    .session
                    .functions()
                    .into_iter()
                    .find(|r| &r.nid == nid)
                    .and_then(|r| r.name)
                    .or_else(|| self.session.known_name(nid).map(|k| k.name.clone()))
                    .unwrap_or_else(|| nid.clone());
                Ok(Followed::Place {
                    library: here.clone(),
                    function: nid.clone(),
                    message: format!("{here}: {name}"),
                })
            }
            Jump::Import { nid, library } => {
                let library = library
                    .clone()
                    .ok_or_else(|| format!("the import {nid} names no library"))?;
                let Some((measured, names)) = self.session.library_parts(&library) else {
                    // ABI-136.22: its code is read from the store's image, read-only.
                    return self
                        .unmeasured_place(&library, nid)
                        .map(Self::unmeasured_followed);
                };
                if measured["functions"].get(nid.as_str()).is_none() {
                    return Err(format!("{library} measures no function {nid}"));
                }
                let name = names["functions"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|e| e["function"].as_str())
                    .find(|n| atlas_choices::names::nid(n) == *nid)
                    .unwrap_or(nid);
                Ok(Followed::Place {
                    message: format!("{library}: {name}"),
                    library,
                    function: nid.clone(),
                })
            }
        }
    }

    /// Show `function` of `library`, as a URL names it (ABI-136.15): an export by its NID, selected in
    /// the list, or `fn_<address>`, an unexported function start listed in place of the selection.
    /// A function of a library nothing measures (ABI-136.22) is shown read-only in place of the
    /// selection, the current library left as it was.
    pub fn show(&mut self, library: &str, function: &str) -> Result<(), String> {
        if !self.is_measured(library) {
            self.unmeasured = Some(self.unmeasured_place(library, function)?);
            return Ok(());
        }
        self.unmeasured = None;
        if library != self.session.library() {
            self.open_library(library)?;
        }
        if let Some(hex) = function.strip_prefix("fn_") {
            let start = u64::from_str_radix(hex, 16)
                .map_err(|_| format!("{function} is no function start: fn_<hex address>"))?;
            let code = self.code.as_ref().ok_or(Self::NO_CODE)?;
            let (end, _) = code.unexported(&self.session, start)?.ok_or_else(|| {
                format!("{library} has no unexported function starting at {start:#x}")
            })?;
            self.unexported = Some((start, end));
            return Ok(());
        }
        let i = self
            .marks()
            .rows
            .iter()
            .position(|r| r.nid == function)
            .ok_or_else(|| format!("{library} measures no function {function}"))?;
        self.select(i);
        self.unexported = None;
        Ok(())
    }

    /// Whether measured/ holds `library`: open, or readable from the session's catalog.
    pub fn is_measured(&self, library: &str) -> bool {
        library == self.session.library()
            || self.session.libraries().iter().any(|l| l == library)
            || self.session.library_parts(library).is_some()
    }

    /// The firmware of the image the code shows: an unmeasured library's, else the current
    /// library's selected one.
    fn firmware_shown(&self) -> String {
        if let Some(u) = &self.unmeasured {
            return u.firmware.clone();
        }
        self.session
            .shown_measured()
            .ok()
            .and_then(|m| m["image"]["firmware"].as_str().map(str::to_string))
            .unwrap_or_else(|| self.session.selection().firmware.clone())
    }

    /// `function` of `library`, which nothing measures, in the image the store holds of it for the
    /// firmware shown (ABI-136.22): an export found by its NID in the image's own export table, or
    /// `fn_<address>` a function start `.eh_frame` lists that it does not export. Refused where the
    /// store holds no such image, or the image no such function.
    pub fn unmeasured_place(&self, library: &str, function: &str) -> Result<Unmeasured, String> {
        let code = self.code.as_ref().ok_or(Self::NO_CODE)?;
        let image = code.unmeasured(&self.session, library, &self.firmware_shown())?;
        let (start, end) = if let Some(hex) = function.strip_prefix("fn_") {
            let start = u64::from_str_radix(hex, 16)
                .map_err(|_| format!("{function} is no function start: fn_<hex address>"))?;
            let (end, _) = code
                .unexported_of(&self.session, &image, start)?
                .ok_or_else(|| {
                    format!("{library} has no unexported function starting at {start:#x}")
                })?;
            (start, Some(end))
        } else {
            let start = code
                .export_address(&self.session, &image, function)?
                .ok_or_else(|| {
                    format!("{library}'s image exports no function {function}: nowhere to go")
                })?;
            (start, None)
        };
        let field = |k: &str| image["image"][k].as_str().unwrap_or("").to_string();
        Ok(Unmeasured {
            library: library.to_string(),
            function: function.to_string(),
            name: code
                .known_name(&image, function)
                .unwrap_or_else(|| function.to_string()),
            firmware: field("firmware"),
            source_path: field("source_path"),
            sha256: field("sha256"),
            banner: unmeasured_banner(library),
            image,
            start,
            end,
        })
    }

    /// Where following leads into a function of a library nothing measures.
    fn unmeasured_followed(u: Unmeasured) -> Followed {
        Followed::Place {
            message: format!(
                "{}: {}, not measured: its code, read-only",
                u.library, u.name
            ),
            library: u.library,
            function: u.function,
        }
    }

    /// Where line `line` of the listing shown leads: a branch to its target's line, a call or a named
    /// address to its function's place, in another library if it is an import (doc-5 §3.3). Nothing
    /// changes: the place is answered, not gone to (ABI-136.15).
    pub fn follow(&self, line: usize) -> Result<Followed, String> {
        use atlas_decomp::listing::Jump;
        let lines = self.code_lines()?;
        let jump = lines
            .get(line)
            .and_then(|l| l.jump.clone())
            .ok_or("nothing to follow on this line")?;
        match jump {
            Jump::Local(to) => match lines.iter().position(|l| l.address == Some(to)) {
                Some(i) => Ok(Followed::Line { line: i }),
                None => Err(format!("{to:#x} is not in this listing")),
            },
            jump => self.place_of(&jump),
        }
    }

    /// Where call `call` of line `line` of the C shown leads (its `calls`, in order), read by the
    /// decompiler if it was not yet; nothing changes.
    pub fn follow_c(&self, line: usize, call: usize) -> Result<Followed, String> {
        self.place_of(&self.jump_c(line, call)?)
    }

    /// Where call `call` of line `line` of the C shown leads.
    fn jump_c(&self, line: usize, call: usize) -> Result<atlas_decomp::listing::Jump, String> {
        let pseudo = self.decompile_shown()?;
        let Some(l) = pseudo.lines.get(line) else {
            return Err("no such line of the C".into());
        };
        let Some(c) = l.calls.get(call) else {
            return Err(format!("line {line} of the C names no call {call}"));
        };
        c.jump.clone().ok_or_else(|| {
            format!(
                "{}: nowhere to go, it is no export, import or function start of the image",
                c.name
            )
        })
    }

    /// Where line `line` of the listing shown calls, or names a function.
    fn jump_listing(&self, line: usize) -> Result<atlas_decomp::listing::Jump, String> {
        use atlas_decomp::listing::Jump;
        let jump = self
            .code_lines()?
            .get(line)
            .and_then(|l| l.jump.clone())
            .ok_or("nothing is called on this line")?;
        match jump {
            Jump::Local(_) => Err("a branch: no function is called on this line".into()),
            j => Ok(j),
        }
    }

    /// The card of what a call leads to (ABI-136.23): the callee's declaration as decomp is told
    /// it, by the one precedence ([`Code::function_at`]), in the callee's own library as follow
    /// resolves it, with where it came from, its one line and its state. Nothing changes.
    pub fn card(&self, from: CardFrom) -> Result<Card, String> {
        use atlas_decomp::ghidra_facts::{From as FactFrom, Prototype};
        use atlas_decomp::listing::Jump;
        let jump = match from {
            CardFrom::Listing(line) => self.jump_listing(line)?,
            CardFrom::C { line, call } => self.jump_c(line, call)?,
        };
        let place = self.place_of(&jump);
        let (library, function, follow) = match &place {
            Ok(Followed::Place {
                library,
                function,
                message,
            }) => (library.clone(), function.clone(), message.clone()),
            Ok(Followed::Line { .. }) => return Err("a branch, not a call".into()),
            Err(why) => {
                let (library, function) = match &jump {
                    Jump::Import { nid, library } => {
                        (library.clone().unwrap_or_default(), nid.clone())
                    }
                    _ => (self.session.library().to_string(), String::new()),
                };
                (library, function, why.clone())
            }
        };
        let code = self.code.as_ref().ok_or(Self::NO_CODE)?;
        let image = match &self.unmeasured {
            Some(u) => u.image.clone(),
            None => self.session.shown_measured()?.clone(),
        };
        let f = code.function_at(&self.session, &image, &jump)?;
        let said = f.as_ref().map_or_else(
            || crate::code::Said::Guess("decomp knows no function there by a name".into()),
            crate::code::Said::of,
        );
        let signature = f.as_ref().and_then(|f| f.prototype.signature());
        let parts = self.session.library_parts(&library);
        let entry = parts.as_ref().and_then(|(_, names)| {
            names["functions"]
                .as_array()?
                .iter()
                .find(|e| {
                    e["function"]
                        .as_str()
                        .is_some_and(|n| atlas_choices::names::nid(n) == function)
                })
                .cloned()
        });
        // Its name in its own library's names/, else as decomp knows it.
        let name = entry
            .as_ref()
            .and_then(|e| e["function"].as_str().map(str::to_string))
            .or_else(|| f.as_ref().map(|f| f.name.clone()))
            .unwrap_or_else(|| function.clone());
        let prototype = f.as_ref().map(|f| &f.prototype);
        let (from_chip, doc) = match prototype {
            Some(Prototype::Ours { from, .. }) => (
                match from {
                    FactFrom::Measured => format!("measured/{library}.json (decision-14)"),
                    _ => format!("names/{library}.yaml"),
                },
                entry
                    .as_ref()
                    .and_then(|e| e["doc"].as_str().map(str::to_string)),
            ),
            Some(Prototype::Libc { declaration, .. })
            | Some(Prototype::LibcUnchecked { declaration, .. }) => (
                format!("{} · {}", declaration.tree, declaration.page),
                self.session.freebsd_one_line(&name),
            ),
            Some(Prototype::Wrapper { source, .. }) => (source.clone(), None),
            Some(Prototype::Guess { .. }) | None => ("Ghidra's guess (ABI-131)".into(), None),
        };
        let state = if matches!(jump, Jump::Function { .. }) {
            "not exported"
        } else if parts.is_none() {
            "not measured"
        } else {
            match prototype {
                Some(Prototype::Ours {
                    from: FactFrom::Names,
                    ..
                }) => "declared",
                Some(Prototype::Ours {
                    from: FactFrom::NamesPending,
                    ..
                }) => "pending",
                Some(Prototype::Ours {
                    from: FactFrom::Measured,
                    ..
                }) => "measured, not named",
                Some(Prototype::Libc { .. }) => "declared by libc",
                Some(Prototype::LibcUnchecked { .. }) => "not measured",
                Some(Prototype::Wrapper { .. }) => "a proven thin wrapper",
                Some(Prototype::Guess { .. }) | None => "Ghidra's guess",
            }
        };
        Ok(Card {
            library,
            function,
            name,
            state: state.to_string(),
            said,
            signature,
            doc,
            from: from_chip,
            follow,
            followable: place.is_ok(),
        })
    }

    /// What can be done with token `token` of line `line` of the code shown (ABI-136.24), each with
    /// its key: a local, a call, a global, a constant, or nothing. The C is read by decomp if it
    /// was not yet; nothing changes.
    pub fn token_menu(
        &self,
        view: CodeView,
        line: usize,
        token: usize,
    ) -> Result<TokenMenu, String> {
        use atlas_decomp::decomp::TokenKind;
        use atlas_decomp::listing::{Jump, SpanKind};
        let item = |action: &str, label: &str, detail: String, key: &str| MenuItem {
            action: action.into(),
            label: label.into(),
            detail,
            key: key.into(),
        };
        let copy = |text: &str| item("copy", "Copy", text.to_string(), "c");
        let call_items = |text: &str, jump: Option<&Jump>| -> (String, Vec<MenuItem>) {
            let place = jump.map(|j| self.place_of(j));
            let mut items = vec![item(
                "card",
                "Show the declaration",
                "the call card".into(),
                "K",
            )];
            match &place {
                Some(Ok(Followed::Place { message, .. })) => {
                    items.push(item("follow", "Follow it", message.clone(), "Enter"))
                }
                Some(Err(why)) => items.push(item("follow", "Follow it", why.clone(), "Enter")),
                _ => {}
            }
            if matches!(jump, Some(Jump::Function { .. })) {
                items.push(item(
                    "name",
                    "Name it",
                    "an unexported start, in annotations/".into(),
                    "n",
                ));
            }
            items.push(copy(text));
            (format!("{text} · a call"), items)
        };
        let menu =
            |kind: &str, head: String, items: Vec<MenuItem>, local: Option<LocalInfo>| TokenMenu {
                kind: kind.into(),
                head,
                items,
                local,
            };
        match view {
            CodeView::Listing => {
                let lines = self.code_lines()?;
                let l = lines.get(line).ok_or("no such line of the listing")?;
                let s = l
                    .spans
                    .get(token)
                    .ok_or_else(|| format!("line {line} has no token {token}"))?;
                Ok(match s.kind {
                    SpanKind::Name | SpanKind::Label
                        if l.jump
                            .as_ref()
                            .is_some_and(|j| !matches!(j, Jump::Local(_))) =>
                    {
                        let (head, items) = call_items(&s.text, l.jump.as_ref());
                        menu("call", head, items, None)
                    }
                    SpanKind::Immediate => menu(
                        "constant",
                        format!("{} · a constant", s.text),
                        vec![copy(&s.text)],
                        None,
                    ),
                    _ => menu("none", s.text.clone(), Vec::new(), None),
                })
            }
            CodeView::C => {
                let c = self.decompile_shown()?;
                let l = c.lines.get(line).ok_or("no such line of the C")?;
                let t = l
                    .tokens
                    .get(token)
                    .ok_or_else(|| format!("line {line} has no token {token}"))?;
                if let Some(storage) = t.local {
                    let mut items = vec![item(
                        "customize",
                        "Customize variable…",
                        "name and type, in annotations/".into(),
                        "y",
                    )];
                    if t.value.is_some() {
                        items.push(item(
                            "value",
                            "Name this value only",
                            "one value of a merged local (ABI-156)".into(),
                            "v",
                        ));
                    }
                    items.push(item(
                        "uses",
                        "Show every use",
                        "its lines in this function".into(),
                        "u",
                    ));
                    items.push(copy(&t.text));
                    let uses = c
                        .lines
                        .iter()
                        .enumerate()
                        .filter(|(_, l)| l.tokens.iter().any(|x| x.local == Some(storage)))
                        .map(|(i, _)| i)
                        .collect();
                    let ty = declared_type(&c, &t.text);
                    let target = Target::LocalSource {
                        function: c.address,
                        storage,
                        part: Part::Name,
                    };
                    let source = self
                        .reading_pick(&target)
                        .and_then(|p| self.annotation_source(&target, &p).ok())
                        .map(|(s, _)| SourceLine {
                            cited: crate::cite::cite(&s, self.session.freebsd_trees()),
                            target,
                        });
                    let local = LocalInfo {
                        source,
                        name: t.text.clone(),
                        storage,
                        storage_words: storage.to_string(),
                        ty,
                        types: self.known_types(),
                        uses,
                        array: "an array of: `<type> [n]`, n elements; a stack local is mapped \
                                there before the first decompile (ABI-166)"
                            .into(),
                    };
                    return Ok(menu(
                        "local",
                        format!("{} · a local, {storage}", t.text),
                        items,
                        Some(local),
                    ));
                }
                if t.global.is_some() {
                    return Ok(menu(
                        "global",
                        format!("{} · a global", t.text),
                        vec![
                            item("global", "Its structure or range", "as G does".into(), "G"),
                            copy(&t.text),
                        ],
                        None,
                    ));
                }
                Ok(match t.kind {
                    TokenKind::Function => {
                        let call = l.calls.iter().find(|k| k.name == t.text);
                        let (head, items) = call_items(&t.text, call.and_then(|k| k.jump.as_ref()));
                        menu("call", head, items, None)
                    }
                    TokenKind::Constant => menu(
                        "constant",
                        format!("{} · a constant", t.text),
                        vec![copy(&t.text)],
                        None,
                    ),
                    _ => menu("none", t.text.clone(), Vec::new(), None),
                })
            }
        }
    }

    /// The types a local may be given from a list: every type names/ spells or defines, the C's
    /// fixed-width ones, and the image's structures in annotations/.
    fn known_types(&self) -> Vec<String> {
        let mut out: BTreeSet<String> = [
            "int8_t",
            "uint8_t",
            "int16_t",
            "uint16_t",
            "int32_t",
            "uint32_t",
            "int64_t",
            "uint64_t",
            "size_t",
            "char",
            "void *",
            "char *",
            "const char *",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let names = self.session.names();
        for f in names["functions"].as_array().into_iter().flatten() {
            for p in f["params"].as_array().into_iter().flatten() {
                if let Some(t) = p["type"].as_str() {
                    out.insert(t.to_string());
                }
            }
        }
        for s in names["structures"].as_array().into_iter().flatten() {
            if let Some(n) = s["structure"].as_str() {
                out.insert(n.to_string());
                out.insert(format!("{n} *"));
            }
        }
        // ABI-166: this image's own structures, from annotations/.
        let image = match &self.unmeasured {
            Some(u) => Some(u.image.clone()),
            None => self.session.shown_measured().ok().cloned(),
        };
        if let Some(Some(Ok(a))) = image.map(|m| self.session.annotations_for(&m)) {
            for s in a.structures {
                out.insert(format!("struct {}", s.name));
            }
        }
        out.into_iter().collect()
    }

    /// Go to the entry of contradiction `i`: its function, at the parameter it names, or its
    /// structure, at the field it names (doc-5 §6).
    pub fn goto_fault(&mut self, i: usize) -> Result<FaultAt, String> {
        let faults = self.marks().faults.clone();
        let f = faults
            .get(i)
            .ok_or("no contradiction: nothing blocks a save")?;
        let place = crate::marks::place(&self.session, &f.at)
            .ok_or_else(|| format!("{} is no entry of names/: {}", f.at, f.message))?;
        let (tab, member) = match place {
            FaultPlace::Function { nid, param } => {
                let row = self
                    .marks()
                    .rows
                    .iter()
                    .position(|r| r.nid == nid)
                    .ok_or_else(|| format!("{}: no function measured under that name", f.at))?;
                self.reveal(row);
                self.tab = Tab::Functions;
                self.selected[0] = row;
                (Tab::Functions, param)
            }
            FaultPlace::Structure { name } => {
                let row = self
                    .session
                    .structures()
                    .iter()
                    .position(|r| r.name.as_deref() == Some(name.as_str()))
                    .ok_or_else(|| format!("{}: no structure bound under that name", f.at))?;
                self.reveal_layout(row);
                self.tab = Tab::Structures;
                self.selected[1] = row;
                let field =
                    f.at.split_once(".fields[")
                        .and_then(|(_, r)| r.split(']').next())
                        .and_then(|i| i.parse::<usize>().ok());
                (Tab::Structures, field)
            }
        };
        self.unexported = None;
        Ok(FaultAt {
            tab,
            member,
            message: format!("{}: {} — {}", f.at, f.code, f.message),
        })
    }

    // --- saving (ABI-98) ----------------------------------------------------------------------------

    /// Every changed library written where check accepts it, each refusal named by its file. ⚠ A
    /// file changed on disk since it was read is overwritten only where `confirmed` names it: the
    /// refusal says so, and [`Saved::changed_on_disk`] lists the files to confirm.
    pub fn save(&mut self, confirmed: &[PathBuf]) -> Saved {
        let results: Vec<(PathBuf, Result<(), String>)> = self
            .session
            .save_all_overwriting(confirmed)
            .into_iter()
            .map(|(p, r)| (p, r.map_err(|e| e.0)))
            .collect();
        if results.is_empty() {
            return Saved {
                results,
                changed_on_disk: Vec::new(),
                message: "nothing changed: nothing to save".into(),
                faults: Vec::new(),
            };
        }
        let own = PathBuf::from(self.session.names_file());
        let refused = results.iter().any(|(p, r)| {
            *p == own
                && r.as_ref()
                    .is_err_and(|e| !e.contains(crate::CHANGED_ON_DISK))
        });
        let faults = if refused {
            self.save_faults()
        } else {
            Vec::new()
        };
        let changed_on_disk = results
            .iter()
            .filter(|(_, r)| {
                r.as_ref()
                    .is_err_and(|e| e.contains(crate::CHANGED_ON_DISK))
            })
            .map(|(p, _)| p.clone())
            .collect();
        let message = results
            .iter()
            .map(|(path, r)| match r {
                Ok(()) => format!("saved {}", path.display()),
                Err(e) => e.clone(),
            })
            .collect::<Vec<_>>()
            .join(" · ");
        Saved {
            results,
            changed_on_disk,
            message,
            faults,
        }
    }

    /// The current library's contradictions, each with the step of its function it is fixed in.
    fn save_faults(&self) -> Vec<SaveFault> {
        use crate::steps::Kind;
        let library = self.session.library().to_string();
        let names = self.session.names();
        let sizes = atlas_choices::names::structure_sizes(names, self.session.measured());
        let entry = |n: &str| {
            self.session
                .function_entry(n)
                .map(|e| &names["functions"][e])
        };
        self.marks()
            .faults
            .iter()
            .map(|f| {
                let (nid, param) = match crate::marks::place(&self.session, &f.at) {
                    Some(FaultPlace::Function { nid, param }) => (Some(nid), param),
                    _ => (None, None),
                };
                let part = f
                    .message
                    .strip_prefix("no source backs the ")
                    .and_then(|r| r.split(':').next())
                    .unwrap_or("");
                let (step, position) = match (nid.as_deref(), param) {
                    (None, _) => (None, None),
                    (Some(n), Some(i)) => {
                        let params = entry(n)
                            .and_then(|e| e["params"].as_array().cloned())
                            .unwrap_or_default();
                        let at = atlas_choices::names::integer_positions(&params, &sizes)
                            .get(i)
                            .copied()
                            .flatten()
                            .map(|p| p as usize);
                        (Some(Kind::Param), at)
                    }
                    (Some(_), None) => (
                        Some(match part {
                            "returns" => Kind::Returns,
                            "doc" | "freebsd_page" => Kind::Doc,
                            "returns_doc" | "errors" => Kind::Errors,
                            "arity" => Kind::Arity,
                            "function" => Kind::Name,
                            _ if f.at.contains(".arity") => Kind::Arity,
                            _ => Kind::Ready,
                        }),
                        None,
                    ),
                };
                let function = nid.as_deref().map_or_else(
                    || f.at.clone(),
                    |n| {
                        entry(n)
                            .and_then(|e| e["function"].as_str())
                            .unwrap_or(n)
                            .to_string()
                    },
                );
                let what = match (step, position) {
                    (Some(Kind::Param), Some(p)) => format!("arg {p}"),
                    (Some(k), _) => serde_json::to_value(k)
                        .ok()
                        .and_then(|v| v.as_str().map(|s| s.replace('_', " ")))
                        .unwrap_or_default(),
                    (None, _) => f.code.to_string(),
                };
                SaveFault {
                    library: library.clone(),
                    label: format!("{function} · {what}"),
                    nid,
                    step,
                    position,
                    code: f.code.to_string(),
                    message: f.message.clone(),
                }
            })
            .collect()
    }

    /// Every unsaved edit dropped, each names file read again as it is on disk (ABI-136.6): what was
    /// dropped, and a sentence saying so. Nothing is written.
    pub fn discard(&mut self) -> Result<Discarded, String> {
        let files = self.session.discard_all()?;
        let message = if files.is_empty() {
            "nothing changed: nothing to discard".to_string()
        } else {
            files
                .iter()
                .map(|p| format!("discarded the edits of {}", p.display()))
                .collect::<Vec<_>>()
                .join(" · ")
        };
        Ok(Discarded { files, message })
    }

    // --- the code (ABI-46, ABI-74, ABI-82) -----------------------------------------------------------

    const NO_CODE: &'static str =
        "no module cache was looked in: the code is shown where the store's modules are";

    /// The listing of the function shown: the unexported one entered, else the selected one; or why
    /// there is none.
    pub fn code_lines(&self) -> Result<Vec<atlas_decomp::listing::Line>, String> {
        let code = self.code.as_ref().ok_or(Self::NO_CODE)?;
        if let Some(u) = &self.unmeasured {
            return match u.end {
                Some(end) => code.range_lines_of(&self.session, &u.image, u.start, end),
                None => code.export_lines(&self.session, &u.image, &u.function),
            };
        }
        if let Some((start, end)) = self.unexported {
            return code.range_lines(&self.session, start, end);
        }
        let nid = self.selected_nid().ok_or("no function selected")?;
        code.lines(&self.session, &nid)
    }

    /// The unexported function `[start, end)` of the current library listed in place of the
    /// selected one (ABI-74). A function that does not list is refused.
    pub fn enter_unexported(
        &mut self,
        start: u64,
        end: u64,
        callers: usize,
    ) -> Result<String, String> {
        let code = self.code.as_ref().ok_or(Self::NO_CODE)?;
        code.range_lines(&self.session, start, end)?;
        self.unexported = Some((start, end));
        self.unmeasured = None;
        self.code_cursor = 0;
        let shown = self.session.label(start).map_or_else(
            || format!("fn_{start:x}"),
            |l| format!("{l} (fn_{start:x})"),
        );
        Ok(format!(
            "{}: {shown}, not exported, {callers} site(s) of the image call it",
            self.session.library()
        ))
    }

    /// The address of the function the code shows: the unexported one entered, else the selected
    /// export.
    pub fn shown_address(&self) -> Result<u64, String> {
        if let Some(u) = &self.unmeasured {
            return Ok(u.start);
        }
        if let Some((start, _)) = self.unexported {
            return Ok(start);
        }
        let nid = self.selected_nid().ok_or("no function selected")?;
        self.session.record(&nid)["address"]
            .as_str()
            .and_then(|a| u64::from_str_radix(a.trim_start_matches("0x"), 16).ok())
            .ok_or_else(|| {
                format!(
                    "measured/ records no address for {nid} at {}",
                    self.session.selection().tag()
                )
            })
    }

    /// The shown function's C as read so far, or why there is none; `None` until
    /// [`Self::decompile_shown`] reads it. Never runs the decompiler.
    pub fn c(&self) -> Option<Result<Arc<Pseudo>, String>> {
        let Some(code) = self.code.as_ref() else {
            return Some(Err(Self::NO_CODE.into()));
        };
        if let Some(u) = &self.unmeasured {
            return code.decompiled_of(&self.session, &u.image, u.start);
        }
        match self.shown_address() {
            Ok(at) => code.decompiled(&self.session, at),
            Err(e) => Some(Err(e)),
        }
    }

    /// The shown function's C, read by the decompiler when it was not yet (decision-25).
    pub fn decompile_shown(&self) -> Result<Arc<Pseudo>, String> {
        let code = self.code.as_ref().ok_or(Self::NO_CODE)?;
        if let Some(u) = &self.unmeasured {
            return code.decompile_of(&self.session, &u.image, u.start);
        }
        code.decompile(&self.session, self.shown_address()?)
    }

    /// The unexported function a label is for: the one line `line` of the listing calls, else the
    /// one listed (ABI-76); refused where the image lists no function start there it does not
    /// export.
    pub fn label_target(&self, line: usize) -> Result<u64, String> {
        use atlas_decomp::listing::Jump;
        let called = self.code_lines().ok().and_then(|lines| {
            match lines.get(line).and_then(|l| l.jump.clone()) {
                Some(Jump::Function { address, .. }) => Some(address),
                _ => None,
            }
        });
        self.labelable(called)
    }

    /// As [`Self::label_target`], for line `line` of the C: the first unexported function it calls.
    pub fn label_target_c(&self, line: usize) -> Result<u64, String> {
        use atlas_decomp::listing::Jump;
        let called = self.c().and_then(Result::ok).and_then(|p| {
            p.lines.get(line).and_then(|l| {
                l.calls.iter().find_map(|c| match c.jump {
                    Some(Jump::Function { address, .. }) => Some(address),
                    _ => None,
                })
            })
        });
        self.labelable(called)
    }

    /// The local token `token` of line `line` of the C shown names (decision-38): the function it
    /// is in and where decomp keeps it, which is what a person's name for it is keyed by. Refused
    /// for a parameter, which an export's entry in names/ names, and for a value decomp keeps
    /// nowhere a name can be keyed by.
    /// The words a refusal starts with when the page's C is not the one shown: the page reads it
    /// again on them.
    pub const STALE: &'static str = "the C shown changed";

    /// Refused where token `token` of line `line` of the C shown does not read `text`: the page
    /// addressed a token of a C it read before an edit changed it, and the same indices name
    /// another token now (owner, 2026-09-30: naming axStack_c0 of a stale C named sStack_c8).
    pub fn expect_token(&self, line: usize, token: usize, text: &str) -> Result<(), String> {
        let pseudo = self.decompile_shown()?;
        let now = pseudo
            .lines
            .get(line)
            .and_then(|l| l.tokens.get(token))
            .map(|t| t.text.as_str());
        if now == Some(text) {
            return Ok(());
        }
        Err(format!(
            "{}: line {line} token {token} reads {} now, not {text:?}; the C is read again",
            Self::STALE,
            now.map_or_else(|| "nothing".to_string(), |t| format!("{t:?}")),
        ))
    }

    pub fn local_target(&self, line: usize, token: usize) -> Result<(u64, Storage), String> {
        use atlas_decomp::decomp::TokenKind;
        let pseudo = self.decompile_shown()?;
        let t = pseudo
            .lines
            .get(line)
            .and_then(|l| l.tokens.get(token))
            .ok_or_else(|| format!("line {line} of the C has no token {token}"))?;
        match (t.kind, t.local) {
            (TokenKind::Variable, Some(storage)) => Ok((pseudo.address, storage)),
            (TokenKind::Parameter, _) => Err(format!(
                "{} is a parameter: an export's is named in names/, with its function",
                t.text
            )),
            (TokenKind::Variable, None) => Err(format!(
                "{}: decomp keeps it in no register or stack slot a name can be keyed by",
                t.text
            )),
            _ => Err(format!("{:?} is no local of the C", t.text)),
        }
    }

    /// The value the local token `token` of line `line` of the C shown prints, where decomp merged
    /// its variable from several (ABI-156): the function it is in, and the register and usepoint a
    /// name for that value alone is keyed by, which decomp splits out of the variable. Refused for
    /// a variable of one value (its name is [`Self::local_target`]'s), and for a value no register
    /// holds.
    pub fn value_target(&self, line: usize, token: usize) -> Result<(u64, Storage), String> {
        let (function, _) = self.local_target(line, token)?;
        let pseudo = self.decompile_shown()?;
        let t = pseudo
            .lines
            .get(line)
            .and_then(|l| l.tokens.get(token))
            .ok_or_else(|| format!("line {line} of the C has no token {token}"))?;
        let v = t.value.and_then(|i| pseudo.values.get(i)).ok_or_else(|| {
            if pseudo.values.iter().any(|v| v.variable == t.text) {
                format!(
                    "{} is declared here, which prints none of its values: select one where it \
                     is used",
                    t.text
                )
            } else {
                format!(
                    "{} holds one value: decomp merged nothing into it, and its name is the \
                     local's",
                    t.text
                )
            }
        })?;
        let storage = v.storage.ok_or_else(|| {
            format!(
                "this value of {}: decomp keeps it in no register a name can be keyed by",
                t.text
            )
        })?;
        Ok((function, storage))
    }

    /// The address of the image's data token `token` of line `line` of the C shown names
    /// (ABI-153): a global decomp names by its address, or a person's structure or a field of it;
    /// and what selecting it proposes, the measured candidate range it lies in and its accesses.
    pub fn global_target(
        &self,
        line: usize,
        token: usize,
    ) -> Result<crate::globals::Proposal, String> {
        let pseudo = self.decompile_shown()?;
        let t = pseudo
            .lines
            .get(line)
            .and_then(|l| l.tokens.get(token))
            .ok_or_else(|| format!("line {line} of the C has no token {token}"))?;
        let address = t.global.ok_or_else(|| {
            format!(
                "{:?} names no address of the image's data: a global decomp names by its \
                 address, or a person's structure",
                t.text
            )
        })?;
        self.session.global_proposal(address).map_err(|e| e.0)
    }

    fn labelable(&self, called: Option<u64>) -> Result<u64, String> {
        let address = called
            .or(self.unexported.map(|(start, _)| start))
            .ok_or("a label names an unexported function: a line calling a fn_, or one listed")?;
        let code = self.code.as_ref().ok_or(Self::NO_CODE)?;
        if code.is_unexported(&self.session, address)? {
            Ok(address)
        } else {
            Err(format!(
                "{address:#x} is no function start the image lists without exporting it: nothing \
                 to label"
            ))
        }
    }

    // --- findings (doc-5 §3.4) ------------------------------------------------------------------------

    /// The selected function's findings.
    pub fn findings(&self) -> Vec<Finding> {
        self.selected_nid()
            .map(|n| crate::findings::of(&self.session, &n))
            .unwrap_or_default()
    }

    /// The findings seen at the listing line the code cursor is on, as indexes of
    /// [`Self::findings`].
    pub fn linked_findings(&self) -> Vec<usize> {
        match self.code_lines() {
            Ok(lines) => crate::findings::linked(&lines, self.code_cursor, &self.findings()),
            Err(_) => Vec::new(),
        }
    }

    /// The code cursor on the line of `at`; `false` where the listing has none.
    pub fn code_to(&mut self, at: u64) -> bool {
        let Ok(lines) = self.code_lines() else {
            return false;
        };
        match lines.iter().position(|l| l.address == Some(at)) {
            Some(i) => {
                self.code_cursor = i;
                true
            }
            None => false,
        }
    }

    /// Finding `i` followed: the code cursor on its next address, round to its first; for a usage
    /// line, its sample call among the function's sites (ABI-54).
    pub fn point(&mut self, i: usize) -> Result<Pointed, String> {
        let findings = self.findings();
        let f = findings.get(i).ok_or("no such findings line")?;
        if let (Some((corpus, id)), Some(nid)) = (&f.sample, self.selected_nid()) {
            let xrefs = self.xrefs.as_mut().ok_or_else(|| {
                format!(
                    "the sample call is {id} in {corpus}: no module cache was looked in, so its \
                     code cannot be shown"
                )
            })?;
            let sites = xrefs.sites(&self.session, &nid)?;
            let row = xrefs.find(&sites, corpus, id);
            return Ok(Pointed::Sample { sites, row });
        }
        let now = self
            .code_lines()
            .ok()
            .and_then(|l| l.get(self.code_cursor).and_then(|l| l.address));
        let next = f
            .next_address(now)
            .ok_or("this line was seen at no instruction: nothing to show in the code")?;
        if self.code_to(next) {
            Ok(Pointed::Line {
                line: self.code_cursor,
            })
        } else {
            Err(format!("{next:#x} is not in this listing"))
        }
    }

    /// The selected function's cross-references.
    pub fn sites(&mut self) -> Result<Sites, String> {
        let nid = self.selected_nid().ok_or("no function selected")?;
        let xrefs = self.xrefs.as_mut().ok_or(
            "no module cache was looked in: cross-references are listed where the store's \
             modules are",
        )?;
        xrefs.sites(&self.session, &nid)
    }

    /// What the parameters show of function `nid`: its entry's head, then one row per parameter
    /// declared or measured, each with its measurement and its suggestions (doc-5 §3.4).
    pub fn parameters(&self, nid: &str) -> (Head, Vec<Param>) {
        let entry = self
            .session
            .function_entry(nid)
            .map(|i| self.session.names()["functions"][i].clone());
        let members = entry
            .as_ref()
            .and_then(|e| e["params"].as_array().cloned())
            .unwrap_or_default();
        let floor = self.session.measured()["functions"][nid]["arity"]["floor"]["value"]
            .as_u64()
            .unwrap_or(0) as usize;
        let trees = self.session.freebsd_trees();
        let rows = (0..members.len().max(floor))
            .map(|i| {
                let declared = members.get(i).cloned();
                let (sources, unsourced) = declared.as_ref().map(sources).unwrap_or_default();
                let cited = declared
                    .as_ref()
                    .map(|d| crate::cite::cited(d, trees))
                    .unwrap_or_default();
                Param {
                    position: i,
                    sourced: sourced(&cited),
                    cited,
                    declared,
                    sources,
                    unsourced,
                    measure: self.session.param_measure(nid, i),
                    suggestions: self.session.suggestions(nid, i),
                    derived: self
                        .session
                        .derived_context(nid, i)
                        .into_iter()
                        .chain(
                            self.session
                                .ioctl_context(nid, i)
                                .into_iter()
                                .map(|d| format!("ioctl field: {d}")),
                        )
                        .collect(),
                }
            })
            .collect();
        (
            head(
                entry.as_ref(),
                self.session.measured()["functions"].get(nid),
                trees,
            ),
            rows,
        )
    }

    /// The function's status after its declaration: the library, the NID, the address, whether it is
    /// named, what kind of wrapper it is, and what copying from FreeBSD would do (doc-5 §3.2).
    pub fn status(&self) -> Vec<String> {
        let Some(nid) = self.selected_nid() else {
            return vec!["no function".into()];
        };
        let marks = self.marks();
        let Some(row) = marks.rows.get(self.selected[0]) else {
            return vec![nid];
        };
        let named = match row.mark() {
            '✓' => "✓ named",
            '·' => "· known name only",
            _ => "unnamed",
        };
        let mut parts = vec![
            self.session.library().to_string(),
            nid.clone(),
            row.address.clone(),
            named.to_string(),
        ];
        for (label, text) in self.session.function_findings(&nid) {
            match label {
                "wrapper" => parts.push(text),
                "F" => parts.push(format!("F {text}")),
                _ => {}
            }
        }
        parts
    }

    /// The block the header will carry for function `nid`, or why it carries none; and, where the
    /// names contradict the measurement, that no header is generated until they do not.
    pub fn header_block(&self, nid: &str) -> Vec<String> {
        let mut out = self.blocked();
        // decision-24: without FreeBSD's descriptions this block may lack the header's /** */ block.
        if let Some(why) = self.session.docs_missing() {
            out.push(format!(
                "⚠ {why}: a /** */ block the header carries from FreeBSD's pages is not shown here."
            ));
            out.push(String::new());
        }
        match self.session.header_block(nid) {
            Ok(lines) => out.extend(lines),
            Err(why) => out.push(format!("○ the header carries no block for {nid}: {why}")),
        }
        out
    }

    /// The block the header will carry for the structure bound to `key`, every `_Static_assert` with
    /// it, or why it carries none (doc-5 §7.3).
    pub fn structure_block(&self, key: &str) -> Vec<String> {
        let mut out = self.blocked();
        match self.session.structure_block(key) {
            Ok(lines) => out.extend(lines),
            Err(why) => out.push(format!("○ the header carries no block for {key}: {why}")),
        }
        out
    }

    fn blocked(&self) -> Vec<String> {
        let faults = self.marks().faults.len();
        if faults == 0 {
            return Vec::new();
        }
        vec![
            format!(
                "⚠ {faults} contradiction(s): `ps4-abi generate` writes no header until they are \
                 resolved. This is the block it would carry."
            ),
            String::new(),
        ]
    }

    /// The page `ps4-abi manuals` would write for `nid` from the session's names, unsaved edits
    /// included (decision-33, ABI-134), rendered `width` columns wide by the pinned mandoc; where
    /// that mandoc is missing, the page's mdoc as written, saying so; where no page is written, why.
    /// An mdoc page as the pinned mandoc renders it, `width` columns wide: the one renderer of the
    /// manual preview and FreeBSD's pages.
    pub fn render_mdoc(&self, page: &str, width: usize) -> Result<Vec<String>, String> {
        let mandoc = match &self.mandoc {
            Some(m) => m.clone(),
            None => crate::settings::current()?.mandoc.clone(),
        };
        atlas_generate::manuals::render(&mandoc, page, width)
    }

    /// FreeBSD's pages for `nid` ([`abi_session::Session::freebsd_manuals`]), each with its render by
    /// [`Self::render_mdoc`], so a front end shows the page as `man` does and not its source.
    pub fn freebsd_pages(&self, nid: &str, width: usize) -> Vec<FreeBsdPage> {
        self.session
            .freebsd_manuals(nid)
            .into_iter()
            .map(|manual| {
                let rendered = match &manual.source {
                    Ok(source) => self.render_mdoc(source, width),
                    Err(why) => Err(why.clone()),
                };
                FreeBsdPage { manual, rendered }
            })
            .collect()
    }

    pub fn manual_page(&self, nid: &str, width: usize) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(why) = self.session.docs_missing() {
            out.push(format!(
                "⚠ {why}: SEE ALSO lacks the FreeBSD page the manual names."
            ));
            out.push(String::new());
        }
        let page = match self.session.manual_page(nid) {
            Ok(page) => page,
            Err(why) => {
                out.push(format!("○ ps4-abi manuals writes no page for {nid}: {why}"));
                return out;
            }
        };
        match self.render_mdoc(&page, width) {
            Ok(lines) => out.extend(lines),
            Err(why) => {
                out.push(format!("⚠ {why}: the page as written, in mdoc"));
                out.push(String::new());
                out.extend(page.lines().map(str::to_string));
            }
        }
        out
    }

    // --- edits (decision-18, decision-24, decision-33, ABI-76) ----------------------------------------

    /// What the line for `target` starts with: the value it sets as the names entry has it now; for
    /// a function's name, which its NID forces, the verified one where names/ gives none.
    pub fn current(&self, target: Target) -> String {
        let function = |key: &str| {
            self.selected_nid()
                .and_then(|n| self.session.function_entry(&n))
                .and_then(|i| {
                    self.session.names()["functions"][i][key]
                        .as_str()
                        .map(str::to_string)
                })
        };
        let members = self.members();
        let member = |i: usize, part: &str| {
            members
                .get(i)
                .map(|m| match part {
                    "offset" => m["offset"].to_string(),
                    p => m[p].as_str().unwrap_or("").to_string(),
                })
                .unwrap_or_default()
        };
        let part = |p: Part| match p {
            Part::Name => "name",
            Part::Type => "type",
            Part::Offset => "offset",
        };
        match target {
            Target::FunctionName => function("function")
                .or_else(|| {
                    self.selected_nid()
                        .and_then(|n| self.session.known_name(&n).map(|k| k.name.clone()))
                })
                .unwrap_or_default(),
            Target::Returns => function("returns").unwrap_or_default(),
            Target::Doc { param: None } => function("doc").unwrap_or_default(),
            Target::ReturnsDoc => function("returns_doc").unwrap_or_default(),
            Target::FreebsdPage => function("freebsd_page").unwrap_or_default(),
            Target::Doc { param: Some(i) } => member(i, "doc"),
            Target::Param { index, part: p } | Target::Field { index, part: p } => {
                member(index, part(p))
            }
            Target::StructureName => self
                .selected_key()
                .and_then(|k| self.session.structure_entry(&k))
                .and_then(|i| {
                    self.session.names()["structures"][i]["structure"]
                        .as_str()
                        .map(str::to_string)
                })
                .unwrap_or_default(),
            Target::Label { address } => self.session.label(address).unwrap_or_default(),
            Target::LabelSource { address } => self.session.label_reading(address),
            Target::Local {
                function,
                storage,
                part,
            } => self
                .session
                .local(function, storage)
                .and_then(|(name, ty)| if part == Part::Type { ty } else { Some(name) })
                .unwrap_or_default(),
            Target::LocalSource {
                function, storage, ..
            } => self.session.local_reading(function, storage),
            Target::Global { at, .. } => self
                .session
                .global(at)
                .map(|(name, _)| name)
                .unwrap_or_default(),
            Target::GlobalScalar { at, part, .. } => self
                .session
                .global_scalar(at)
                .and_then(|(name, ty)| if part == Part::Type { ty } else { Some(name) })
                .unwrap_or_default(),
            Target::GlobalScalarSource { at, .. } => self.session.global_reading(at),
            Target::GlobalSource { at } => self.session.global_reading(at),
            Target::Structure { .. } => self.structure_named.clone().unwrap_or_default(),
            Target::StructureSource => String::new(),
            Target::GlobalField {
                at, offset, part, ..
            } => self
                .session
                .global_field(at, offset)
                .and_then(|(name, ty)| if part == Part::Type { ty } else { Some(name) })
                .unwrap_or_default(),
            Target::GlobalFieldSource { at, offset, .. } => {
                self.session.global_reading(at + offset)
            }
            Target::Arity => self
                .selected_nid()
                .and_then(|n| self.session.function_entry(&n))
                .and_then(|i| {
                    atlas_choices::names::chosen_arity(&self.session.names()["functions"][i])
                })
                .map(|n| n.to_string())
                .unwrap_or_default(),
            Target::Source { .. } | Target::Error | Target::SeeAlso => String::new(),
        }
    }

    /// The console runs that called the selected function, oldest first (decision-26).
    pub fn runs_that_called(&self) -> Vec<String> {
        self.selected_nid()
            .map(|n| self.session.runs_that_called(&n))
            .unwrap_or_default()
    }

    /// The source line for a person's prose, `part` of `what` (decision-24, decision-33):
    /// filled with the most recent console run that called the function, else the most recent in
    /// hardware/, the message naming the others.
    fn prose_source(&self, what: Sourced, part: &'static str) -> Committed {
        let runs = self.session.console_runs();
        let called = self.runs_that_called();
        let prefill = called
            .last()
            .or(runs.last())
            .map_or(String::new(), |r| format!("console-run {r}"));
        let mut message = format!("source for the {part}: {DOC_SOURCE_FORMS}");
        if !called.is_empty() {
            message += &format!(" · runs that called it: {}", called.join(", "));
        }
        if !runs.is_empty() {
            message += &format!(" · runs in hardware/: {}", runs.join(", "));
        }
        Committed {
            message,
            then: Some((Target::Source { what, part }, prefill)),
        }
    }

    fn on_nid<R>(
        &mut self,
        f: impl FnOnce(&mut Session, &str) -> Result<R, crate::Refusal>,
    ) -> Result<R, String> {
        let nid = self.selected_nid().ok_or("no function selected")?;
        f(&mut self.session, &nid).map_err(|e| e.to_string())
    }

    fn on_key<R>(
        &mut self,
        f: impl FnOnce(&mut Session, &str) -> Result<R, crate::Refusal>,
    ) -> Result<R, String> {
        let key = self
            .selected_key()
            .filter(|k| !k.is_empty())
            .ok_or("no measured layout selected")?;
        f(&mut self.session, &key).map_err(|e| e.to_string())
    }

    /// `text` typed for `target` of the selected entry, set through the session. ⚠ A refusal leaves
    /// nothing set, and the person fixes the line; a name, a type or a doc is not done until its
    /// source is, so what is committed asks for it next (decision-18).
    pub fn commit(&mut self, target: Target, text: &str) -> Result<Committed, String> {
        if let Some(u) = &self.unmeasured {
            return Err(format!(
                "{} is not measured: its code is shown read-only, and nothing of names/ or \
                 annotations/ is edited from it (ABI-136.22)",
                u.library
            ));
        }
        // ABI-136.19: prose is set with its source in one edit, so none reaches the unsaved state
        // unsourced; only its removal is a line alone (an error's code alone removes it).
        let sets = match target {
            Target::Doc { .. } | Target::ReturnsDoc => !text.trim().is_empty(),
            Target::Error => text.trim().contains(' '),
            _ => false,
        };
        if sets {
            let what = match target {
                Target::Error => "an error",
                Target::ReturnsDoc => "a returns_doc",
                _ => "a doc",
            };
            return Err(format!(
                "{what} is set with its source, in one edit: say how you know it \
                 (POST .../sourced, ABI-136.19)"
            ));
        }
        self.commit_text(target, text)
    }

    /// [`Self::commit`] without its rule for prose: what [`Self::sourced`] sets the text by.
    fn commit_text(&mut self, target: Target, text: &str) -> Result<Committed, String> {
        match target {
            Target::Label { address } => {
                return if self.session.set_label(address, text).map_err(|e| e.0)? {
                    // ⚠ A label is a name like any other: it is not done until its source is.
                    Ok(Committed {
                        message: format!(
                            "source for the label: the reading offered · {SOURCE_FORMS}"
                        ),
                        then: Some((
                            Target::LabelSource { address },
                            self.session.label_reading(address),
                        )),
                    })
                } else {
                    Ok(Committed::done(format!("fn_{address:x}: no label")))
                };
            }
            Target::LabelSource { address } => {
                self.session
                    .type_label_source(address, text)
                    .map_err(|e| e.0)?;
                return Ok(Committed::done("set"));
            }
            Target::Local {
                function,
                storage,
                part,
            } => {
                let word = if part == Part::Type { "type" } else { "name" };
                return if self
                    .session
                    .set_local(function, storage, part, text)
                    .map_err(|e| e.0)?
                    && !(part == Part::Type && text.trim().is_empty())
                {
                    // ⚠ A person's name is a name like any other: not done until its source is.
                    Ok(Committed {
                        message: format!(
                            "source for the local's {word}: the reading offered · {SOURCE_FORMS}"
                        ),
                        then: Some((
                            Target::LocalSource {
                                function,
                                storage,
                                part,
                            },
                            self.session.local_reading(function, storage),
                        )),
                    })
                } else {
                    Ok(Committed::done(format!(
                        "the local at {storage}: no {word}"
                    )))
                };
            }
            Target::LocalSource {
                function,
                storage,
                part,
            } => {
                self.session
                    .type_local_source(function, storage, part, text)
                    .map_err(|e| e.0)?;
                return Ok(Committed::done("set"));
            }
            Target::Structure { size } => {
                let name = text.trim().trim_start_matches("struct ").trim().to_string();
                self.session
                    .set_image_structure(&name, size)
                    .map_err(|e| e.0)?;
                let reading = self
                    .shown_address()
                    .map(|at| self.session.label_reading(at))
                    .unwrap_or_default();
                let message = format!(
                    "source for the structure {name}: the reading offered · {SOURCE_FORMS}"
                );
                self.structure_named = Some(name);
                return Ok(Committed {
                    message,
                    then: Some((Target::StructureSource, reading)),
                });
            }
            Target::StructureSource => {
                let name = self
                    .structure_named
                    .clone()
                    .ok_or("no structure was just named: name one first")?;
                self.session
                    .type_image_structure_source(&name, text)
                    .map_err(|e| e.0)?;
                return Ok(Committed::done(format!("{name}: sourced")));
            }
            Target::Global { at, size } => {
                return if self.session.set_global(at, size, text).map_err(|e| e.0)? {
                    // ⚠ A person's name is a name like any other: not done until its source is.
                    Ok(Committed {
                        message: format!(
                            "source for the structure at {at:#x}: the reading offered · \
                             {SOURCE_FORMS}"
                        ),
                        then: Some((Target::GlobalSource { at }, self.session.global_reading(at))),
                    })
                } else {
                    Ok(Committed::done(format!("{at:#x}: no structure")))
                };
            }
            Target::GlobalScalar { at, size, part } => {
                let word = if part == Part::Type { "type" } else { "name" };
                return if self
                    .session
                    .set_global_scalar_part(at, size, part, text)
                    .map_err(|e| e.0)?
                    && !(part == Part::Type && text.trim().is_empty())
                {
                    // A person's name or type is a choice like any other: not done until its
                    // source is.
                    Ok(Committed {
                        message: format!(
                            "source for the scalar's {word} at {at:#x}: the reading offered \u{b7} \
                             {SOURCE_FORMS}"
                        ),
                        then: Some((
                            Target::GlobalScalarSource { at, part },
                            self.session.global_reading(at),
                        )),
                    })
                } else {
                    Ok(Committed::done(format!("{at:#x}: no scalar {word}")))
                };
            }
            Target::GlobalScalarSource { at, part } => {
                self.session
                    .type_global_scalar_source(at, part, text)
                    .map_err(|e| e.0)?;
                return Ok(Committed::done("set"));
            }
            Target::GlobalSource { at } => {
                self.session.type_global_source(at, text).map_err(|e| e.0)?;
                return Ok(Committed::done("set"));
            }
            Target::GlobalField {
                at,
                offset,
                size,
                part,
            } => {
                let word = if part == Part::Type { "type" } else { "name" };
                return if self
                    .session
                    .set_global_field(at, offset, size, part, text)
                    .map_err(|e| e.0)?
                    && !(part == Part::Type && text.trim().is_empty())
                {
                    Ok(Committed {
                        message: format!(
                            "source for the field's {word}: the reading offered · {SOURCE_FORMS}"
                        ),
                        then: Some((
                            Target::GlobalFieldSource { at, offset, part },
                            self.session.global_reading(at + offset),
                        )),
                    })
                } else {
                    Ok(Committed::done(format!(
                        "+{offset} of the structure at {at:#x}: no {word}"
                    )))
                };
            }
            Target::GlobalFieldSource { at, offset, part } => {
                self.session
                    .type_global_field_source(at, offset, part, text)
                    .map_err(|e| e.0)?;
                return Ok(Committed::done("set"));
            }
            Target::Doc { param } => {
                return if self.on_nid(|s, n| s.set_doc(n, param, text))? {
                    Ok(self.prose_source(param.map_or(Sourced::Function, Sourced::Param), "doc"))
                } else {
                    Ok(Committed::done("doc removed"))
                };
            }
            Target::ReturnsDoc => {
                return if self.on_nid(|s, n| s.set_returns_doc(n, text))? {
                    Ok(self.prose_source(Sourced::Function, "returns_doc"))
                } else {
                    Ok(Committed::done("return doc removed"))
                };
            }
            Target::Error => {
                return if self.on_nid(|s, n| s.set_error(n, text))? {
                    Ok(self.prose_source(Sourced::Function, "errors"))
                } else {
                    Ok(Committed::done("the last error removed"))
                };
            }
            Target::Arity => {
                return if self.on_nid(|s, n| s.set_arity(n, text))? {
                    // ⚠ A chosen number is a choice like a name: not done until its source is.
                    Ok(Committed {
                        message: format!("source for the arity: {ARITY_SOURCE_FORMS}"),
                        then: Some((
                            Target::Source {
                                what: Sourced::Arity,
                                part: "arity",
                            },
                            String::new(),
                        )),
                    })
                } else {
                    Ok(Committed::done(
                        "arity removed: the list waits for the measurement",
                    ))
                };
            }
            Target::FreebsdPage => {
                if !self.on_nid(|s, n| s.set_freebsd_page(n, text))? {
                    return Ok(Committed::done(
                        "FreeBSD page taken back: the page matched by measurement stands",
                    ));
                }
                // decision-40: a match is a claim like a doc; the page itself is the source offered.
                let prefill = self
                    .selected_nid()
                    .and_then(|n| self.session.freebsd_match(&n))
                    .filter(|m| m.by_person)
                    .map_or(String::new(), |m| {
                        format!("freebsd {} {}", m.commit, m.page)
                    });
                return Ok(Committed {
                    message: format!("source for the freebsd_page: {DOC_SOURCE_FORMS}"),
                    then: Some((
                        Target::Source {
                            what: Sourced::Function,
                            part: "freebsd_page",
                        },
                        prefill,
                    )),
                });
            }
            Target::SeeAlso => {
                let added = self.on_nid(|s, n| s.toggle_see_also(n, text))?;
                return Ok(Committed::done(if added {
                    "see also added"
                } else {
                    "see also removed"
                }));
            }
            _ => {}
        }
        match target {
            Target::FunctionName => self.on_nid(|s, n| s.name_function(n, text))?,
            Target::Returns => self.on_nid(|s, n| s.set_returns(n, text))?,
            Target::Param { index, part } => {
                self.on_nid(|s, n| s.set_param(n, index, part, text))?
            }
            Target::StructureName => self.on_key(|s, k| s.name_structure(k, text))?,
            Target::Field { index, part } => {
                self.on_key(|s, k| s.set_field(k, index, part, text))?
            }
            Target::Source { what, part } => match what {
                Sourced::Function | Sourced::Param(_) | Sourced::Arity => {
                    self.on_nid(|s, n| s.type_source(n, what, &[part], text))?
                }
                Sourced::Structure | Sourced::Field(_) => {
                    self.on_key(|s, k| s.type_source(k, what, &[part], text))?
                }
            },
            _ => {}
        }
        let Some((what, part)) = source_after(target) else {
            return Ok(Committed::done("set"));
        };
        let mut message = format!("source for the {part}: {SOURCE_FORMS}");
        // A run that called the function is offered, never typed for the person: a name it backs
        // is one the person read in its lines.
        let called = match what {
            Sourced::Function | Sourced::Param(_) | Sourced::Arity => self.runs_that_called(),
            Sourced::Structure | Sourced::Field(_) => Vec::new(),
        };
        if let Some(last) = called.last() {
            message += &format!(
                " · runs that called it: {} (console-run {last})",
                called.join(", ")
            );
        }
        Ok(Committed {
            message,
            then: Some((Target::Source { what, part }, String::new())),
        })
    }

    // --- the source form (ABI-136.19) ---------------------------------------------------------------

    /// The form asking the source of `part` (`doc`, `0.name`, `arity`) of the selected function,
    /// with `page` (`name(section)`, a search's) among its FreeBSD pages
    /// ([`Session::source_form`]); the callers are [`Self::sites`], asked only where the part
    /// accepts a call site.
    pub fn source_form(
        &mut self,
        part: &str,
        page: Option<&str>,
    ) -> Result<crate::source_form::Form, String> {
        let (what, part) = crate::source_form::parse_part(part)
            .ok_or_else(|| format!("{part:?} is no part a source backs"))?;
        let nid = self.selected_nid().ok_or("no function selected")?;
        let callers = if crate::source_form::accepts(part, "call-site") {
            self.sites().map(|s| {
                s.rows
                    .iter()
                    .map(|r| (r.text.clone(), r.image.clone(), r.at))
                    .collect()
            })
        } else {
            Err(String::new())
        };
        Ok(self.session.source_form(&nid, what, part, page, callers))
    }

    /// What of annotations/ the source line `target` asks for (ABI-136.24): the part check holds it
    /// by, the word its `for` writes, the form's title and the address a reading cites first.
    /// `None` for a target that is no source line of annotations/.
    fn annotation_part(&self, target: &Target) -> Option<crate::source_form::AnnotationPart> {
        use crate::source_form::AnnotationPart;
        let word = |p: Part| if p == Part::Type { "type" } else { "name" };
        let scalar = |at: u64| self.session.global_scalar(at).is_some();
        Some(match *target {
            Target::LabelSource { address } => AnnotationPart {
                part: "name",
                for_word: "name",
                title: format!("the name of fn_{address:x}"),
                at: Some(address),
            },
            Target::LocalSource {
                function,
                storage,
                part,
            } => AnnotationPart {
                part: word(part),
                for_word: word(part),
                title: format!(
                    "the {} of the local at {storage} of {:#x}",
                    word(part),
                    function
                ),
                at: Some(match storage {
                    Storage::Register { at, .. } => at,
                    Storage::Stack { .. } => function,
                }),
            },
            Target::GlobalSource { at } => AnnotationPart {
                part: "name",
                for_word: if scalar(at) { "name" } else { "structure" },
                title: format!("the name of the global at {at:#x}"),
                at: Some(at),
            },
            Target::GlobalFieldSource { at, offset, part } => AnnotationPart {
                part: word(part),
                for_word: word(part),
                title: format!("the {} of the field +{offset} at {at:#x}", word(part)),
                at: Some(at + offset),
            },
            Target::GlobalScalarSource { at, part } => AnnotationPart {
                part: word(part),
                for_word: word(part),
                title: format!("the {} of the scalar at {at:#x}", word(part)),
                at: Some(at),
            },
            Target::StructureSource => AnnotationPart {
                part: "name",
                for_word: "structure",
                title: format!(
                    "the structure {}",
                    self.structure_named.as_deref().unwrap_or("just named")
                ),
                at: self.shown_address().ok(),
            },
            _ => return None,
        })
    }

    /// The source form of a line of annotations/ a name asked for next (ABI-136.24): the one form
    /// (ABI-136.19), its subject the line `target`.
    pub fn annotation_source_form(
        &mut self,
        target: Target,
    ) -> Result<crate::source_form::Form, String> {
        let what = self
            .annotation_part(&target)
            .ok_or("that is no source line of annotations/")?;
        let nid = self.selected_nid();
        let callers = self.sites().map(|s| {
            s.rows
                .iter()
                .map(|r| (r.text.clone(), r.image.clone(), r.at))
                .collect()
        });
        Ok(self
            .session
            .annotation_source_form(&what, nid.as_deref(), callers))
    }

    /// The source `pick` writes for the line `target` of annotations/, its `for` the line's own.
    fn annotation_source(
        &self,
        target: &Target,
        pick: &serde_json::Map<String, Value>,
    ) -> Result<(Value, Option<String>), crate::source_form::FieldRefusal> {
        let what = self.annotation_part(target).ok_or_else(|| {
            crate::source_form::FieldRefusal::whole("that is no source line of annotations/")
        })?;
        let (mut source, quote) =
            self.session
                .source_of(what.part, &[], pick, &self.quote_address())?;
        source["for"] = serde_json::json!([what.for_word]);
        Ok((source, quote))
    }

    /// What `pick` would write as the source of the line `target` of annotations/, as the form
    /// shows it.
    pub fn check_annotation_source(
        &self,
        target: &Target,
        pick: &serde_json::Map<String, Value>,
    ) -> crate::source_form::Checked {
        match self.annotation_source(target, pick) {
            Ok((source, quote)) => crate::source_form::Checked {
                cited: Some(crate::cite::cite(&source, self.session.freebsd_trees())),
                line: Some(atlas_choices::names::source_line(&source)),
                source: Some(source),
                quote,
                refused: None,
            },
            Err(r) => crate::source_form::Checked {
                source: None,
                cited: None,
                line: None,
                quote: None,
                refused: Some(r),
            },
        }
    }

    /// The line `target` of annotations/ sourced by `pick`, through the edit that writes it, as
    /// every source of annotations/ is (ABI-136.24): a field refused by name.
    pub fn annotation_sourced(
        &mut self,
        target: Target,
        pick: &serde_json::Map<String, Value>,
    ) -> Result<Committed, crate::source_form::FieldRefusal> {
        let (source, _) = self.annotation_source(&target, pick)?;
        let text = crate::source_form::source_text(&source);
        self.commit(target, &text)
            .map_err(crate::source_form::FieldRefusal::whole)
    }

    /// The pick "code I read" for the line `target` of annotations/: the image shown at the address
    /// its form offers first (the line the name is read at). `None` where no address is known.
    pub fn reading_pick(&self, target: &Target) -> Option<serde_json::Map<String, Value>> {
        let at = self.annotation_part(target)?.at?;
        let m = self.session.shown_measured().ok()?;
        let image = m["image"]["name"].as_str().filter(|s| !s.is_empty())?;
        let mut pick = serde_json::Map::new();
        pick.insert("kind".into(), "reading".into());
        pick.insert("image".into(), image.into());
        pick.insert("at".into(), format!("{at:#x}").into());
        Some(pick)
    }

    /// An edit of annotations/ from the code view, and the source its line asks next written with
    /// it in the same call (owner, 2026-09-30): [`SourceWith::Read`] the reading of the image at the
    /// line's address, [`SourceWith::Pick`] a pick of the one source form, [`SourceWith::Ask`] left
    /// asked as `then`, as it is where no address is known. A pick is checked before anything is
    /// written, so a refused one leaves the session as it was.
    pub fn commit_annotation(
        &mut self,
        target: Target,
        text: &str,
        with: &SourceWith,
    ) -> Result<AnnotationCommitted, crate::source_form::FieldRefusal> {
        use crate::source_form::FieldRefusal;
        if let SourceWith::Pick(pick) = with {
            let part = match target {
                Target::Local { part, .. }
                | Target::GlobalField { part, .. }
                | Target::GlobalScalar { part, .. }
                    if part == Part::Type =>
                {
                    "type"
                }
                _ => "name",
            };
            self.session
                .source_of(part, &[], pick, &self.quote_address())?;
        }
        let done = self.commit(target, text).map_err(FieldRefusal::whole)?;
        let asked = done
            .then
            .as_ref()
            .map(|(t, _)| *t)
            .filter(|t| self.annotation_part(t).is_some());
        let pick = match (with, &asked) {
            (SourceWith::Pick(p), Some(_)) => Some(p.clone()),
            (SourceWith::Read, Some(t)) => self.reading_pick(t),
            _ => None,
        };
        let (Some(line), Some(pick)) = (asked, pick) else {
            return Ok(AnnotationCommitted {
                committed: done,
                sourced: None,
            });
        };
        let title = self
            .annotation_part(&line)
            .map(|w| w.title)
            .unwrap_or_default();
        let (source, _) = self.annotation_source(&line, &pick)?;
        let cited = crate::cite::cite(&source, self.session.freebsd_trees());
        self.annotation_sourced(line, &pick)?;
        Ok(AnnotationCommitted {
            committed: Committed {
                message: format!("{title} set · source: {}", cited.label),
                then: None,
            },
            sourced: Some(SourceLine {
                target: line,
                cited,
            }),
        })
    }

    /// The C of the function shown as it would read with the local token `token` of line `line`
    /// given each of `parts` (its name, its type) (ABI-136.24): decomp's own C, the edits tried on
    /// the session's annotations and put back, so nothing of them is kept. Read once per pending
    /// value and what it rests on.
    pub fn trial_local(
        &mut self,
        (line, token): (usize, usize),
        parts: &[(Part, String)],
    ) -> Result<Arc<Pseudo>, String> {
        if self.unmeasured.is_some() {
            return Err("a library nothing measures is read-only: no trial".into());
        }
        let (function, storage) = self.local_target(line, token)?;
        let parts: Vec<(Part, String)> = parts
            .iter()
            .map(|(p, t)| (*p, t.trim().to_string()))
            .collect();
        let key = (
            self.session.revision(),
            function,
            storage.to_string(),
            format!("{parts:?}"),
        );
        if let Some(done) = self.trials.borrow().get(&key) {
            return done.clone();
        }
        let at = self.shown_address()?;
        let code = self.code.as_ref().ok_or(Self::NO_CODE)?;
        let result = self
            .session
            .trial(
                |s| {
                    // The name first: a type is given to a named local.
                    let mut ordered = parts.clone();
                    ordered.sort_by_key(|(p, _)| *p != Part::Name);
                    for (p, t) in &ordered {
                        s.set_local(function, storage, *p, t)?;
                    }
                    Ok(())
                },
                |s| {
                    let measured = s.shown_measured()?.clone();
                    code.decompile_of(s, &measured, at)
                },
            )
            .map_err(|r| r.0)
            .and_then(|r| r);
        self.trials.borrow_mut().insert(key, result.clone());
        result
    }

    /// The instruction at an address of the code shown, where its listing holds it.
    fn quote_address(&self) -> impl Fn(u64) -> Option<String> {
        let lines = self.code_lines().unwrap_or_default();
        move |address| {
            lines
                .iter()
                .find(|l| l.address == Some(address))
                .map(|l| format!("{address:#x}  {}", l.text().trim()))
        }
    }

    /// What `pick` would write as the source of `part`, and of `also` ([`Session::check_pick`]).
    pub fn check_source(
        &self,
        part: &str,
        also: &[String],
        pick: &serde_json::Map<String, Value>,
    ) -> Result<crate::source_form::Checked, String> {
        let (_, part) = crate::source_form::parse_part(part)
            .ok_or_else(|| format!("{part:?} is no part a source backs"))?;
        Ok(self
            .session
            .check_pick(part, also, pick, &self.quote_address()))
    }

    /// `text` for `target` of the selected function set with the source `pick` makes, in one edit
    /// (ABI-136.19): the source written on the part `target` sets and on `also`, the other parts of
    /// the entry it backs too. A target `source` sets only the source of a part already written.
    /// ⚠ Nothing is kept where any of it is refused: the field refused is named.
    pub fn sourced(
        &mut self,
        target: Target,
        text: &str,
        pick: &serde_json::Map<String, Value>,
        also: &[String],
    ) -> Result<Committed, crate::source_form::FieldRefusal> {
        use crate::source_form::{parse_part, FieldRefusal};
        let (what, part, sets) = match target {
            Target::Source { what, part } => (what, part, false),
            t => match source_after(t) {
                Some((what, part)) => (what, part, true),
                None => {
                    return Err(FieldRefusal::whole(
                        "that line needs no source: its commit sets it",
                    ))
                }
            },
        };
        if matches!(what, Sourced::Structure | Sourced::Field(_)) {
            return Err(FieldRefusal::whole(
                "a layout's source is set on the Layouts screen",
            ));
        }
        if sets && text.trim().is_empty() {
            return Err(FieldRefusal::on(
                "text",
                format!("write the {part} first; an empty one is removed by its line alone"),
            ));
        }
        let nid = self
            .selected_nid()
            .ok_or_else(|| FieldRefusal::whole("no function selected"))?;
        // Every source made first, before anything is set: a refused field keeps nothing.
        let mine: Vec<String> = also
            .iter()
            .filter(|a| parse_part(a).map(|(w, _)| w) == Some(what))
            .cloned()
            .collect();
        let (source, _) = self
            .session
            .source_of(part, &mine, pick, &self.quote_address())?;
        let mut others: Vec<(Sourced, Value)> = Vec::new();
        for a in also.iter().filter(|a| !mine.contains(a)) {
            let (w, p) = parse_part(a).ok_or_else(|| {
                FieldRefusal::on("also", format!("{a:?} is no part of the entry"))
            })?;
            let (s, _) = self.session.source_of(p, &[], pick, &|_| None)?;
            others.push((w, s));
        }
        let before = self.session.snapshot();
        let done = self.set_all(sets.then_some((target, text)), &nid, what, &source, others);
        if let Err(r) = done {
            self.session.restore(before);
            return Err(r);
        }
        let cited = crate::cite::cite(&source, self.session.freebsd_trees());
        Ok(Committed::done(format!(
            "{part} set, citing {}",
            cited.label
        )))
    }

    /// The text, then each source: the steps of [`Self::sourced`], stopped at the first refused.
    fn set_all(
        &mut self,
        text: Option<(Target, &str)>,
        nid: &str,
        what: Sourced,
        source: &Value,
        others: Vec<(Sourced, Value)>,
    ) -> Result<(), crate::source_form::FieldRefusal> {
        use crate::source_form::FieldRefusal;
        if let Some((target, text)) = text {
            self.commit_text(target, text)
                .map_err(|e| FieldRefusal::on("text", e))?;
        }
        self.session
            .add_source(nid, what, source.clone())
            .map_err(|e| FieldRefusal::whole(e.0))?;
        for (w, s) in others {
            self.session
                .add_source(nid, w, s)
                .map_err(|e| FieldRefusal::on("also", e.0))?;
        }
        Ok(())
    }

    /// Mark the selected entry of `self.tab`'s list ready in names/, or unmark it (ABI-104). Check
    /// refuses the mark on an entry that contradicts the measurement, so a save does too.
    pub fn toggle_ready(&mut self) -> Result<String, String> {
        match self.tab {
            Tab::Functions => self.on_nid(|s, n| s.toggle_function_flag(n, "ready"))?,
            Tab::Structures => self.on_key(|s, k| s.toggle_structure_ready(k))?,
        }
        Ok("ready toggled: a judgement in names/, saved with a save".into())
    }

    /// The selected entry copied into a `when` variant for the version selected (decision-29 §7).
    pub fn scope_to_selection(&mut self) -> Result<String, String> {
        match self.tab {
            Tab::Functions => self.on_nid(|s, n| s.scope_function(n)),
            Tab::Structures => self.on_key(|s, k| s.scope_structure(k)),
        }
    }

    // --- the version looked at (decision-29 §7) ---------------------------------------------------

    /// The bar every view shows.
    pub fn version_bar(&self) -> String {
        crate::versions::bar(&self.session, self.selected_nid().as_deref())
    }

    /// The version `to` looked at; the code starts again at its top.
    pub fn select_version(
        &mut self,
        to: atlas_generate::versions::Selection,
    ) -> Result<String, String> {
        let result = self.session.select(to);
        self.selection_changed();
        result.map(|()| format!("selected {}", self.session.selection().tag()))
    }

    /// Platform `platform` looked at, at its own reference firmware, with its own names file.
    pub fn select_platform(&mut self, platform: &str) -> Result<String, String> {
        if platform == self.session.selection().platform {
            return Ok(format!("still {}", self.session.selection().tag()));
        }
        self.session.select_platform(platform)?;
        self.selection_changed();
        self.selected = [0, 0];
        Ok(format!("selected {}", self.session.selection().tag()))
    }

    /// The versions the selection can be compared with, or why there is none (ABI-120).
    pub fn compare_choices(&self) -> Result<Vec<crate::versions::Choice>, String> {
        crate::compare::choices(&self.session, self.selected_nid().as_deref())
    }

    /// The selection compared with the version `choice` names.
    pub fn start_compare(&mut self, choice: &crate::versions::Choice) -> Result<String, String> {
        let b = crate::compare::second(&self.session, choice);
        let c = crate::compare::start(&self.session, b, self.selected_nid().as_deref())?;
        let message = c.summary();
        self.compare = Some(c);
        self.settle_compare();
        Ok(message)
    }

    /// The function list shows only the functions that differ, or every one again.
    pub fn toggle_only_differing(&mut self) -> Result<String, String> {
        let c = self.compare.as_mut().ok_or("no compare is open")?;
        c.only_differing = !c.only_differing;
        let on = c.only_differing;
        self.settle_compare();
        Ok(if on {
            "only the functions that differ".into()
        } else {
            "every function".into()
        })
    }

    fn settle_compare(&mut self) {
        let visible = self.visible();
        if !visible.contains(&self.selected[0]) {
            if let Some(first) = visible.first() {
                self.selected[0] = *first;
            }
        }
    }

    /// The selected function's two listings side by side (ABI-120).
    pub fn compare_rows(&self) -> Result<Vec<crate::compare::Row>, String> {
        let c = self.compare.as_ref().ok_or("no compare is open")?;
        let code = self.code.as_ref().ok_or(Self::NO_CODE)?;
        let nid = self.selected_nid().ok_or("no function selected")?;
        crate::compare::rows(&self.session, code, c, &nid)
    }

    /// Read both sides' C of the selected function where it was not read.
    pub fn prepare_compare_c(&self) {
        if let (Some(c), Some(code), Some(nid)) = (
            self.compare.as_ref(),
            self.code.as_ref(),
            self.selected_nid(),
        ) {
            crate::compare::prepare_c(&self.session, code, c, &nid);
        }
    }

    /// The selected function's two readings of C side by side.
    pub fn compare_c_rows(&self) -> Result<Vec<crate::compare::Row>, String> {
        let c = self.compare.as_ref().ok_or("no compare is open")?;
        let code = self.code.as_ref().ok_or(Self::NO_CODE)?;
        let nid = self.selected_nid().ok_or("no function selected")?;
        crate::compare::c_rows(&self.session, code, c, &nid)
    }

    /// What the compare says of the selected function.
    pub fn compare_lines(&self) -> Vec<String> {
        match self.compare.as_ref() {
            Some(c) => crate::compare::lines(&self.session, c, self.selected_nid().as_deref()),
            None => Vec::new(),
        }
    }

    // --- the layouts (doc-5 §7, ABI-68) ------------------------------------------------------------

    /// The layout list, built again only when the library changed or was edited.
    pub fn layouts(&self) -> Arc<Layouts> {
        if let Some(l) = self.layouts.borrow().as_ref() {
            if l.is_for(&self.session) {
                return Arc::clone(l);
            }
        }
        let members = self.set.as_ref().map(|s| &s.members);
        let built = Arc::new(Layouts::build(&self.session, &self.marks(), members));
        self.layouts_built.set(self.layouts_built.get() + 1);
        *self.layouts.borrow_mut() = Some(Arc::clone(&built));
        built
    }

    /// The layout rows the filters admit, as indexes of every row, grouped by progress (ABI-105); a
    /// folded group's rows are left out.
    pub fn layout_rows(&self) -> Vec<usize> {
        let layouts = self.layouts();
        grouped(
            self.layout_admitted()
                .into_iter()
                .filter(|i| !self.collapsed[1].contains(&layouts.rows[*i].group)),
            |i| (layouts.rows[i].group, layouts.rows[i].permille),
        )
    }

    /// The layout rows the view, the search and the set admit, folded or not, in list order.
    pub fn layout_admitted(&self) -> Vec<usize> {
        self.layouts()
            .rows
            .iter()
            .enumerate()
            .filter(|(i, r)| {
                // ABI-137: a layout a jump went to is listed whatever hides it, while selected.
                (self.layout_followed == Some(*i) && self.selected[1] == *i)
                    || (self.layout_view.admits(r)
                        && (self.layout_search.is_empty() || r.matches(&self.layout_search))
                        // ABI-138: with a set on, only the layouts its functions reach.
                        && self.set.as_ref().is_none_or(|set| !set.on || r.in_set))
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// The set's progress over its layouts while it is on, else the library's (ABI-138).
    pub fn layout_progress_line(&self) -> String {
        let marks = self.marks();
        if !self.set.as_ref().is_some_and(|s| s.on) {
            return marks.progress_line();
        }
        let entries = self
            .layouts()
            .rows
            .iter()
            .filter(|r| r.in_set)
            .filter_map(|r| marks.layout_progress(&r.key, r.name.as_deref()).cloned())
            .collect();
        crate::marks::progress_line(&atlas_generate::progress::Library {
            library: marks.progress.library.clone(),
            entries,
        })
    }

    /// The layout list: each progress group, then its rows shown; `None` for a heading.
    pub fn layout_entries(&self) -> Vec<(Group, Option<usize>)> {
        let layouts = self.layouts();
        let rows = self.layout_rows();
        let mut out = Vec::new();
        // A layout is never libc's to link: only a function is (ABI-145).
        for group in Group::ALL.into_iter().filter(|g| g.queued()) {
            out.push((group, None));
            out.extend(
                rows.iter()
                    .filter(|i| layouts.rows[**i].group == group)
                    .map(|i| (group, Some(*i))),
            );
        }
        out
    }

    /// FreeBSD's layout for `key`, read once per layout: it depends on the measurement and the
    /// pinned trees only, and reading it compiles a header.
    pub fn proposal(&self, key: &str) -> Arc<Proposal> {
        let at = (self.session.library().to_string(), key.to_string());
        if let Some(p) = self.proposals.borrow().get(&at) {
            return Arc::clone(p);
        }
        let p = Arc::new(self.session.freebsd_layout_proposal(key).map_err(|r| r.0));
        self.proposals.borrow_mut().insert(at, Arc::clone(&p));
        p
    }

    /// The model of the selected layout, or `None` for none or an opaque structure bound to none.
    pub fn layout_model(&self) -> Option<Model> {
        let key = self.selected_key().filter(|k| !k.is_empty())?;
        Some(layouts::model(&self.session, &key))
    }

    /// The findings of the selected layout.
    pub fn layout_findings(&self) -> Vec<layouts::Item> {
        let Some(m) = self.layout_model() else {
            return Vec::new();
        };
        let proposal = self.proposal(&m.keys[0]);
        layouts::findings(&self.session, &self.marks(), &m, &proposal)
    }

    /// The steps of the selected layout (ABI-136.9): [`crate::steps::of_layout`] over its model,
    /// its findings and its field rows; `None` for none selected or an opaque one bound to none.
    pub fn layout_steps(&self) -> Option<crate::steps::Steps> {
        let m = self.layout_model()?;
        let proposal = self.proposal(&m.keys[0]);
        let items = layouts::findings(&self.session, &self.marks(), &m, &proposal);
        let fields = layouts::field_rows(&self.session, &self.marks().faults, &m);
        Some(crate::steps::of_layout(
            &self.session,
            &self.marks(),
            &m,
            &items,
            &fields,
        ))
    }

    /// The steps of the candidate range `[start, end)` of the image shown's module state
    /// (ABI-136.9): [`crate::steps::of_range`], with whether the range is API.
    pub fn range_steps(&self, start: u64, end: u64) -> Result<crate::steps::Steps, String> {
        let measured = self.session.shown_measured()?;
        let hands_out = self.session.range_hands_out(measured, start, end);
        Ok(crate::steps::of_range(
            &self.session,
            measured,
            start,
            end,
            hands_out,
        ))
    }

    /// Merge the adjacent candidate ranges `[a, b)` and `[b, c)` into one structure over `[a, c)`
    /// named `name` (ABI-136.9): refused where they are not two measured candidate ranges meeting
    /// at `b`, else written like any structure and held to the accesses by `check`.
    pub fn merge_ranges(
        &mut self,
        a: u64,
        b: u64,
        c: u64,
        name: &str,
    ) -> Result<Committed, String> {
        let measured = self.session.shown_measured()?;
        let ranges: Vec<(u64, u64)> = self
            .session
            .module_ranges()
            .into_iter()
            .map(|r| (r.start, r.end))
            .collect();
        if !ranges.contains(&(a, b)) || !ranges.contains(&(b, c)) {
            return Err(format!(
                "{a:#x}..{b:#x} and {b:#x}..{c:#x} are not two adjacent candidate ranges of \
                 measured/ (ABI-152): only adjacent ranges merge into one structure"
            ));
        }
        let _ = measured;
        self.commit(Target::Global { at: a, size: c - a }, name)
    }

    /// The byte grid of the selected layout.
    pub fn layout_grid(&self) -> Vec<layouts::GridRow> {
        match self.layout_model() {
            Some(m) => layouts::grid(&m, &self.proposal(&m.keys[0])),
            None => Vec::new(),
        }
    }

    /// Keep the layout selection on a row the list shows: the first one when the selected is hidden.
    fn settle_layouts(&mut self) {
        let rows = self.layout_rows();
        if !rows.contains(&self.selected[1]) {
            if let Some(first) = rows.first() {
                self.selected[1] = *first;
            }
        }
    }

    /// Select layout row `i`.
    pub fn select_layout(&mut self, i: usize) {
        self.changing(|w| {
            w.tab = Tab::Structures;
            w.selected[1] = i;
        });
    }

    /// Narrow the layout list to the rows `search` is part of; empty for every row.
    pub fn set_layout_search(&mut self, search: &str) {
        self.changing(|w| {
            w.layout_search = search.to_string();
            w.settle_layouts();
        });
    }

    /// Narrow the layout list to `view`.
    pub fn set_layout_view(&mut self, view: LayoutView) -> String {
        self.changing(|w| {
            w.layout_view = view;
            w.settle_layouts();
        });
        format!("view: {}", view.word())
    }

    /// Move the layout selection `delta` rows among those the list shows.
    pub fn move_layout(&mut self, delta: isize) {
        let rows = self.layout_rows();
        let at = rows
            .iter()
            .position(|i| *i == self.selected[1])
            .unwrap_or(0);
        let to = at
            .saturating_add_signed(delta)
            .min(rows.len().saturating_sub(1));
        if let Some(i) = rows.get(to) {
            self.select_layout(*i);
        }
    }

    /// Show layout row `i` even where the filters hide it, without changing them (ABI-137).
    fn reveal_layout(&mut self, i: usize) {
        self.layout_followed = None;
        if !self.layout_rows().contains(&i) {
            self.layout_followed = Some(i);
        }
    }

    fn with_model<R>(
        &mut self,
        f: impl FnOnce(&mut Session, &Model) -> Result<R, String>,
    ) -> Result<R, String> {
        let m = self.layout_model().ok_or("no measured layout selected")?;
        f(&mut self.session, &m)
    }

    /// The field under byte `at` split there, where `check` would accept what it makes.
    pub fn split(&mut self, at: u64) -> Result<String, String> {
        self.with_model(|s, m| {
            let fields = layouts::split(m, at)?;
            s.replace_fields(&m.keys[0], fields).map_err(|r| r.0)?;
            Ok(format!("split at +{at:#x}: a field of filler begins here"))
        })
    }

    /// Field `i` merged with the next, into filler.
    pub fn merge(&mut self, i: usize) -> Result<String, String> {
        self.with_model(|s, m| {
            let fields = layouts::merge(m, i)?;
            s.replace_fields(&m.keys[0], fields).map_err(|r| r.0)?;
            Ok("merged into filler: uint8_t[N] until a person divides it".into())
        })
    }

    /// Type suggestion `rank` of field `i` taken, with the access it rests on as its source.
    pub fn take_type(&mut self, i: usize, rank: usize) -> Result<String, String> {
        self.with_model(|s, m| {
            if i >= m.fields.len() {
                return Err("a type is for a field: choose one".into());
            }
            let suggestions = layouts::all_type_suggestions(s, m, i);
            let t = suggestions.iter().find(|t| t.rank == rank).ok_or_else(|| {
                format!(
                    "no type suggestion {rank}: an access that begins at this field suggests one"
                )
            })?;
            s.replace_fields(&m.keys[0], layouts::with_type(m, i, t))
                .map_err(|e| e.0)?;
            Ok(format!("{} from {}", t.ty, t.why))
        })
    }

    /// Name proposal `rank` for the structure or a field taken, with its source (ABI-77).
    pub fn take_name(&mut self, what: Named, rank: usize) -> Result<String, String> {
        self.with_model(|s, m| {
            let p = layouts::name_proposals(s, m, what)
                .into_iter()
                .find(|p| p.rank == rank)
                .ok_or_else(|| format!("no name proposal {rank} here"))?;
            let key = m.keys[0].clone();
            match what {
                Named::Structure => s.take_structure_name(&key, &p.name, p.source.clone()),
                Named::Field(i) => s.take_field_name(&key, i, &p.name, p.source.clone()),
            }
            .map_err(|e| e.0)?;
            Ok(format!("named {} from {}", p.name, p.what))
        })
    }

    /// FreeBSD's layout written over the selected structure, each field with its `freebsd` source.
    pub fn take_freebsd(&mut self) -> Result<String, String> {
        let what = self.on_key(|s, k| s.accept_freebsd_layout(k))?;
        Ok(format!("taken from FreeBSD: {what}"))
    }

    /// Where a line of a layout leads: its function's code, at the instruction where there is one,
    /// as a jump [`Self::back`] returns from.
    pub fn go(&mut self, go: &Go) -> Result<String, String> {
        let (library, nid, at) = match go {
            Go::Code { library, nid, at } => (library, nid, Some(*at)),
            Go::Function { library, nid } => (library, nid, None),
        };
        let message = self.jump_to(library, nid)?;
        if let Some(at) = at {
            if !self.code_to(at) {
                return Err(format!(
                    "{at:#x} is not in this function's listing: the access was made by a function \
                     it calls"
                ));
            }
        }
        Ok(message)
    }
}

/// What the doc and errors steps offer (decision-40, [`Workbench::carry`]): the session's
/// [`crate::carry::Carry`], each section rendered as the Sony page would show it.
#[derive(Debug, Clone, serde::Serialize)]
pub struct CarryView {
    pub chosen: Option<String>,
    pub matched: Option<atlas_external::freebsd_carry::Match>,
    pub missing: Option<String>,
    pub sections: Vec<CarryPreview>,
}

/// One section of a [`CarryView`].
#[derive(Debug, Clone, serde::Serialize)]
pub struct CarryPreview {
    pub section: String,
    pub slug: String,
    pub carried: bool,
    pub refused: Vec<crate::carry::CarryRefusal>,
    /// The Sony page's section with the ticked paragraphs carried, its origin line first, as the
    /// pinned mandoc renders it; or why there is none.
    pub preview: Result<Vec<String>, String>,
    /// Each paragraph, with its render, to tick or untick.
    pub paragraphs: Vec<ParagraphPreview>,
}

/// One paragraph of a [`CarryPreview`], as the pinned mandoc renders it alone.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ParagraphPreview {
    #[serde(flatten)]
    pub paragraph: crate::carry::CarryParagraph,
    pub rendered: Result<Vec<String>, String>,
}

/// Section `name` of a page mandoc rendered: its heading and every line up to the next heading.
pub fn rendered_section(lines: &[String], name: &str) -> Vec<String> {
    // A heading, or the footer: any line not indented.
    let heading = |l: &str| !l.is_empty() && !l.starts_with([' ', '\t']);
    let Some(start) = lines.iter().position(|l| l.trim_end() == name) else {
        return Vec::new();
    };
    let end = lines[start + 1..]
        .iter()
        .position(|l| heading(l))
        .map_or(lines.len(), |e| start + 1 + e);
    let mut out = lines[start..end].to_vec();
    while out.last().is_some_and(|l| l.trim().is_empty()) {
        out.pop();
    }
    out
}

impl Workbench {
    /// What the doc and errors steps offer for `nid` (decision-40): the matched page and how, and
    /// each section as the Sony page would carry it, `width` columns wide, beside what check refuses.
    pub fn carry(&self, nid: &str, width: usize) -> CarryView {
        let c = self.session.carry(nid);
        CarryView {
            chosen: c.chosen,
            matched: c.matched,
            missing: c.missing,
            sections: c
                .sections
                .into_iter()
                .map(|s| {
                    let preview = s
                        .page
                        .and_then(|page| self.render_mdoc(&page, width))
                        .map(|lines| rendered_section(&lines, &s.section));
                    let paragraphs = s
                        .paragraphs
                        .into_iter()
                        .map(|p| {
                            let page = format!(
                                ".Dd {}\n.Dt P 3\n.Os {}\n.Sh PARAGRAPH\n{}\n",
                                atlas_generate::manuals::DATE,
                                atlas_generate::manuals::OS,
                                p.lines.join("\n")
                            );
                            let rendered = self.render_mdoc(&page, width).map(|lines| {
                                let mut body = rendered_section(&lines, "PARAGRAPH");
                                if !body.is_empty() {
                                    body.remove(0);
                                }
                                body
                            });
                            ParagraphPreview {
                                paragraph: p,
                                rendered,
                            }
                        })
                        .collect();
                    CarryPreview {
                        section: s.section,
                        slug: s.slug,
                        carried: s.carried,
                        refused: s.refused,
                        preview,
                        paragraphs,
                    }
                })
                .collect(),
        }
    }
}

/// One of FreeBSD's pages with its render ([`Workbench::freebsd_pages`]).
#[derive(Debug, Clone, serde::Serialize)]
pub struct FreeBsdPage {
    #[serde(flatten)]
    pub manual: crate::Manual,
    /// The page as the pinned mandoc renders it, or why it could not.
    pub rendered: Result<Vec<String>, String>,
}
