// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The measured layouts and what a person does with one (doc-5 §7, ABI-68): the list, the model of
//! one layout — its bound keys, extent, accesses and fields — the byte grid, the fields beside their
//! measurement, the findings, and the edits a split, a merge, a type or a name make. ⚠ A split is
//! offered only where `check` would accept what it makes (decision-21), a type only from an access
//! under the field, and a FreeBSD layout only where every access agrees with it (decision-20): this
//! proposes, a person takes, and `check` holds the file to the measurement on save.

use std::collections::BTreeSet;

use atlas_choices::names::{self, Fault};
use serde::Serialize;
use serde_json::{json, Value};

use crate::marks::{self, Marks};
use crate::Session;

/// Bytes a row of the byte grid.
pub const ROW: u64 = 16;

// --- the list (doc-5 §7.3) ------------------------------------------------------------------------

/// One row of the layout list: a measured layout, or an opaque structure bound to none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LayoutRow {
    /// The index in [`Session::structures`].
    pub index: usize,
    pub key: String,
    pub nid: String,
    pub arg: Option<u64>,
    /// The function whose argument it is: its name in names/, else ps4libdoc's, else its NID.
    pub function: String,
    /// The structure bound to it.
    pub name: Option<String>,
    pub extent: Option<u64>,
    pub opaque: bool,
    /// A contradiction of `check` is reported at the structure bound to it.
    pub contradiction: bool,
    /// Its group in abi-core's progress model (ABI-105), and its percentage in tenths.
    pub group: atlas_generate::progress::Group,
    pub permille: u32,
    /// The set's functions reach it (ABI-138, [`crate::domain::sets::layouts`]); `false` with no set.
    pub in_set: bool,
}

impl LayoutRow {
    /// `⚠` a contradiction, `✓` bound, `▫` no extent (opaque only), `·` unbound.
    pub fn mark(&self) -> char {
        if self.contradiction {
            '⚠'
        } else if self.name.is_some() {
            '✓'
        } else if self.extent.is_none() {
            '▫'
        } else {
            '·'
        }
    }

    /// Whether `query` is part of its key, NID, function or structure name, ignoring case.
    pub fn matches(&self, query: &str) -> bool {
        let q = query.to_lowercase();
        [
            Some(&self.key),
            Some(&self.nid),
            Some(&self.function),
            self.name.as_ref(),
        ]
        .into_iter()
        .flatten()
        .any(|s| s.to_lowercase().contains(&q))
    }
}

/// What the layout list is narrowed to (doc-5 §7.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LayoutView {
    #[default]
    All,
    WithExtent,
    Bound,
    Unbound,
}

impl LayoutView {
    pub const ALL: [LayoutView; 4] = [
        LayoutView::All,
        LayoutView::WithExtent,
        LayoutView::Bound,
        LayoutView::Unbound,
    ];

    pub fn next(self) -> LayoutView {
        match self {
            LayoutView::All => LayoutView::WithExtent,
            LayoutView::WithExtent => LayoutView::Bound,
            LayoutView::Bound => LayoutView::Unbound,
            LayoutView::Unbound => LayoutView::All,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            LayoutView::All => "all",
            LayoutView::WithExtent => "with extent",
            LayoutView::Bound => "bound",
            LayoutView::Unbound => "unbound",
        }
    }

    pub fn admits(self, row: &LayoutRow) -> bool {
        match self {
            LayoutView::All => true,
            LayoutView::WithExtent => row.extent.is_some(),
            LayoutView::Bound => row.name.is_some(),
            LayoutView::Unbound => row.name.is_none(),
        }
    }
}

/// The layout list of one revision of one library, built once per change.
#[derive(Debug, Clone, Serialize)]
pub struct Layouts {
    pub library: String,
    /// What the list is cached on: a count this process keeps, never shown to a front end, which
    /// would read a different number for the same list in every run.
    #[serde(skip)]
    pub revision: u64,
    pub rows: Vec<LayoutRow>,
}

impl Layouts {
    /// The list, with the layouts `members` reach marked [`LayoutRow::in_set`] (ABI-138).
    pub fn build(
        session: &Session,
        marks: &Marks,
        members: Option<&BTreeSet<(String, String)>>,
    ) -> Layouts {
        let in_set = members
            .map(|m| crate::domain::sets::layouts(m, &marks.progress))
            .unwrap_or_default();
        let entries = session.names()["structures"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        // A fault names a structure by its name or by its index.
        let mut blamed: BTreeSet<String> = BTreeSet::new();
        for f in &marks.faults {
            let Some(rest) = f.at.strip_prefix("structures") else {
                continue;
            };
            let name = if let Some(rest) = rest.strip_prefix('.') {
                rest.split(['.', '[']).next().map(str::to_string)
            } else {
                rest.strip_prefix('[')
                    .and_then(|r| r.split(']').next())
                    .and_then(|i| i.parse::<usize>().ok())
                    .and_then(|i| entries.get(i))
                    .and_then(|e| e["structure"].as_str().map(str::to_string))
            };
            blamed.extend(name);
        }
        let measured = session.measured();
        let rows = session
            .structures()
            .into_iter()
            .enumerate()
            .map(|(index, r)| {
                let from = &measured["structures"][&r.key]["from"];
                let nid = from["function_nid"].as_str().unwrap_or("").to_string();
                let (group, permille) = marks
                    .layout_progress(&r.key, r.name.as_deref())
                    .map_or((atlas_generate::progress::Group::Untouched, 0), |e| {
                        (e.group, marks::permille(&e.row.progress))
                    });
                LayoutRow {
                    index,
                    group,
                    permille,
                    in_set: in_set.contains(&r.key),
                    function: function_name(session, &nid),
                    arg: from["arg"].as_u64(),
                    contradiction: r.name.as_ref().is_some_and(|n| blamed.contains(n)),
                    nid,
                    key: r.key,
                    name: r.name,
                    extent: r.extent,
                    opaque: r.opaque,
                }
            })
            .collect();
        Layouts {
            library: session.library().to_string(),
            revision: session.revision(),
            rows,
        }
    }

    pub fn is_for(&self, session: &Session) -> bool {
        self.revision == session.revision() && self.library == session.library()
    }
}

/// The name a function goes by: names/'s, else ps4libdoc's, else its NID; empty for none.
pub fn function_name(session: &Session, nid: &str) -> String {
    if nid.is_empty() {
        return String::new();
    }
    session
        .function_entry(nid)
        .and_then(|i| session.names()["functions"][i]["function"].as_str())
        .map(str::to_string)
        .or_else(|| session.known_name(nid).map(|k| k.name.clone()))
        .unwrap_or_else(|| nid.to_string())
}

/// A FreeBSD header's layout for a measured layout, or why there is none (decision-20).
pub type Proposal =
    Result<(atlas_external::freebsd_layout::Layout, Vec<Value>), crate::LayoutRefusal>;

/// Where going from a line of a layout leads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Go {
    /// A function's code at an instruction.
    Code {
        library: String,
        nid: String,
        at: u64,
    },
    /// A function.
    Function { library: String, nid: String },
}

