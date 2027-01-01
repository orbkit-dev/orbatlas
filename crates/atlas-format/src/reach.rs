// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What the code reaches through each argument (atl-107.87): the `reach` kind.
//!
//! ```text
//! measured/<platform>/<library>/reach.json    a library's exports, each argument's accesses
//! ```
//!
//! The run of an export records the accesses one path makes. This kind records what a reading of
//! the code finds on every path, in the function and in the functions it hands the pointer to: at
//! which offset from the argument, how wide, at which instruction and through which calls. It says
//! nothing of a value but one: that every byte a store writes is the same ([`Access::fill`]).
//!
//! - An access with no [`steps`](Access::steps) is at exactly its offset.
//! - One with steps is at its offset and a multiple of one of them: an element of an array, whose
//!   index the reading does not know.
//! - [`Argument::lost`] says what of the pointer was not followed ([`LOST`]), and
//!   [`Argument::handed`] each import it is handed to. Without either every use of it was followed
//!   ([`Argument::is_whole`]).
//! - [`Argument::copies`] lists what is copied of it, or to it, as one object ([`Copied`]).
//! - [`Argument::lengths`] lists the constant numbers handed on together with it ([`Length`]).
//! - [`Argument::own_copy`] lists what the library reads of its own copy of it ([`OwnCopy`]).
//! - An argument no access was found through, nor a read of a copy of it, is not listed. Nothing is
//!   said of it: it may be unused, handed on or lost, or its function not read.
//!
//! The file is written by the library writer ([`crate::layout::split`]) as a `kernel.json` is, its
//! `methods` table and its `digest` the same way, with its `kind` `reach` and its record under
//! `reach`; [`assemble`] reads it back through the same loader into
//! `{schema: SCHEMA, library, reach}`, whose record's typed model is [`Reach`]. It is not one of
//! `layout::LIBRARY_KINDS`: a library's directory reads the same with or without it. The
//! validator's `check_reach_file` holds it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::layout::{self, Family};

/// The kind, and the key its record stands under.
pub const KIND: &str = "reach";

/// The schema of a library's file read back: `{schema, library, reach}`.
pub const SCHEMA: &str = "orbatlas-reach/1";

/// The integer arguments a call passes in registers: an argument is below it.
pub const ARGUMENTS: u8 = 6;

/// The most steps an access lists; more are written as their greatest common divisor.
pub const MAX_STEPS: usize = 4;

/// Why part of what is done with a pointer was not read, sorted.
pub const LOST: &[&str] = &[
    // Given to a call whose target the code does not name.
    "indirect-call",
    // Alive in a function with a jump whose targets the code does not name (a jump table).
    "indirect-jump",
    // Taken by an instruction the reading has no rule for, or alive where string instructions are
    // made to run downwards.
    "instruction",
    // Given to a function that is on the way to its own call.
    "recursion",
    // Given to a string instruction whose count is not a constant, or to one whose width is not.
    "repeat",
    // Where a call that is given it, or a function called, finds it on the stack; or in a stack slot
    // whose place is no longer known.
    "stack",
    // Written to memory the reading does not follow, or put in a vector.
    "stored",
    // Given to a system call.
    "system-call",
    // An access, or a call, through the pointer and an amount nothing bounds.
    "unknown-index",
    // The same through a value made from the pointer in a way not followed.
    "unknown-pointer",
    // Alive at a jump to code outside every function's extent, or that does not decode, or to a
    // part of the function that is one of its own.
    "unread-code",
];

/// An address as the files write it: `0x` and lower-case hex.
mod hex {
    use serde::{de::Error, Deserialize, Deserializer, Serialize, Serializer};

    pub fn text(address: u64) -> String {
        format!("{address:#x}")
    }

    pub fn number(s: &str) -> Result<u64, String> {
        s.strip_prefix("0x")
            .and_then(|h| u64::from_str_radix(h, 16).ok())
            .filter(|n| text(*n) == s)
            .ok_or_else(|| format!("{s:?} is not 0x<lower-case hex>"))
    }

