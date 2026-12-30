// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! How complete each function and each structure is (ps4-abi ABI-104): a checklist of elements, the share
//! established, and for each missing element the methods that could still establish it. An entry
//! is exhausted when nothing but a person's choice, or nothing known, is left; a person marks it
//! `ready: true` in `names/`. `ps4-abi progress` and the workbench read this one API. docs/progress.md.
//!
//! ⚠ Nothing here is a rule of its own. Whether an element is established is asked of the code that
//! decides it everywhere else: the generator's declaration and arity rule, check's faults and its
//! source rules, console-candidates' classification of a layout, FreeBSD's agreeing page, and the
//! corpus and console overlays. A second rule would let this list call something done that the
//! header does not declare.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Map, Value};

use atlas_format::measured::{self as model, Argument, FunctionRecord, StructureRecord};

use crate::candidates::{self, Layout};
use crate::flows;
use crate::generate;
use crate::libc_report::TreeVerdict;
use atlas_choices::names::{self, Fault};
use atlas_external::freebsd_compare;
use atlas_external::freebsd_man::{self, Prototype};

/// A way a missing element could still be established, derived from what is measured.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Method {
    /// A console run that fills an out-buffer twice (0xAA, 0x55) and reads what the call wrote:
    /// the layout is on console-candidates' list.
    ConsoleTwoFills,
    /// A console run that finds how far the call reads an input.
    ConsoleReadExtent,
    /// No caller in the system modules or any corpus: a bound callers give needs a new corpus, or
    /// a console run.
    CorpusOrConsole,
    /// A FreeBSD page that agrees with the measurement proposes it (ps4-abi decision-15): the page.
    FreeBsdPage(String),
    /// A person's choice, with a clean source (ps4-abi decision-18).
    Person(String),
    /// Nothing known could establish it, and why.
    NoneKnown(String),
    /// Context, not a method: the argument reaches a callee's parameter after arithmetic (ps4-abi ABI-144),
    /// which says what the value is used as there, weaker than an unmoved flow.
    Derived(String),
    /// Context, not a method: the argument was stored into the structure an ioctl call passed
    /// (ps4-abi ABI-144), a field of a structure of the command's length.
    IoctlField(String),
    /// Nothing measured it, but names/ gives the parameter a type with a source of this kind
    /// (ps4-abi ABI-142): a person's choice, which still establishes no measurement.
    Sourced(String),
    /// Nothing of its own: it follows once the named elements are established.
    Follows(String),
}

impl Method {
    /// Whether this method is one a tool or a console could still apply. A person's choice, a
    /// method nobody knows and an element that only follows others are not.
    pub fn available(&self) -> bool {
        matches!(
            self,
            Method::ConsoleTwoFills
                | Method::ConsoleReadExtent
                | Method::CorpusOrConsole
                | Method::FreeBsdPage(_)
        )
    }

    pub fn text(&self) -> String {
        match self {
            Method::ConsoleTwoFills => {
                "console two-fills run (an out-buffer console-candidates lists)".into()
            }
            Method::ConsoleReadExtent => "console read-extent run".into(),
            Method::CorpusOrConsole => {
                "no callers in any corpus: only from a console run or a new corpus".into()
            }
            Method::FreeBsdPage(page) => format!("FreeBSD page proposes: {page}"),
            Method::Person(what) => format!("a person: {what}"),
            Method::NoneKnown(why) => format!("none known: {why}"),
            Method::Sourced(kind) => format!("sourced ({kind}), not measured"),
            Method::Derived(context) => format!("derived: {context}"),
            Method::IoctlField(context) => format!("ioctl field: {context}"),
            Method::Follows(what) => format!("follows from: {what}"),
        }
    }
}

/// One item of an entry's checklist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
    pub what: String,
    /// A person's part — a name or a type — rather than a measurement.
    pub person: bool,
    pub established: bool,
    /// What could still establish it; empty when it is established.
    pub methods: Vec<Method>,
    /// The version it is about, for a difference across the range (ps4-abi decision-29 §7): its tag. `None`
    /// for an element of the declared version itself.
    pub across: Option<String>,
}

impl Element {
    fn measured(what: impl Into<String>, established: bool, methods: Vec<Method>) -> Element {
        Element {
            what: what.into(),
            person: false,
            established,
            methods: if established { Vec::new() } else { methods },
            across: None,
        }
    }

    fn chosen(what: impl Into<String>, established: bool, methods: Vec<Method>) -> Element {
        Element {
            person: true,
            ..Element::measured(what, established, methods)
        }
    }

    /// Its methods as one line.
    pub fn methods_text(&self) -> String {
        if self.methods.is_empty() {
            return "none known".into();
        }
        self.methods
            .iter()
            .map(Method::text)
            .collect::<Vec<_>>()
            .join("; ")
    }
}

/// An entry's checklist.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Progress {
    pub elements: Vec<Element>,
    /// What the checklist leaves out as not applicable, and why: a string argument's size (ps4-abi ABI-109).
    pub not_applicable: Vec<String>,
}

impl Progress {
    pub fn applicable(&self) -> usize {
        self.elements.len()
    }

    pub fn established(&self) -> usize {
        self.elements.iter().filter(|e| e.established).count()
    }

    /// Established ÷ applicable, in percent; 100 where nothing applies.
    pub fn percent(&self) -> f64 {
        match self.applicable() {
            0 => 100.0,
            n => self.established() as f64 * 100.0 / n as f64,
        }
    }

    /// The person's part: `(established, applicable)`.
    pub fn person(&self) -> (usize, usize) {
        let mine = self.elements.iter().filter(|e| e.person);
        (mine.clone().filter(|e| e.established).count(), mine.count())
    }

    pub fn missing(&self) -> impl Iterator<Item = &Element> {
        self.elements.iter().filter(|e| !e.established)
    }

    /// Whether no missing element has a method but a person's choice, or none at all. Computed,
    /// never declared.
    pub fn exhausted(&self) -> bool {
        self.missing()
            .all(|e| !e.methods.iter().any(Method::available))
    }

    /// What to do next: the first missing element a tool or a console could establish, with that
    /// method; else the first a person could; else the first missing.
    pub fn next_step(&self) -> Option<(&Element, Option<&Method>)> {
        let first = |pick: &dyn Fn(&Method) -> bool| {
            self.missing()
                .find_map(|e| e.methods.iter().find(|m| pick(m)).map(|m| (e, Some(m))))
        };
        first(&|m| m.available())
            .or_else(|| first(&|m| matches!(m, Method::Person(_))))
            .or_else(|| self.missing().next().map(|e| (e, e.methods.first())))
    }
}

// The kinds of row, and which faults contradict one (ps4-abi ABI-111), are the names check's: one rule.
use atlas_choices::names::{contradicts, Kind};

/// How much is known of a row, most first (ATL-34): the order the site lists a library's functions
/// in, and the badge each row shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
pub enum Known {
    /// Marked `ready: true` in names/.
    Ready,
    /// Named in names/, with every parameter named and typed and a return type.
    Typed,
    /// Named in names/.
    Named,
    /// Nothing named in names/, and a measurement established.
    Measured,
    /// Nothing named, nothing measured.
    Nothing,
}

impl Known {
    pub const ALL: [Known; 5] = [
        Known::Ready,
        Known::Typed,
        Known::Named,
        Known::Measured,
        Known::Nothing,
    ];

    pub fn word(self) -> &'static str {
        match self {
            Known::Ready => "ready",
            Known::Typed => "named and typed",
            Known::Named => "named",
            Known::Measured => "measured only",
            Known::Nothing => "nothing known",
        }
    }

    /// The CSS class of its badge.
    pub fn class(self) -> &'static str {
        match self {
            Known::Ready => "k-ready",
            Known::Typed => "k-typed",
            Known::Named => "k-named",
            Known::Measured => "k-measured",
            Known::Nothing => "k-nothing",
        }
    }

    /// Of a row whose names entry is `entry` (a function's or a structure's) and whose checklist
    /// is `progress`.
    pub fn of(entry: Option<&Value>, progress: &Progress) -> Known {
        match entry {
            Some(e) if e["ready"] == true => Known::Ready,
            Some(e) => {
                let filled = |v: &Value, key: &str| v[key].as_str().is_some_and(|s| !s.is_empty());
                let typed = match (e.get("params"), e.get("fields")) {
                    (Some(Value::Array(ps)), _) => {
                        filled(e, "returns")
                            && ps.iter().all(|p| filled(p, "name") && filled(p, "type"))
                    }
                    (_, Some(Value::Array(fs))) => {
                        !fs.is_empty() && fs.iter().all(|f| filled(f, "name") && filled(f, "type"))
                    }
                    _ => false,
                };
                if typed {
                    Known::Typed
                } else {
                    Known::Named
                }
            }
            None if progress
                .elements
                .iter()
                .any(|el| !el.person && el.established) =>
            {
                Known::Measured
            }
            None => Known::Nothing,
        }
    }
}