// --- the model of one layout ------------------------------------------------------------------------

/// How an access reached its bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Write,
    Zero,
    Read,
}

/// One measured access through a layout bound to the structure (every bound key's, decision-22).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Access {
    /// Which of [`Model::keys`] it was measured at.
    pub key: usize,
    pub offset: u64,
    pub width: u64,
    pub kind: Kind,
    /// A store of zero wider than 8 bytes: a clear, never a boundary (decision-21).
    pub clear: bool,
    pub at: String,
}

impl Access {
    pub fn end(&self) -> u64 {
        self.offset + self.width
    }

    /// The grid's symbol: `▒` a clear, `W` a value written, `0` zero written, `R` read.
    pub fn symbol(&self) -> char {
        if self.clear {
            return '▒';
        }
        match self.kind {
            Kind::Write => 'W',
            Kind::Zero => '0',
            Kind::Read => 'R',
        }
    }

    fn word(&self) -> &'static str {
        match self.kind {
            Kind::Write => "write",
            Kind::Zero => "write of zero",
            Kind::Read => "read",
        }
    }

    /// `4-byte write of zero at +8, 0x228cb`, and the key where more than one is bound.
    pub fn describe(&self, m: &Model) -> String {
        let of = if m.keys.len() > 1 {
            format!(" of {} ({})", m.keys[self.key], self.key + 1)
        } else {
            String::new()
        };
        let clear = if self.clear {
            ", a clear: the evidence of an extent, never a field boundary (decision-21)"
        } else {
            ""
        };
        format!(
            "{}-byte {} at +{}, {}{of}{clear}",
            self.width,
            self.word(),
            self.offset,
            self.at
        )
    }

    /// Its function's code, at its instruction.
    pub fn go(&self, session: &Session, m: &Model) -> Go {
        let nid = session.measured()["structures"][&m.keys[self.key]]["from"]["function_nid"]
            .as_str()
            .unwrap_or("")
            .to_string();
        match names::parse_address(&self.at) {
            Some(at) => Go::Code {
                library: session.library().to_string(),
                nid,
                at,
            },
            None => Go::Function {
                library: session.library().to_string(),
                nid,
            },
        }
    }
}

/// A layout as a person divides it: its bound keys, its extent, every access, and the fields.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Model {
    /// The key selected, then every other key the structure binds.
    pub keys: Vec<String>,
    /// The extent `check` holds the fields to: the largest bound, or a console's exact size.
    pub extent: Option<u64>,
    /// How many bytes the grid holds: the extent, or the furthest access without one.
    pub bytes: u64,
    /// By offset, then width.
    pub accesses: Vec<Access>,
    /// `[start, end)` a console saw written (decision-9).
    pub written: Vec<(u64, u64)>,
    pub fields: Vec<Value>,
    pub bound: Option<String>,
    pub opaque: bool,
}

/// The model of the layout measured at `key`, with every key its structure binds.
pub fn model(session: &Session, key: &str) -> Model {
    let measured = session.measured();
    let entry = session
        .structure_entry(key)
        .map(|i| session.names()["structures"][i].clone());
    let mut keys = vec![key.to_string()];
    if let Some(e) = &entry {
        keys.extend(
            names::bound_keys(e)
                .into_iter()
                .filter(|k| *k != key)
                .map(str::to_string),
        );
    }
    let mut accesses = Vec::new();
    let mut written = Vec::new();
    for (k, key) in keys.iter().enumerate() {
        let record = &measured["structures"][key];
        for a in record["accesses"].as_array().into_iter().flatten() {
            let (Some(offset), Some(width)) = (a["offset"].as_u64(), a["width"].as_u64()) else {
                continue;
            };
            let kind = match (a["access"].as_str(), a["zero"] == true) {
                (Some("read"), _) => Kind::Read,
                (_, true) => Kind::Zero,
                _ => Kind::Write,
            };
            accesses.push(Access {
                key: k,
                offset,
                width,
                kind,
                clear: names::is_wide_clear(a),
                at: a["at"].as_str().unwrap_or("").to_string(),
            });
        }
        for range in record["console_written"].as_array().into_iter().flatten() {
            if let (Some(s), Some(e)) = (range[0].as_u64(), range[1].as_u64()) {
                written.push((s, e));
            }
        }
    }
    accesses.sort_by_key(|a| (a.offset, a.width, a.key));
    let extent = match &entry {
        Some(e) => names::structure_size(e, measured),
        None => None,
    }
    .or_else(|| names::sizing_extent(&measured["structures"][key]));
    let furthest = accesses.iter().map(Access::end).max().unwrap_or(0);
    Model {
        keys,
        bytes: extent.unwrap_or(furthest),
        extent,
        accesses,
        written,
        fields: entry
            .as_ref()
            .and_then(|e| e["fields"].as_array().cloned())
            .unwrap_or_default(),
        bound: entry
            .as_ref()
            .and_then(|e| e["structure"].as_str().map(str::to_string)),
        opaque: entry.as_ref().is_some_and(|e| e["opaque"] == true),
    }
}

