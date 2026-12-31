// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The pinned FreeBSD trees as the check looks a `freebsd` source up in them
//! ([`crate::names::HeaderMembers`]): atlas-external's laid-out headers and constant families, and
//! the trees' pages for a binding to a libc function.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use atlas_external::Tree;

use crate::libc::Pages;
use crate::names::{HeaderMember, HeaderMembers};

/// The FreeBSD trees pins.toml pins, where they were fetched, and the pinned clang's `bin`, as the
/// check reads them. Each structure is laid out once, and each tree's pages scanned once.
pub struct PinnedHeaders {
    headers: atlas_external::freebsd_layout::PinnedHeaders,
    trees: Vec<Tree>,
    pages: OnceLock<Vec<Pages>>,
    errnos: OnceLock<Result<Arc<atlas_external::errno::Errnos>, String>>,
    defines: OnceLock<Vec<(String, atlas_external::constants::Defines)>>,
}

impl PinnedHeaders {
    pub fn new(trees: Vec<Tree>, bin: PathBuf) -> PinnedHeaders {
        PinnedHeaders {
            headers: atlas_external::freebsd_layout::PinnedHeaders::new(trees.clone(), bin),
            trees,
            pages: OnceLock::new(),
            errnos: OnceLock::new(),
            defines: OnceLock::new(),
        }
    }

    /// The trees, in pins.toml's order.
    pub fn trees(&self) -> &[Tree] {
        &self.trees
    }

    /// Each tree's pages, scanned once; a tree that cannot be scanned has none.
    pub fn pages(&self) -> &[Pages] {
        self.pages.get_or_init(|| {
            self.trees
                .iter()
                .filter_map(|t| atlas_external::freebsd_man::scan(t.checkout().ok()?).ok())
                .collect()
        })
    }
}

impl HeaderMembers for PinnedHeaders {
    fn member(&self, commit: &str, at: &str) -> Result<HeaderMember, String> {
        self.headers.member(commit, at).map(|m| HeaderMember {
            name: m.name,
            offset: m.offset,
            size: m.size,
        })
    }

    fn family(
        &self,
        tree: &str,
        header: &str,
        prefix: &str,
    ) -> Result<atlas_external::constants::Family, String> {
        self.headers.family(tree, header, prefix)
    }

    fn second_names(&self, tree: &str, header: &str, prefix: &str) -> BTreeMap<String, String> {
        self.headers.second_names(tree, header, prefix)
    }

    fn declares_type(&self, name: &str) -> bool {
        self.headers.declares_type(name)
    }

    fn type_declaration(&self, name: &str) -> Result<String, String> {
        self.headers.type_declaration(name)
    }

    fn libc_params(&self, function: &str) -> Option<Vec<Option<String>>> {
        let (_, p) = crate::libc::libc_page(self.pages().iter(), function)?;
        Some(p.params.iter().map(|q| q.name.clone()).collect())
    }

    fn errnos(&self) -> Result<Arc<atlas_external::errno::Errnos>, String> {
        self.errnos
            .get_or_init(|| {
                let tree = self
                    .trees
                    .first()
                    .ok_or("no FreeBSD tree is pinned: sys/sys/errno.h is not read")?;
                tree.errnos().map(Arc::new)
            })
            .clone()
    }

    fn freebsd_define(&self, name: &str) -> Option<String> {
        let defines = self.defines.get_or_init(|| {
            self.trees
                .iter()
                .map(|t| (t.label(), atlas_external::constants::Defines::installed(t)))
                .collect()
        });
        defines
            .iter()
            .find_map(|(label, d)| Some(format!("{label} {}", d.header_of(name)?)))
    }
}