/// One function or one layout, with its checklist.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub kind: Kind,
    /// The NID of a function; the measured key of a layout, empty for a structure bound to none.
    pub key: String,
    /// Its name in `names/`, else ps4libdoc's; the structure bound to a layout.
    pub name: Option<String>,
    /// Marked `ready: true` in `names/`.
    pub ready: bool,
    /// How much is known of it ([`Known::of`], ATL-34).
    pub known: Known,
    /// The NID of the function whose argument or return a layout is ([`reached_from`]); `None` for a
    /// function and a structure bound to none.
    pub reached_from: Option<String>,
    pub progress: Progress,
    /// Where a pinned tree's page makes the function libc's ([`linked_by_libc`]): what each tree's
    /// page says of it, libc-report's own computation. `None` for a row in the naming queue.
    pub libc: Option<Vec<TreeVerdict>>,
    /// The system image a function is only in, or the function a layout is reached from is
    /// ([`crate::roots::system_image`], ps4-abi ABI-154): out of the naming queue unless a set names it.
    pub system: Option<String>,
}

impl Row {
    /// How the row is shown: its name, else its key.
    pub fn shown(&self) -> String {
        match (&self.name, self.kind) {
            (Some(n), Kind::Structure) if !self.key.is_empty() => format!("{n} ({})", self.key),
            (Some(n), _) => n.clone(),
            (None, _) => self.key.clone(),
        }
    }

    /// `<key>: ` for a layout, so a structure bound to several says which one misses what.
    pub fn prefix(&self) -> String {
        match self.kind {
            Kind::Structure if !self.key.is_empty() => format!("{}: ", self.key),
            _ => String::new(),
        }
    }
}

/// What a row is to a person naming the library.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    /// Marked `ready: true`, and consistent.
    Ready,
    /// Nothing but a person's choice, or nothing known, is left: ready to mark.
    Exhausted,
    InProgress,
    /// None of the person's part is done.
    Untouched,
    /// Its names entry contradicts the measurement.
    Contradicts,
    /// An export a pinned FreeBSD tree's page makes libc's to declare (ps4-abi decision-17): linked through
    /// the NID database and held to its page by libc-report, never in the naming queue (ps4-abi ABI-145).
    Linked,
    /// An export only a system image has (ps4-abi ABI-154): it resolves only in a system process, and is in
    /// no naming queue but a set's that names it.
    System,
}

impl Group {
    pub const ALL: [Group; 7] = [
        Group::Ready,
        Group::Exhausted,
        Group::InProgress,
        Group::Untouched,
        Group::Contradicts,
        Group::Linked,
        Group::System,
    ];

    pub fn word(self) -> &'static str {
        match self {
            Group::Ready => "ready",
            Group::Exhausted => "exhausted",
            Group::InProgress => "in progress",
            Group::Untouched => "untouched",
            Group::Contradicts => "contradicts",
            Group::Linked => "linked by libc",
            Group::System => "system processes only",
        }
    }

    /// Whether a row of this group is in the naming queue: every group but [`Group::Linked`] and
    /// [`Group::System`].
    pub fn queued(self) -> bool {
        self != Group::Linked && self != Group::System
    }
}

/// A row, the contradictions check reports about its entry, and its group.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub row: Row,
    pub faults: Vec<Fault>,
    pub group: Group,
}

impl Entry {
    /// Whether libc declares it (ps4-abi decision-17), whatever image exports it: a function only
    /// a system image has is of [`Group::System`] in its library's rows, and is libc's all the same.
    pub fn is_libcs(&self) -> bool {
        queue_group(&self.row, &self.faults) == Group::Linked
    }
}

/// A library's rows, functions by address first, then layouts by key.
#[derive(Debug, Clone, PartialEq)]
pub struct Library {
    pub library: String,
    pub entries: Vec<Entry>,
}

impl Library {
    pub fn count(&self, group: Group) -> usize {
        self.entries.iter().filter(|e| e.group == group).count()
    }

    /// The entries in the naming queue: every one but those linked by libc (ps4-abi ABI-145) and those only
    /// a system image exports (ps4-abi ABI-154).
    pub fn queue(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|e| e.group.queued())
    }

    /// How many entries are in the naming queue.
    pub fn queued(&self) -> usize {
        self.queue().count()
    }

    /// The mean of the percentage of every row in the naming queue; 0 for a library with none.
    pub fn mean_percent(&self) -> f64 {
        let n = self.queued();
        if n == 0 {
            return 0.0;
        }
        self.queue().map(|e| e.row.progress.percent()).sum::<f64>() / n as f64
    }

    /// The entries of `group`, in progress by percentage, highest first; the others in row order.
    pub fn group(&self, group: Group) -> Vec<&Entry> {
        let mut out: Vec<&Entry> = self.entries.iter().filter(|e| e.group == group).collect();
        if group == Group::InProgress {
            out.sort_by(|a, b| {
                b.row
                    .progress
                    .percent()
                    .total_cmp(&a.row.progress.percent())
            });
        }
        out
    }
}

/// What a checklist is computed from. `measured` is the library's measurement as the generator
/// reads it: every corpus and the console's laid over the image's ([`generate::measured_for`]).
pub struct Facts<'a> {
    pub measured: &'a Value,
    /// Every caller corpus of the library, as read: who calls what, and the layouts callers wrote.
    pub corpora: &'a [Value],
    /// What a console run holds per layout key ([`candidates::console_notes`]).
    pub console: &'a BTreeMap<String, Option<String>>,
    pub names: &'a Map<String, Value>,
    /// ps4libdoc's name per NID, hash-checked (ps4-abi decision-8).
    pub known: &'a BTreeMap<String, String>,
    /// FreeBSD's manual pages, per pinned tree in pins.toml's order (ps4-abi decision-15).
    pub pages: &'a [(String, BTreeMap<String, Vec<Prototype>>)],
    /// Every other library an argument's flow may reach (ps4-abi ABI-143); [`flows::Nothing`] where none
    /// can be opened.
    pub others: &'a dyn flows::Libraries,
    /// Where a set's FreeBSD family is read (ps4-abi decision-41): the pinned trees, as check reads them.
    pub families: &'a dyn Families,
}

use atlas_choices::names::FamiliesOf;
use atlas_external::constants::Families;

fn items<'d>(names: &'d Map<String, Value>, section: &str) -> &'d [Value] {
    names
        .get(section)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn function_entry<'d>(names: &'d Map<String, Value>, nid: &str) -> Option<&'d Value> {
    items(names, "functions").iter().find(|e| {
        e["function"]
            .as_str()
            .is_some_and(|n| atlas_shared::nid(n) == nid)
    })
}

fn structure_entry<'d>(names: &'d Map<String, Value>, key: &str) -> Option<&'d Value> {
    items(names, "structures")
        .iter()
        .find(|e| names::bound_keys(e).contains(&key))
}

/// The layout keys of the library: the measurement's and every corpus's, in key order.
fn layout_keys(facts: &Facts) -> Vec<String> {
    let mut keys: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for doc in std::iter::once(facts.measured).chain(facts.corpora.iter()) {
        keys.extend(
            doc["structures"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(k, _)| k.clone()),
        );
    }
    keys.into_iter().collect()
}

/// A layout's records, the measurement's first, then each corpus's.
fn layout_records<'f>(facts: &Facts<'f>, key: &str) -> Vec<&'f Value> {
    std::iter::once(facts.measured)
        .chain(facts.corpora.iter())
        .filter_map(|doc| doc["structures"].get(key).filter(|r| r.is_object()))
        .collect()
}

/// The layout keys reached through each function, by its NID, in key order (ATL-38): what a
/// function's row reads of the layouts, read once for every row of the library.
type Reach = BTreeMap<String, Vec<String>>;

fn reach(facts: &Facts) -> Reach {
    let mut out = Reach::new();
    for key in layout_keys(facts) {
        if let Some(nid) = reached_from(facts, &key) {
            out.entry(nid).or_default().push(key);
        }
    }
    out
}

/// The NID of the function layout `key` is an argument or the return of: its first record's.
pub fn reached_from(facts: &Facts, key: &str) -> Option<String> {
    Some(argument_of(layout_records(facts, key).first()?)?.function_nid)
}

/// The argument a layout's record is of.
fn argument_of(record: &Value) -> Option<Argument> {
    model::read(&record["from"])
}

/// Whether anything in the system modules or a corpus calls `nid`.
fn has_callers(facts: &Facts, nid: &str) -> bool {
    std::iter::once(facts.measured)
        .chain(facts.corpora.iter())
        .any(|doc| {
            model::read::<Vec<Value>>(&doc["functions"][nid]["callers"])
                .is_some_and(|c| !c.is_empty())
        })
}

/// FreeBSD's prototype for `nid` from the first pinned tree whose page agrees with the measurement:
/// the page [`freebsd_man::freebsd_name`] finds, held to [`freebsd_compare::disagreements`], as the
/// workbench's proposals are.
pub fn freebsd_proposal<'p>(
    nid: &str,
    record: &Value,
    written: Option<&str>,
    known: &BTreeMap<String, String>,
    pages: &'p [(String, BTreeMap<String, Vec<Prototype>>)],
) -> Option<&'p Prototype> {
    let has_page = |name: &str| pages.iter().any(|(_, p)| p.contains_key(name));
    let known_name = |n: &str| known.get(n).cloned();
    let (name, _) = freebsd_man::freebsd_name(nid, record, written, &known_name, &has_page)?;
    pages.iter().find_map(|(_, p)| {
        let proto = p.get(&name)?.first()?;
        freebsd_compare::disagreements(proto, record)
            .is_empty()
            .then_some(proto)
    })
}