/// A field's `[offset, end)`, when its type can be sized.
pub fn span(field: &Value) -> Option<(u64, u64)> {
    let offset = field["offset"].as_u64()?;
    let size = atlas_shared::types::type_size(field["type"].as_str()?, &Default::default())?;
    Some((offset, offset + size))
}

/// The field whose bytes hold `byte`.
pub fn field_at(m: &Model, byte: u64) -> Option<usize> {
    m.fields
        .iter()
        .position(|f| span(f).is_some_and(|(o, e)| o <= byte && byte < e))
}

fn is_filler(field: &Value) -> bool {
    field["type"].as_str().is_some_and(names::is_filler)
}

/// One run of filler, named by its offset and backed by the measurement that says why it is bytes.
fn filler(offset: u64, bytes: u64, fact: String) -> Value {
    json!({"offset": offset, "name": format!("unmeasured{offset}"),
           "type": format!("uint8_t[{bytes}]"),
           "sources": [{"for": ["name", "type"], "kind": "measurement", "fact": fact}]})
}

// --- dividing (doc-5 §7.4, decision-21) -------------------------------------------------------------

/// Where a split is offered: where an access that is not a clear begins or ends, and where a run a
/// console saw written begins or ends. A named field begins at an access start (`check`); the part
/// a split leaves behind is filler, which may begin anywhere, and it ends where an access did.
pub fn split_points(m: &Model) -> BTreeSet<u64> {
    let mut out = BTreeSet::new();
    for a in m.accesses.iter().filter(|a| !a.clear) {
        out.insert(a.offset);
        out.insert(a.end());
    }
    for (s, e) in &m.written {
        out.insert(*s);
        out.insert(*e);
    }
    out.retain(|p| *p > 0 && *p < m.bytes);
    out
}

/// Whether a split at `at` splits a field, and which; else why not, in a sentence.
pub fn split_check(m: &Model, at: u64) -> Result<usize, String> {
    if m.bound.is_none() {
        return Err("name the structure first: a split divides its fields".into());
    }
    let i = field_at(m, at).ok_or_else(|| format!("no field covers byte +{at:#x}"))?;
    let (offset, _) = span(&m.fields[i]).unwrap_or((0, 0));
    if offset == at {
        return Err(format!("a field begins at +{at:#x} already"));
    }
    if !is_filler(&m.fields[i]) {
        return Err(format!(
            "{} is {}, one value: merging it into filler lets it be divided",
            m.fields[i]["name"].as_str().unwrap_or("?"),
            m.fields[i]["type"].as_str().unwrap_or("?")
        ));
    }
    if split_points(m).contains(&at) {
        return Ok(i);
    }
    let clear = m
        .accesses
        .iter()
        .find(|a| a.clear && a.offset <= at && at < a.end());
    Err(match clear {
        Some(c) => format!(
            "no split at +{at:#x}: only the {}-byte clear at +{} ({}) reaches it, and a clear is \
             the evidence of an extent, not a boundary (decision-21)",
            c.width, c.offset, c.at
        ),
        None => format!(
            "no split at +{at:#x}: no access begins or ends there, and a named field begins where \
             an access began (decision-21)"
        ),
    })
}

/// The fields with the one under `at` split there, into two runs of filler.
pub fn split(m: &Model, at: u64) -> Result<Vec<Value>, String> {
    let i = split_check(m, at)?;
    let (offset, end) = span(&m.fields[i]).unwrap_or((0, 0));
    let mut fields = m.fields.clone();
    let mut left = fields[i].clone();
    left["type"] = json!(format!("uint8_t[{}]", at - offset));
    fields[i] = left;
    fields.insert(
        i + 1,
        filler(
            at,
            end - at,
            format!(
                "bytes {at}..{} split off where an access begins or ends; no type measured for them",
                end - 1
            ),
        ),
    );
    Ok(fields)
}

/// The fields with field `i` and the next merged into one run of filler.
pub fn merge(m: &Model, i: usize) -> Result<Vec<Value>, String> {
    let (Some((offset, _)), Some((_, end))) = (
        m.fields.get(i).and_then(span),
        m.fields.get(i + 1).and_then(span),
    ) else {
        return Err("a merge joins a field with the next, and this one has none after it".into());
    };
    let mut fields = m.fields.clone();
    fields.splice(
        i..i + 2,
        [filler(
            offset,
            end - offset,
            format!(
                "bytes {offset}..{} merged: no type chosen for them",
                end - 1
            ),
        )],
    );
    Ok(fields)
}

// --- typing (doc-5 §7.4) ----------------------------------------------------------------------------

/// A type the accesses under a field suggest, with the access it rests on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TypeSuggestion {
    pub rank: usize,
    pub ty: String,
    pub width: u64,
    /// The access, as [`Access::describe`] names it.
    pub why: String,
}

/// The types the accesses beginning at field `i` suggest: for each width, unsigned then signed.
/// ⚠ Nothing chooses a signedness, or `float` over an integer: the person does.
pub fn type_suggestions(m: &Model, i: usize) -> Vec<TypeSuggestion> {
    let Some((offset, end)) = m.fields.get(i).and_then(span) else {
        return Vec::new();
    };
    let mut out: Vec<TypeSuggestion> = Vec::new();
    let mut widths = BTreeSet::new();
    for a in m
        .accesses
        .iter()
        .filter(|a| a.offset == offset && !a.clear && offset + a.width <= end)
    {
        let bits = match a.width {
            1 => "8",
            2 => "16",
            4 => "32",
            8 => "64",
            _ => continue,
        };
        if !widths.insert(a.width) {
            continue;
        }
        let why = a.describe(m);
        for ty in [format!("uint{bits}_t"), format!("int{bits}_t")] {
            out.push(TypeSuggestion {
                rank: 0,
                ty,
                width: a.width,
                why: why.clone(),
            });
        }
    }
    out.truncate(9);
    for (n, s) in out.iter_mut().enumerate() {
        s.rank = n + 1;
    }
    out
}

