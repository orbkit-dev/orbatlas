// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What a person working through the libraries has in front of them, with no terminal and no HTTP
//! (ps4-abi ABI-139, decision-36): the session, the entry selected in each list, what narrows the lists (the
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
use atlas_choices::entries::{Entry, FunctionEntry, Names};
use atlas_external::Tree;
use atlas_generate::progress::Group;
use serde::Serialize;
use serde_json::Value;

use crate::cite::Cited;
use crate::code::{Code, Pseudo};
use crate::findings::Finding;
use crate::layouts::{self, Layouts, Model, Named, Proposal};
use crate::marks::{Marks, Place as FaultPlace};
use crate::xrefs::{Sites, Xrefs};
use crate::{Part, Session, Sourced};

mod code;
mod edits;
mod findings;
pub mod global_names;
pub mod internal;
mod list_and_jumps;
pub use list_and_jumps::TEMPORARY_WHY;
mod saving;
mod source_form;
pub mod split;
pub mod structures;
pub mod summary;
mod versions_and_layouts;

/// `rows`, indexes of a list, grouped by progress in [`Group::ALL`]'s order: in progress by
/// percentage, highest first, every other group in list order (ps4-abi ABI-105).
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

/// What a line typed by a person will set when it is committed. A front end sends back the target a
/// [`Committed`] asked for, as it was serialised (ps4-abi ABI-136.6).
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
    /// The source of what was just typed: the entry, and the part it backs (ps4-abi decision-18), one of
    /// [`SOURCE_PARTS`].
    Source {
        what: Sourced,
        part: &'static str,
    },
    /// The doc of the function (`None`) or of its parameter (ps4-abi decision-24).
    Doc {
        param: Option<usize>,
    },
    /// What the manual page says of the return value (ps4-abi decision-33).
    ReturnsDoc,
    /// One error of the manual page, `<code> <text>` (ps4-abi decision-33).
    Error,
    /// One `see_also` of the manual page, added or removed (ps4-abi decision-33).
    SeeAlso,
    /// The integer arity a person chooses within the measured bounds (ps4-abi decision-39).
    Arity,
    /// That the function takes a variable list after its parameters, which its prologue shows
    /// (ps4-abi ABI-6).
    Variadic,
    /// A person's match of the function to a FreeBSD page, `name(section)` or `none` (ps4-abi decision-40).
    FreebsdPage,
    /// A label for the unexported function start at the address (ps4-abi ABI-76).
    Label {
        address: u64,
    },
    /// The source of the label just typed.
    LabelSource {
        address: u64,
    },
    /// The name or the type of the local at `storage` of the function at `function`, in the
    /// annotations of the image shown (ps4-abi decision-38, ABI-153).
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
    /// the annotations of the image shown (ps4-abi decision-38, ABI-153); typed again, it renames it and
    /// sets its range.
    Global {
        at: u64,
        size: u64,
    },
    /// A plain scalar global over `[at, at + size)` (ps4-abi ABI-136.9): one value, no fields; its name,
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
    /// A structure of the image shown, `size` bytes, a type a local may take (ps4-abi ABI-166): its name.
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
    "variadic",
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
    Variadic,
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
            TargetLine::Variadic => Target::Variadic,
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

/// What a person types for a doc's source (ps4-abi decision-24): a console run is the one expected.
pub const DOC_SOURCE_FORMS: &str = "console-run <run> · reading <image> <0xaddr> · \
    sony-string <image> <0xaddr> <text> · freebsd <commit> <page:line>";

/// What a person types for a chosen arity's source (ps4-abi decision-39).
pub const ARITY_SOURCE_FORMS: &str =
    "freebsd <commit> <page:line> · console-run <run> · reading <image> <0xaddr>";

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
        Target::Variadic => Some((Sourced::Function, "variadic")),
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
/// where the value needs its source (ps4-abi decision-18).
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

/// Where following a line of the code leads (ps4-abi ABI-136.15): a place, answered and never gone to.
/// The front end goes there, and the browser's history is the only way back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Followed {
    /// A branch: the line of its target in the same listing.
    Line { line: usize },
    /// A function: its library, and its NID, or `fn_<address>` for a function start the image does
    /// not export (ps4-abi ABI-74); the message says which.
    Place {
        library: String,
        function: String,
        message: String,
    },
}