    pub fn serialize<S: Serializer>(v: &u64, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&text(*v))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
        number(&String::deserialize(d)?).map_err(D::Error::custom)
    }

    pub mod maybe {
        use super::*;

        pub fn serialize<S: Serializer>(v: &Option<u64>, s: S) -> Result<S::Ok, S::Error> {
            v.map(text).serialize(s)
        }

        pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u64>, D::Error> {
            let text = Option::<String>::deserialize(d)?;
            let number = |s: String| number(&s).map_err(D::Error::custom);
            text.map(number).transpose()
        }
    }

    pub mod list {
        use super::*;

        pub fn serialize<S: Serializer>(v: &[u64], s: S) -> Result<S::Ok, S::Error> {
            s.collect_seq(v.iter().map(|a| text(*a)))
        }

        pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u64>, D::Error> {
            Vec::<String>::deserialize(d)?
                .iter()
                .map(|s| number(s).map_err(D::Error::custom))
                .collect()
        }
    }
}

/// What an access does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Read,
    Write,
}

/// One access through the argument.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Access {
    /// From the pointer the caller passes; below it for a negative offset.
    pub offset: i64,
    pub width: u64,
    pub access: Direction,
    /// The instruction.
    #[serde(with = "hex")]
    pub at: u64,
    /// The start of the function that holds it.
    #[serde(with = "hex")]
    pub function: u64,
    /// A write of more than one byte whose every byte is this value, on every way to it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<u8>,
    /// The access is at `offset` and any multiple of one of these. None: at `offset` exactly.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<u64>,
    /// The calls from the export to `function`, in order: none where the export itself holds it.
    #[serde(with = "hex::list", default, skip_serializing_if = "Vec::is_empty")]
    pub through: Vec<u64>,
}

/// The pointer, or an address counted from it, in a parameter register at a call of an import. A
/// note, never evidence of a field: whether the import has that parameter the code does not say, nor
/// what it does with it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Handed {
    pub offset: i64,
    /// The import's NID.
    pub nid: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library: Option<String>,
    /// Which parameter register holds it, counted from 0.
    pub parameter: u8,
    #[serde(with = "hex")]
    pub at: u64,
    #[serde(with = "hex")]
    pub function: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<u64>,
    #[serde(with = "hex::list", default, skip_serializing_if = "Vec::is_empty")]
    pub through: Vec<u64>,
}

/// How a [`Copied`] is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum By {
    /// Loads whose values are stored as they are, in one straight run of code.
    Moves,
    /// A string instruction repeated a constant number of times.
    String,
    /// A call of an import that copies memory, for a constant number of bytes. The pointer is
    /// [`Argument::handed`] there, and no access is known of it.
    Import,
}

/// The names of the imports a [`By::Import`] is a call of: `(to, from, bytes)` all three.
pub const COPIES: &[&str] = &["memcpy", "memmove"];

/// Bytes of the argument copied as those of one object, from or to one other place, without a gap.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Copied {
    /// Where it starts, from the pointer the caller passes.
    pub offset: i64,
    pub bytes: u64,
    /// `read`: the argument is copied. `write`: it is what is copied to.
    pub access: Direction,
    pub by: By,
    /// Of [`By::Moves`] the instruction of each piece that is the argument's access, by its offset;
    /// else the one instruction.
    #[serde(with = "hex::list")]
    pub at: Vec<u64>,
    #[serde(with = "hex")]
    pub function: u64,
    /// The copy starts at `offset` and any multiple of one of these, as its accesses do: of an
    /// element of an array, by [`By::Moves`] alone. None: at `offset` exactly.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<u64>,
    #[serde(with = "hex::list", default, skip_serializing_if = "Vec::is_empty")]
    pub through: Vec<u64>,
}

