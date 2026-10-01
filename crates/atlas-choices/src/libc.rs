// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Which export libc declares (ps4-abi decision-17) and which is Sony's own (ps4-abi decision-19): the one rule, by
//! a pinned FreeBSD tree's page, that the check, the generator and the progress view share.

use atlas_external::freebsd_man::Prototype;

/// One pinned tree's pages, as `atlas_external::freebsd_man::scan` reads them: name → prototypes.
pub type Pages = std::collections::BTreeMap<String, Vec<Prototype>>;

/// The page for `name` in one tree's pages: the name's own, or else the page of the name with its
/// underscores taken off (`_exit` has its own page; `__error` does not, and `error` is not its name
/// either, so it has none). The `bool` is whether the page is the name's without underscores.
/// [`libc_page`] is the rule over every tree.
pub fn page_in<'t>(pages: &'t Pages, name: &str) -> Option<(&'t Prototype, bool)> {
    if let Some(p) = pages.get(name).and_then(|p| p.first()) {
        return Some((p, false));
    }
    let plain = name.trim_start_matches('_');
    (plain != name && !plain.is_empty())
        .then(|| pages.get(plain).and_then(|p| p.first()))
        .flatten()
        .map(|p| (p, true))
}

/// The page that makes `name` libc's to declare, and the index in `trees` of the first tree that
/// has it: the one rule by which an export without the sce prefix is libc's (ps4-abi decision-17) or Sony's
/// own (ps4-abi decision-19). `None` for an sce name.
pub fn libc_page<'t>(
    trees: impl IntoIterator<Item = &'t Pages>,
    name: &str,
) -> Option<(usize, &'t Prototype)> {
    if crate::names::is_sony_api(name) {
        return None;
    }
    trees
        .into_iter()
        .enumerate()
        .find_map(|(i, pages)| page_in(pages, name).map(|(p, _)| (i, p)))
}
