// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The names known for the NIDs an image exports: the one path every reader of external/ takes
//! (atl-107.78). ps4libdoc's names come first ([`crate::ps4libdoc`]), and a NID it gives none is
//! named by ps5rs's list ([`crate::ps5rs`]) where that one does. Each name says which list it is
//! from ([`List`]).
//!
//! ⚠ A known name is a proposal: a person takes it into names/. The hash is checked again at every
//! read, so a hand-edited `external/` cannot slip a wrong name through.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;

use crate::{ps4libdoc, ps5rs};

/// What is known of one export by its NID: its name, the list that gives it, and the firmware
/// branches ps4libdoc's dumps list it on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Known {
    pub name: String,
    /// Ranges over ps4libdoc's `source.json`'s firmware order; `None` when the name comes only from
    /// a list of names and no dump lists the export.
    pub firmware: Option<String>,
    /// The file it is read from, relative to its list's directory in external/ (ATL-22).
    pub file: String,
    pub list: List,
}

/// Which list gives a known name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum List {
    Ps4libdoc,
    /// ps5rs's, at the commit it was read at.
    Ps5rs {
        commit: String,
    },
}

impl List {
    /// The list's name, as words name whose a name is.
    pub fn name(&self) -> &'static str {
        match self {
            List::Ps4libdoc => ps4libdoc::NAME,
            List::Ps5rs { .. } => ps5rs::NAME,
        }
    }

    /// The list as a sentence names it: `ps4libdoc`, `ps5rs at 6122a08e05be`.
    pub fn said(&self) -> String {
        match self {
            List::Ps4libdoc => ps4libdoc::NAME.into(),
            List::Ps5rs { commit } => {
                format!("{} at {}", ps5rs::NAME, commit.get(..12).unwrap_or(commit))
            }
        }
    }
}

/// Names for the NIDs `library` exports from the module at the console path `source_path`: `external`
/// is ps4libdoc's directory (`external/ps4libdoc`), and ps5rs's is the one beside it. An empty
/// library and path give both lists' names alone, whatever exports them.
pub fn known_names(
    library: &str,
    source_path: &str,
    external: &Path,
) -> Result<BTreeMap<String, Known>, String> {
    with_ps5rs(
        ps4libdoc::names_in(library, source_path, external)?,
        external,
    )
}

/// As [`known_names`], for the library `measured` measures, over each of its images
/// ([`ps4libdoc::names_of`]).
pub fn known_names_of(
    library: &str,
    measured: &Value,
    external: &Path,
) -> Result<BTreeMap<String, Known>, String> {
    with_ps5rs(ps4libdoc::names_of(library, measured, external)?, external)
}

/// `names`, ps4libdoc's, with ps5rs's for the NIDs they lack.
fn with_ps5rs(
    mut names: BTreeMap<String, Known>,
    external: &Path,
) -> Result<BTreeMap<String, Known>, String> {
    for (nid, known) in ps5rs::names(&ps5rs::beside(external))? {
        names.entry(nid).or_insert(known);
    }
    Ok(names)
}