/// A constant number the code hands on together with the pointer: the two are the halves
/// `{pointer, number}` of a pair on the stack whose address a call is given (atl-107.95). ⚠ What
/// the number means the code does not say: it may be the length of what the pointer points at, or
/// a count, a command or a flag. It gives no size until somebody's reading, cited, says it is one.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Length {
    /// Where the pointer handed on points, from the one the caller passes.
    pub offset: i64,
    /// The number.
    pub bytes: u64,
    /// The register of the call that has the pair's address, counted from 0.
    pub parameter: u8,
    /// The instructions that set the number, by address: the one that has it or reads it, and the
    /// one that stores it in the pair where that is another.
    #[serde(with = "hex::list")]
    pub set: Vec<u64>,
    /// Where in the image's constant data it is read, where it is no immediate.
    #[serde(with = "hex::maybe", default, skip_serializing_if = "Option::is_none")]
    pub data: Option<u64>,
    /// The call.
    #[serde(with = "hex")]
    pub at: u64,
    /// The start of the function that holds the call.
    #[serde(with = "hex")]
    pub function: u64,
    #[serde(with = "hex::list", default, skip_serializing_if = "Vec::is_empty")]
    pub through: Vec<u64>,
}

/// A read of the library's own copy of the argument's bytes, no wider than a field: on every way to
/// it the address is this place of the argument or of a copy of it, and nothing wrote the bytes since
/// they were copied (atl-107.99). It is no access through the pointer.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnCopy {
    /// Where the bytes are in the argument, from the pointer the caller passes.
    pub offset: i64,
    pub width: u64,
    /// The read.
    #[serde(with = "hex")]
    pub at: u64,
    /// The start of the function that holds the read.
    #[serde(with = "hex")]
    pub function: u64,
    /// The instructions that made the copy, by address: each load, each store, and each call or
    /// string instruction that copies.
    #[serde(with = "hex::list")]
    pub copied: Vec<u64>,
    #[serde(with = "hex::list", default, skip_serializing_if = "Vec::is_empty")]
    pub through: Vec<u64>,
}

/// The widest read of a copy that is one of a field.
pub const FIELD: u64 = 8;

/// One argument of an export an access was found through, or a read of the library's own copy of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Argument {
    /// Counted from 0.
    pub arg: u8,
    /// Of [`LOST`], sorted: what of the pointer was not followed.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub lost: BTreeSet<String>,
    pub accesses: Vec<Access>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub handed: Vec<Handed>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub copies: Vec<Copied>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lengths: Vec<Length>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub own_copy: Vec<OwnCopy>,
}

impl Argument {
    /// Whether every use of the pointer was followed: nothing of it lost, and none of it handed to
    /// an import. How far they reach is known only where no access has [`Access::steps`].
    pub fn is_whole(&self) -> bool {
        self.lost.is_empty() && self.handed.is_empty()
    }
}

/// An export and each argument an access was found through.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Function {
    #[serde(with = "hex")]
    pub address: u64,
    /// The NIDs the library exports there, sorted.
    pub nids: Vec<String>,
    pub arguments: Vec<Argument>,
}

/// What of the library's exports was read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Counts {
    /// The addresses the library exports a function at.
    pub exports: u64,
    /// Those `.eh_frame` gives an extent, each read.
    pub read: u64,
    /// Those it gives none, not read.
    pub no_extent: u64,
}

/// A library's record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reach {
    /// The image read, by its file name: the one the library is measured from.
    pub image: String,
    pub sha256: String,
    pub method: String,
    pub assumes: String,
    pub task: String,
    pub counts: Counts,
    /// By library and NID, the most registers an import takes: the measured ceiling of each one a
    /// call was held to, and 0 for `__stack_chk_fail`, by the platform's ABI. A register past it is
    /// handed to nobody. An import with none may take all.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub ceilings: BTreeMap<String, BTreeMap<String, u8>>,
    /// By address, those with an argument to list.
    pub functions: Vec<Function>,
}

impl Reach {
    /// The record of `value`, a file's `reach` read back.
    pub fn of(value: &Value) -> Result<Reach, String> {
        Reach::deserialize(value).map_err(|e| format!("{KIND}: {e}"))
    }
}

/// The file of `library` in `root`, a platform's root.
pub fn library_file(root: &Path, library: &str) -> PathBuf {
    layout::file(&layout::library_dir(root, library), KIND)
}

/// The library's file's path below a platform's root.
pub fn library_rel(library: &str) -> String {
    format!("{library}/{KIND}.json")
}