/// [`type_suggestions`] with the address class of the field's contents: `void *` where a call passes
/// its 8 bytes to a parameter the callee's own measurement classes as a pointer (ABI-77).
pub fn all_type_suggestions(session: &Session, m: &Model, i: usize) -> Vec<TypeSuggestion> {
    let mut out = type_suggestions(m, i);
    let Some((offset, end)) = m.fields.get(i).and_then(span) else {
        return out;
    };
    if offset + 8 <= end {
        if let Some(why) = session.field_pointer(&m.keys, offset) {
            out.push(TypeSuggestion {
                rank: 0,
                ty: "void *".into(),
                width: 8,
                why,
            });
        }
    }
    out.truncate(9);
    for (n, s) in out.iter_mut().enumerate() {
        s.rank = n + 1;
    }
    out
}

// --- naming (doc-5 §7.4, ABI-77) -------------------------------------------------------------------

/// A name proposed for the structure or a field, and the source taking it writes.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NameProposal {
    /// 1-based.
    pub rank: usize,
    pub name: String,
    /// What proposed it, in a few words.
    pub what: String,
    pub source: Value,
}

/// Where a name is proposed: for the structure, or for one of its fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Named {
    Structure,
    Field(usize),
}

/// The names proposed for the structure, from the function whose argument the layout is; or for a
/// field, from where its contents go and the log strings printing them.
pub fn name_proposals(session: &Session, m: &Model, what: Named) -> Vec<NameProposal> {
    let found: Vec<(String, Value, String)> = match what {
        Named::Structure => session
            .structure_proposals(&m.keys[0])
            .into_iter()
            .map(|(name, source)| (name, source, "argument-flow".to_string()))
            .collect(),
        Named::Field(i) => match m.fields.get(i).and_then(span) {
            Some((offset, _)) => session.field_proposals(&m.keys, offset),
            None => Vec::new(),
        },
    };
    found
        .into_iter()
        .take(9)
        .enumerate()
        .map(|(n, (name, source, what))| NameProposal {
            rank: n + 1,
            name,
            what,
            source,
        })
        .collect()
}

/// The fields with field `i` typed `s`, its width's worth, and filler after it for the rest. A
/// field named by its offset alone is `field<offset>` now; a name a person gave stays with its
/// source. The type's source is the access.
pub fn with_type(m: &Model, i: usize, s: &TypeSuggestion) -> Vec<Value> {
    let Some((offset, end)) = m.fields.get(i).and_then(span) else {
        return m.fields.clone();
    };
    let old = &m.fields[i];
    let name = old["name"].as_str().unwrap_or("");
    let mechanical = name == format!("field{offset}") || name == format!("unmeasured{offset}");
    let mut sources: Vec<Value> = Vec::new();
    let name = if mechanical {
        sources.push(json!({"for": ["name"], "kind": "measurement",
                            "fact": format!("the offset, {offset}")}));
        format!("field{offset}")
    } else {
        for src in old["sources"].as_array().into_iter().flatten() {
            if src["for"]
                .as_array()
                .is_some_and(|f| f.iter().any(|p| p == "name"))
            {
                let mut src = src.clone();
                src["for"] = json!(["name"]);
                sources.push(src);
            }
        }
        name.to_string()
    };
    sources.push(json!({"for": ["type"], "kind": "measurement",
        "fact": format!("{}; the signedness is a person's choice", s.why)}));
    let mut fields = m.fields.clone();
    let mut replaced = vec![json!({"offset": offset, "name": name, "type": s.ty,
                                   "sources": sources})];
    if offset + s.width < end {
        let at = offset + s.width;
        replaced.push(filler(
            at,
            end - at,
            format!(
                "bytes {at}..{} after the {}-byte access at {offset}; no type measured for them",
                end - 1,
                s.width
            ),
        ));
    }
    fields.splice(i..i + 1, replaced);
    fields
}

// --- the findings (doc-5 §7.3) ------------------------------------------------------------------------

/// What a findings line is, which a front end shows by colour and mark (doc-5 §5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    Heading,
    Measured,
    Sourced,
    Unsourced,
    Unknown,
    Dim,
    Plain,
}

/// Which part of a layout's findings a line is in: what the steps of the layout read to show each
/// step only the lines that bear on it (ABI-136.9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    #[default]
    Progress,
    /// The extent, what was reached, a console's size and read floor.
    Extent,
    Accesses,
    /// The same layout elsewhere: bound, or one object with it.
    Same,
    /// Where the function passes the pointer on.
    CarriedOn,
    /// Where the fields' contents go, and the log strings printing them.
    Contents,
    /// What callers wrote before the call.
    Callers,
    Freebsd,
}

/// One findings line, and where going from it leads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Item {
    pub text: String,
    pub tone: Tone,
    pub go: Option<Go>,
    /// The access it is, an index of [`Model::accesses`].
    pub access: Option<usize>,
    /// The part of the findings it is in.
    pub part: Part,
    /// The byte it is about, where it is about one.
    pub offset: Option<u64>,
}

fn item(text: impl Into<String>, tone: Tone) -> Item {
    Item {
        text: text.into(),
        tone,
        go: None,
        access: None,
        part: Part::Progress,
        offset: None,
    }
}

/// The lines of `out` from `from` on marked as in `part`.
fn mark(out: &mut [Item], from: usize, part: Part) {
    for i in out.iter_mut().skip(from) {
        i.part = part;
    }
}

/// `i` about byte `offset`.
fn at(mut i: Item, offset: Option<u64>) -> Item {
    i.offset = offset;
    i
}

fn heading(text: &str) -> Item {
    item(format!("── {text} "), Tone::Heading)
}