/// A function of a library nothing measures, shown read-only (ps4-abi ABI-136.22): its image as the store
/// holds it for the firmware shown, found by the image's own export table or `.eh_frame`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Unmeasured {
    pub library: String,
    /// Its NID, or `fn_<address>` for a function start the image does not export.
    pub function: String,
    /// ps4libdoc's name for it, hashed to its NID (ps4-abi decision-8), else the function as given.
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

/// A destination and its independent code availability in the caller's firmware.
#[derive(Default)]
pub(crate) struct Destination {
    pub function: Option<atlas_api::FunctionId>,
    pub unavailable: Option<String>,
    pub message: String,
}

impl Destination {
    fn place(&self) -> Result<Followed, String> {
        let function = self.function.as_ref().ok_or_else(|| {
            self.unavailable
                .clone()
                .unwrap_or_else(|| "no function destination".into())
        })?;
        Ok(Followed::Place {
            library: function.library.clone(),
            function: function.function.clone(),
            message: self.message.clone(),
        })
    }
}

/// A call's card (ps4-abi ABI-136.23): the callee's declaration as decomp is told it, and what it rests on.
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    /// The resolved navigation identity, retained from the shared jump resolver.
    pub destination: Option<atlas_api::FunctionId>,
    /// The callee's library, and its NID or `fn_<address>`.
    pub library: String,
    pub function: String,
    pub name: String,
    /// `declared`, `pending`, `measured, not named`, `named, prototype measured`, `declared by libc`,
    /// `a proven thin wrapper`, `not measured`, `not exported` or `Ghidra's guess`.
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
    /// The line passes the function by its address, not calls it (ATL-25).
    pub passed: bool,
}

/// A trial's key: the revision, the local's function and storage, and the parts tried.
type Trial = (crate::code::ReadKey, u64, String, String);

/// A trial refused (ATL-55.7): why, and the part of the local it was refused on, where it was
/// one, so the refusal is drawn under that part's field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrialRefused {
    pub part: Option<crate::Part>,
    pub why: String,
}

/// Which view of the code a token is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeView {
    Listing,
    C,
}

/// What a token of the code offers (ps4-abi ABI-136.24): `local`, `call`, `global`, `constant` or `none`,
/// a heading, and each thing it offers with its key. Only what applies is listed.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TokenMenu {
    pub kind: String,
    pub head: String,
    pub items: Vec<MenuItem>,
    /// For a local: what Customize variable shows.
    pub local: Option<LocalInfo>,
    /// For a global: the names its `take` items take, in their order (ATL-29).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub takes: Vec<global_names::NameProposal>,
    /// For an unexported function, called, passed or shown (ATL-39): its address and the names
    /// its `take` items take, in their order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub named: Vec<(u64, internal::InternalName)>,
    /// What the menu is of, as its head names it (ATL-55.7): the token's text, a global's address.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title: String,
    /// Where a name given here goes (ATL-55.7): `header` or `reading`, for what can be named.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub destination: Option<&'static str>,
    /// What it is, in a sentence (ATL-55.7).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub about: String,
    /// For a pointer a line reads or writes through at an offset (owner, 2026-10-16): the field
    /// of the structure it points to its `field_of` item names.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field_of: Option<FieldThrough>,
}

/// A field of the structure a global points to, as a line of the C reads or writes it through
/// the global: the structure, the offset and width the code gives, the instruction and the image
/// it is read in; and why it cannot be named here, where a field of the structure has those bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FieldThrough {
    pub structure: String,
    pub offset: u64,
    pub width: u64,
    pub at: u64,
    pub image: String,
    pub taken: Option<String>,
}

/// One thing a token offers: what the page does for it (`customize`, `value`, `uses`, `copy`,
/// `card`, `follow`, `name`, `global`), its label, a detail and its key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MenuItem {
    pub action: String,
    pub label: String,
    pub detail: String,
    pub key: String,
    /// Why it cannot be chosen here, where it cannot (ATL-55.7): listed, not offered.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled: Option<String>,
    /// How many of what it shows there are (ATL-55.7): the lines of every use, a local's values.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<usize>,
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
    c.lines
        .iter()
        .find_map(|l| declaration_type(l.text().trim(), name))
}

