// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The session's methods by what they serve, each an `impl Session` of its own (ATL-7.4): the
//! libraries opened, the names proposed, the rows and their evidence, the edits, FreeBSD's
//! structures and the structures a parameter may take, the annotations and the versions.

mod annotated;
mod candidates;
mod evidence;
mod freebsd_layouts;
mod function_edits;
mod libraries;
mod rows;
mod structure_edits;
mod structure_names;
mod structure_references;
mod suggestions;
mod versions;

pub(crate) use libraries::{BesideLibrary, TextsHeld};
pub use suggestions::{NameList, ProposedName};
