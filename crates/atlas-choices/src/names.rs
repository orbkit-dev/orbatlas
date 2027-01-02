// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `names/<lib>.yaml`: read it, and refuse it when it contradicts a measurement. ps4-abi ABI-3, ported in
//! ps4-abi ABI-14. `docs/names-schema.md` is the specification, including the table of every refusal.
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

pub const SCHEMA: &str = "orbatlas-names/1";

const TOP_KEYS: &[&str] = &["schema", "library", "note"];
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
/// An error a function returns, as a person lists it for its manual page (ps4-abi decision-33), with
/// its name in Sony's image and the sources of its own (decision-25).
const ERROR_KEYS: &[&str] = &["code", "text", "name", "sources"];
/// One section carried from FreeBSD's page, and the paragraphs of it chosen (ps4-abi decision-40),
/// or an errno-wrapper's ERRORS entries chosen (orbatlas decision-17).
const CARRY_KEYS: &[&str] = &["section", "paragraphs", "errors"];
/// A person's exact integer arity, within the measured bounds, with its source (ps4-abi decision-39).
const ARITY_KEYS: &[&str] = &["value", "sources"];
/// The kinds of source a chosen arity may cite (ps4-abi decision-39): a FreeBSD page or `syscalls.master`
/// line, a console run, or a reading of the code at an address. Never a measurement: a measurement
/// that fixed the number would make it exact, and one that does not is what the choice is about.
pub const ARITY_KINDS: &[&str] = &["freebsd", "console-run", "reading", "model-reading"];
/// The kinds of source that are a reading of the assembly, a person's or a model's: what an error
/// code's name may cite where Sony's table has none (decision-25 amended), and what a return
/// type rests on that departs from the code's write of rax ([`return_by_reading`]).
pub const READING_KINDS: &[&str] = &["reading", "model-reading"];
/// The most integer arguments the registers carry, rdi to r9: what the measured integer floor and
/// ceiling count. A chosen arity (ps4-abi decision-39) counts those on the stack too, from the
/// seventh on.
pub const MAX_INTEGER_ARITY: u64 = 6;
/// The most float arguments the registers carry, xmm0 to xmm7.
pub const MAX_FLOAT_ARITY: u64 = 8;
/// The most stack arguments a chosen arity may put past the registers where no stack ceiling is
/// measured (atl-107.57): the eightbytes above the return address the measurement watches
/// (atlas-probe's `STACK_SLOTS`; a test holds the two equal). Past them neither a floor nor a
/// ceiling could ever contradict the choice, and a list to offer or to fill in needs an end.
pub const MAX_STACK_ARITY: u64 = 16;
const PARAM_KEYS: &[&str] = &["name", "type", "note", "unsure", "sources", "doc"];
const STRUCTURE_KEYS: &[&str] = &[
    "id",
    "previous_ids",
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
use atlas_shared::types::{array, is_pointer, Sizes, TypeSizes};
use atlas_shared::types::{collapse, without_qualifiers, SIZES};
const FILLER_BASES: &[&str] = &["uint8_t", "char", "unsigned char"];

// --- the NID --------------------------------------------------------------------------------------

/// A symbol's NID (atlas_shared, decision-3).
use atlas_shared::nid;

// --- the parts, a module each --------------------------------------------------------------------

mod check;
mod constant_names;
mod declarations;
mod error_names;
mod format;
mod functions;
mod kernel_errors;
mod labels;
mod layouts;
mod objects;
mod sources;
mod structures;
mod types;
mod wide;
mod write;
pub use check::*;
pub use constant_names::*;
pub use declarations::*;
pub use error_names::*;
pub use format::*;
pub use functions::*;
use kernel_errors::*;
pub use labels::*;
pub use layouts::*;
pub use objects::*;
pub use sources::*;
use structures::*;
pub use types::*;
pub use wide::*;
pub use write::*;