/// Whether `ty`, a type as a FreeBSD page spells it, is `const char *`: a NUL-terminated string the
/// call reads, which has no size of its own. `restrict` does not change it; `char *` does, since a
/// function may write one (`getcwd`), and so does `unsigned char *`.
pub fn is_const_c_string(ty: &str) -> bool {
    let spaced = ty.replace('*', " * ");
    let words: Vec<&str> = spaced
        .split_whitespace()
        .filter(|w| !matches!(*w, "restrict" | "__restrict"))
        .collect();
    matches!(
        words.as_slice(),
        ["const", "char", "*"] | ["char", "const", "*"]
    )
}

/// The page that makes layout `record` a string argument (ps4-abi ABI-109), as `<page>:<line>`: the function
/// it is reached through has a pinned FreeBSD page that agrees with the measurement
/// ([`freebsd_proposal`]), and that page spells the parameter at the layout's integer position
/// `const char *` ([`is_const_c_string`]). Nothing in `measured/` records a NUL-terminated read, so
/// the page is the only evidence asked. docs/progress.md.
pub fn string_argument(facts: &Facts, record: &Value) -> Option<String> {
    let from = argument_of(record)?;
    let (nid, arg) = (from.function_nid.as_str(), usize::try_from(from.arg?).ok()?);
    let function = facts.measured["functions"]
        .get(nid)
        .filter(|r| r.is_object())?;
    let written = function_entry(facts.names, nid).and_then(|e| e["function"].as_str());
    let page = freebsd_proposal(nid, function, written, facts.known, facts.pages)?;
    let i = freebsd_compare::integer_index(page.params.iter().map(|q| q.ty.as_str()), arg)?;
    is_const_c_string(&page.params.get(i)?.ty).then(|| format!("{}:{}", page.page, page.line))
}

/// What the checklist of layout `key` leaves out: a string argument that is not an out-buffer has
/// no size, no field to name and no console run (ps4-abi ABI-109).
fn layout_not_applicable(facts: &Facts, key: &str) -> Option<String> {
    let records = layout_records(facts, key);
    let record = records.first()?;
    let layout = candidates::classify(&records, facts.console.get(key));
    if matches!(
        layout,
        Layout::Candidate { .. } | Layout::Sized | Layout::BelowPointer
    ) {
        return None;
    }
    string_argument(facts, record).map(|page| {
        format!("{key}: a string, {page} says const char *: no size, no fields, no console run")
    })
}

/// The checklist of layout `key`: its size, a console's size where console-candidates lists it
/// as an out-buffer, and a person's name for every field that begins at an access. A string
/// argument has none ([`layout_not_applicable`]).
fn layout_elements(facts: &Facts, key: &str) -> Vec<Element> {
    let records = layout_records(facts, key);
    let Some(record) = records.first() else {
        return Vec::new();
    };
    if layout_not_applicable(facts, key).is_some() {
        return Vec::new();
    }
    let layout = candidates::classify(&records, facts.console.get(key));
    if layout == Layout::BelowPointer {
        return vec![Element::measured(
            "size",
            false,
            vec![Method::NoneKnown(
                "accessed below the pointer (ABI-17): no extent from zero, and no structure may be \
                 declared over it"
                    .into(),
            )],
        )];
    }
    let out_buffer = matches!(layout, Layout::Candidate { .. } | Layout::Sized);
    let mut out = vec![Element::measured(
        "size",
        atlas_choices::names::sizing_extent(record).is_some()
            || atlas_choices::reach::largest(&[key], facts.measured).is_some(),
        vec![if out_buffer {
            Method::ConsoleTwoFills
        } else {
            Method::ConsoleReadExtent
        }],
    )];
    if out_buffer {
        out.push(Element::measured(
            "console size",
            layout == Layout::Sized,
            vec![Method::ConsoleTwoFills],
        ));
    }
    let entry = structure_entry(facts.names, key);
    // The accesses of the runs and of the code read, as check holds the fields to them.
    let sizes = names::constant_set_sizes(facts.names);
    let end = entry.map_or(Some(u64::MAX), |e| {
        atlas_choices::reach::fields_end(e, &sizes)
    });
    let mut own = [(key, record.structure().into_owned())];
    atlas_choices::reach::settle(&mut own, end);
    let fields = entry.and_then(|e| e["fields"].as_array());
    let spans = names::field_spans(fields.map_or(&[][..], Vec::as_slice), &sizes);
    let mut starts: Vec<u64> = names::access_starts(&own[0].1.accesses, &spans)
        .into_iter()
        .map(|(o, _)| o)
        .collect();
    starts.sort_unstable();
    for offset in starts {
        let named = entry
            .and_then(|e| e["fields"].as_array())
            .into_iter()
            .flatten()
            .any(|f| {
                f["offset"].as_u64() == Some(offset)
                    && f["name"]
                        .as_str()
                        .is_some_and(|n| !n.is_empty() && !names::is_mechanical_name(n, offset))
                    && names::backed_parts("field", f).contains("name")
            });
        out.push(Element::chosen(
            format!("field name at +0x{offset:x}"),
            named,
            vec![Method::Person("a field name, with its source".into())],
        ));
    }
    out
}

/// The layouts reached through function `nid` ([`Reach`]): those reached through an argument, and
/// those [`past_the_arguments`].
struct Reached<'k> {
    within: Vec<&'k String>,
    past: Vec<&'k String>,
}

