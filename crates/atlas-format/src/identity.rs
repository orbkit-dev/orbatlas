// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The same code across images (decision-31, the plan's stage A): the `identity` kind, one file per
//! library (`measured/<platform>/<library>/identity.json`) and one per image no library reads
//! (`measured/<platform>/images/<image>/identity.json`, decision-28's family).
//!
//! A file records relations between functions, never a fingerprint: for each function of the
//! image at or above the floor ([`MIN_BYTES`], [`MIN_INSTRUCTIONS`]), the other functions of the
//! platform's firmware with the same body ([`Same`]) at a [`Level`], with the reference positions
//! that keep each from the level above ([`Difference`]); and for a function that is one jump, where
//! it jumps (`jump_only`). The functions under the floor are counted by length ([`SHORT_BUCKETS`]),
//! never listed. Strings are compared by content in memory; what is written of one is its address.
//!
//! The file is written by the library writer ([`crate::layout::split`]) as a `kernel.json` is, its
//! `methods` table and its `digest` the same way, with its `kind` `identity` and its record under
//! `identity`; an image's file names its `image` where a library's names its `library`, and its
//! `schema` is an image file's ([`crate::image_kernel::FILE_SCHEMA`]). [`assemble`] reads it back
//! through the same loader into [`SCHEMA`]'s document: `schema`, `library` or `image`, and
//! `identity`, the record whose typed model is [`Identity`]. The validator's `check_identity_file`
//! holds it.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{json, Map, Value};

use crate::layout::{self, Family};

/// The kind, and the key its record stands under.
pub const KIND: &str = "identity";

/// The schema of a file read back: `{schema, library | image, identity}`.
pub const SCHEMA: &str = "orbatlas-identity/1";

/// The fewest bytes of a function that is listed (decision-31 Q2).
pub const MIN_BYTES: u64 = 16;

/// The fewest instructions of a function that is listed (decision-31 Q2).
pub const MIN_INSTRUCTIONS: u64 = 4;

/// The buckets the functions under the floor are counted in, by length in bytes (the plan's 2.2):
/// each `<low>-<high>` inclusive, the last open.
pub const SHORT_BUCKETS: &[&str] = &[
    "0-7", "8-15", "16-31", "32-63", "64-127", "128-255", "256-1023", "1024-",
];

/// The bucket of [`SHORT_BUCKETS`] a function of `bytes` is counted in.
pub fn bucket(bytes: u64) -> &'static str {
    let index = match bytes {
        0..=7 => 0,
        8..=15 => 1,
        16..=31 => 2,
        32..=63 => 3,
        64..=127 => 4,
        128..=255 => 5,
        256..=1023 => 6,
        _ => 7,
    };
    SHORT_BUCKETS[index]
}

/// Whether a function of `bytes` and `instructions` is at or above the floor.
pub fn at_floor(bytes: u64, instructions: u64) -> bool {
    bytes >= MIN_BYTES && instructions >= MIN_INSTRUCTIONS
}

/// How alike two functions with the same instructions are (the plan's 3.1), best first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Level {
    /// Every reference names the same thing: the same address in one image; across images the
    /// same import, the same export, a function itself identical, a string of the same content.
    Identical,
    /// Every reference that names an import or an export names the same one; the rest (an
    /// unexported function, data) is not shown the same.
    SameReferences,
    /// The same instructions; some reference to an import or an export names another.
    SameInstructions,
}

/// The levels as the file writes them, best first.
pub const LEVELS: &[&str] = &["identical", "same-references", "same-instructions"];

impl Level {
    pub fn word(self) -> &'static str {
        match self {
            Level::Identical => LEVELS[0],
            Level::SameReferences => LEVELS[1],
            Level::SameInstructions => LEVELS[2],
        }
    }

    pub fn of(word: &str) -> Option<Level> {
        [
            Level::Identical,
            Level::SameReferences,
            Level::SameInstructions,
        ]
        .into_iter()
        .find(|l| l.word() == word)
    }
}

/// An address or an offset as the file writes it: `0x` and lower-case hex.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Address(pub u64);

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:#x}", self.0)
    }
}

impl Serialize for Address {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for Address {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        s.strip_prefix("0x")
            .filter(|h| !h.is_empty() && h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
            .and_then(|h| u64::from_str_radix(h, 16).ok())
            .map(Address)
            .ok_or_else(|| serde::de::Error::custom(format!("{s:?} is not 0x<lower-case hex>")))
    }
}

/// What an outside reference of a body names, as far as its image says (the plan's 3.2).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Target {
    /// An import, by NID and library, through its PLT entry or its GOT slot.
    Import {
        nid: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        library: Option<String>,
    },
    /// An export of the same image: every NID exported at the address, sorted.
    Export { nids: Vec<String>, address: Address },
    /// An `.eh_frame` function start nothing exports.
    Function(Address),
    /// A NUL-terminated string of a read-only segment: its address; its content is never written.
    String(Address),
    /// Any other address: a global, a table, a constant pool.
    Data(Address),
}