/// Every reach file of `root`, a platform's root, by its path below it with `/`, sorted.
pub fn every(root: &Path) -> Vec<String> {
    let mut out: Vec<String> = layout::libraries(root)
        .iter()
        .filter(|l| library_file(root, l).is_file())
        .map(|l| library_rel(l))
        .collect();
    out.sort();
    out
}

/// The text of `library`'s file, its record written at `digest` (the kind's): the library writer's
/// file of a kind, its `kind` [`KIND`] and its record under [`KIND`].
pub fn render(library: &str, record: &Reach, digest: &str) -> Result<String, String> {
    // The library writer's file of the `kernel` kind, its record ours: one writer of a kind's
    // envelope and methods table.
    let doc = json!({
        "schema": Family::Library.schema(),
        "library": library,
        "kernel": record,
    });
    let mut files = layout::split(&doc, Family::Library, &|_| digest.to_string())?;
    let mut file = files.remove("kernel").ok_or("no kernel file")?;
    let o = file.as_object_mut().ok_or("a file is an object")?;
    let content = o.remove("kernel").ok_or("no record")?;
    o.insert(KIND.into(), content);
    o.insert("kind".into(), json!(KIND));
    Ok(crate::render::render(&file))
}

/// `file`, a reach file parsed, read back through the library loader ([`layout::assemble`]):
/// `{schema: SCHEMA, library, reach}`, every method id its text. Refused where its envelope is no
/// library's file of the kind, or the loader refuses it.
pub fn assemble(file: &Value) -> Result<Value, String> {
    let path = format!("{KIND}.json");
    let o = file.as_object().ok_or("a reach file is an object")?;
    if !is_reach_file(file) {
        return Err(format!(
            "{path}: kind {}, not {KIND}",
            o.get("kind").unwrap_or(&Value::Null)
        ));
    }
    let schema = Family::Library.file_schema();
    let library = match (o.get("schema").and_then(Value::as_str), o.get("library")) {
        (Some(s), Some(Value::String(l))) if s == schema => l.clone(),
        _ => return Err(format!("{path}: no library's file ({schema}, a library)")),
    };
    if o.contains_key("kernel") {
        return Err(format!("{path} holds kernel, which no reader of it reads"));
    }
    let digest = o.get("digest").and_then(Value::as_str).unwrap_or_default();
    // As a library's files: this one as its kernel.json, every other kind empty.
    let mut files: BTreeMap<String, Value> = Family::Library
        .kinds()
        .iter()
        .map(|kind| {
            let empty = json!({
                "schema": schema,
                "kind": kind,
                "library": library,
                "digest": digest,
                "methods": {},
            });
            (kind.to_string(), empty)
        })
        .collect();
    let mut as_kernel = o.clone();
    as_kernel.insert("kind".into(), json!("kernel"));
    if let Some(record) = as_kernel.remove(KIND) {
        as_kernel.insert("kernel".into(), record);
    }
    files.insert("kernel".into(), Value::Object(as_kernel));
    let mut doc = layout::assemble(&files, Family::Library)
        .map_err(|e| format!("{path}: {}", e.replace("kernel.json", &path)))?;
    let doc = doc.as_object_mut().ok_or("a document is an object")?;
    let record = doc
        .remove("kernel")
        .ok_or_else(|| format!("{path}: no {KIND} record"))?;
    if let Some(extra) = doc.keys().find(|k| *k != "schema" && *k != "library") {
        return Err(format!("{path} holds {extra}, which no reader of it reads"));
    }
    Ok(json!({"schema": SCHEMA, "library": library, KIND: record}))
}

/// The reach file at `path` read back ([`assemble`]).
pub fn read(path: &Path) -> Result<Value, String> {
    std::fs::read_to_string(path)
        .map_err(|e| e.to_string())
        .and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string()))
        .and_then(|v| assemble(&v))
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// Whether `file`, a file of measured/ parsed, is of the reach kind.
pub fn is_reach_file(file: &Value) -> bool {
    file.get("kind").and_then(Value::as_str) == Some(KIND)
}