impl<'k> Reached<'k> {
    fn of(facts: &Facts, reach: &'k Reach, nid: &str) -> Reached<'k> {
        let keys = reach.get(nid).map_or(&[][..], Vec::as_slice);
        if keys.is_empty() {
            return Reached {
                within: Vec::new(),
                past: Vec::new(),
            };
        }
        let record = facts.measured["functions"][nid].function();
        let entry = function_entry(facts.names, nid);
        let (past, within) = keys
            .iter()
            .partition(|key| past_the_arguments(facts, entry, record.as_ref(), key));
        Reached { within, past }
    }
}

/// What the checklist of function `nid` leaves out: each string layout reached through one of its
/// parameters.
fn function_not_applicable(facts: &Facts, reached: &Reached) -> Vec<String> {
    let mut out: Vec<String> = reached
        .within
        .iter()
        .filter_map(|key| layout_not_applicable(facts, key))
        .collect();
    out.extend(reached.past.iter().map(|key| {
        format!(
            "{key}: reached through a register at or above the arguments the arity bounds \
                     (ABI-159): a caller's leftover pointer, no argument"
        )
    }));
    out
}

/// Whether layout `key` of a function (its measured `record` and its names `entry`) is reached
/// through an integer position at or above the arity the measurement fixes or bounds from above, or
/// a person's sourced choice within it: a register a caller left pointing at its own memory, which
/// is no argument (ps4-abi ABI-159).
fn past_the_arguments(
    facts: &Facts,
    entry: Option<&Value>,
    record: &model::Function,
    key: &str,
) -> bool {
    let Some(arg) = layout_records(facts, key)
        .first()
        .and_then(|r| argument_of(r))
        .and_then(|from| from.arg)
    else {
        return false;
    };
    let settled = entry.and_then(|e| names::settled_arity(e, record));
    let ceiling = record.arity.as_ref().and_then(|a| a.ceiling.as_ref());
    generate::exact_integer_arity(record)
        .ok()
        .or(settled)
        .or(ceiling.map(|c| c.value))
        .is_some_and(|bound| arg >= bound)
}

/// `f` over this library and the others `facts` can open, as [`flows`] reads them.
fn with_libraries<R>(facts: &Facts, f: impl FnOnce(&dyn flows::Libraries, &str) -> R) -> R {
    let library = facts.measured["library"].as_str().unwrap_or("");
    let known = |n: &str| facts.known.get(n).cloned();
    let libs = flows::Around {
        current: flows::View {
            library,
            measured: facts.measured,
            names: facts.names,
            known: &known,
        },
        others: facts.others,
    };
    f(&libs, library)
}

/// Why argument `i` of `nid` is not applicable ([`flows::not_applicable`]).
fn not_applicable_arg(facts: &Facts, nid: &str, i: usize) -> Option<String> {
    with_libraries(facts, |libs, library| {
        flows::not_applicable(libs, library, nid, i)
    })
}

/// What argument `i` of `nid` reaches after arithmetic ([`flows::derived`]) and the ioctl structure
/// it was stored into ([`flows::ioctl_fields`]), ps4-abi ABI-144.
fn derived_arg(facts: &Facts, nid: &str, i: usize) -> Vec<Method> {
    let sources = flows::Sources {
        pages: facts.pages,
        syscalls: None,
    };
    with_libraries(facts, |libs, library| {
        flows::derived(libs, &sources, library, nid, i)
    })
    .into_iter()
    .map(Method::Derived)
    .chain(
        with_libraries(facts, |libs, library| {
            flows::ioctl_fields(libs, library, nid, i)
        })
        .into_iter()
        .map(Method::IoctlField),
    )
    .collect()
}

/// The checklist of function `nid`, and what it leaves out as not applicable into `not_applicable`.
fn function_elements(
    facts: &Facts,
    reached: &Reached,
    nid: &str,
    not_applicable: &mut Vec<String>,
) -> Vec<Element> {
    let entry = function_entry(facts.names, nid);
    let written = entry.and_then(|e| e["function"].as_str());
    let Some(record) = facts.measured["functions"]
        .get(nid)
        .filter(|r| r.is_object())
    else {
        return vec![
            Element::measured("name", written.is_some(), Vec::new()),
            Element::measured(
                "measurement",
                false,
                vec![Method::NoneKnown(
                    "not in the measurements of this library".into(),
                )],
            ),
        ];
    };
    let known = facts.known.get(nid).map(String::as_str);
    let callers = has_callers(facts, nid);
    let function = record.function();
    let function = function.as_ref();
    let bound = || {
        if callers {
            Method::NoneKnown(
                "its callers prove no such bound: a ceiling is only what a clobbered register \
                 proves (decision-7)"
                    .into(),
            )
        } else {
            Method::CorpusOrConsole
        }
    };
    // A name a pinned tree's page makes libc's (ps4-abi decision-17) has no person's part and no declaration
    // here; every other one, Sony's own without the sce prefix included (ps4-abi decision-19), has.
    let ours = linked_by_libc(facts, nid).is_none();
    let page = freebsd_proposal(nid, record, written, facts.known, facts.pages);
    let mut out = vec![Element::measured(
        "name",
        written.is_some() || known.is_some(),
        vec![Method::Person(
            "a function name that hashes to its NID".into(),
        )],
    )];
    let value = |key: &str, bound: &str| {
        let bounds = names::bounds_of(function, key)?;
        match bound {
            "floor" => bounds.floor.as_ref().map(|f| f.value),
            _ => bounds.ceiling.as_ref().map(|c| c.value),
        }
    };
    // ps4-abi decision-39: where the measurement leaves the number open, a person may choose it within the
    // bounds, with a source; a sourced choice settles it as a person's part, not a measurement.
    let settled = entry.and_then(|e| names::settled_arity(e, function));
    let ceiling = value("arity", "ceiling").is_some();
    let exact = generate::exact_integer_arity(function);
    let sizes = names::structure_sizes(facts.names, facts.measured);
    // A function its entry declares variadic, where it is measured so, has no fixed count: its floor
    // counts the register save area and a ceiling the variable arguments. The parameters listed are
    // those before the ellipsis, the person's part once `variadic` has its source.
    let variadic = entry.filter(|e| names::fixed_before_ellipsis(e, function).is_some());
    if let Some(e) = variadic {
        let sourced = names::backed_parts("function", e).contains("variadic");
        for what in [
            "integer ceiling",
            "exact integer arity",
            "float ceiling",
            "stack ceiling",
        ] {
            let person = "a source for `variadic`: a variable list follows the parameters listed";
            out.push(Element::chosen(
                what,
                sourced,
                vec![Method::Person(person.into())],
            ));
        }
    } else {
        // The chosen number settles what the integer ceiling leaves open too (decision-39): with no
        // ceiling measured, a count chosen within `names::arity_choices` with its source is the
        // person's part, not one still waiting on a caller (a PS5 library with no corpus:
        // sceKernelGetDirectMemorySize chosen 0 stayed open there).
        out.push(if !ceiling && ours && settled.is_some() {
            Element::chosen("integer ceiling", true, Vec::new())
        } else {
            Element::measured("integer ceiling", ceiling, vec![bound()])
        });
        let measuring = match exact {
            Err("no arity ceiling") => Method::Follows("integer ceiling".into()),
            Err(why) => Method::NoneKnown(why.into()),
            Ok(_) => Method::NoneKnown(String::new()),
        };
        out.push(if exact.is_ok() || !ours {
            Element::measured("exact integer arity", exact.is_ok(), vec![measuring])
        } else {
            Element::chosen(
                "exact integer arity",
                settled.is_some(),
                vec![
                    measuring,
                    Method::Person({
                        let r = names::arity_choices(function);
                        format!(
                            "an arity of {}..{} ({}), with its source (decision-39)",
                            r.start(),
                            r.end(),
                            names::bounds_phrase_for(*r.end(), function)
                        )
                    }),
                ],
            )
        });
        // decision-15: where the measurement leaves the float or the stack count open (no ceiling, or
        // a ceiling above 0 that its floor does not meet: what check calls not exact), the parameter
        // list chosen with the arity settles it as a person's part, its types the integer class,
        // sourced, or the arity chosen 0 (ATL-78). A ceiling above 0 alone settles nothing: the header
        // writes no fixed list on it.
        let list = entry
            .map(|e| names::settled_list(e, function, &sizes))
            .unwrap_or_default();
        for (what, key, settled, person) in [
            (
                "float ceiling",
                "float_arity",
                list.float,
                "an arity chosen and every parameter typed, with a source, as an integer or a \
                 pointer, or the arity chosen 0: no float argument (orbatlas decision-15)",
            ),
            (
                "stack ceiling",
                "stack_arity",
                list.stack,
                "an arity chosen and every parameter typed, with a source, as an integer or a \
                 pointer: those past the sixth are on the stack; or the arity chosen 0: no stack \
                 argument (orbatlas decision-15)",
            ),
        ] {
            let ceiling = value(key, "ceiling");
            let exact = match ceiling {
                Some(0) => true,
                Some(c) => value(key, "floor") == Some(c),
                None => false,
            };
            out.push(if exact || !ours {
                Element::measured(what, ceiling.is_some(), vec![bound()])
            } else {
                // A ceiling measured above 0 is no bound still to come: only the person's part.
                let mut methods = Vec::new();
                if ceiling.is_none() {
                    methods.push(bound());
                }
                methods.push(Method::Person(person.into()));
                Element::chosen(what, settled, methods)
            });
        }
    }
    out.push(Element::measured(
        "variadic verdict",
        function.variadic.is_some(),
        vec![Method::NoneKnown(
            "the prologue read gave no verdict (ABI-6)".into(),
        )],
    ));
    // The parameters: as many as the arity fixes, else its ceiling or floor, and at least as many
    // integer ones as the names entry lists.
    let params: &[Value] = entry
        .and_then(|e| e["params"].as_array())
        .map_or(&[], Vec::as_slice);
    let positions = names::integer_positions(params, &sizes);
    let listed = positions.iter().flatten().count() as u64;
    // A chosen count comes first: six measured exactly are the registers full, and it may count
    // more on the stack.
    let count = match variadic {
        Some(_) => listed,
        None => settled
            .or(exact.ok())
            .or(value("arity", "ceiling"))
            .or(names::floor_of(function, "arity"))
            .unwrap_or(0)
            .max(listed),
    };
    let mut own_missing: Vec<String> = out
        .iter()
        .skip(1)
        .filter(|e| !e.established)
        .map(|e| e.what.clone())
        .collect();
    let args = Args {
        facts,
        nid,
        function,
        callers,
        ours,
        page,
        params,
        positions: &positions,
        sizes: &sizes,
        named: written.or(known),
    };
    for i in 0..count as usize {
        arg_elements(&args, i, &mut out, &mut own_missing, not_applicable);
    }
    return_elements(&args, entry, known, own_missing, &mut out);
    // Every layout reached through one of its parameters.
    for key in &reached.within {
        for mut e in layout_elements(facts, key) {
            e.what = format!("{key}: {}", e.what);
            out.push(e);
        }
    }
    out
}

/// The elements of the return value and of the declaration into `out`: the declaration follows
/// `own_missing`, what of its own is not established.
fn return_elements(
    a: &Args,
    entry: Option<&Value>,
    known: Option<&str>,
    mut own_missing: Vec<String>,
    out: &mut Vec<Element>,
) {
    let width = atlas_choices::measured::measured_return(a.function).is_some();
    // As an argument's width (atl-107.81): a type names/ gives with a source is said beside a
    // width nothing measured, unless a caller contradicts it.
    let sourced = entry
        .filter(|e| {
            e["returns"].as_str().is_some_and(|r| !r.trim().is_empty())
                && names::backed_parts("function", e).contains("returns")
                && names::return_disagreement(e, a.function, a.sizes).is_none()
        })
        .and_then(|e| sourced_by(e, "returns"));
    if !width {
        own_missing.push("return width".into());
    }
    out.push(Element::measured(
        "return width",
        width,
        with_sourced(
            if a.callers {
                Method::NoneKnown(
                    "its callers' reads and its own writes establish no one width (ABI-28, ABI-18)"
                        .into(),
                )
            } else {
                Method::CorpusOrConsole
            },
            sourced.as_ref(),
        ),
    ));
    if a.ours {
        let returns = entry.is_some_and(|e| {
            e["returns"].as_str().is_some_and(|r| !r.trim().is_empty())
                && names::backed_parts("function", e).contains("returns")
        });
        let mut return_methods = Vec::new();
        if let Some(p) = a.page.filter(|p| p.returns.is_some()) {
            return_methods.push(Method::FreeBsdPage(format!("{}:{}", p.page, p.line)));
        }
        return_methods.push(Method::Person("a return type, with its source".into()));
        out.push(Element::chosen("return type", returns, return_methods));
        // What the header declares: the generator's own verdict.
        let declared =
            generate::function_declaration(a.facts.measured, a.facts.names, a.nid, known);
        let exact_declaration = matches!(&declared, Ok(d) if !d.is_unspecified());
        let method = if !own_missing.is_empty() {
            Method::Follows(own_missing.join(", "))
        } else if entry.is_some() {
            Method::Person("the parameter list the measurement fixes, in names/".into())
        } else {
            Method::Person(format!(
                "a names entry: {}",
                declared.err().unwrap_or_else(|| "unspecified".into())
            ))
        };
        out.push(Element::measured(
            "exact declaration",
            exact_declaration,
            vec![method],
        ));
    }
}

/// What the checklist of one function's arguments reads of it.
struct Args<'a, 'f> {
    facts: &'a Facts<'f>,
    nid: &'a str,
    function: &'a model::Function,
    /// Whether a caller corpus calls it.
    callers: bool,
    /// Whether its declaration is ours, not libc's (ps4-abi decision-17).
    ours: bool,
    /// The pinned tree's page that proposes its parts.
    page: Option<&'a Prototype>,
    /// Its names entry's parameters, and the integer position of each.
    params: &'a [Value],
    positions: &'a [Option<u64>],
    /// The library's structures and sets, as a type is sized by them.
    sizes: &'a atlas_shared::types::Sizes,
    /// Its name: names/', else ps4libdoc's.
    named: Option<&'a str>,
}

/// The kind of the first source of `entry` for `part`, as a way ([`Method::Sourced`], ps4-abi
/// ABI-142): said beside what no measurement showed.
fn sourced_by(entry: &Value, part: &str) -> Option<Method> {
    entry["sources"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|s| {
            s["for"]
                .as_array()
                .is_some_and(|f| f.iter().any(|p| p == part))
        })
        .and_then(|s| s["kind"].as_str())
        .map(|k| Method::Sourced(k.to_string()))
}

/// `method` with a person's sourced choice beside it: in its place where nothing known could
/// establish the element.
fn with_sourced(method: Method, sourced: Option<&Method>) -> Vec<Method> {
    match (method, sourced) {
        (Method::NoneKnown(_), Some(s)) => vec![s.clone()],
        (m, Some(s)) => vec![m, s.clone()],
        (m, None) => vec![m],
    }
}

/// The page's proposal for integer argument `i`, its name (`name`) or its type: where the page
/// names it.
fn proposes(page: Option<&Prototype>, i: usize, name: bool) -> Vec<Method> {
    let mut m = Vec::new();
    let found = page.and_then(|p| {
        freebsd_compare::integer_index(p.params.iter().map(|q| q.ty.as_str()), i)
            .and_then(|j| p.params.get(j))
            .map(|q| (p, q))
    });
    if let Some((p, q)) = found {
        if !name || q.name.is_some() {
            m.push(Method::FreeBsdPage(format!("{}:{}", p.page, p.line)));
        }
    }
    m
}

/// The elements of argument `i` into `out`, those of its own not established into `own_missing`,
/// and those that do not apply to it into `not_applicable`.
fn arg_elements(
    a: &Args,
    i: usize,
    out: &mut Vec<Element>,
    own_missing: &mut Vec<String>,
    not_applicable: &mut Vec<String>,
) {
    let class = generate::param_class(a.function, i).is_some()
        && !generate::classes_disagree(a.function, i);
    // The measurement reads the class and the width of an argument in a register alone.
    let stack = i as u64 >= names::MAX_INTEGER_ARITY;
    let on_the_stack =
        || Method::NoneKnown("it is passed on the stack, where nothing measures it".into());
    let class_method = if stack {
        on_the_stack()
    } else if generate::classes_disagree(a.function, i) {
        Method::NoneKnown("the callee's use and its callers' disagree (ABI-100)".into())
    } else if a.callers {
        Method::NoneKnown("no use in the callee or its callers showed it".into())
    } else {
        Method::CorpusOrConsole
    };
    let width = a
        .function
        .widths
        .iter()
        .flatten()
        .any(|w| w.position == i as u64);
    let param = a
        .params
        .iter()
        .zip(a.positions)
        .find(|(_, pos)| **pos == Some(i as u64))
        .map(|(p, _)| p);
    let backed = param
        .map(|p| names::backed_parts("param", p))
        .unwrap_or_default();
    let named = backed.contains("name")
        && param.is_some_and(|p| p["name"].as_str().is_some_and(|n| !n.is_empty()));
    let typed = backed.contains("type");
    // ps4-abi ABI-142: a type names/ gives with a source is said beside what no measurement showed.
    let sourced = param.filter(|_| typed).and_then(|p| sourced_by(p, "type"));
    // ps4-abi ABI-142, ABI-143: an argument only the kernel reads, here or down a chain of whole
    // passes, has no class or width to measure.
    let kernel = if stack || (class && width) {
        None
    } else {
        not_applicable_arg(a.facts, a.nid, i)
    };
    let mut elements = Vec::new();
    for (what, established, method) in [
        (format!("arg {i} class"), class, class_method),
        (
            format!("arg {i} width"),
            width,
            if stack {
                on_the_stack()
            } else {
                Method::NoneKnown("only a use in the callee shows a width".into())
            },
        ),
    ] {
        match &kernel {
            Some(why) if !established => not_applicable.push(format!("{what}: {why}")),
            _ => {
                let mut methods = with_sourced(method, sourced.as_ref());
                // ps4-abi ABI-144: where it reaches after arithmetic, beside what could establish it.
                if !established && what.ends_with("class") {
                    methods.extend(derived_arg(a.facts, a.nid, i));
                }
                elements.push(Element::measured(what, established, methods))
            }
        }
    }
    own_missing.extend(
        elements
            .iter()
            .filter(|e| !e.established)
            .map(|e| e.what.clone()),
    );
    out.extend(elements);
    // ps4-abi decision-41: where a set is bound to it, whether it names every value callers pass.
    if let Some(v) = a.named.and_then(|f| {
        atlas_choices::constant_sets::argument_values(
            a.facts.names,
            a.facts.families,
            f,
            a.positions
                .iter()
                .position(|p| *p == Some(i as u64))
                .unwrap_or(i),
            i,
            param.and_then(|p| p["type"].as_str()),
            a.function,
        )
    }) {
        let gaps: Vec<String> = v
            .gaps
            .iter()
            .map(|(g, _)| atlas_choices::constant_sets::value_words(*g))
            .collect();
        let beyond: Vec<String> = v.beyond.iter().map(|(b, _)| format!("{b:#x}")).collect();
        let methods = match &v.unread {
            Some(why) => vec![Method::NoneKnown(format!(
                "the set {}'s FreeBSD family is not read: {why}",
                v.set.name
            ))],
            None if gaps.is_empty() => vec![Method::NoneKnown(format!(
                "callers pass {}, and names/ records no value above {:#x}",
                beyond.join(", "),
                i64::MAX
            ))],
            None => vec![Method::Person(format!(
                "a name in the set {} for the value(s) callers pass that it does not name: {}",
                v.set.name,
                gaps.join(", ")
            ))],
        };
        out.push(Element::chosen(
            format!("arg {i} values"),
            v.gaps.is_empty() && v.beyond.is_empty() && v.unread.is_none(),
            methods,
        ));
    }
    if !a.ours {
        return;
    }
    let mut name_methods = proposes(a.page, i, true);
    name_methods.push(Method::Person("a parameter name, with its source".into()));
    out.push(Element::chosen(
        format!("arg {i} name"),
        named,
        name_methods,
    ));
    let mut type_methods = proposes(a.page, i, false);
    type_methods.push(Method::Person("a parameter type, with its source".into()));
    out.push(Element::chosen(
        format!("arg {i} type"),
        typed,
        type_methods,
    ));
}

/// Where function `nid` is libc's to declare, what each pinned tree's page says of it: its name (in
/// names/, else ps4libdoc's) has a page in a pinned tree, by the rule generate refuses a names entry
/// by ([`atlas_choices::libc::libc_page`]), and the verdicts are libc-report's
/// ([`crate::libc_report::verdicts`]). `None` for a function in the naming queue: an sce name, one
/// without the prefix that no tree has a page for (ps4-abi decision-19), or one nothing names.
pub fn linked_by_libc(facts: &Facts, nid: &str) -> Option<Vec<TreeVerdict>> {
    let name = function_entry(facts.names, nid)
        .and_then(|e| e["function"].as_str())
        .or_else(|| facts.known.get(nid).map(String::as_str))?;
    atlas_choices::libc::libc_page(facts.pages.iter().map(|(_, p)| p), name)?;
    Some(crate::libc_report::verdicts(
        facts.pages.iter().map(|(l, p)| (l.as_str(), p)),
        name,
        &facts.measured["functions"][nid],
    ))
}

fn function_row(facts: &Facts, reach: &Reach, nid: &str) -> Row {
    let entry = function_entry(facts.names, nid);
    let reached = Reached::of(facts, reach, nid);
    let progress = {
        let mut not_applicable = Vec::new();
        let elements = function_elements(facts, &reached, nid, &mut not_applicable);
        not_applicable.extend(function_not_applicable(facts, &reached));
        Progress {
            elements,
            not_applicable,
        }
    };
    Row {
        libc: linked_by_libc(facts, nid),
        system: crate::roots::system_image(facts.measured, nid).map(str::to_string),
        kind: Kind::Function,
        key: nid.to_string(),
        name: entry
            .and_then(|e| e["function"].as_str())
            .or_else(|| facts.known.get(nid).map(String::as_str))
            .map(str::to_string),
        ready: entry.is_some_and(|e| e["ready"] == true),
        known: Known::of(entry, &progress),
        reached_from: None,
        progress,
    }
}

fn layout_row(facts: &Facts, key: &str) -> Row {
    let entry = structure_entry(facts.names, key);
    let progress = Progress {
        elements: layout_elements(facts, key),
        not_applicable: layout_not_applicable(facts, key).into_iter().collect(),
    };
    Row {
        known: Known::of(entry, &progress),
        kind: Kind::Structure,
        key: key.to_string(),
        name: entry
            .and_then(|e| e["structure"].as_str())
            .map(str::to_string),
        ready: entry.is_some_and(|e| e["ready"] == true),
        reached_from: reached_from(facts, key),
        libc: None,
        system: reached_from(facts, key)
            .and_then(|nid| crate::roots::system_image(facts.measured, &nid))
            .map(str::to_string),
        progress,
    }
}

/// A named structure bound to no measured layout: opaque, or bound to nothing measured.
fn unbound_row(entry: &Value) -> Row {
    Row {
        kind: Kind::Structure,
        key: String::new(),
        name: entry["structure"].as_str().map(str::to_string),
        ready: entry["ready"] == true,
        known: if entry["ready"] == true {
            Known::Ready
        } else {
            Known::Named
        },
        reached_from: None,
        libc: None,
        system: None,
        progress: Progress {
            elements: vec![Element::measured(
                "size",
                false,
                vec![Method::NoneKnown("bound to no measured layout".into())],
            )],
            not_applicable: Vec::new(),
        },
    }
}

/// The checklist as the names check asks it what a consistent entry marked `ready: true` still
/// misses (ps4-abi ABI-104): each element of each of the entry's rows, as `<prefix><what>: <methods>`.
pub struct Checklist<'a> {
    pub families: &'a dyn Families,
}