/// The type `line` declares `name` of, if it is that local's declaration: `T name;`, `T name
/// [n];`, or a declarator in parentheses, a pointer to an array or to a function (`T (*name)
/// [n];`, typed `T (*) [n]`). A statement (an assignment, a call) declares nothing.
fn declaration_type(line: &str, name: &str) -> Option<String> {
    let rest = line.strip_suffix(';')?;
    let identifier = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let at = rest
        .match_indices(name)
        .find(|(at, _)| {
            !rest[..*at].ends_with(identifier) && !rest[*at + name.len()..].starts_with(identifier)
        })?
        .0;
    let after = rest[at + name.len()..].trim();
    let before = rest[..at].trim();
    if before.is_empty() || before.contains('=') {
        return None;
    }
    if !before.contains(['(', ')']) {
        return (after.is_empty() || after.starts_with('[')).then(|| {
            if after.is_empty() {
                before.to_string()
            } else {
                format!("{before} {after}")
            }
        });
    }
    // `T (*name) [n]`: one parenthesis opened before the name, only stars after it, closed
    // right after the name, and what follows an array's or a parameter list's.
    let (base, stars) = before.split_once('(')?;
    let (base, stars) = (base.trim(), stars.trim());
    let closed = after.strip_prefix(')')?.trim();
    (!base.is_empty()
        && !base.contains(['(', ')'])
        && !stars.is_empty()
        && stars.chars().all(|c| c == '*')
        && (closed.starts_with('[') || closed.starts_with('(')))
    .then(|| format!("{base} ({stars}) {closed}"))
}

/// Why `library` is not measured, and what that leaves of it (ps4-abi ABI-136.22).
pub fn unmeasured_banner(library: &str) -> String {
    // ATL-84 (owner, 2026-10-13): a corpus image's code is not annotated for now.
    if let Some(c) = atlas_api::CorpusImage::of(library) {
        let whose = match c.kind() {
            atlas_api::CorpusKind::Title { title } => format!("retail title {title}'s own code"),
            atlas_api::CorpusKind::Sony => "Sony's application".to_string(),
            atlas_api::CorpusKind::Other { id } => format!("an application of corpus {id}"),
        };
        return format!(
            "{} is {whose}, a caller read from the store's corpus {}, read only: nothing of it is \
             named or annotated, and nothing of it is saved into the project. What the \
             libraries name applies to its calls into them; its own functions and locals stay \
             the decompiler's",
            c.image, c.corpus
        );
    }
    if let Some(s) = atlas_api::SystemImage::of(library) {
        return format!(
            "The code of the file {}, read by its path and not by a library's name, which may open \
             another file. It is read from your own image in the store, read only: no steps, \
             nothing of names/ or annotations/; its calls can be followed",
            s.file()
        );
    }
    let why = if atlas_generate::libc_report::LIBC_LIBRARIES.contains(&library) {
        "libc is FreeBSD's in orbsdk, built over libkernel, so orbatlas measures and declares none \
         of it (ps4-abi decision-37)"
            .to_string()
    } else {
        format!(
            "measured/ holds no {library}/; orbatlas measures the Sony APIs open source cannot replace \
             (ps4-abi decision-37), and this library is not among those measured"
        )
    };
    format!(
        "{library} is not measured: {why}. Its code is read from your own image in the store, read \
         only: no steps, nothing of names/ or annotations/; its calls can be followed"
    )
}

/// What a save did: each file, saved or refused, and the files it refused because they changed on
/// disk since they were read (ps4-abi ABI-98), which only a save confirming them overwrites.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Saved {
    /// No writes were attempted because the submission preflight refused.
    #[serde(skip)]
    pub(crate) preflight_refused: bool,
    pub results: Vec<(PathBuf, Result<(), String>)>,
    pub changed_on_disk: Vec<PathBuf>,
    pub message: String,
    /// Every contradiction that refused the current library's file, each with the step it is
    /// fixed in (ps4-abi ABI-136.19).
    pub faults: Vec<SaveFault>,
}

