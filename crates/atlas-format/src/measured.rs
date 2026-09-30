// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `measured/<lib>.json` (schema `ps4-abi/4`, `docs/measured-schema.md`) as a reader reads it, and the
//! conventions it is written in.
//!
//! ⚠ A floor and a ceiling are different types, each with the basis it rests on ([`Basis`]); nothing
//! here collapses them into one number. What a model does not type it keeps in `rest`, so nothing is
//! lost; a key that may be written as `null` is a [`Nullable`], so a null is not confused with an
//! absent key. A model requires what identifies a fact and its number; the prose around it (a
//! basis, a source) the validator requires of a file, and a reader of a fragment shows what is there.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

/// The conventions measured/ is written in (decision-3, amended in ATL-5.7): the reference firmware,
/// the default platform, a firmware's spelling, the rule for a difference, the raw value's spelling,
/// the corroborated floor and a corpus's rank. ⚠ Still atlas-shared's, whose `measured` is hashed
/// into the measuring digest; the source moves here in the digest batch (ATL-7.7).
pub use atlas_shared::measured::*;

/// A key that is either absent (`None`), written as `null` (`Some(None)`), or a value.
pub type Nullable<T> = Option<Option<T>>;

/// Reads a present key, `null` included, as `Some`: with `#[serde(default)]` an absent key is `None`.
pub(crate) fn present<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

/// `T` read from a fragment of a document, `None` where the fragment is absent, `null` or not a `T`:
/// how a reader that indexes a `Value` meets the typed model.
pub fn read<'v, T: Deserialize<'v>>(fragment: &'v Value) -> Option<T> {
    if fragment.is_null() {
        return None;
    }
    T::deserialize(fragment).ok()
}

/// One library's measurement: `measured/<lib>.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Measured {
    pub schema: String,
    pub library: String,
    pub module: String,
    pub image: Image,
    /// By NID.
    pub functions: BTreeMap<String, Function>,
    /// By `<library>:<nid>:arg<N>`.
    pub structures: BTreeMap<String, Structure>,
    /// `tools`, `pins`, `reproduce`, `globals`, `caller_relocations`, `other_images`.
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// The image a measurement is of. The validator requires its name, sha256 and firmware.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Image {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub firmware: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// One exported function's record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Function {
    pub nid: String,
    pub address: String,
    pub library: String,
    /// The integer arguments.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arity: Option<Bounds>,
    /// The float arguments.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub float_arity: Option<Bounds>,
    /// The stack arguments.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stack_arity: Option<Bounds>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variadic: Option<Variadic>,
    /// Every `ret` the run reached, and what it returned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub returns: Option<Vec<Return>>,
    /// How the callers used the return value (ABI-28).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub return_use: Option<ReturnUse>,
    /// The errno-wrapper template (ABI-43, ABI-92).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub errno_wrapper: Option<ErrnoWrapper>,
    /// The SDK gates the function branches on (ABI-121).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sdk_gates: Option<Gates>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// What bounds a count of arguments from below and from above, each with its own basis.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Bounds {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub floor: Option<Floor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ceiling: Option<Ceiling>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// How a fact was learned: the method, what it assumes, what it was read from, and the task. The
/// validator requires each in a measured/ file; a reader shows what is there.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Basis {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assumes: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
}

/// A floor: the function's own code was seen using at least `value` arguments.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Floor {
    pub value: u64,
    #[serde(flatten)]
    pub basis: Basis,
    /// The route the fact came by (a forwarder's callee, a thin wrapper's syscall).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
    /// FreeBSD's syscall table raised it (ABI-89, decision-28): see
    /// [`corroborated_floor`](atlas_shared::measured::corroborated_floor).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kernel_table: Option<Value>,
    /// A run that answered calls instead of running them (ABI-144): the calls it answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answered_calls: Option<Vec<Value>>,
    /// The ordinary run's floor beside the planted one, `null` where it saw none.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub ordinary_run: Nullable<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub planted: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// A ceiling: callers compiled against the prototype set at most `value` arguments.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ceiling {
    pub value: u64,
    #[serde(flatten)]
    pub basis: Basis,
    /// The call sites it rests on, by site id.
    #[serde(default)]
    pub callers: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// Whether the function is variadic, and how that was learned.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Variadic {
    pub value: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// One `ret` the run reached.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Return {
    /// What wrote rax last: `instruction`, a call, …
    pub by: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bits: Option<u64>,
    /// The value came back from an import the run did not run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub import_value: Option<bool>,
    /// The value is the thread's (fs-relative), not the function's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_value: Option<bool>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl Return {
    /// Written by the function's own instruction, not an import's or the thread's value.
    pub fn by_own_instruction(&self) -> bool {
        self.by == "instruction"
            && self.import_value != Some(true)
            && self.thread_value != Some(true)
    }
}

/// How the callers used the return value (ABI-28).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReturnUse {
    /// By width in bits, how many sites read rax at it.
    #[serde(default)]
    pub reads: BTreeMap<String, u64>,
    /// How many sites used it as an address.
    #[serde(default)]
    pub address: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// The errno-wrapper template (ABI-43): the callee's result, or `0x80020000 | errno`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErrnoWrapper {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub success: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub errno_function_nid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub callee: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// The SDK gates a function branches on, and what each arm does (ABI-121).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gates {
    #[serde(default)]
    pub gates: Vec<Gate>,
    #[serde(default)]
    pub arms: Vec<Arm>,
    /// The arm the function takes at the SDK it is declared for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub declared: Option<Sdk>,
    /// The facts in which two arms differ.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub differs: Option<Vec<String>>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// One comparison of the compiled SDK with a threshold.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gate {
    pub at: String,
    #[serde(rename = "in")]
    pub within: String,
    pub threshold: String,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// An SDK range: `from` inclusive, `below` exclusive, either `null` where unbounded.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sdk {
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub from: Nullable<String>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub below: Nullable<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// What the function does on one arm of its gates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Arm {
    pub sdk: Sdk,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub floor: Nullable<u64>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// A layout: what one argument points to, as the accesses through it show.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Structure {
    pub from: Argument,
    #[serde(default)]
    pub accesses: Vec<Access>,
    #[serde(default)]
    pub holes: Vec<Hole>,
    /// How far the call wrote (ABI-151).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub write_extent: Option<Extent>,
    /// How far any access reached (ABI-151).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access_extent: Option<Extent>,
    /// Pairs of layouts one object was passed to (ABI-48).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared_objects: Option<SharedObjects>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// The argument a layout is of.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Argument {
    pub function_nid: String,
    pub arg: u64,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// One access through the argument.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Access {
    /// `read`, `write` or `execute`.
    pub access: String,
    /// From the pointer; below it for a negative offset.
    pub offset: i64,
    pub width: u64,
    /// Where, `0x<hex>`.
    pub at: String,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl Access {
    /// The byte past the access, `None` for one that ends below the pointer.
    pub fn end(&self) -> Option<u64> {
        u64::try_from(self.offset.saturating_add_unsigned(self.width)).ok()
    }
}

/// A range inside the written extent the call did not write: a hole, never called padding.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hole {
    pub offset: u64,
    pub bytes: u64,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// An extent in bytes, with its basis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Extent {
    pub bytes: u64,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// The layouts one object was passed to (ABI-48).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SharedObjects {
    #[serde(default)]
    pub with: Vec<Shared>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// One other layout the object was passed to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Shared {
    pub key: String,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}