impl names::Readiness for Checklist<'_> {
    fn missing(&self, facts: &names::ReadyFacts, section: &str, entry: &Value) -> Vec<String> {
        let mut console = BTreeMap::new();
        if let Some(h) = facts.hardware {
            candidates::console_notes(h, &mut console);
        }
        let rows = entry_rows(
            &Facts {
                measured: facts.measured,
                corpora: facts.corpora,
                console: &console,
                names: facts.names,
                known: &BTreeMap::new(),
                pages: &[],
                others: &flows::Nothing,
                families: self.families,
            },
            section,
            entry,
        );
        let mut out = Vec::new();
        for row in &rows {
            for e in row.progress.missing() {
                out.push(format!("{}{}: {}", row.prefix(), e.what, e.methods_text()));
            }
        }
        out
    }

    /// The generator's own verdict ([`generate::Carried::writes_less`]), the one the header is
    /// written by and ready is refused by (ATL-54, ATL-61).
    fn unspecified(
        &self,
        facts: &names::ReadyFacts,
        section: &str,
        entry: &Value,
    ) -> Option<String> {
        if section != "functions" {
            return None;
        }
        let nid = atlas_shared::nid(entry["function"].as_str()?);
        generate::carried_declaration(facts.measured, facts.names, &nid, None)
            .ok()?
            .writes_less()
            .map(|w| w.why)
    }
}