/// A fault a save was refused for (a contradiction, or a part not given yet), and where it is
/// fixed: the function and its step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SaveFault {
    pub library: String,
    /// The function's NID, where the contradiction is in a function's entry.
    pub nid: Option<String>,
    /// That function's name as its entry writes it.
    pub name: Option<String>,
    /// `sceKernelUnlink · doc`.
    pub label: String,
    pub step: Option<crate::steps::Kind>,
    pub position: Option<usize>,
    pub code: String,
    pub message: String,
    /// It says only that a part is not given yet ([`atlas_choices::names::not_given_yet`]).
    pub unfinished: bool,
}

/// What a discard did: the names files whose unsaved edits were dropped, and a sentence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Discarded {
    pub files: Vec<PathBuf>,
    pub message: String,
}

/// The name, the return type and the manual page's fields of a function's entry.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Head {
    pub name: Option<String>,
    /// Marked ready in names/ (ps4-abi ABI-104).
    pub ready: bool,
    pub unsure: bool,
    pub variadic: bool,
    pub doc: Option<String>,
    /// The manual page's errors, each `{code, text}` as names/ holds it (ps4-abi decision-33).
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
    /// that source; and the parts written with no source backing them (ps4-abi decision-18, decision-33).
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
    /// Its place in the list, what an edit of it names.
    pub position: usize,
    /// The integer argument it is, what the measurement and its step name: other than `position`
    /// after a float, which takes no integer register, and none for the float itself.
    pub argument: Option<usize>,
    /// The names entry, `None` for an argument measured or counted by the chosen arity and not
    /// declared yet.
    pub declared: Option<atlas_choices::entries::Param>,
    /// The kinds of source on it, and the parts (name, type, doc) none backs (ps4-abi decision-18).
    pub sources: Vec<String>,
    pub unsourced: Vec<String>,
    /// Every source of the parameter, labelled, and each part a source backs, with that source.
    pub cited: Vec<Cited>,
    pub sourced: BTreeMap<String, Cited>,
    /// What was measured at the position.
    pub measure: String,
    /// The same, as facts (ATL-55.12).
    pub measured: atlas_api::Measure,
    /// Whether the measured floor counts it: the function was seen using it.
    pub seen: bool,
    pub suggestions: Vec<crate::Suggestion>,
    /// Why no suggestion can be taken into it, where none can: the names entry lacks it and may
    /// not be given it ([`crate::Session::params_missing`], ATL-37).
    pub untakeable: Option<String>,
    /// Where the argument reaches after arithmetic, and the ioctl structure it was stored into
    /// (ps4-abi ABI-144): context, weaker than a suggestion.
    pub derived: Vec<String>,
}

/// The parts of a function's own entry a person writes prose or a type for, each needing a source.
const HEAD_PARTS: &[&str] = &["returns", "doc", "returns_doc", "errors", "freebsd_page"];

fn head(
    entry: Option<&FunctionEntry>,
    record: Option<&Value>,
    trees: &[Tree],
    sizes: &atlas_shared::types::Sizes,
) -> Head {
    let Some(e) = entry else {
        return Head {
            returns_measured: atlas_generate::manuals::return_facts(None, record, sizes),
            ..Head::default()
        };
    };
    let cited = crate::cite::cited_sources(e.sources(), trees);
    let strings = |key: &str| -> Vec<String> {
        e.rest
            .get(key)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect()
    };
    Head {
        name: Some(e.function.clone()),
        ready: e.flag("ready"),
        unsure: e.flag("unsure"),
        variadic: e.flag("variadic"),
        doc: e.text("doc").map(str::to_string),
        errors: e
            .rest
            .get("errors")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
        see_also: strings("see_also"),
        returns: e.returns.clone(),
        returns_sourced: e
            .returns
            .as_ref()
            .map(|_| e.sources().iter().any(|s| s.backs("returns"))),
        returns_doc: e.text("returns_doc").map(str::to_string),
        returns_measured: atlas_generate::manuals::return_facts(
            serde_json::to_value(e).ok().as_ref(),
            record,
            sizes,
        ),
        sourced: sourced(&cited),
        cited,
        unsourced: e.unbacked(HEAD_PARTS),
    }
}

/// The kinds of source on a parameter or field, and the parts none backs (ps4-abi decision-18,
/// ps4-abi decision-24).
pub fn sources(v: &impl Entry) -> (Vec<String>, Vec<String>) {
    let kinds = v.sources().iter().filter_map(|s| s.kind.clone()).collect();
    (kinds, v.unbacked(&["name", "type", "doc"]))
}

