// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! external/freebsd-man as the session's names carry it (ATL-36): the FreeBSD sections names/
//! carries, the pages a person matched and the constant families its sets take, transposed in
//! memory by `atlas-cli external-freebsd-man`'s own code
//! ([`atlas_generate::outputs::freebsd_man_of`]) over names/ with the session's edits read in
//! place of its files. The preview reads FreeBSD's pages through it, so nothing
//! names/ carries is refused as not transposed; a save writes it into external/freebsd-man/, the
//! files the command writes, byte for byte ([`crate::commands::external::write`]).
//!
//! A transposition is kept by what of names/ it reads ([`atlas_generate::outputs::freebsd_man_key`])
//! and made again only when that moves.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use atlas_generate::names_dir::NamesDir;
use atlas_generate::reader::Paths;

/// Every file of external/freebsd-man, by its path under it.
pub type Files = BTreeMap<String, String>;

/// One transposition, by the key of what of names/ it was made from.
#[derive(Clone, Debug)]
pub struct Transposed {
    pub key: u64,
    pub files: Result<Arc<Files>, String>,
}

impl Transposed {
    /// FreeBSD's pages as [`atlas_external::freebsd_doc::Docs::load`] reads them from `man`
    /// (external/freebsd-man), with the sections carried and the pages a person matched these
    /// files' (what names/ carries now) in place of those `man` holds. The descriptions stay
    /// `man`'s, which `atlas-cli generate` reads now: no name of names/ changes them.
    pub fn docs(
        &self,
        trees: &[atlas_external::Tree],
        man: &Path,
    ) -> Result<atlas_external::freebsd_doc::Docs, String> {
        let files = self.files.as_ref().map_err(|why| {
            format!("atlas-cli external-freebsd-man refuses what names/ carries: {why}")
        })?;
        atlas_external::freebsd_doc::Docs::load(trees, man)?.with_transposed(files)
    }
}

/// How many transpositions are kept: the session's names as they are now, and as saved.
const KEPT: usize = 4;

/// The transpositions made, the newest last.
#[derive(Default)]
pub struct Transpositions {
    held: Vec<Transposed>,
    /// How many were made: what a test counts.
    pub made: usize,
}

impl Transpositions {
    /// external/freebsd-man as `names` carries it, over the project's `paths` and the `pinned`
    /// inputs: kept, unless what of `names` it reads moved.
    pub fn of(
        &mut self,
        names: NamesDir,
        paths: &Paths,
        pinned: &atlas_generate::Pinned,
    ) -> Transposed {
        let key = match atlas_generate::outputs::freebsd_man_key(names) {
            Ok(key) => key,
            Err(why) => {
                return Transposed {
                    key: u64::MAX,
                    files: Err(why),
                }
            }
        };
        if let Some(t) = self.held.iter().find(|t| t.key == key) {
            return t.clone();
        }
        self.made += 1;
        let t = Transposed {
            key,
            files: atlas_generate::outputs::freebsd_man_of(names, paths, pinned).map(Arc::new),
        };
        if self.held.len() == KEPT {
            self.held.remove(0);
        }
        self.held.push(t.clone());
        t
    }

    /// external/freebsd-man written as names/ on disk carries it, as `atlas-cli
    /// external-freebsd-man` writes it: what a save calls once the names are written. How many
    /// files it wrote or removed.
    pub fn write(
        &mut self,
        paths: &Paths,
        pinned: &atlas_generate::Pinned,
    ) -> Result<usize, String> {
        let t = self.of(NamesDir::from(paths.names.as_path()), paths, pinned);
        let files = t.files?;
        crate::commands::external::write(Path::new(&paths.freebsd_man), &files, true)
    }
}
