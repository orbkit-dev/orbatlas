// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `measured/callers/<id>/<lib>.json` (schema `ps4-abi-callers/2`, ps4-abi decision-10) as a reader reads
//! it: what one caller corpus beyond the system modules shows of a library's functions. What a
//! model does not type it keeps in `rest`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::measured::{Bounds, CallerWrites, Class, ReturnUse, SharedObjects, Usage};

/// One corpus's file for one library.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Corpus {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    pub library: String,
    pub corpus: Id,
    pub callee: Callee,
    /// By NID.
    #[serde(default)]
    pub functions: BTreeMap<String, Callers>,
    /// By `<library>:<nid>:arg<N>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub structures: Option<BTreeMap<String, CallerStructure>>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// Which corpus.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Id {
    /// `npxs`, or `cusa-<titleid>` for a retail title.
    pub id: String,
    /// The decision that admits it: a retail title's names ps4-abi decision-13.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// The measurement the corpus was read against.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Callee {
    /// `measured/<lib>.json`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measured: Option<String>,
    pub image_sha256: String,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// What the corpus's callers show of one function. Only ceilings: a caller bounds a count from
/// above, never from below.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Callers {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arity: Option<Bounds>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub float_arity: Option<Bounds>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stack_arity: Option<Bounds>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub return_use: Option<ReturnUse>,
    /// What the callers passed each argument as (ps4-abi ABI-41).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caller_classes: Option<Vec<Class>>,
    /// The usage protocol in this corpus (ps4-abi ABI-54).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<Usage>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// What the corpus's callers show of one layout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CallerStructure {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared_objects: Option<SharedObjects>,
    /// What the corpus's callers wrote into the object before the call.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caller_writes: Option<CallerWrites>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}