/// The rows of one names entry: a function's own, or one per layout a structure binds.
pub fn entry_rows(facts: &Facts, section: &str, entry: &Value) -> Vec<Row> {
    if section == "functions" {
        return entry["function"]
            .as_str()
            .map(|n| vec![function_row(facts, &reach(facts), &atlas_shared::nid(n))])
            .unwrap_or_default();
    }
    let keys = names::bound_keys(entry);
    if keys.is_empty() {
        return vec![unbound_row(entry)];
    }
    keys.into_iter().map(|k| layout_row(facts, k)).collect()
}

/// Every row of the library: each measured function by address, each function `names/` names that
/// is not measured, each layout by key, each named structure bound to none.
pub fn rows(facts: &Facts) -> Vec<Row> {
    let mut functions: Vec<(u64, &String)> = facts.measured["functions"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(nid, r)| {
            let address = r["address"]
                .as_str()
                .and_then(names::parse_address)
                .unwrap_or(0);
            (address, nid)
        })
        .collect();
    functions.sort();
    let reach = reach(facts);
    let mut out: Vec<Row> = functions
        .into_iter()
        .map(|(_, nid)| function_row(facts, &reach, nid))
        .collect();
    for entry in items(facts.names, "functions") {
        if let Some(name) = entry["function"].as_str() {
            let nid = atlas_shared::nid(name);
            if !facts.measured["functions"][&nid].is_object() {
                out.push(function_row(facts, &reach, &nid));
            }
        }
    }
    out.extend(layout_keys(facts).iter().map(|k| layout_row(facts, k)));
    let keys = layout_keys(facts);
    for entry in items(facts.names, "structures") {
        if !names::bound_keys(entry)
            .iter()
            .any(|k| keys.iter().any(|m| m == k))
        {
            out.push(unbound_row(entry));
        }
    }
    out
}

/// The prefixes check writes a fault about `row`'s names entry under.
fn fault_prefixes(names: &Map<String, Value>, row: &Row) -> Vec<String> {
    let mut out = Vec::new();
    let (section, key) = match row.kind {
        Kind::Function => ("functions", "function"),
        Kind::Structure => ("structures", "structure"),
    };
    for (i, entry) in items(names, section).iter().enumerate() {
        let mine = match row.kind {
            Kind::Function => entry["function"]
                .as_str()
                .is_some_and(|n| atlas_shared::nid(n) == row.key),
            Kind::Structure if row.key.is_empty() => {
                entry["structure"].as_str() == row.name.as_deref()
                    && names::bound_keys(entry).is_empty()
            }
            Kind::Structure => names::bound_keys(entry).contains(&row.key.as_str()),
        };
        if mine {
            out.push(format!("{section}[{i}]"));
            if let Some(n) = entry[key].as_str() {
                out.push(format!("{section}.{n}"));
            }
        }
    }
    out
}

/// Every row of the library with its group: contradicts where check reports a fault about its
/// entry, else ready where marked, else exhausted, else untouched where none of the person's part
/// is done, else in progress. `report` is what check said of these names.
pub fn assess(facts: &Facts, report: &names::Report) -> Library {
    assess_of(facts, report, None)
}

/// As [`assess`], of function `nid` alone where it is given (ATL-38): its row, as [`assess`] has
/// it, the one entry of the library returned. What an edit of it shows at once, before the whole
/// library is assessed again.
pub fn assess_function(facts: &Facts, report: &names::Report, nid: &str) -> Library {
    assess_of(facts, report, Some(nid))
}

fn assess_of(facts: &Facts, report: &names::Report, only: Option<&str>) -> Library {
    let rows = match only {
        None => rows(facts),
        Some(nid) => vec![function_row(facts, &reach(facts), nid)],
    };
    let entries = rows
        .into_iter()
        .map(|row| {
            let prefixes = fault_prefixes(facts.names, &row);
            let subjects = [(row.kind, row.key.as_str())];
            let faults: Vec<Fault> = report
                .faults
                .iter()
                .filter(|f| contradicts(&f.at, &prefixes, &subjects))
                .cloned()
                .collect();
            let group = group_of(&row, &faults);
            Entry { row, faults, group }
        })
        .collect();
    let mut lib = Library {
        library: model::read(&facts.measured["library"]).unwrap_or_default(),
        entries,
    };
    // ps4-abi decision-29 §7: a gated function's other arms are versions of the range too.
    let image = model::read::<model::Image>(&facts.measured["image"]).unwrap_or_default();
    let platform = image
        .platform
        .as_deref()
        .unwrap_or(atlas_format::conventions::DEFAULT_PLATFORM);
    let differences = crate::versions::differences_of(
        facts.names,
        facts.measured,
        platform,
        image.firmware.as_deref().unwrap_or("?"),
        &[],
        true,
        only,
    );
    // ps4-abi ABI-117's pending `differs-in-older-version`: what an arm contradicts of an unscoped entry.
    let pending = crate::versions::pending(&report.differs, platform);
    over_range(&mut lib, facts.names, &differences, &pending);
    lib
}

/// A row's group: contradicts where check reports a fault about its entry, else linked by libc where
/// a pinned tree's page makes it libc's, else ready where marked, else exhausted, else untouched
/// where none of the person's part is done, else in progress.
pub fn group_of(row: &Row, faults: &[Fault]) -> Group {
    if faults.is_empty() && row.system.is_some() {
        return Group::System;
    }
    queue_group(row, faults)
}

/// A row's group in a naming queue that holds it whatever image exports it: [`group_of`] but for
/// [`Group::System`], which a set that names the function does not apply (ps4-abi ABI-154).
fn queue_group(row: &Row, faults: &[Fault]) -> Group {
    if !faults.is_empty() {
        Group::Contradicts
    } else if row.libc.is_some() {
        Group::Linked
    } else if row.ready {
        Group::Ready
    } else if row.progress.exhausted() {
        Group::Exhausted
    } else if row.progress.person().0 == 0 {
        Group::Untouched
    } else {
        Group::InProgress
    }
}