/// The kinds of a [`Target`], each the one key of its object.
pub const TARGETS: &[&str] = &["import", "export", "function", "string", "data"];

impl Target {
    /// Whether it names an import or an export: what `same-references` holds equal.
    pub fn is_named(&self) -> bool {
        matches!(self, Target::Import { .. } | Target::Export { .. })
    }

    /// Whether `self` and `other` name the same import, or exports of the same NIDs: then they are
    /// no difference.
    pub fn names_the_same(&self, other: &Target) -> bool {
        match (self, other) {
            (Target::Import { .. }, Target::Import { .. }) => self == other,
            (Target::Export { nids: a, .. }, Target::Export { nids: b, .. }) => a == b,
            _ => false,
        }
    }
}

/// A NID exported at a member's address, with its library.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Export {
    pub nid: String,
    pub library: String,
}

/// One reference position that keeps a member from the level above: the offset of its instruction
/// from the function's start, and what it names here and there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Difference {
    pub offset: Address,
    pub here: Target,
    pub there: Target,
}

/// A function of the platform's firmware with the same body: its image (named as decision-28
/// names an image's directory), its start, the NIDs exported there (empty for an unexported one),
/// its level and what keeps it from the level above (empty at [`Level::Identical`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Same {
    pub image: String,
    pub at: Address,
    pub nids: Vec<Export>,
    pub level: Level,
    pub differs: Vec<Difference>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// A listed function: its extent, its count of instructions, the NIDs its image exports at its
/// start, where it jumps when it is one jump, and the functions with its body.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Function {
    pub start: Address,
    pub end: Address,
    pub instructions: u64,
    pub exported: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jump_only: Option<Target>,
    pub same: Vec<Same>,
    /// How many distinct NID sets `same` names ([`classes`]); more than one is an ambiguous match,
    /// said so, never chosen between. Written where `same` is not empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub classes: Option<u64>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// What of the image's functions was read, and how many are listed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Counts {
    /// Every `.eh_frame` extent of the image, the PLT left out.
    pub functions: u64,
    /// Those decoded whole.
    pub read: u64,
    /// Those that hit an invalid instruction (data in the extent).
    pub invalid: u64,
    /// Those read and under the floor.
    pub short: u64,
    /// `short` by length, every bucket of [`SHORT_BUCKETS`].
    pub short_by_length: BTreeMap<String, u64>,
    /// The function exports `.eh_frame` gives no extent.
    pub no_extent_exports: u64,
    /// The functions listed.
    pub listed: u64,
}

/// A file's record (decision-8: a read model that loses nothing).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Identity {
    pub image: String,
    pub sha256: String,
    pub method: String,
    pub assumes: String,
    pub task: String,
    pub counts: Counts,
    pub functions: Vec<Function>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// How many distinct NID sets `same` names: each member's that is not empty, once, by its NIDs
/// alone (one name exported by two libraries is one name).
pub fn classes(same: &[Same]) -> u64 {
    let sets: BTreeSet<BTreeSet<&str>> = same
        .iter()
        .map(|s| {
            s.nids
                .iter()
                .map(|n| n.nid.as_str())
                .collect::<BTreeSet<_>>()
        })
        .filter(|n| !n.is_empty())
        .collect();
    sets.len() as u64
}

impl Identity {
    /// Every list in the order the file writes it: functions by start; a function's exported NIDs
    /// sorted, its `same` by level, then image, then address, each member's NIDs sorted and its
    /// differences by offset; and `classes` and `counts.listed` what the lists say.
    pub fn sort(&mut self) {
        self.functions.sort_by_key(|f| f.start);
        for f in &mut self.functions {
            f.exported.sort();
            f.exported.dedup();
            for s in &mut f.same {
                s.nids.sort();
                s.nids.dedup();
                s.differs.sort_by_key(|d| d.offset);
            }
            f.same
                .sort_by(|a, b| (a.level, &a.image, a.at).cmp(&(b.level, &b.image, b.at)));
            f.classes = (!f.same.is_empty()).then(|| classes(&f.same));
        }
        self.counts.listed = self.functions.len() as u64;
    }

    /// The record as a file holds it.
    pub fn to_value(&self) -> Result<Value, String> {
        serde_json::to_value(self).map_err(|e| e.to_string())
    }

    /// The record of `value`, a file's `identity` read back.
    pub fn of(value: &Value) -> Result<Identity, String> {
        Identity::deserialize(value).map_err(|e| format!("{KIND}: {e}"))
    }
}