fn going(text: String, go: Option<Go>) -> Item {
    Item {
        go,
        ..item(text, Tone::Plain)
    }
}

/// The findings of layout `m`: its progress, its extent and how it was measured, a console's size and
/// read floor beside the image's, every access, the same layout elsewhere, the flows carrying the
/// pointer on, the fields' contents, what callers wrote, and FreeBSD's layout where it agrees.
pub fn findings(session: &Session, marks: &Marks, m: &Model, proposal: &Proposal) -> Vec<Item> {
    let measured = session.measured();
    let library = session.library().to_string();
    let key = &m.keys[0];
    let record = &measured["structures"][key];
    let mut out = Vec::new();
    // ABI-105: how complete it is, and what could still establish each missing element.
    if let Some(entry) = marks.layout_progress(key, None) {
        let mut lines = marks::progress_lines(entry).into_iter();
        if let Some(first) = lines.next() {
            out.push(heading(&format!("progress — {first}")));
        }
        for line in lines {
            out.push(item(format!("  {line}"), Tone::Dim));
        }
    }
    let from = out.len();
    let size = &record["write_extent"];
    let image = if record["image_write_extent"].is_object() {
        &record["image_write_extent"]
    } else if size["console"].is_string() {
        &Value::Null
    } else {
        size
    };
    out.push(item(
        format!(
            "extent   {}",
            match image["bytes"].as_u64() {
                Some(b) => format!(
                    "{b} B · {} ({})",
                    method_word(image),
                    image["task"].as_str().unwrap_or("no task")
                ),
                None => "none: nothing was seen written, so only opaque may be declared".into(),
            }
        ),
        Tone::Measured,
    ));
    // ABI-151: how far any access reached, reads included: a lower bound, never the size.
    if let Some(reach) = names::access_extent(record) {
        out.push(item(
            format!(
                "accessed {reach} B · {} ({}): a lower bound, never the size",
                method_word(&record["access_extent"]),
                record["access_extent"]["task"]
                    .as_str()
                    .unwrap_or("no task")
            ),
            Tone::Measured,
        ));
    }
    // A console's exact size, beside the image's; where they disagree, neither is taken.
    match (size["console"].as_str(), size["bytes"].as_u64()) {
        (Some(runs), Some(exact)) => {
            out.push(item(
                format!("console  {exact} B exact · {}", method_word(size)),
                Tone::Measured,
            ));
            out.push(item(format!("         {runs}"), Tone::Dim));
            if let Some(e) = image["bytes"].as_u64() {
                out.push(agreement(
                    e <= exact,
                    e == exact,
                    format!("image {e} B, a floor, within the console's {exact} B"),
                    format!("image {e} B > console {exact} B: they disagree, neither taken"),
                ));
            }
        }
        _ => out.push(item(
            "console  — no console run measured this layout",
            Tone::Dim,
        )),
    }
    if let Some(floor) = record["console_read_floor"]["bytes"].as_u64() {
        out.push(item(
            format!(
                "read     ≥ {floor} B read on a console ({}): a floor on reads, not a size",
                record["console_read_floor"]["task"]
                    .as_str()
                    .unwrap_or("no task")
            ),
            Tone::Measured,
        ));
        let exact = size["console"]
            .is_string()
            .then(|| size["bytes"].as_u64())
            .flatten();
        match (exact, image["bytes"].as_u64()) {
            (Some(exact), _) => out.push(agreement(
                floor <= exact,
                floor == exact,
                format!("reads within the console's exact {exact} B"),
                format!("reads {floor} B > console {exact} B: they disagree, neither taken"),
            )),
            (None, Some(e)) if e != floor => out.push(item(
                format!(
                    "         ≠ image {e} B: they measure different things, neither is the size"
                ),
                Tone::Unknown,
            )),
            _ => {}
        }
    }

    mark(&mut out, from, Part::Extent);
    let from = out.len();
    out.push(heading(
        "accesses — each goes to the code at its instruction",
    ));
    if m.accesses.is_empty() {
        out.push(item("  none measured through this layout", Tone::Dim));
    }
    for (i, a) in m.accesses.iter().enumerate() {
        let tag = if m.keys.len() > 1 {
            format!(" [{}]", a.key + 1)
        } else {
            String::new()
        };
        let what = match (a.kind, a.clear) {
            (_, true) => "▒ clear",
            (Kind::Write, _) => "W value",
            (Kind::Zero, _) => "0 zero ",
            (Kind::Read, _) => "R read ",
        };
        out.push(Item {
            go: Some(a.go(session, m)),
            access: Some(i),
            offset: Some(a.offset),
            ..item(
                format!(" +{:<4} {:>3} B {what} {}{tag}  ⏎", a.offset, a.width, a.at),
                Tone::Measured,
            )
        });
    }
    mark(&mut out, from, Part::Accesses);

    let from = out.len();
    out.push(heading("same layout — each goes to its function"));
    let mut same = 0;
    if m.keys.len() > 1 {
        out.push(item(format!("  [1] this layout: {key}"), Tone::Plain));
    }
    for (k, other) in m.keys.iter().enumerate().skip(1) {
        let nid = measured["structures"][other]["from"]["function_nid"]
            .as_str()
            .unwrap_or("");
        out.push(going(
            format!(
                "  [{}] bound: {other} · {}  ⏎",
                k + 1,
                function_name(session, nid)
            ),
            Some(Go::Function {
                library: library.clone(),
                nid: nid.to_string(),
            }),
        ));
        same += 1;
    }
    for w in record["shared_objects"]["with"]
        .as_array()
        .into_iter()
        .flatten()
    {
        let other = w["key"].as_str().unwrap_or("");
        let nid = measured["structures"][other]["from"]["function_nid"]
            .as_str()
            .unwrap_or("");
        let bound = if m.keys.iter().any(|k| k == other) {
            " (bound)"
        } else {
            ""
        };
        out.push(going(
            format!(
                "  one object with {other}{bound} · {} · {} site(s), e.g. {}  ⏎",
                function_name(session, nid),
                w["sites"],
                w["call_sites"][0]["caller"].as_str().unwrap_or("?")
            ),
            (!nid.is_empty()).then(|| Go::Function {
                library: library.clone(),
                nid: nid.to_string(),
            }),
        ));
        same += 1;
    }
    if same == 0 {
        out.push(item("  (none found)", Tone::Dim));
    }
    mark(&mut out, from, Part::Same);
    let carried = out.len();

    // ABI-53: where the function passes this pointer on.
    let from = &record["from"];
    let (nid, arg) = (
        from["function_nid"].as_str().unwrap_or(""),
        from["arg"].as_u64(),
    );
    let edges: Vec<&Value> = measured["functions"][nid]["flows"]["edges"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| e["position"].as_u64() == arg && arg.is_some())
        .collect();
    if !edges.is_empty() {
        out.push(heading("carried on — the pointer passed to"));
        for e in edges {
            let callee = e["nids"][0].as_str().unwrap_or("");
            let to = e["to"].as_str().unwrap_or("");
            let target = match to {
                "syscall" => format!("syscall {}", e["syscall"]),
                _ if !callee.is_empty() => function_name(session, callee),
                _ => e["target"].as_str().unwrap_or("?").to_string(),
            };
            let go = callee_go(&library, to, e["library"].as_str(), callee);
            let moved = if e["moved"] == false {
                " · still in its register, not proved passed"
            } else {
                ""
            };
            out.push(going(
                format!(
                    "  arg{} → {target} #{} at {} ({to}){moved}{}",
                    arg.unwrap_or(0),
                    e["callee_position"],
                    e["at"].as_str().unwrap_or("?"),
                    if go.is_some() { "  ⏎" } else { "" }
                ),
                go,
            ));
        }
    }

    mark(&mut out, carried, Part::CarriedOn);
    // ABI-77: where the fields' contents go, and the strings printing them.
    let mut contents: Vec<Item> = Vec::new();
    for key in &m.keys {
        let record = &measured["structures"][key];
        for e in record["field_flows"]["edges"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let to = e["to"].as_str().unwrap_or("");
            let callee = match to {
                "internal" => e["nids"][0].as_str(),
                "import" => e["nid"].as_str(),
                _ => None,
            }
            .unwrap_or("");
            let target = match to {
                "syscall" => format!("syscall {}", e["nr"]),
                _ if !callee.is_empty() => function_name(session, callee),
                _ => e["target"].as_str().unwrap_or("?").to_string(),
            };
            let go = callee_go(&library, to, e["library"].as_str(), callee);
            contents.push(at(
                going(
                    format!(
                        "  +{} {} B → {target} #{} at {} ({to}){}",
                        e["offset"],
                        e["width"],
                        e["callee_position"],
                        e["at"].as_str().unwrap_or("?"),
                        if go.is_some() { "  ⏎" } else { "" }
                    ),
                    go,
                ),
                e["offset"].as_u64(),
            ));
        }
        for l in record["field_logs"]["logs"]
            .as_array()
            .into_iter()
            .flatten()
        {
            contents.push(at(
                item(
                    format!(
                        "  +{} {} B printed as {} at {}: {:?}",
                        l["offset"],
                        l["width"],
                        l["word"].as_str().unwrap_or("(no word)"),
                        l["at"].as_str().unwrap_or("?"),
                        l["string"].as_str().unwrap_or("")
                    ),
                    Tone::Measured,
                ),
                l["offset"].as_u64(),
            ));
        }
    }
    let from = out.len();
    if !contents.is_empty() {
        out.push(heading("the fields' contents — passed to, printed by"));
        out.extend(contents);
    }
    mark(&mut out, from, Part::Contents);

    let from = out.len();
    let callers: Vec<(String, Option<u64>)> = m
        .keys
        .iter()
        .flat_map(|k| {
            measured["structures"][k]["caller_writes"]["writes"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|w| {
                    (
                        format!(
                            "  +{} {} B at {} site(s){}",
                            w["offset"],
                            w["width"],
                            w["sites"],
                            if w["import_value"] == true {
                                " · an imported address"
                            } else {
                                ""
                            }
                        ),
                        w["offset"].as_u64(),
                    )
                })
                .collect::<Vec<_>>()
        })
        .collect();
    if !callers.is_empty() {
        out.push(heading(
            "written by callers before the call (ABI-24) — never a size",
        ));
        for (c, offset) in callers.into_iter().take(8) {
            out.push(at(item(c, Tone::Measured), offset));
        }
    }
    mark(&mut out, from, Part::Callers);

    let from = out.len();
    out.extend(freebsd_items(m, proposal));
    mark(&mut out, from, Part::Freebsd);
    out
}