/// Count every difference across the range as an element of its row (ps4-abi decision-29 §7): missing
/// unless a `when` variant covers its version, with the method that could establish it. `functions`
/// is [`crate::versions::differences`]' map; `pending` every `differs-in-older-version` fault, each
/// about the entry it names. The groups are recomputed; no sixth group is added.
pub fn over_range(
    lib: &mut Library,
    names: &Map<String, Value>,
    functions: &BTreeMap<String, Vec<crate::versions::Difference>>,
    pending: &[(String, Fault)],
) {
    for e in &mut lib.entries {
        let mut added = Vec::new();
        if e.row.kind == Kind::Function {
            for d in functions.get(&e.row.key).into_iter().flatten() {
                added.push(Element {
                    what: format!("≠ {} {}", d.version, d.what),
                    person: matches!(d.method, Method::Person(_)),
                    established: d.covered,
                    methods: if d.covered {
                        Vec::new()
                    } else {
                        vec![d.method.clone()]
                    },
                    across: Some(d.version.clone()),
                });
            }
        }
        for (version, f) in pending {
            let prefixes = fault_prefixes(names, &e.row);
            if contradicts(&f.at, &prefixes, &[(e.row.kind, e.row.key.as_str())]) {
                let message = f
                    .message
                    .split_once(": ")
                    .map_or(f.message.as_str(), |(_, m)| m);
                added.push(Element {
                    what: format!("≠ {version} {}: {message}", f.at),
                    person: true,
                    established: false,
                    methods: vec![Method::Person(format!(
                        "scope it with `when` for {}",
                        version.trim_matches(['[', ']'])
                    ))],
                    across: Some(version.clone()),
                });
            }
        }
        // Laid on twice (the arms by `assess`, then every version by `load_roots`), counted once.
        added.retain(|a| !e.row.progress.elements.iter().any(|x| x.what == a.what));
        added.dedup_by(|a, b| a.what == b.what);
        if added.is_empty() {
            continue;
        }
        e.row.progress.elements.extend(added);
        e.group = group_of(&e.row, &e.faults);
    }
}

impl Row {
    /// Whether a version in the range differs from the declared one here: the row carries `≠`.
    pub fn differs(&self) -> bool {
        self.progress.elements.iter().any(|e| e.across.is_some())
    }
}

/// What a library's progress is computed from, as read from disk or held by the workbench.
pub struct Inputs<'a> {
    /// The image's measurement, `measured/<platform>/<lib>/`, as read.
    pub measured: &'a Value,
    pub corpora: &'a [Value],
    /// `measured/ps4/hardware/<lib>.json`, where a console measured the library.
    pub hardware: Option<&'a Value>,
    pub names: &'a Map<String, Value>,
    pub known: &'a BTreeMap<String, String>,
    pub pages: &'a [(String, BTreeMap<String, Vec<Prototype>>)],
    /// Where a `freebsd` header source is looked up, as check looks it up.
    pub headers: &'a dyn names::HeaderMembers,
    /// Every other library an argument's flow may reach (ps4-abi ABI-143).
    pub others: &'a dyn flows::Libraries,
}

/// A library's progress: check's report over `inputs`, and every row assessed against the
/// measurement with every corpus and the console's laid over it, as the generator reads it.
pub fn library(inputs: &Inputs) -> Library {
    let families = FamiliesOf(inputs.headers);
    let report = names::report_all(
        inputs.names,
        Some(inputs.measured),
        inputs.hardware,
        inputs.corpora,
        inputs.headers,
        &Checklist {
            families: &families,
        },
    );
    let with_corpora = atlas_choices::measured::corpus_overlay(inputs.measured, inputs.corpora);
    let measured = atlas_choices::measured::hardware_overlay(Some(&with_corpora), inputs.hardware);
    let mut console = BTreeMap::new();
    if let Some(h) = inputs.hardware {
        candidates::console_notes(h, &mut console);
    }
    assess(
        &Facts {
            measured: &measured,
            corpora: inputs.corpora,
            console: &console,
            names: inputs.names,
            known: inputs.known,
            pages: inputs.pages,
            others: inputs.others,
            families: &families,
        },
        &report,
    )
}

/// `measured_dir/hardware/<name>.json`, read, where a console measured the library.
pub fn hardware(measured_dir: &Path, name: &str) -> Result<Option<Value>, String> {
    let path = measured_dir.join("hardware").join(format!("{name}.json"));
    if !path.is_file() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text)
        .map(Some)
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// What a console run holds per layout key of library `name` ([`candidates::console_notes`]).
pub fn console(
    measured_dir: &Path,
    name: &str,
) -> Result<BTreeMap<String, Option<String>>, String> {
    let mut out = BTreeMap::new();
    if let Some(doc) = hardware(measured_dir, name)? {
        candidates::console_notes(&doc, &mut out);
    }
    Ok(out)
}

/// Library `name`'s progress from the repository's trees: `measured_dir`, `names_dir` (a library with
/// no names file has an empty one), `external` (ps4libdoc) and FreeBSD's `pages`.
pub fn load<'n>(
    measured_dir: &Path,
    names_dir: impl Into<crate::names_dir::NamesDir<'n>>,
    external: &Path,
    pages: &[(String, BTreeMap<String, Vec<Prototype>>)],
    headers: &dyn names::HeaderMembers,
    name: &str,
) -> Result<Library, String> {
    let names_dir = names_dir.into();
    let others = OnDisk::new(measured_dir, names_dir, external);
    load_with(
        measured_dir,
        names_dir,
        external,
        pages,
        headers,
        name,
        &others,
    )
}

/// As [`load`], the libraries a flow reaches read through `others`, which may be shared by every
/// library read over the same trees, so each is read once (ATL-31).
pub fn load_with<'n>(
    measured_dir: &Path,
    names_dir: impl Into<crate::names_dir::NamesDir<'n>>,
    external: &Path,
    pages: &[(String, BTreeMap<String, Vec<Prototype>>)],
    headers: &dyn names::HeaderMembers,
    name: &str,
    others: &OnDisk,
) -> Result<Library, String> {
    let names_dir = names_dir.into();
    let measured = atlas_choices::reach::read(measured_dir, name)?;
    let corpora = crate::inputs::read_corpora(measured_dir, name)?;
    let hardware = hardware(measured_dir, name)?;
    let names_doc = names_of(names_dir, name)?;
    let known: BTreeMap<String, String> =
        atlas_external::known::known_names_of(name, &measured, external)?
            .into_iter()
            .map(|(nid, k)| (nid, k.name))
            .collect();
    Ok(library(&Inputs {
        measured: &measured,
        corpora: &corpora,
        hardware: hardware.as_ref(),
        names: &names_doc,
        known: &known,
        pages,
        headers,
        others,
    }))
}

/// The libraries of `measured_dir`, each read the first time a flow reaches it, as [`load`] reads
/// one: its measurement with its corpora laid over, its names file and ps4libdoc's names. One that
/// cannot be read is not reached (ps4-abi ABI-143).
pub struct OnDisk<'p> {
    measured_dir: &'p Path,
    names_dir: crate::names_dir::NamesDir<'p>,
    external: &'p Path,
    read: std::cell::RefCell<BTreeMap<String, Option<Read>>>,
}

struct Read {
    measured: Value,
    names: Map<String, Value>,
    known: BTreeMap<String, String>,
}

impl<'p> OnDisk<'p> {
    pub fn new(
        measured_dir: &'p Path,
        names_dir: impl Into<crate::names_dir::NamesDir<'p>>,
        external: &'p Path,
    ) -> OnDisk<'p> {
        OnDisk {
            measured_dir,
            names_dir: names_dir.into(),
            external,
            read: Default::default(),
        }
    }

    fn open(&self, name: &str) -> Option<Read> {
        let image: Value = atlas_format::layout::read(self.measured_dir, name).ok()?;
        let corpora = crate::inputs::read_corpora(self.measured_dir, name).ok()?;
        let known = atlas_external::known::known_names_of(name, &image, self.external)
            .ok()?
            .into_iter()
            .map(|(nid, k)| (nid, k.name))
            .collect();
        Some(Read {
            measured: atlas_choices::measured::corpus_overlay(&image, &corpora),
            names: names_of(self.names_dir, name).ok()?,
            known,
        })
    }
}

impl flows::Libraries for OnDisk<'_> {
    fn with(&self, library: &str, f: &mut dyn FnMut(&flows::View)) {
        if !self.read.borrow().contains_key(library) {
            let read = self.open(library);
            self.read.borrow_mut().insert(library.to_string(), read);
        }
        let read = self.read.borrow();
        if let Some(Some(r)) = read.get(library) {
            let known = |n: &str| r.known.get(n).cloned();
            f(&flows::View {
                library,
                measured: &r.measured,
                names: &r.names,
                known: &known,
            });
        }
    }
}

/// Library `name`'s names file in `names_dir` (or edited, ATL-17), or an empty one where nobody
/// named it.
pub fn names_of<'n>(
    names_dir: impl Into<crate::names_dir::NamesDir<'n>>,
    name: &str,
) -> Result<Map<String, Value>, String> {
    let names_dir = names_dir.into();
    let names_path = names_dir.dir.join(format!("{name}.yaml"));
    match names_dir.read(name, &names_path.display().to_string())? {
        Some(doc) => Ok(doc),
        None => {
            let mut doc = Map::new();
            doc.insert("schema".into(), Value::String(names::SCHEMA.into()));
            doc.insert("library".into(), Value::String(name.into()));
            Ok(doc)
        }
    }
}

