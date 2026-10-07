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
//! A transposition is made of three parts (ATL-53), each kept by what it reads and made again only
//! when that moves: the pinned trees' [`Base`] (their descriptions and pages), by the trees; the
//! sections carried and the pages matched, by what of names/ they read
//! ([`atlas_generate::outputs::freebsd_carry_key`]) over that base; and the constants, by the
//! families names/' sets take ([`atlas_generate::outputs::freebsd_families`]). An edit that
//! changes none of them transposes nothing, and one that does makes only its part again. The first
//! is made on a thread of its own as the project opens ([`Transpositions::prepare`]), so the first
//! save does not make it.
//!
//! [`Base`]: atlas_external::freebsd_carry::Base

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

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

/// How many transpositions, and of each part, are kept: the session's names as they are now, and
/// as saved.
const KEPT: usize = 4;

/// How many of each were made: what a test counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Made {
    /// Transpositions joined from their parts.
    pub whole: usize,
    pub base: usize,
    pub carried: usize,
    pub constants: usize,
}

/// The parts made, by key, the newest last.
struct Parts<T>(Vec<(u64, T)>);

impl<T> Default for Parts<T> {
    fn default() -> Self {
        Parts(Vec::new())
    }
}

impl<T: Clone> Parts<T> {
    /// The part of `key`, made by `make` where none is kept, which `made` counts.
    fn of(&mut self, key: u64, made: &mut usize, make: impl FnOnce() -> T) -> T {
        if let Some((_, t)) = self.0.iter().find(|(k, _)| *k == key) {
            return t.clone();
        }
        *made += 1;
        let t = make();
        if self.0.len() == KEPT {
            self.0.remove(0);
        }
        self.0.push((key, t.clone()));
        t
    }
}

type Part = Result<Arc<Files>, String>;

fn hash(what: impl std::hash::Hash) -> u64 {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    what.hash(&mut h);
    h.finish()
}

/// The transpositions made, and their parts.
#[derive(Default)]
struct State {
    held: Parts<Transposed>,
    base: Parts<Result<Arc<atlas_external::freebsd_carry::Base>, String>>,
    carried: Parts<Part>,
    constants: Parts<Part>,
    made: Made,
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The transpositions made, and their parts, shared with the thread that makes the first of them
/// ([`Transpositions::prepare`]).
#[derive(Default)]
pub struct Transpositions {
    state: Arc<Mutex<State>>,
    preparing: Option<std::thread::JoinHandle<()>>,
    prepared: bool,
}

impl Transpositions {
    /// external/freebsd-man as `names` carries it, over the project's `paths` and the `pinned`
    /// inputs, joined from its parts: each kept, unless what it reads moved. Where the thread of
    /// [`Self::prepare`] is making one, it waits for it.
    pub fn of(
        &mut self,
        names: NamesDir,
        paths: &Paths,
        pinned: &atlas_generate::Pinned,
    ) -> Transposed {
        lock(&self.state).of(names, paths, pinned)
    }

    /// How many transpositions, and of each part, were made: what a test counts. Once the thread
    /// of [`Self::prepare`] ended.
    pub fn made(&mut self) -> Made {
        self.settle();
        lock(&self.state).made
    }

    /// The first transposition made on a thread of its own (ATL-53), over names/ as the session
    /// has it now, where none is made yet: what a save writes when no edit moved what it reads,
    /// so the save does not make it. Started once.
    pub fn prepare(
        &mut self,
        names: (&Path, &atlas_generate::names_dir::Edited),
        paths: &Paths,
        tools: &crate::settings::Tools,
    ) {
        if self.prepared {
            return;
        }
        self.prepared = true;
        let state = Arc::clone(&self.state);
        let (dir, edited) = (names.0.to_path_buf(), names.1.clone());
        let (paths, tools) = (paths.clone(), tools.clone());
        self.preparing = Some(std::thread::spawn(move || {
            let mut state = lock(&state);
            if !state.held.0.is_empty() {
                return;
            }
            if let Ok(pinned) = tools.pinned() {
                state.of(NamesDir::with(&dir, &edited), &paths, pinned);
            }
        }));
    }

    /// Until the thread of [`Self::prepare`] has ended.
    pub fn settle(&mut self) {
        if let Some(t) = self.preparing.take() {
            t.join().ok();
        }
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

impl State {
    fn of(
        &mut self,
        names: NamesDir,
        paths: &Paths,
        pinned: &atlas_generate::Pinned,
    ) -> Transposed {
        let keys = atlas_generate::outputs::freebsd_carry_key(names).and_then(|carry| {
            atlas_generate::outputs::freebsd_families(names).map(|families| (carry, families))
        });
        let (carry, families) = match keys {
            Ok(keys) => keys,
            Err(why) => {
                return Transposed {
                    key: u64::MAX,
                    files: Err(why),
                }
            }
        };
        let trees: Vec<(&str, &Path)> = pinned
            .trees
            .iter()
            .map(|t| (t.commit.as_str(), t.dir.as_path()))
            .collect();
        let trees = hash((&trees, &pinned.bin));
        // The carried part reads the measurement and ps4libdoc's names too.
        let carried = hash((trees, carry, &paths.measured, &paths.external));
        let constants = hash((trees, &families));
        let key = hash((carried, constants));
        let Self {
            held,
            base,
            carried: carried_parts,
            constants: constants_parts,
            made,
        } = self;
        held.of(key, &mut made.whole, || {
            let base = base.of(trees, &mut made.base, || {
                atlas_external::freebsd_carry::Base::of(&pinned.trees).map(Arc::new)
            });
            let files = base.and_then(|base| {
                let carried = carried_parts.of(carried, &mut made.carried, || {
                    atlas_generate::outputs::freebsd_carried(names, paths, &base.docs).map(Arc::new)
                })?;
                let constants = constants_parts.of(constants, &mut made.constants, || {
                    atlas_external::constants::transpose(&pinned.trees, &pinned.bin, &families)
                        .map(Arc::new)
                })?;
                Ok(Arc::new(atlas_external::freebsd_carry::joined(
                    &base.files,
                    &carried,
                    &constants,
                )))
            });
            Transposed { key, files }
        })
    }
}
