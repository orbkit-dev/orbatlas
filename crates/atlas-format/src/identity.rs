// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The same code across images (decision-31, the plan's stage A, layout (e)): the `identity` kind.
//!
//! ```text
//! measured/<platform>/identity/classes.json        every class of the same code, each once
//! measured/<platform>/<library>/identity.json      a library's image: each function's class
//! measured/<platform>/images/<image>/identity.json an image no library reads (decision-28)
//! ```
//!
//! The files record relations between functions, never a fingerprint.
//!
//! - **A class** ([`Class`]) is the functions of the platform's firmware with the same
//!   instructions (one shape), at or above the floor ([`MIN_BYTES`], [`MIN_INSTRUCTIONS`]), where
//!   one of them is an export: its id, its first member (the export that comes first by image and
//!   address) and every other member ([`Member`]: image, address, the NIDs exported there) by its
//!   [`Level`] against the first. Classes are ordered by their first member, and a class's id is
//!   its place in that order. How many distinct NID sets its members are exported under is
//!   `nid_sets`: more than one is an ambiguous match, said so, never chosen between.
//! - **An image's file** lists each function of a class with the class's id, and its level and the
//!   reference positions that keep it from the level above ([`Difference`], here this function's
//!   target, there the first member's) where it is not identical to the first member; and each
//!   function that is one jump with where it jumps (`jump_only`). Differences between two other
//!   members are not written: a reader derives them when it needs them. The functions under the
//!   floor are counted by length ([`SHORT_BUCKETS`]), never listed. Strings are compared by
//!   content in memory; what is written of one is its address.
//!
//! The files are written by the library writer ([`crate::layout::split`]) as a `kernel.json` is,
//! their `methods` table and their `digest` the same way, with their `kind` `identity` and their
//! record under `identity`; an image's file names its `image` where a library's names its
//! `library`, and its `schema` is an image file's ([`crate::image_kernel::FILE_SCHEMA`]); the class
//! file names its `platform`. [`assemble`] reads one back through the same loader into [`SCHEMA`]'s
//! document (`schema`, `library` or `image`, and `identity`, the record whose typed model is
//! [`Identity`]) or [`CLASSES_SCHEMA`]'s (`schema`, `platform`, `identity`: [`ClassList`]). The
//! validator's `check_identity_file`, `check_classes_file` and `check_identity_files` (the files
//! of one platform held to one another) hold them.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{json, Map, Value};

use crate::layout::{self, Family};

/// The kind, and the key its record stands under.
pub const KIND: &str = "identity";

/// The schema of an image's or a library's file read back: `{schema, library | image, identity}`.
pub const SCHEMA: &str = "orbatlas-identity/1";

/// The schema of the class file read back: `{schema, platform, identity}`.
pub const CLASSES_SCHEMA: &str = "orbatlas-identity-classes/1";

/// The directory of a platform's root that holds the class file.
pub const DIR: &str = "identity";

/// The class file's name in [`DIR`], without `.json`.
pub const CLASSES_FILE: &str = "classes";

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

/// The levels as the files write them, best first.
pub const LEVELS: &[&str] = &["identical", "same-references", "same-instructions"];

/// Every level, best first.
pub const ALL_LEVELS: [Level; 3] = [
    Level::Identical,
    Level::SameReferences,
    Level::SameInstructions,
];

impl Level {
    pub fn word(self) -> &'static str {
        match self {
            Level::Identical => LEVELS[0],
            Level::SameReferences => LEVELS[1],
            Level::SameInstructions => LEVELS[2],
        }
    }

    pub fn of(word: &str) -> Option<Level> {
        ALL_LEVELS.into_iter().find(|l| l.word() == word)
    }
}

/// An address or an offset as the files write it: `0x` and lower-case hex.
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

/// One reference position that keeps a function from the level above against its class's first
/// member: the offset of its instruction from the function's start, and what it names here (in
/// this function) and there (in the first member).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Difference {
    pub offset: Address,
    pub here: Target,
    pub there: Target,
}

/// A member of a class: its image (named as decision-28 names an image's directory), its start,
/// and the NIDs exported there, sorted (none written for an unexported one).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    pub image: String,
    pub at: Address,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nids: Vec<String>,
}

impl Member {
    /// Its key of order: image, then address.
    pub fn key(&self) -> (&str, Address) {
        (&self.image, self.at)
    }
}