/// A library's progress over a platform's roots (ps4-abi decision-29 §3, §7): the rows of the declared root,
/// which is the newest, the roots each row's facts come from, and what an older root shows otherwise.
#[derive(Debug, Clone, PartialEq)]
pub struct Rooted {
    pub library: Library,
    /// Each root's file of the library, newest first, with its firmware and its part. Empty for a
    /// platform of one root, whose report is exactly [`render`]'s.
    pub roots: Vec<String>,
    /// `(row, what)`: an entry an older root contradicts (`differs-in-older-version`), an export an
    /// older root lacks, or a fact it measured otherwise.
    pub differs: Vec<(String, String)>,
}

/// As [`load`], over `roots`, oldest first: the rows are the newest root's, and every older root is
/// compared with it. One root is [`load`] over it.
pub fn load_roots<'n>(
    roots: &[crate::roots::Root],
    names_dir: impl Into<crate::names_dir::NamesDir<'n>>,
    external: &Path,
    pages: &[(String, BTreeMap<String, Vec<Prototype>>)],
    headers: &dyn names::HeaderMembers,
    name: &str,
) -> Result<Rooted, String> {
    let names_dir = names_dir.into();
    let newest = roots.last().ok_or("no root to read")?;
    let others = OnDisk::new(&newest.dir, names_dir, external);
    load_roots_with(roots, names_dir, external, pages, headers, name, &others)
}

/// As [`load_roots`], the libraries a flow reaches read through `others` over the newest root, as
/// [`load_with`] reads them.
pub fn load_roots_with<'n>(
    roots: &[crate::roots::Root],
    names_dir: impl Into<crate::names_dir::NamesDir<'n>>,
    external: &Path,
    pages: &[(String, BTreeMap<String, Vec<Prototype>>)],
    headers: &dyn names::HeaderMembers,
    name: &str,
    others: &OnDisk,
) -> Result<Rooted, String> {
    let names_dir = names_dir.into();
    let newest = roots.last().ok_or("no root to read")?;
    let mut library = load_with(
        &newest.dir,
        names_dir,
        external,
        pages,
        headers,
        name,
        others,
    )?;
    if roots.len() == 1 {
        return Ok(Rooted {
            library,
            roots: Vec::new(),
            differs: Vec::new(),
        });
    }
    let mut shown = Vec::new();
    for root in roots.iter().rev() {
        let part = if root == newest {
            "declared"
        } else if atlas_format::layout::has_library(&root.dir, name) {
            "older"
        } else {
            "older, not measured"
        };
        shown.push(format!("{} ({}, {part})", root.file(name), root.firmware));
    }
    let mut measured = crate::roots::measured_in(newest, name)?
        .ok_or_else(|| format!("{}: not measured", newest.file(name)))?;
    let older = crate::roots::older_measured(roots, name)?;
    let names_doc = names_of(names_dir, name)?;
    let report = atlas_choices::scopes::report_versions(
        &names_doc,
        Some(&measured),
        None,
        &[],
        &older,
        headers,
        &Checklist {
            families: &FamiliesOf(headers),
        },
    );
    let platform = model::read::<model::Image>(&measured["image"])
        .and_then(|i| i.platform)
        .unwrap_or_else(|| atlas_format::conventions::DEFAULT_PLATFORM.to_string());
    let pending = crate::versions::pending(&report.differs, &platform);
    let mut differs = Vec::new();
    for f in report.differs {
        for e in &library.entries {
            let prefixes = fault_prefixes(&names_doc, &e.row);
            if contradicts(&f.at, &prefixes, &[(e.row.kind, e.row.key.as_str())]) {
                differs.push((
                    e.row.shown(),
                    format!("{}: {}: {}", f.at, f.code, f.message),
                ));
            }
        }
    }
    // ps4-abi decision-29 §7: every difference is a missing element of its row. The arms were counted by
    // `load`, so only the older roots are laid on here.
    let functions = crate::versions::differences(
        &names_doc,
        &measured,
        &platform,
        &newest.firmware,
        &older,
        false,
    );
    over_range(&mut library, &names_doc, &functions, &pending);
    crate::roots::overlay_versions(&mut measured, &newest.firmware, &older, None);
    for e in library
        .entries
        .iter()
        .filter(|e| e.row.kind == Kind::Function)
    {
        for line in crate::roots::version_lines(&measured["functions"][&e.row.key]) {
            let what = line.trim_start_matches("/* ").trim_end_matches(" */");
            differs.push((e.row.shown(), what.to_string()));
        }
    }
    Ok(Rooted {
        library,
        roots: shown,
        differs,
    })
}

/// What `ps4-abi progress` prints over several roots: [`render`]'s report, the roots after its
/// summary line, and each difference an older root shows, marked `≠`.
pub fn render_roots(r: &Rooted, summary: bool) -> String {
    let text = render(&r.library, summary);
    if r.roots.is_empty() {
        return text;
    }
    let (first, rest) = text.split_once('\n').unwrap_or((&text, ""));
    let mut out = format!("{first}\n  roots: {}\n", r.roots.join("; "));
    out.push_str(rest);
    if !summary && !r.differs.is_empty() {
        out.push_str(&format!("  ≠ older versions ({})\n", r.differs.len()));
        for (row, what) in &r.differs {
            out.push_str(&format!("    {row}  ≠ {what}\n"));
        }
    }
    out
}

/// The report `ps4-abi progress` prints for one library: the summary line, then each group with
/// its count, each row with its percentage and its next step. `summary` prints the first line only.
pub fn render(lib: &Library, summary: bool) -> String {
    let mut out = format!(
        "{}: {} entries; ready {}, exhausted {}, in progress {}, untouched {}, contradicts {}; \
         mean {:.1}%; linked by libc {}{}\n",
        lib.library,
        lib.queued(),
        lib.count(Group::Ready),
        lib.count(Group::Exhausted),
        lib.count(Group::InProgress),
        lib.count(Group::Untouched),
        lib.count(Group::Contradicts),
        lib.mean_percent(),
        lib.count(Group::Linked),
        match lib.count(Group::System) {
            0 => String::new(),
            n => format!("; system processes only {n}"),
        }
    );
    if summary {
        return out;
    }
    for group in Group::ALL {
        let entries = lib.group(group);
        out.push_str(&format!("  {} ({})\n", group.word(), entries.len()));
        for e in entries {
            let p = &e.row.progress;
            out.push_str(&format!(
                "    {} {}  {:.0}% ({}/{})  {}\n",
                e.row.kind.word(),
                e.row.shown(),
                p.percent(),
                p.established(),
                p.applicable(),
                next_text(e)
            ));
        }
    }
    out
}

/// What an entry's row says after its percentage: the faults of one that contradicts, else its next
/// step and the method for it, else `complete`. `ps4-abi progress` and the reader show this one line.
pub fn next_text(e: &Entry) -> String {
    if let (Group::Linked, Some(trees)) = (e.group, &e.row.libc) {
        return format!(
            "linked by libc: {}",
            crate::libc_report::verdicts_line(trees)
        );
    }
    if let (Group::System, Some(image)) = (e.group, &e.row.system) {
        return format!(
            "{}; named only when a set names it (ABI-154)",
            crate::roots::system_only_text(image)
        );
    }
    match (e.group, e.row.progress.next_step()) {
        (Group::Contradicts, _) => e
            .faults
            .iter()
            .map(|f| format!("{}: {}", f.at, f.code))
            .collect::<Vec<_>>()
            .join("; "),
        (_, Some((el, Some(m)))) => format!("next: {} — {}", el.what, m.text()),
        (_, Some((el, None))) => format!("next: {}", el.what),
        (_, None) => "complete".into(),
    }
}

/// Every element of the entries whose name or key is `wanted`, established or not, each missing
/// one with its methods: what `ps4-abi progress --entry` prints.
pub fn render_entry(lib: &Library, wanted: &str) -> String {
    let mut out = String::new();
    for e in lib
        .entries
        .iter()
        .filter(|e| e.row.key == wanted || e.row.name.as_deref() == Some(wanted))
    {
        let p = &e.row.progress;
        out.push_str(&format!(
            "{}: {}, {:.0}% ({}/{}), person {}/{}{}\n",
            e.row.shown(),
            e.group.word(),
            p.percent(),
            p.established(),
            p.applicable(),
            p.person().0,
            p.person().1,
            if p.exhausted() { ", exhausted" } else { "" }
        ));
        for f in &e.faults {
            out.push_str(&format!("  ✗ {}: {}: {}\n", f.at, f.code, f.message));
        }
        for v in e.row.libc.iter().flatten() {
            out.push_str(&format!(
                "  libc: {}: {}\n",
                v.tree,
                crate::libc_report::tree_text(v)
            ));
            for w in &v.wrong {
                out.push_str(&format!("    - {w}\n"));
            }
        }
        for why in &p.not_applicable {
            out.push_str(&format!("  – not applicable: {why}\n"));
        }
        for el in &p.elements {
            let mark = if el.established { '●' } else { '○' };
            let who = if el.person { " (person)" } else { "" };
            if el.established {
                out.push_str(&format!("  {mark} {}{who}\n", el.what));
            } else {
                out.push_str(&format!(
                    "  {mark} {}{who} — {}\n",
                    el.what,
                    el.methods_text()
                ));
            }
        }
    }
    out
}