/// Where a flow's callee leads: an internal function of `library`, or an import of another.
fn callee_go(library: &str, to: &str, imported: Option<&str>, callee: &str) -> Option<Go> {
    match (to, imported) {
        ("internal", _) if !callee.is_empty() => Some(Go::Function {
            library: library.to_string(),
            nid: callee.to_string(),
        }),
        ("import", Some(lib)) if !callee.is_empty() => Some(Go::Function {
            library: lib.to_string(),
            nid: callee.to_string(),
        }),
        _ => None,
    }
}

/// A console's number beside another: `=` agree, `≤` within, `⚠` they disagree.
fn agreement(agrees: bool, equal: bool, within: String, disagree: String) -> Item {
    match (agrees, equal) {
        (true, true) => item("         = they agree", Tone::Sourced),
        (true, false) => item(format!("         ≤ {within}"), Tone::Sourced),
        (false, _) => item(format!("         ⚠ {disagree}"), Tone::Unsourced),
    }
}

/// How a size was measured, in a few words: `write extent`, `console, two fills`.
pub fn method_word(size: &Value) -> String {
    let method = size["method"].as_str().unwrap_or("");
    let short: String = method
        .split([':', '.', ';'])
        .next()
        .unwrap_or("")
        .chars()
        .take(40)
        .collect();
    if short.is_empty() {
        "method not recorded".into()
    } else {
        short
    }
}

