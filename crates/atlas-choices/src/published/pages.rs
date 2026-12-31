// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Which of FreeBSD's pages a function's manual page refers to, so that no text may copy them
//! (atl-107.97): one answer, for the generator (atlas-generate's `Manual::pages`, whose files the
//! site is held to) and for a names file ([`super::copied`]).

use std::collections::{BTreeSet, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use atlas_external::freebsd_carry::{self, Match};
use atlas_external::freebsd_doc::{page_paths, Docs};
use serde_json::Value;

use super::shapes;
use crate::see_also::SECTION;

/// Pages as (section, name), in mandoc's order.
pub type Pages = BTreeSet<(String, String)>;

/// The function a page is of, as far as its FreeBSD pages follow from it.
#[derive(Clone, Copy)]
pub struct Function<'a> {
    pub nid: &'a str,
    /// The name it is declared under, or empty.
    pub name: &'a str,
    /// Its record in the measurement.
    pub record: Option<&'a Value>,
    /// Its entry in names/.
    pub entry: Option<&'a Value>,
    /// A NID's export name.
    pub known: &'a dyn Fn(&str) -> Option<String>,
}

impl Function<'_> {
    /// The FreeBSD page it is matched to, by a person or by its measurement.
    pub fn matched(&self, docs: &Docs) -> Option<Match> {
        freebsd_carry::matched(docs, self.nid, self.record, self.entry, self.known)
    }

    /// The pages its SEE ALSO names: the match, then the person's `see_also`, without itself.
    pub fn see_also(&self, docs: Option<&Docs>) -> Pages {
        let mut out = Pages::new();
        if let Some(m) = docs.and_then(|d| self.matched(d)) {
            out.insert((m.section, m.name));
        }
        let listed = self.entry.and_then(|e| e["see_also"].as_array());
        for s in listed.into_iter().flatten().filter_map(Value::as_str) {
            if let Some((name, section)) = atlas_external::page_ref(s) {
                out.insert((section.to_string(), name.to_string()));
            }
        }
        out.retain(|(section, name)| !(name == self.name && section == SECTION));
        out
    }

    /// The sections it carries from its FreeBSD page, each with its lines as FreeBSD has them. An
    /// error where the page cannot be read.
    pub fn carried(&self, docs: &Docs) -> Result<Vec<(String, Vec<String>)>, String> {
        let carry = freebsd_carry::carry(self.entry);
        if carry.is_empty() {
            return Ok(Vec::new());
        }
        let Some(m) = self.matched(docs) else {
            return Ok(Vec::new());
        };
        let text = docs.carried_text(&m)?;
        Ok(carry
            .iter()
            .map(|c| {
                let lines = text.lines(c.section, &c.paragraphs, &c.errors);
                (c.section.to_string(), lines)
            })
            .collect())
    }

    /// Every page its manual page refers to: those of SEE ALSO, and each `.Xr` of a section
    /// carried.
    pub fn pages(&self, docs: &Docs) -> Result<Pages, String> {
        let mut out = self.see_also(Some(docs));
        for (_, lines) in self.carried(docs)? {
            out.extend(freebsd_carry::xr_targets(&lines));
        }
        Ok(out)
    }
}

/// The files of FreeBSD's that `pages` are, in every pinned tree. A function the headers declare
/// (`declared`) is our own page in section 3, not FreeBSD's.
pub fn files<'p>(
    docs: &Docs,
    pages: impl IntoIterator<Item = &'p (String, String)>,
    declared: &dyn Fn(&str) -> bool,
) -> BTreeSet<PathBuf> {
    pages
        .into_iter()
        .filter(|(section, name)| !(section == SECTION && declared(name)))
        .flat_map(|(section, name)| {
            docs.trees
                .iter()
                .flat_map(move |tree| page_paths(tree, name, section))
        })
        .collect()
}

/// `run`, [`shapes::SHINGLE`] words in a row, as one number.
fn digest(run: &[String]) -> u64 {
    let mut hasher = DefaultHasher::new();
    run.hash(&mut hasher);
    hasher.finish()
}

/// The digest of every run of `text`.
pub(super) fn digests(text: &str) -> HashSet<u64> {
    shapes::runs(text).iter().map(|run| digest(run)).collect()
}

/// The digests of the runs of the page at `path`, read once for as long as `docs` is held.
pub(super) fn page_digests(docs: &Docs, path: &Path) -> Result<Arc<Vec<u64>>, String> {
    let held = |docs: &Docs| {
        let read = docs.digests.lock().unwrap_or_else(|e| e.into_inner());
        read.get(path).cloned()
    };
    if let Some(read) = held(docs) {
        return Ok(read);
    }
    let read: Arc<Vec<u64>> = Arc::new(digests(&shapes::page_text(path)?).into_iter().collect());
    docs.digests
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(path.to_path_buf(), read.clone());
    Ok(read)
}