/// A class of the same code: its id, its first member (an export) and every other member by its
/// level against the first, each level's members by image and address (a level with none is not
/// written), and how many distinct NID sets its members are exported under.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Class {
    pub id: u64,
    pub first: Member,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub identical: Vec<Member>,
    #[serde(
        rename = "same-references",
        default,
        skip_serializing_if = "Vec::is_empty"
    )]
    pub same_references: Vec<Member>,
    #[serde(
        rename = "same-instructions",
        default,
        skip_serializing_if = "Vec::is_empty"
    )]
    pub same_instructions: Vec<Member>,
    pub nid_sets: u64,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl Class {
    /// The members at `level` against the first (the first is not among them).
    pub fn at(&self, level: Level) -> &[Member] {
        match level {
            Level::Identical => &self.identical,
            Level::SameReferences => &self.same_references,
            Level::SameInstructions => &self.same_instructions,
        }
    }

    fn at_mut(&mut self, level: Level) -> &mut Vec<Member> {
        match level {
            Level::Identical => &mut self.identical,
            Level::SameReferences => &mut self.same_references,
            Level::SameInstructions => &mut self.same_instructions,
        }
    }

    /// Every member, the first first, then each level's in order, each with its level against the
    /// first (`None` for the first itself).
    pub fn members(&self) -> impl Iterator<Item = (&Member, Option<Level>)> {
        std::iter::once((&self.first, None)).chain(
            ALL_LEVELS
                .into_iter()
                .flat_map(move |l| self.at(l).iter().map(move |m| (m, Some(l)))),
        )
    }

    /// Put `member` in at `level`.
    pub fn push(&mut self, member: Member, level: Level) {
        self.at_mut(level).push(member);
    }
}

/// How many distinct NID sets `members` are exported under: each one's that is not empty, once.
pub fn nid_sets<'a>(members: impl Iterator<Item = &'a Member>) -> u64 {
    let sets: BTreeSet<BTreeSet<&str>> = members
        .map(|m| m.nids.iter().map(String::as_str).collect::<BTreeSet<_>>())
        .filter(|n| !n.is_empty())
        .collect();
    sets.len() as u64
}

/// What the class file counts: the images read, the classes, and their members (each class's
/// first with them).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClassCounts {
    pub images: u64,
    pub classes: u64,
    pub members: u64,
}

/// The class file's record: the platform and the firmware whose images were read, and every class.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClassList {
    pub platform: String,
    pub firmware: String,
    pub method: String,
    pub assumes: String,
    pub task: String,
    pub counts: ClassCounts,
    pub classes: Vec<Class>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl ClassList {
    /// Every list in the order the file writes it: each class's members by image and address and
    /// their NIDs sorted, the classes by their first member, each id its place, and `nid_sets` and
    /// the counts of classes and members what the lists say.
    pub fn sort(&mut self) {
        for c in &mut self.classes {
            c.first.nids.sort();
            c.first.nids.dedup();
            for level in ALL_LEVELS {
                let list = c.at_mut(level);
                for m in list.iter_mut() {
                    m.nids.sort();
                    m.nids.dedup();
                }
                list.sort_by(|a, b| a.key().cmp(&b.key()));
            }
            c.nid_sets = nid_sets(c.members().map(|(m, _)| m));
        }
        self.classes
            .sort_by(|a, b| a.first.key().cmp(&b.first.key()));
        for (i, c) in self.classes.iter_mut().enumerate() {
            c.id = i as u64;
        }
        self.counts.classes = self.classes.len() as u64;
        self.counts.members = self
            .classes
            .iter()
            .map(|c| c.members().count() as u64)
            .sum();
    }

    /// The record as a file holds it.
    pub fn to_value(&self) -> Result<Value, String> {
        serde_json::to_value(self).map_err(|e| e.to_string())
    }

    /// The record of `value`, the class file's `identity` read back.
    pub fn of(value: &Value) -> Result<ClassList, String> {
        ClassList::deserialize(value).map_err(|e| format!("{KIND} classes: {e}"))
    }
}

/// A listed function: its extent, its count of instructions, the NIDs its image exports at its
/// start, where it jumps when it is one jump, and its class: the class's id, and its level and its
/// differences against the class's first member where it is not identical to it (none written for
/// the first member itself, nor for one identical to it).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Function {
    pub start: Address,
    pub end: Address,
    pub instructions: u64,
    pub exported: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jump_only: Option<Target>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<u64>,
    /// Below [`Level::Identical`] only; `None` where it is identical to the first member.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<Level>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub differs: Vec<Difference>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl Function {
    /// Its level against its class's first member, identical where none is written; `None` where
    /// it is in no class.
    pub fn level(&self) -> Option<Level> {
        self.class.map(|_| self.level.unwrap_or(Level::Identical))
    }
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

/// An image's file's record (decision-8: a read model that loses nothing).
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