/// FreeBSD's layout (decision-20): shown only where every access agrees with the header, each
/// member marked by the access that agrees with it.
fn freebsd_items(m: &Model, proposal: &Proposal) -> Vec<Item> {
    let mut out = Vec::new();
    match proposal {
        Ok((layout, fields)) => {
            out.push(heading(&format!(
                "FreeBSD proposes struct {} — taking it writes it with its sources",
                layout.tag
            )));
            out.push(item(
                format!(
                    "  {} at {}, every access agrees (decision-20)",
                    layout.at(layout.line),
                    layout.tree
                ),
                Tone::Dim,
            ));
            for f in fields {
                let Some((o, e)) = span(f) else {
                    continue;
                };
                let exact = m
                    .accesses
                    .iter()
                    .any(|a| !a.clear && a.offset == o && a.end() == e);
                let inside = m.accesses.iter().any(|a| a.offset <= o && e <= a.end());
                let mark = if exact {
                    "● an access is this member"
                } else if inside {
                    "▒ within an access, no boundary measured"
                } else {
                    "· no access reached it"
                };
                out.push(at(
                    item(
                        format!(
                            "  +{o:<4} {} {}  {mark}",
                            f["type"].as_str().unwrap_or("?"),
                            f["name"].as_str().unwrap_or("?")
                        ),
                        Tone::Measured,
                    ),
                    Some(o),
                ));
            }
        }
        Err(crate::LayoutRefusal::NoPrototype | crate::LayoutRefusal::NotPinned) => {}
        Err(why) => {
            out.push(heading("FreeBSD proposes nothing"));
            out.push(item(format!("  {why}"), Tone::Dim));
        }
    }
    out
}

// --- the definition, the grid and the fields (doc-5 §7.2) ---------------------------------------------

/// What the definition is measured at, after it: the key, whose argument it is, the extent and its
/// method, and the console run where there is one.
pub fn definition_context(session: &Session, key: &str) -> Vec<String> {
    let measured = session.measured();
    let record = &measured["structures"][key];
    let nid = record["from"]["function_nid"].as_str().unwrap_or("");
    let mut parts = vec![key.to_string()];
    if let Some(arg) = record["from"]["arg"].as_u64() {
        parts.push(format!("arg {arg} of {}", function_name(session, nid)));
    }
    let size = &record["write_extent"];
    parts.push(match size["bytes"].as_u64() {
        Some(b) => format!("{b} B · {}", method_word(size)),
        None => "no extent".into(),
    });
    if let Some(runs) = size["console"].as_str() {
        parts.push(runs.to_string());
    }
    parts
}

/// One byte of one lane of a grid row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Cell {
    pub byte: u64,
    /// The access symbol, `·` a byte of the extent nothing touched, a space beyond it or under
    /// another lane's access.
    pub symbol: char,
    /// The access drawn here, an index of [`Model::accesses`], and the key it was measured at.
    pub access: Option<usize>,
    pub key: Option<usize>,
    /// A field begins at this byte.
    pub boundary: bool,
    /// A clear continues from the byte before.
    pub band: bool,
}

/// Sixteen bytes of the layout: every access in a lane where it fits, clears first, and FreeBSD's
/// members under them where its header agrees.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GridRow {
    pub base: u64,
    pub lanes: Vec<Vec<Cell>>,
    /// FreeBSD's members under the row's bytes, three columns a byte, `┊` where one begins.
    pub freebsd: Option<String>,
}

/// The byte grid of `m`, 16 bytes a row (doc-5 §7.2).
pub fn grid(m: &Model, proposal: &Proposal) -> Vec<GridRow> {
    let starts: BTreeSet<u64> = m
        .fields
        .iter()
        .filter_map(span)
        .map(|(o, _)| o)
        .filter(|o| *o > 0)
        .collect();
    let proposed: Option<Vec<(u64, u64, String)>> = proposal.as_ref().ok().map(|(_, f)| {
        f.iter()
            .filter_map(|f| {
                let (o, e) = span(f)?;
                Some((o, e, f["name"].as_str().unwrap_or("?").to_string()))
            })
            .collect()
    });
    let rows = m.bytes.div_ceil(ROW).max(1);
    let mut out = Vec::new();
    for row in 0..rows {
        let base = row * ROW;
        let end = (base + ROW).min(m.bytes.max(1));
        // Lanes: clears first, so a band is one line; then every other access where it fits.
        let mut lanes: Vec<Vec<usize>> = Vec::new();
        let mut order: Vec<usize> = (0..m.accesses.len())
            .filter(|i| {
                let a = &m.accesses[*i];
                a.offset < end && base < a.end()
            })
            .collect();
        order.sort_by_key(|i| (!m.accesses[*i].clear, m.accesses[*i].offset));
        for i in order {
            let a = &m.accesses[i];
            let free = lanes.iter().position(|lane| {
                lane.iter().all(|j| {
                    let b = &m.accesses[*j];
                    a.end() <= b.offset || b.end() <= a.offset
                })
            });
            match free {
                Some(l) => lanes[l].push(i),
                None => lanes.push(vec![i]),
            }
        }
        if lanes.is_empty() {
            lanes.push(Vec::new());
        }
        let cells = lanes
            .iter()
            .enumerate()
            .map(|(l, lane)| {
                (base..base + ROW)
                    .map(|byte| {
                        let hit = lane.iter().copied().find(|i| {
                            let a = &m.accesses[*i];
                            a.offset <= byte && byte < a.end()
                        });
                        let symbol = match hit {
                            Some(i) => m.accesses[i].symbol(),
                            None if byte >= m.bytes => ' ',
                            None if l == 0
                                && !m
                                    .accesses
                                    .iter()
                                    .any(|a| a.offset <= byte && byte < a.end()) =>
                            {
                                '·'
                            }
                            None => ' ',
                        };
                        Cell {
                            byte,
                            symbol,
                            access: hit,
                            key: hit.map(|i| m.accesses[i].key),
                            boundary: starts.contains(&byte) && byte < m.bytes,
                            // Within a row a clear is one band; each row begins aligned.
                            band: byte > base
                                && hit.is_some_and(|i| {
                                    let a = &m.accesses[i];
                                    a.clear && a.offset < byte
                                }),
                        }
                    })
                    .collect()
            })
            .collect();
        let freebsd = proposed.as_ref().map(|members| {
            let mut cells: Vec<char> = vec![' '; (ROW * 3) as usize];
            for (o, e, name) in members
                .iter()
                .filter(|(o, e, _)| *o < base + ROW && base < *e)
            {
                let from = (*o).max(base);
                let first = ((from - base) * 3) as usize;
                let stop = ((e.min(&(base + ROW)) - base) * 3) as usize;
                let text: Vec<char> = if *o >= base {
                    std::iter::once('┊').chain(name.chars()).collect()
                } else {
                    Vec::new()
                };
                for (at, c) in (first..stop).zip(text) {
                    cells[at] = c;
                }
            }
            cells.into_iter().collect()
        });
        out.push(GridRow {
            base,
            lanes: cells,
            freebsd,
        });
    }
    out
}

