// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The measured layouts and what a person does with one (ps4-abi doc-5 §7, ABI-68): the list, the model of
//! one layout — its bound keys, extent, accesses and fields — the byte grid, the fields beside their
//! measurement, the findings, and the edits a split, a merge, a type or a name make. ⚠ A split is
//! offered only where `check` would accept what it makes (ps4-abi decision-21), a type only from an access
//! under the field, and a FreeBSD layout only where every access agrees with it (ps4-abi decision-20): this
//! proposes, a person takes, and `check` holds the file to the measurement on save.

use std::collections::BTreeSet;

use atlas_choices::names::{self, Fault};
use serde::Serialize;
use serde_json::{json, Value};

use crate::marks::{self, Marks};
use crate::Session;

/// Bytes a row of the byte grid.
pub const ROW: u64 = 16;

mod definition;
mod dividing;
mod findings;
mod list;
mod model;
mod naming;
mod typing;

pub use definition::*;
pub use dividing::*;
pub use findings::*;
pub use list::*;
pub use model::*;
pub use naming::*;
pub use typing::*;