/// The function the code views show (ps4-abi ABI-136.15): an export of the current library by its NID, an
/// unexported function start of it (ps4-abi ABI-74), or a function of a library nothing measures, read
/// only (ps4-abi ABI-136.22). Which one is shown is the front end's; every view of the code is asked with
/// it (decision-10).
#[derive(Debug, Clone, PartialEq)]
pub enum Shown {
    Export(String),
    Unexported {
        start: u64,
        end: u64,
    },
    Unmeasured(Unmeasured),
    /// A complete measured view carried with a read, never selected for edits.
    InImage {
        explicit: bool,
        measured: Arc<Value>,
        function: String,
        start: u64,
        end: Option<u64>,
    },
}

impl Shown {
    pub(crate) fn measured<'a>(&'a self, session: &'a Session) -> Result<&'a Value, String> {
        match self {
            Self::InImage { measured, .. } => Ok(measured),
            Self::Unmeasured(u) => Ok(&u.image),
            _ => session.shown_measured(),
        }
    }

    /// The export's NID, where the code shows one.
    pub fn nid(&self) -> Option<&str> {
        match self {
            Shown::Export(nid) => Some(nid),
            _ => None,
        }
    }
}

/// What an edit is made on: a function of the current library by its NID, a layout by its key,
/// or the code shown (decision-10: which one is the front end's).
#[derive(Debug, Clone, Copy)]
pub enum On<'a> {
    Function(&'a str),
    Layout(&'a str),
    Code(&'a Shown),
}

impl On<'_> {
    /// The function it names: the one shown, where the code shows an export.
    fn nid(&self) -> Option<&str> {
        match self {
            On::Function(nid) => Some(nid),
            On::Code(shown) => shown.nid(),
            On::Layout(_) => None,
        }
    }
}

/// A library and its revision: what a cache of the workbench is kept by.
type Revised = (String, u64);

/// A function's progress entry, where it has one.
type Assessed = Option<atlas_generate::progress::Entry>;

/// What is left of each function of a library (ATL-55.6), by its NID.
pub type Lefts = BTreeMap<String, Vec<crate::steps::Left>>;

/// What is left of each function of a library, by the marks it was read for (ATL-55.6).
type LeftsOf = BTreeMap<String, (Arc<Marks>, Arc<Lefts>)>;

/// The workbench: a session, its edits, and the caches every answer about it is read from. What a
/// front end shows, selects, searches and follows is its own (decision-10).
pub struct Workbench {
    /// Every library opened; the current one is what every action works on (ps4-abi doc-5 §3.6).
    pub session: Session,
    /// The image structure last named, whose source the next line asks (ps4-abi ABI-166).
    structure_named: Option<String>,
    /// The ranges of data, `(start, end)`, a submission's own instances lay the structure it makes
    /// over: a source of it may be read where its bytes are accessed (atl-107.48).
    pub(crate) structure_over: Vec<(u64, u64)>,
    /// Customize variable's C after, per pending value and the revision it was tried over
    /// (ps4-abi ABI-136.24).
    trials: RefCell<BTreeMap<Trial, Result<Arc<Pseudo>, TrialRefused>>>,
    /// The code (ps4-abi ABI-46), when an image was looked for.
    pub code: Option<Code>,
    /// The cross-references (ps4-abi ABI-65), when an index can be built.
    pub xrefs: Option<Xrefs>,
    /// ATL-84: the store's caller corpora a corpus source is held to, read once per store and
    /// platform.
    corpora: RefCell<BTreeMap<(std::path::PathBuf, String), crate::corpus_source::Corpora>>,
    /// The list's marks and the contradictions, per library, for one revision of each.
    marks: RefCell<BTreeMap<String, Arc<Marks>>>,
    /// How many times the marks were built: once per change, never per request.
    pub marks_built: Cell<usize>,
    /// The library of each build of the marks, in order (ATL-78: what the project's progress
    /// counts is built, and a test counts it).
    pub marks_of: RefCell<Vec<String>>,
    /// What is left of each function of the marks it was read for (ATL-55.6), per library.
    lefts: RefCell<LeftsOf>,
    /// What check says of the current library, for one revision of it (ATL-38): the marks' and the
    /// edited function's alone.
    faults: RefCell<Option<(Revised, Arc<Vec<atlas_choices::names::Fault>>)>>,
    /// One function's progress entry, assessed alone for one revision while the marks of that
    /// revision are not built (ATL-38).
    entry: RefCell<Option<((Revised, String), Assessed)>>,
    layouts: RefCell<Option<Arc<Layouts>>>,
    /// How many times the layout list was built: once per change.
    pub layouts_built: Cell<usize>,
    /// FreeBSD's layout per library and key: reading one compiles a header.
    proposals: RefCell<BTreeMap<(String, String), Arc<Proposal>>>,
    /// The pinned mandoc a manual page is rendered by; `None` takes the settings'.
    mandoc: Option<PathBuf>,
    /// Who reaches each function start, per image, read once (ATL-30).
    reach: RefCell<BTreeMap<crate::code::ReadKey, Arc<summary::Reach>>>,
}

/// What the workbench keeps for the revisions it has read, set aside while an edit is tried and
/// put back after it (ATL-55.4), so a trial costs no later answer its cache.
pub(crate) struct Kept {
    marks: BTreeMap<String, Arc<Marks>>,
    lefts: LeftsOf,
    faults: Option<(Revised, Arc<Vec<atlas_choices::names::Fault>>)>,
    entry: Option<((Revised, String), Assessed)>,
}

impl Workbench {
    /// Run one edit/form operation against a complete image view. Never leave the selected
    /// measurement or image-dependent progress caches behind, including on refusal.
    pub(crate) fn editing_image<T, E>(
        &mut self,
        measured: Value,
        annotations: Option<PathBuf>,
        f: impl FnOnce(&mut Self) -> Result<T, E>,
    ) -> Result<T, E> {
        let same_image =
            crate::code::image_key(&measured) == crate::code::image_key(&self.session.lib.image);
        let name = crate::code::record_image(&measured, &Value::Null).to_string();
        let catalog = self
            .session
            .complete_measurements()
            .into_iter()
            .cloned()
            .collect();
        let outer_catalog = self.session.original_catalog.replace(catalog);
        let older = std::mem::take(&mut self.session.lib.older);
        self.session.lib.older = older
            .iter()
            .filter_map(|(fw, doc)| {
                crate::code::measured_image(doc, &name)
                    .ok()
                    .map(|view| (fw.clone(), view.into_owned()))
            })
            .collect();
        let runs = (!same_image).then(|| {
            // A set is the library's in every image, so its numbers are still held to the runs.
            let numbers = self.session.lib.hardware.as_ref();
            let numbers = numbers.and_then(atlas_format::hardware::values::alone);
            (
                std::mem::replace(&mut self.session.lib.hardware, numbers),
                std::mem::take(&mut self.session.lib.corpora),
                std::mem::take(&mut self.session.lib.console),
            )
        });
        let read = std::mem::take(&mut self.session.lib.read);
        let previous = std::mem::replace(&mut self.session.lib.measured, measured);
        let outer = self.session.original_measurement.replace(previous);
        let outer_annotations =
            std::mem::replace(&mut self.session.editing_annotations, annotations);
        let image = std::mem::replace(
            &mut self.session.lib.image,
            self.session.lib.measured.clone(),
        );
        let kept = self.kept();
        // Layout keys and proposal keys omit the image. Keep these caches inside the
        // same measurement scope instead of reusing another image's answers.
        let layouts = self.layouts.borrow_mut().take();
        let proposals = std::mem::take(&mut *self.proposals.borrow_mut());
        self.marks.borrow_mut().clear();
        self.lefts.borrow_mut().clear();
        self.faults.borrow_mut().take();
        self.entry.borrow_mut().take();
        let answer = f(self);
        self.session.lib.measured = self
            .session
            .original_measurement
            .take()
            .expect("scoped measurement");
        self.session.original_measurement = outer;
        self.session.original_catalog = outer_catalog;
        self.session.editing_annotations = outer_annotations;
        self.session.lib.image = image;
        self.session.lib.older = older;
        self.session.lib.read = read;
        if let Some((hardware, corpora, console)) = runs {
            self.session.lib.hardware = hardware;
            self.session.lib.corpora = corpora;
            self.session.lib.console = console;
        }
        self.put_back(kept);
        *self.layouts.borrow_mut() = layouts;
        *self.proposals.borrow_mut() = proposals;
        answer
    }

    /// What the caches hold now, to [`Workbench::put_back`] after a trial.
    pub(crate) fn kept(&self) -> Kept {
        Kept {
            marks: self.marks.borrow().clone(),
            lefts: self.lefts.borrow().clone(),
            faults: self.faults.borrow().clone(),
            entry: self.entry.borrow().clone(),
        }
    }

    /// The caches as [`Workbench::kept`] found them: what a trial read at its own revision, which
    /// no later query asks, gone.
    pub(crate) fn put_back(&self, k: Kept) {
        *self.marks.borrow_mut() = k.marks;
        *self.lefts.borrow_mut() = k.lefts;
        *self.faults.borrow_mut() = k.faults;
        *self.entry.borrow_mut() = k.entry;
    }

    pub fn new(session: Session) -> Workbench {
        Workbench {
            session,
            structure_named: None,
            structure_over: Vec::new(),
            trials: RefCell::new(BTreeMap::new()),
            code: None,
            xrefs: None,
            corpora: RefCell::new(BTreeMap::new()),
            marks: RefCell::new(Default::default()),
            marks_built: Cell::new(0),
            marks_of: RefCell::new(Vec::new()),
            lefts: RefCell::new(Default::default()),
            faults: RefCell::new(None),
            entry: RefCell::new(None),
            layouts: RefCell::new(None),
            layouts_built: Cell::new(0),
            proposals: RefCell::new(Default::default()),
            mandoc: None,
            reach: RefCell::new(BTreeMap::new()),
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
}

/// What the doc and errors steps offer (ps4-abi decision-40, [`Workbench::carry`]): the session's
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
    /// The Sony page's section with the ticked paragraphs carried, its origin line below them, as the
    /// pinned mandoc renders it; or why there is none.
    pub preview: Result<Vec<String>, String>,
    /// Each paragraph, with its render, to tick or untick.
    pub paragraphs: Vec<ParagraphPreview>,
    /// An errno-wrapper's ERRORS, its paragraphs its entries (decision-17).
    pub by_entry: bool,
}

/// One paragraph of a [`CarryPreview`], as the pinned mandoc renders it alone.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ParagraphPreview {
    #[serde(flatten)]
    pub paragraph: crate::carry::CarryParagraph,
    pub rendered: Result<Vec<String>, String>,
    /// Its Markdown, as the pinned mandoc writes it (`-T markdown`): what the material's page reads
    /// back into the structure mandoc gives it.
    pub markdown: Result<Vec<String>, String>,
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
    /// What the doc and errors steps offer for `nid` (ps4-abi decision-40): the matched page and how, and
    /// each section as the Sony page would carry it, `width` columns wide, beside what check refuses.
    pub fn carry(&self, nid: &str, width: usize) -> CarryView {
        let c = self.session.carry(nid);
        // An entry of an errno-wrapper's ERRORS: its text, its error shown beside it as the value
        // returned (decision-17).
        let body = |p: &crate::carry::CarryParagraph| -> Vec<String> {
            match p.error {
                Some(_) => p.lines.get(1..).unwrap_or_default().to_vec(),
                None => p.lines.clone(),
            }
        };
        // Every paragraph's Markdown, which the material's page reads back into its structure
        // (ATL-55.8 follow-up), in one run of mandoc.
        let bodies: Vec<Vec<String>> = c
            .sections
            .iter()
            .flat_map(|s| s.paragraphs.iter().map(body))
            .collect();
        let mut markdown = self.paragraphs_markdown(&bodies).into_iter();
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
                            let lines = body(&p);
                            let page = format!(
                                ".Dd {}\n.Dt P 3\n.Os {}\n.Sh PARAGRAPH\n{}\n",
                                atlas_generate::manuals::DATE,
                                atlas_generate::manuals::OS,
                                lines.join("\n")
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
                                markdown: markdown.next().unwrap_or_else(|| {
                                    Err("mandoc wrote fewer paragraphs than it was given".into())
                                }),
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
                        by_entry: s.by_entry,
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

#[cfg(test)]
mod tests {
    use super::declaration_type;

    #[test]
    fn editing_image_isolates_layout_caches_and_restores_them_on_refusal() {
        use super::*;
        use serde_json::json;
        let library = "libSynthetic";
        let key = "libSynthetic:synthetic:arg0";
        let extra = "libSynthetic:synthetic:arg1";
        let measured = json!({"library":library, "image":{"name":"base.sprx", "source_path":"base.sprx", "firmware":"1.00"},
        "functions":{}, "structures":{
            (key):{"from":{"function_nid":"synthetic", "arg":0}},
            (extra):{"from":{"function_nid":"synthetic", "arg":1}}
        }});
        let mut alternate = measured.clone();
        alternate["image"]["name"] = json!("alternate.sprx");
        alternate["image"]["source_path"] = json!("alternate.sprx");
        alternate["structures"]
            .as_object_mut()
            .unwrap()
            .remove(extra);
        alternate["structures"][key]
            .as_object_mut()
            .unwrap()
            .remove("from");
        let session = Session::from_parts(
            crate::NamesPath::new("names/libSynthetic.yaml").unwrap(),
            measured,
            None,
        )
        .unwrap();
        let mut wb = Workbench::new(session);
        let base_layouts = wb.layouts();
        let base_proposal = wb.proposal(key);
        assert!(matches!(
            base_proposal.as_ref(),
            Err(crate::LayoutRefusal::NoPrototype)
        ));
        let answer = wb.editing_image(alternate, None, |wb| {
            let layouts = wb.layouts();
            assert!(!Arc::ptr_eq(&layouts, &base_layouts));
            assert!(!layouts.rows.iter().any(|r| r.key == extra));
            let proposal = wb.proposal(key);
            assert!(matches!(
                proposal.as_ref(),
                Err(crate::LayoutRefusal::NotAnArgument(_))
            ));
            assert!(!Arc::ptr_eq(&proposal, &base_proposal));
            Err::<(), _>("synthetic refusal")
        });
        assert_eq!(answer, Err("synthetic refusal"));
        // Control: outside the image scope, the exact base answers are still cached.
        assert!(Arc::ptr_eq(&wb.layouts(), &base_layouts));
        assert!(wb.layouts().rows.iter().any(|r| r.key == extra));
        assert!(Arc::ptr_eq(&wb.proposal(key), &base_proposal));
    }

    /// A local declared through a pointer to an array (decomp's `T (*name) [n]`, as a caller's
    /// C in a corpus has it) has its declared type, and so its Customize form; as have a scalar
    /// and an array. The control: a statement naming the local, an assignment or a call, in
    /// parentheses or not, declares nothing.
    #[test]
    fn a_pointer_to_an_array_is_declared_as_a_scalar_and_an_array_are() {
        for (line, name, ty) in [
            ("pid_t pid;", "pid", "pid_t"),
            ("off_t off;", "off", "off_t"),
            ("uint32_t t;", "t", "uint32_t"),
            ("SyntheticValue *Value;", "Value", "SyntheticValue *"),
            ("pid_t (*pid) [4];", "pid", "pid_t (*) [4]"),
            ("uint8 in_RCX;", "in_RCX", "uint8"),
            (
                "xunknown1 axStack_128 [24];",
                "axStack_128",
                "xunknown1 [24]",
            ),
            ("xunknown1 (*in_R8) [16];", "in_R8", "xunknown1 (*) [16]"),
            (
                "xunknown1 (**ppxStack_100) [16];",
                "ppxStack_100",
                "xunknown1 (**) [16]",
            ),
            ("int4 (*pfVar1)(int8 *);", "pfVar1", "int4 (*) (int8 *)"),
        ] {
            assert_eq!(Some(ty.to_string()), declaration_type(line, name), "{line}");
        }
        for (line, name) in [
            ("pid_t other_pid;", "pid"),
            ("pid_t pid_other;", "pid"),
            ("pid_t pid;", "pi"),
            ("uVar4 = (uint8)param_10;", "param_10"),
            ("paxStack_100 = param_14;", "paxStack_100"),
            ("fn_20e0d10(param_1,in_R8);", "in_R8"),
            ("fn_20e0d10((*in_R8));", "in_R8"),
            ("(*in_R8)[0] = 1;", "in_R8"),
        ] {
            assert_eq!(None, declaration_type(line, name), "{line}");
        }
    }
}