/// The grid as text, a line per lane: `+0010 ` then each byte as a separator (`│` a field begins,
/// `▒` a clear goes on) and two characters, its symbol and the key's digit where several are bound;
/// FreeBSD's members on a line of their own under the row, led by `  F   `.
pub fn grid_text(m: &Model, rows: &[GridRow]) -> Vec<String> {
    let multi = m.keys.len() > 1;
    let mut head = String::from("      ");
    for c in 0..ROW {
        head.push_str(&format!(" {c:02x}"));
    }
    let mut out = vec![head];
    for row in rows {
        for (l, lane) in row.lanes.iter().enumerate() {
            let mut line = if l == 0 {
                format!("+{:04x} ", row.base)
            } else {
                "      ".to_string()
            };
            for c in lane {
                line.push(if c.boundary {
                    '│'
                } else if c.band {
                    '▒'
                } else {
                    ' '
                });
                line.push(c.symbol);
                line.push(match (c.symbol, c.key) {
                    ('▒', _) => '▒',
                    (_, Some(k)) if multi => {
                        char::from_digit((k as u32 + 1) % 10, 10).unwrap_or('?')
                    }
                    _ => ' ',
                });
            }
            out.push(line);
        }
        if let Some(f) = &row.freebsd {
            out.push(format!("  F   {f}"));
        }
    }
    out
}

/// What byte `at` is in, and whether a split there is offered, or the first clause of why not.
pub fn cursor(m: &Model, at: u64) -> (String, Result<(), String>) {
    let field = field_at(m, at)
        .map(|i| {
            format!(
                "in {} ({})",
                m.fields[i]["name"].as_str().unwrap_or("?"),
                m.fields[i]["type"].as_str().unwrap_or("?")
            )
        })
        .unwrap_or_else(|| "in no field".into());
    let split = split_check(m, at).map(|_| ()).map_err(|why| {
        why.split(", and ")
            .next()
            .and_then(|w| w.split(", which").next())
            .unwrap_or("")
            .to_string()
    });
    (field, split)
}

/// A part's status: `◐` measured, `●` sourced, `✗` no source backs it.
fn part_status(field: &Value, part: &str, measured: bool) -> char {
    let backed = names::backed_parts("field", field).contains(part);
    match (backed, measured) {
        (true, true) => '◐',
        (true, false) => '●',
        (false, _) => '✗',
    }
}

/// One field beside its measurement (ABI-16): each part's status, and every contradiction `check`
/// finds in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FieldRow {
    pub index: usize,
    pub offset: u64,
    pub name: String,
    pub ty: String,
    /// `◐` measured, `●` sourced, `✗` unsourced.
    pub name_status: char,
    pub type_status: char,
    pub filler: bool,
    pub unsure: bool,
    /// The codes of the contradictions reported at it.
    pub faults: Vec<String>,
    /// What was measured under it.
    pub evidence: String,
    /// Its sources, as serve labels each ([`crate::cite::cite`], ABI-136.9).
    pub cited: Vec<crate::cite::Cited>,
}

/// The fields of `m`, each beside its measurement.
pub fn field_rows(session: &Session, faults: &[Fault], m: &Model) -> Vec<FieldRow> {
    let bound = m.bound.clone().unwrap_or_default();
    m.fields
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let offset = f["offset"].as_u64().unwrap_or(0);
            let name = f["name"].as_str().unwrap_or("").to_string();
            let ty = f["type"].as_str().unwrap_or("").to_string();
            let mechanical =
                name == format!("field{offset}") || name == format!("unmeasured{offset}");
            let here = format!("structures.{bound}.fields[{i}]");
            FieldRow {
                index: i,
                offset,
                name_status: part_status(f, "name", mechanical),
                type_status: part_status(f, "type", names::is_filler(&ty)),
                filler: names::is_filler(&ty),
                unsure: f["unsure"] == true,
                faults: faults
                    .iter()
                    .filter(|x| x.at.starts_with(&here))
                    .map(|x| x.code.to_string())
                    .collect(),
                cited: crate::cite::cited(f, session.freebsd_trees()),
                evidence: session.field_evidence(
                    &m.keys[0],
                    offset,
                    atlas_shared::types::type_size(&ty, &Default::default()),
                ),
                name,
                ty,
            }
        })
        .collect()
}

/// The structure's name's status: `●` sourced, `✗` unsourced.
pub fn structure_status(entry: &Value) -> char {
    if names::backed_parts("structure", entry).contains("structure") {
        '●'
    } else {
        '✗'
    }
}