/// Whose file it is: a library's, or an image's no library reads (by its directory's name).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner<'a> {
    Library(&'a str),
    Image(&'a str),
}

/// The file of `library` in `root`, a platform's (or a firmware's) root.
pub fn library_file(root: &Path, library: &str) -> PathBuf {
    layout::file(&layout::library_dir(root, library), KIND)
}

/// The file of the image `image` in `root`.
pub fn image_file(root: &Path, image: &str) -> PathBuf {
    layout::file(&crate::image_kernel::dir(root, image), KIND)
}

/// The text of `owner`'s `identity.json`, its `record` written at `digest` (the `identity` kind's):
/// the library writer's file of a kind, its `kind` [`KIND`] and its record under [`KIND`]; an
/// image's names its `image` in place of `library` and its `schema` is an image file's.
pub fn render(owner: Owner, record: &Value, digest: &str) -> Result<String, String> {
    let name = match owner {
        Owner::Library(n) | Owner::Image(n) => n,
    };
    // The library writer's file of the `kernel` kind, its record ours: one writer of a kind's
    // envelope and methods table.
    let doc = json!({
        "schema": Family::Library.schema(),
        "library": name,
        "kernel": record,
    });
    let mut files = layout::split(&doc, Family::Library, &|_| digest.to_string())?;
    let mut file = files.remove("kernel").ok_or("no kernel file")?;
    let o = file.as_object_mut().ok_or("a file is an object")?;
    let content = o.remove("kernel").ok_or("no record")?;
    o.insert(KIND.into(), content);
    o.insert("kind".into(), json!(KIND));
    if let Owner::Image(image) = owner {
        o.remove("library");
        o.insert("image".into(), json!(image));
        o.insert("schema".into(), json!(crate::image_kernel::FILE_SCHEMA));
    }
    Ok(crate::render::render(&file))
}

/// `file`, an `identity.json` parsed, read back through the library loader
/// ([`layout::assemble`]): `{schema: SCHEMA, library | image, identity}`, every method id its text.
/// Refused where its envelope is neither a library's nor an image's file of the kind, or the loader
/// refuses it.
pub fn assemble(file: &Value) -> Result<Value, String> {
    let o = file.as_object().ok_or("an identity file is an object")?;
    let path = format!("{KIND}.json");
    if o.get("kind").and_then(Value::as_str) != Some(KIND) {
        return Err(format!(
            "{path}: kind {}, not {KIND}",
            o.get("kind").unwrap_or(&Value::Null)
        ));
    }
    let schema = o.get("schema").and_then(Value::as_str).unwrap_or_default();
    let (owner_key, name) = match (schema, o.get("library"), o.get("image")) {
        (s, Some(Value::String(l)), None) if s == Family::Library.file_schema() => {
            ("library", l.clone())
        }
        (s, None, Some(Value::String(i))) if s == crate::image_kernel::FILE_SCHEMA => {
            ("image", i.clone())
        }
        _ => {
            return Err(format!(
                "{path}: neither a library's file ({}, a library) nor an image's ({}, an image)",
                Family::Library.file_schema(),
                crate::image_kernel::FILE_SCHEMA
            ))
        }
    };
    if o.contains_key("kernel") {
        return Err(format!("{path} holds kernel, which no reader of it reads"));
    }
    let digest = o
        .get("digest")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    // As a library's files: this one as its kernel.json, every other kind empty.
    let mut as_kernel = o.clone();
    as_kernel.remove("image");
    as_kernel.remove(KIND);
    as_kernel.insert("library".into(), json!(name));
    as_kernel.insert("schema".into(), json!(Family::Library.file_schema()));
    as_kernel.insert("kind".into(), json!("kernel"));
    if let Some(record) = o.get(KIND) {
        as_kernel.insert("kernel".into(), record.clone());
    }
    let mut files: BTreeMap<String, Value> = BTreeMap::new();
    for kind in Family::Library.kinds() {
        files.insert(
            kind.to_string(),
            json!({
                "schema": Family::Library.file_schema(),
                "kind": kind,
                "library": name,
                "digest": digest,
                "methods": {},
            }),
        );
    }
    files.insert("kernel".to_string(), Value::Object(as_kernel));
    let doc = layout::assemble(&files, Family::Library)
        .map_err(|e| format!("{path}: {}", e.replace("kernel.json", &path)))?;
    let kept: BTreeSet<&str> = ["schema", "library", "kernel"].into_iter().collect();
    if let Some(extra) = doc
        .as_object()
        .and_then(|d| d.keys().find(|k| !kept.contains(k.as_str())))
    {
        return Err(format!("{path} holds {extra}, which no reader of it reads"));
    }
    Ok(json!({
        "schema": SCHEMA,
        owner_key: name,
        KIND: doc.get("kernel").cloned().ok_or_else(|| format!("{path}: no identity record"))?,
    }))
}

/// The `identity.json` at `path` read back ([`assemble`]).
pub fn read(path: &Path) -> Result<Value, String> {
    std::fs::read_to_string(path)
        .map_err(|e| e.to_string())
        .and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string()))
        .and_then(|v| assemble(&v))
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// Whether `file`, a file of measured/ parsed, is of the identity kind.
pub fn is_identity_file(file: &Value) -> bool {
    file.get("kind").and_then(Value::as_str) == Some(KIND)
}