impl Identity {
    /// Every list in the order the file writes it: functions by start; a function's exported NIDs
    /// sorted and its differences by offset; and `counts.listed` what the list says.
    pub fn sort(&mut self) {
        self.functions.sort_by_key(|f| f.start);
        for f in &mut self.functions {
            f.exported.sort();
            f.exported.dedup();
            f.differs.sort_by_key(|d| d.offset);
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

/// Whose file it is: a library's, an image's no library reads (by its directory's name), or the
/// platform's class file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner<'a> {
    Library(&'a str),
    Image(&'a str),
    Platform(&'a str),
}

impl Owner<'_> {
    /// The key of the file's envelope that names it.
    fn key(&self) -> &'static str {
        match self {
            Owner::Library(_) => "library",
            Owner::Image(_) => "image",
            Owner::Platform(_) => "platform",
        }
    }

    fn name(&self) -> &str {
        match self {
            Owner::Library(n) | Owner::Image(n) | Owner::Platform(n) => n,
        }
    }

    /// The `schema` its file names.
    fn file_schema(&self) -> &'static str {
        match self {
            Owner::Image(_) => crate::image_kernel::FILE_SCHEMA,
            Owner::Library(_) | Owner::Platform(_) => Family::Library.file_schema(),
        }
    }
}

/// The file of `library` in `root`, a platform's (or a firmware's) root.
pub fn library_file(root: &Path, library: &str) -> PathBuf {
    layout::file(&layout::library_dir(root, library), KIND)
}

/// The file of the image `image` in `root`.
pub fn image_file(root: &Path, image: &str) -> PathBuf {
    layout::file(&crate::image_kernel::dir(root, image), KIND)
}

/// The class file of `root`, a platform's root: `identity/classes.json`.
pub fn classes_file(root: &Path) -> PathBuf {
    layout::file(&root.join(DIR), CLASSES_FILE)
}

/// Whether `rel`, a path below measured/ with `/`, is a platform's class file
/// (`<platform>/identity/classes.json`): a file of no library.
pub fn is_classes_path(rel: &str) -> bool {
    let file = format!("{CLASSES_FILE}.json");
    matches!(rel.split('/').collect::<Vec<_>>().as_slice(), [p, d, f]
        if atlas_shared::platforms::is_platform(p) && *d == DIR && *f == file)
}

/// Every identity file of `root`, a platform's root, by its path below it with `/`: the class
/// file, each library's and each image's that is there, sorted.
pub fn every(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    if classes_file(root).is_file() {
        out.push(format!("{DIR}/{CLASSES_FILE}.json"));
    }
    for library in layout::libraries(root) {
        if library_file(root, &library).is_file() {
            out.push(format!("{library}/{KIND}.json"));
        }
    }
    let images = root.join(crate::image_kernel::DIR);
    for entry in std::fs::read_dir(&images).into_iter().flatten().flatten() {
        if entry.path().join(format!("{KIND}.json")).is_file() {
            out.push(format!(
                "{}/{}/{KIND}.json",
                crate::image_kernel::DIR,
                entry.file_name().to_string_lossy()
            ));
        }
    }
    out.sort();
    out
}

/// The text of `owner`'s file, its `record` written at `digest` (the `identity` kind's): the
/// library writer's file of a kind, its `kind` [`KIND`] and its record under [`KIND`]; an image's
/// names its `image` in place of `library` and its `schema` is an image file's; the class file
/// names its `platform`.
pub fn render(owner: Owner, record: &Value, digest: &str) -> Result<String, String> {
    // The library writer's file of the `kernel` kind, its record ours: one writer of a kind's
    // envelope and methods table.
    let doc = json!({
        "schema": Family::Library.schema(),
        "library": owner.name(),
        "kernel": record,
    });
    let mut files = layout::split(&doc, Family::Library, &|_| digest.to_string())?;
    let mut file = files.remove("kernel").ok_or("no kernel file")?;
    let o = file.as_object_mut().ok_or("a file is an object")?;
    let content = o.remove("kernel").ok_or("no record")?;
    o.insert(KIND.into(), content);
    o.insert("kind".into(), json!(KIND));
    o.remove("library");
    o.insert(owner.key().into(), json!(owner.name()));
    o.insert("schema".into(), json!(owner.file_schema()));
    Ok(crate::render::render(&file))
}

/// `file`, an identity file parsed, read back through the library loader ([`layout::assemble`]):
/// `{schema: SCHEMA, library | image, identity}`, or the class file's
/// `{schema: CLASSES_SCHEMA, platform, identity}`, every method id its text. Refused where its
/// envelope is no library's, image's or platform's file of the kind, or the loader refuses it.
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
    let library = Family::Library.file_schema();
    let image = crate::image_kernel::FILE_SCHEMA;
    let (owner_key, name, read_as) =
        match (schema, o.get("library"), o.get("image"), o.get("platform")) {
            (s, Some(Value::String(l)), None, None) if s == library => {
                ("library", l.clone(), SCHEMA)
            }
            (s, None, Some(Value::String(i)), None) if s == image => ("image", i.clone(), SCHEMA),
            (s, None, None, Some(Value::String(p))) if s == library => {
                ("platform", p.clone(), CLASSES_SCHEMA)
            }
            _ => {
                return Err(format!(
                    "{path}: neither a library's file ({library}, a library), an image's \
                     ({image}, an image) nor a platform's class file ({library}, a platform)"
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
    as_kernel.remove("platform");
    as_kernel.remove(KIND);
    as_kernel.insert("library".into(), json!(name));
    as_kernel.insert("schema".into(), json!(library));
    as_kernel.insert("kind".into(), json!("kernel"));
    if let Some(record) = o.get(KIND) {
        as_kernel.insert("kernel".into(), record.clone());
    }
    let mut files: BTreeMap<String, Value> = BTreeMap::new();
    for kind in Family::Library.kinds() {
        files.insert(
            kind.to_string(),
            json!({
                "schema": library,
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
        "schema": read_as,
        owner_key: name,
        KIND: doc.get("kernel").cloned().ok_or_else(|| format!("{path}: no identity record"))?,
    }))
}

/// The identity file at `path` read back ([`assemble`]).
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
