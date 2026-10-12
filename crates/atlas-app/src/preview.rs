// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The live preview (ATL-17): a library's headers, manual pages and site pages generated from the
//! session's names as they are now, unsaved edits included, by atlas-generate's own code (what
//! `atlas-cli generate`, `manuals` and `site` run), read in memory and written nowhere.
//!
//! Each library's part is kept by the revision of its names and generated again only when that
//! changes, and its pages also when the functions every library declares change. What never
//! depends on names/ (the roots, each library's measurement, FreeBSD's descriptions, the libc
//! report, the availability) is read once. A view showing one function's manual page or header
//! block has that alone generated, by the code that writes the library's (ATL-56.1), and the
//! library's refusal of its pages is asked once per revision, not once per page. docs/preview.md.

use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, MutexGuard};

use atlas_generate::manuals::{Declared, Manual, Read};
use atlas_generate::names_dir::{Edited, NamesDir};
use atlas_generate::reader::{Fixed, Part, Paths, Site};

/// What a preview is generated from now: the project's trees, the pinned inputs, the names edited
/// and the revision of every library open.
pub struct Given<'a> {
    pub paths: &'a Paths,
    pub pinned: &'a atlas_generate::Pinned,
    /// The tools `pinned` is read from, which a thread of its own holds (ATL-31).
    pub tools: &'a crate::settings::Tools,
    pub edited: &'a Edited,
    pub revisions: &'a BTreeMap<String, u64>,
}

impl Given<'_> {
    fn names(&self) -> NamesDir<'_> {
        NamesDir::with(&self.paths.names, self.edited)
    }

    /// The key a library's part is kept by: its revision where it is open, else none (its file on
    /// disk, which the session does not change).
    fn key(&self, library: &str) -> Option<u64> {
        self.revisions.get(library).copied()
    }
}

/// A library's image and progress, as the site's index and the project's progress read them.
type Measured = Arc<(
    atlas_format::measured::Image,
    atlas_generate::progress::Rooted,
)>;

/// Each library's image and progress by the key it was computed at (its revision), shared with
/// the thread that computes the project's progress (ATL-31).
type Kept = Arc<Mutex<BTreeMap<String, (Option<u64>, Result<Option<Measured>, String>)>>>;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The project's progress as the site's index shows it, over the session's names as they are
/// now (ATL-31): each library the newest root measures with its rows and their mean percentage,
/// as last computed, and the libraries whose progress at this revision is still being computed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    pub libraries: BTreeMap<String, Progress>,
    pub computing: Vec<String>,
}

/// One library's progress: how many rows it has and their mean percentage, and the group of each
/// of its functions by NID (ATL-55.10: what the project's tallies count), or why the generator
/// refuses to compute it.
#[derive(Clone, Debug, PartialEq)]
pub enum Progress {
    Shown {
        entries: usize,
        mean_percent: f64,
        groups: Arc<FunctionGroups>,
    },
    Refused(String),
}

/// The group of each function of `library`, by NID.
fn groups_of(
    library: &atlas_generate::progress::Library,
) -> BTreeMap<String, atlas_generate::progress::Group> {
    library
        .entries
        .iter()
        .filter(|e| e.row.kind == atlas_choices::names::Kind::Function)
        .map(|e| (e.row.key.clone(), e.group))
        .collect()
}

/// One library's part, kept by the revision it was generated at.
#[derive(Default)]
struct Lib {
    key: Option<u64>,
    read: Option<Result<Read, String>>,
    declared: Option<Vec<(String, String)>>,
    headers: Option<Result<BTreeMap<String, String>, String>>,
    asserts: Option<atlas_api::Asserts>,
    manuals: Option<(u64, Result<Vec<Manual>, String>)>,
    /// Why none of its pages is written, or that they are ([`atlas_generate::manuals::library_refusal`]),
    /// by the signature of every function declared, as `manuals` (ATL-56.1).
    refused: Option<(u64, Verdict)>,
    part: Option<(u64, Result<Part, String>)>,
    /// Its own header's declarations (ATL-55.10), as read at its revision.
    declarations: Option<Vec<atlas_api::HeaderDeclaration>>,
}

/// FreeBSD's pages kept by the key of the transposition they read: what a trial sets aside and
/// puts back (ATL-55.4).
pub type KeptDocs = Option<(u64, Result<Arc<atlas_external::freebsd_doc::Docs>, String>)>;

/// What a trial sets aside and puts back: FreeBSD's pages, and the part of the library it edits
/// (ATL-56.1: what was generated at the revision before the trial is generated again after it
/// for nothing otherwise).
pub struct Tried {
    docs: KeptDocs,
    library: String,
    lib: Option<Lib>,
}

impl Preview {
    /// The pages and `library`'s part kept now, to [`Preview::put_back`] after an edit of it tried.
    pub fn kept(&mut self, library: &str) -> Tried {
        Tried {
            docs: self.docs.clone(),
            library: library.to_string(),
            lib: self.libs.remove(library),
        }
    }

    /// The pages and the library's part as [`Preview::kept`] found them: what a trial read and
    /// generated for names of its own, which no later query reads, gone.
    pub fn put_back(&mut self, kept: Tried) {
        self.docs = kept.docs;
        match kept.lib {
            Some(lib) => self.libs.insert(kept.library, lib),
            None => self.libs.remove(&kept.library),
        };
    }
}

/// What the generator refuses of one library now: its headers, and its pages (refused wherever
/// its headers are).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verdict {
    pub headers: Result<(), String>,
    pub pages: Result<(), String>,
}

/// What the preview keeps between queries.
#[derive(Default)]
pub struct Preview {
    roots: Option<Result<Vec<atlas_generate::roots::Root>, String>>,
    /// FreeBSD's pages, by the key of the transposition they read (ATL-36).
    docs: KeptDocs,
    /// external/freebsd-man as the session's names carry it, transposed in memory (ATL-36).
    pub transpositions: crate::transposition::Transpositions,
    /// FreeBSD's prototypes, read once, by the thread computing the progress or a query.
    prototypes: Prototypes,
    /// Each library's image and progress, by its revision (ATL-31).
    measured: Kept,
    /// The thread computing the project's progress, while it runs.
    computing: Option<std::thread::JoinHandle<()>>,
    fixed: Option<Result<Fixed, String>>,
    /// The tree's availability.json and kernel_error.h, which no names file changes.
    availability: Option<Result<BTreeMap<String, String>, String>>,
    /// The headers' archive, by a hash of what it holds: made again only when a header changes.
    archive: Option<(u64, Result<Vec<u8>, String>)>,
    libs: BTreeMap<String, Lib>,
    /// Each library's measurement and ps4libdoc's names of its exports, read once: no names edit
    /// changes them, and a job that changes measured/ makes a new preview (ATL-56.1).
    measurements: BTreeMap<String, Result<atlas_generate::manuals::Measurement, String>>,
    /// What the check reads of each library's measurement whatever the names say, read once
    /// with it (ATL-38's, ATL-56.1): the check at every revision is made over it.
    checks: BTreeMap<String, Arc<atlas_choices::scopes::Versions>>,
    /// Each library read again, in order: what a test counts.
    pub generated: Vec<String>,
    /// Each library whose refusal of its pages was asked again, in order (ATL-56.1): what a test
    /// counts.
    pub refusals: Vec<String>,
    /// Each library whose progress was computed again, in order (ATL-31): what a test counts.
    pub progressed: Arc<Mutex<Vec<String>>>,
    /// Each library's functions by group, by the key and the progress they were read from
    /// (ATL-55.10).
    groups: KeptGroups,
    /// The project's sets resolved, each its members or why it does not resolve: read once, on a
    /// thread of its own as the progress is (ATL-55.10: resolving reads every library's exports);
    /// a job that changes measured/ makes a new preview.
    sets: KeptSets,
    resolving: Option<std::thread::JoinHandle<()>>,
}

/// A library's functions by NID, each with its group.
pub type FunctionGroups = BTreeMap<String, atlas_generate::progress::Group>;

/// A set's members on the session's platform, and those it measures nothing of (ATL-77), or why
/// it does not resolve.
pub type SetMembers = Result<crate::launch::SetOn, String>;

/// The project's sets once resolved, shared with the thread that resolves them.
type KeptSets = Arc<Mutex<Option<Vec<(String, SetMembers)>>>>;

/// A library's groups by the key they were read at, with the progress they were read from.
type KeptGroups = BTreeMap<String, (Option<u64>, (Measured, Arc<FunctionGroups>))>;

/// What the generator reads to compute `library`'s image and progress.
struct Inputs<'a> {
    roots: &'a [atlas_generate::roots::Root],
    prototypes: &'a atlas_generate::reader::Prototypes,
    external: &'a std::path::Path,
    pinned: &'a atlas_generate::Pinned,
}

impl Inputs<'_> {
    fn measured(
        &self,
        names: NamesDir,
        library: &str,
        others: &atlas_generate::progress::OnDisk,
    ) -> Result<Option<Measured>, String> {
        atlas_generate::reader::measured(
            self.roots,
            self.prototypes,
            names,
            self.external,
            self.pinned,
            library,
            others,
        )
        .map(|m| m.map(Arc::new))
    }
}

fn kept<T: Clone>(
    slot: &mut Option<Result<T, String>>,
    make: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    slot.get_or_insert_with(make).clone()
}

/// A hash of every function declared: a library's pages are written again when it changes.
fn signature(declared: &BTreeMap<String, Declared>) -> u64 {
    let mut h = DefaultHasher::new();
    for (name, d) in declared {
        (name, &d.library, &d.nid).hash(&mut h);
    }
    h.finish()
}

impl Preview {
    fn roots(&mut self, g: &Given) -> Result<Vec<atlas_generate::roots::Root>, String> {
        kept(&mut self.roots, || {
            atlas_generate::roots::of_root(&g.paths.measured)
        })
    }

    /// FreeBSD's pages with the session's transposition (ATL-36), read again when it moves. A
    /// library's outputs are kept by its own revision: another's carry changes only what that
    /// library carries.
    /// FreeBSD's pages and descriptions as the outputs are generated with: external/freebsd-man
    /// as the names carry it now (ATL-36), what a function's result reads (ATL-55.4).
    pub fn docs(&mut self, g: &Given) -> Result<Arc<atlas_external::freebsd_doc::Docs>, String> {
        let t = self.transpositions.of(g.names(), g.paths, g.pinned);
        match &self.docs {
            Some((k, docs)) if *k == t.key => docs.clone(),
            _ => {
                let docs = t.docs(&g.pinned.trees, &g.paths.freebsd_man).map(Arc::new);
                self.docs = Some((t.key, docs.clone()));
                docs
            }
        }
    }

    /// `library`'s part, emptied where its revision moved.
    fn lib(&mut self, g: &Given, library: &str) -> &mut Lib {
        let key = g.key(library);
        let lib = self.libs.entry(library.to_string()).or_default();
        if lib.key != key {
            *lib = Lib {
                key,
                ..Lib::default()
            };
        }
        lib
    }

    /// Every library the outputs are written for: each names/ names and each the newest root
    /// measures.
    pub fn libraries(&mut self, g: &Given) -> Result<Vec<String>, String> {
        let roots = self.roots(g)?;
        let newest = roots.last().ok_or("no root to read")?;
        Ok(atlas_generate::manuals::libraries(g.names(), &newest.dir))
    }

    /// `library`'s inputs as its names are now: its measurement as first read
    /// ([`atlas_generate::manuals::measurement_of`]) with its names read again where its revision
    /// moved, as [`atlas_generate::manuals::read_library`] reads them.
    fn read(&mut self, g: &Given, library: &str) -> Result<&Read, String> {
        let roots = self.roots(g)?;
        let fresh = self.lib(g, library).read.is_none();
        if fresh {
            self.generated.push(library.to_string());
            let measurement = self
                .measurements
                .entry(library.to_string())
                .or_insert_with(|| {
                    atlas_generate::manuals::measurement_of(&roots, &g.paths.external, library)
                        .map_err(|r| r.0)
                })
                .clone();
            let read = measurement
                .and_then(|(m, known)| Read::renamed(m, known, g.names()).map_err(|r| r.0));
            self.lib(g, library).read = Some(read);
        }
        match &self.lib(g, library).read {
            Some(Ok(r)) => Ok(r),
            Some(Err(e)) => Err(e.clone()),
            None => Err("not read".into()),
        }
    }

    /// `library`'s image and progress where the newest root measures it, as the site reads them,
    /// computed again only when its revision moved.
    fn measured(
        &mut self,
        g: &Given,
        library: &str,
        others: &atlas_generate::progress::OnDisk,
    ) -> Result<Option<Measured>, String> {
        let key = g.key(library);
        if let Some((k, m)) = lock(&self.measured).get(library) {
            if *k == key {
                return m.clone();
            }
        }
        let roots = self.roots(g)?;
        let prototypes = prototypes(&self.prototypes, g.pinned, &g.paths.freebsd_man)
            .as_ref()
            .map_err(Clone::clone)?;
        let inputs = Inputs {
            roots: &roots,
            prototypes,
            external: &g.paths.external,
            pinned: g.pinned,
        };
        let m = inputs.measured(g.names(), library, others);
        lock(&self.progressed).push(library.to_string());
        lock(&self.measured).insert(library.to_string(), (key, m.clone()));
        m
    }

    /// The project's progress as the site's index shows it, over the names as they are now
    /// (ATL-31): each library as last computed, and those whose revision moved computed again on
    /// a thread of its own, so the query answers at once. Neither the manual pages nor the
    /// headers are generated for it, and no generated header is read from disk.
    pub fn summary(&mut self, g: &Given) -> Result<Summary, String> {
        let roots = self.roots(g)?;
        let mut summary = Summary::default();
        let mut stale = Vec::new();
        let libraries = self.libraries(g)?;
        {
            let kept = lock(&self.measured);
            for library in libraries {
                let key = g.key(&library);
                let shown = match kept.get(&library) {
                    Some((k, m)) => {
                        if *k != key {
                            stale.push((library.clone(), key));
                        }
                        m.clone()
                    }
                    None => {
                        stale.push((library.clone(), key));
                        Ok(None)
                    }
                };
                match shown {
                    Ok(None) => {}
                    Ok(Some(m)) => {
                        // ATL-55.10: each function's group, kept by the key its progress is at.
                        let at = kept.get(&library).and_then(|(k, _)| *k);
                        let groups = match self.groups.get(&library) {
                            Some((k, g)) if *k == at && Arc::ptr_eq(&g.0, &m) => g.1.clone(),
                            _ => {
                                let g = Arc::new(groups_of(&m.1.library));
                                self.groups
                                    .insert(library.clone(), (at, (m.clone(), g.clone())));
                                g
                            }
                        };
                        summary.libraries.insert(
                            library.clone(),
                            Progress::Shown {
                                entries: m.1.library.queued(),
                                mean_percent: m.1.library.mean_percent(),
                                groups,
                            },
                        );
                    }
                    Err(why) => {
                        summary
                            .libraries
                            .insert(library.clone(), Progress::Refused(why));
                    }
                }
            }
        }
        summary.computing = stale.iter().map(|(l, _)| l.clone()).collect();
        let running = self.computing.as_ref().is_some_and(|t| !t.is_finished());
        if !stale.is_empty() && !running {
            let prototypes = self.prototypes.clone();
            let freebsd_man = g.paths.freebsd_man.clone();
            let names = g.paths.names.clone();
            let edited = g.edited.clone();
            let external = g.paths.external.clone();
            let tools = g.tools.clone();
            let kept = self.measured.clone();
            let progressed = self.progressed.clone();
            self.computing = Some(std::thread::spawn(move || {
                compute(
                    &roots,
                    (&prototypes, &freebsd_man),
                    &names,
                    &edited,
                    &external,
                    &tools,
                    &stale,
                    &kept,
                    &progressed,
                );
            }));
        }
        Ok(summary)
    }

    /// Until the thread computing the progress has ended: what a test or a recording waits for.
    pub fn settle(&mut self) {
        if let Some(t) = self.computing.take() {
            t.join().ok();
        }
        if let Some(t) = self.resolving.take() {
            t.join().ok();
        }
        self.transpositions.settle();
    }

    /// The project's sets as resolved on `platform`, by the path a set's list resolves them by
    /// ([`crate::launch::members_on`], ATL-77), and while they are not yet, the names of those
    /// still being resolved, on a thread started the first time they are asked (ATL-55.10): the
    /// progress answers at once. A selection of another platform makes a new preview.
    pub fn sets(
        &mut self,
        root: &std::path::Path,
        sets_dir: &std::path::Path,
        platform: &str,
    ) -> (Vec<(String, SetMembers)>, Vec<String>) {
        if let Some(s) = lock(&self.sets).as_ref() {
            return (s.clone(), Vec::new());
        }
        let names = crate::launch::choices(root, sets_dir).sets;
        if self.resolving.is_none() {
            let (root, dir, kept, platform) = (
                root.to_path_buf(),
                sets_dir.to_path_buf(),
                self.sets.clone(),
                platform.to_string(),
            );
            let all = names.clone();
            self.resolving =
                Some(std::thread::spawn(move || {
                    use atlas_format::conventions::DEFAULT_PLATFORM;
                    let read = |platform: &str| crate::launch::exports_on(&root, platform);
                    let exports = read(DEFAULT_PLATFORM).and_then(|project| {
                        let on = match platform.as_str() {
                            DEFAULT_PLATFORM => None,
                            other => Some(read(other)?),
                        };
                        Ok((project, on))
                    });
                    let resolved =
                        all.into_iter()
                            .map(|s| {
                                let members = exports.as_ref().map_err(Clone::clone).and_then(
                                    |(project, on)| {
                                        let on = on.as_ref().unwrap_or(project);
                                        crate::launch::members_on(&dir, &s, project, on)
                                    },
                                );
                                (s, members)
                            })
                            .collect();
                    *lock(&kept) = Some(resolved);
                }));
        }
        (Vec::new(), names)
    }

    /// `library`'s own header's declarations as last read at its revision (ATL-55.10).
    pub fn declarations(
        &mut self,
        g: &Given,
        library: &str,
    ) -> Option<Vec<atlas_api::HeaderDeclaration>> {
        self.lib(g, library).declarations.clone()
    }

    /// `library`'s own header's declarations kept for its revision.
    pub fn keep_declarations(
        &mut self,
        g: &Given,
        library: &str,
        d: Vec<atlas_api::HeaderDeclaration>,
    ) {
        self.lib(g, library).declarations = Some(d);
    }

    /// The functions `library`'s headers declare, by name, with their NIDs.
    pub fn declared_in(
        &mut self,
        g: &Given,
        library: &str,
    ) -> Result<Vec<(String, String)>, String> {
        if let Some(d) = &self.lib(g, library).declared {
            return Ok(d.clone());
        }
        let d = atlas_generate::manuals::declared_in(self.read(g, library)?);
        self.lib(g, library).declared = Some(d.clone());
        Ok(d)
    }

    /// Every function every library declares.
    pub fn declared(&mut self, g: &Given) -> Result<BTreeMap<String, Declared>, String> {
        let mut each = Vec::new();
        for library in self.libraries(g)? {
            each.push((library.clone(), self.declared_in(g, &library)?));
        }
        atlas_generate::manuals::declared_from(each).map_err(|r| r.0)
    }

    /// `library`'s headers as `atlas-cli generate --library <library>` writes them, by file name,
    /// from its inputs as read for its pages.
    pub fn headers(
        &mut self,
        g: &Given,
        library: &str,
    ) -> Result<BTreeMap<String, String>, String> {
        if let Some(h) = &self.lib(g, library).headers {
            return h.clone();
        }
        let docs = self.docs(g)?;
        // ATL-56.1: from its measurement and names as read for its pages, as `generate_roots`
        // writes them.
        let h = self.read(g, library).and_then(|r| {
            atlas_generate::generate::generate_read(
                g.names(),
                Some(&g.paths.external),
                Some(&*docs),
                g.pinned.headers(),
                &r.m,
                &r.n,
            )
            .map_err(|r| r.0)
        });
        self.lib(g, library).headers = Some(h.clone());
        h
    }

    /// What `library`'s own header says of its asserts, compiled alone for the console.
    pub fn asserts(&mut self, g: &Given, library: &str) -> atlas_api::Asserts {
        if let Some(a) = &self.lib(g, library).asserts {
            return a.clone();
        }
        let header = atlas_generate::generate::header_file(library);
        let by = format!("the pinned clang, {}", atlas_generate::compile::TARGET);
        let a = match self.headers(g, library) {
            Err(e) => atlas_api::Asserts::NotRun {
                why: format!("the generator refuses: {e}"),
            },
            Ok(files) if !files.contains_key(&header) => atlas_api::Asserts::NotRun {
                why: format!("no {header} is generated: nothing in {library} is declared"),
            },
            Ok(files) => {
                match atlas_generate::compile::compile_alone(
                    &g.pinned.bin,
                    &files,
                    &header,
                    g.pinned.trees.first(),
                ) {
                    Ok(Ok(count)) => atlas_api::Asserts::Hold { count, by },
                    Ok(Err((count, error))) => atlas_api::Asserts::Fail { count, by, error },
                    Err(why) => atlas_api::Asserts::NotRun { why },
                }
            }
        };
        self.lib(g, library).asserts = Some(a.clone());
        a
    }

    /// `library`'s manual pages as `atlas-cli manuals` writes them
    /// ([`atlas_generate::manuals::library_manuals`]: its refusal, then its pages).
    pub fn manuals(&mut self, g: &Given, library: &str) -> Result<Vec<Manual>, String> {
        let declared = self.declared(g)?;
        let sig = signature(&declared);
        if let Some((s, m)) = &self.lib(g, library).manuals {
            if *s == sig {
                return m.clone();
            }
        }
        let m = self.refusal(g, library, &declared).and_then(|()| {
            let docs = self.docs(g)?;
            atlas_generate::manuals::library_pages(self.read(g, library)?, &docs).map_err(|r| r.0)
        });
        self.lib(g, library).manuals = Some((sig, m.clone()));
        m
    }

    /// The manual page of `name`, NID `nid`, which `library`'s headers declare, as `atlas-cli
    /// manuals` writes it, generated alone (ATL-56.1): its library's refusal, asked once per
    /// revision, then [`atlas_generate::manuals::function_manual`], the code that writes every page.
    /// Where the library's pages are all generated at this revision, its page among them.
    pub fn manual(
        &mut self,
        g: &Given,
        library: &str,
        name: &str,
        nid: &str,
    ) -> Result<Manual, String> {
        let declared = self.declared(g)?;
        let sig = signature(&declared);
        if let Some((s, m)) = &self.lib(g, library).manuals {
            if *s == sig {
                let all = m.as_ref().map_err(Clone::clone)?;
                if let Some(page) = all.iter().find(|m| m.name == name && m.nid == nid) {
                    return Ok(page.clone());
                }
            }
        }
        self.refusal(g, library, &declared)?;
        let docs = self.docs(g)?;
        atlas_generate::manuals::function_manual(
            self.read(g, library)?,
            &docs,
            name.to_string(),
            nid.to_string(),
        )
        .map_err(|r| r.0)
    }

    /// Why none of `library`'s pages is written, or that they are
    /// ([`atlas_generate::manuals::library_refusal`]), with every function `declared`: asked once
    /// for the library at its revision and the signature of what is declared, however many of its
    /// pages are generated (ATL-56.1).
    fn refusal(
        &mut self,
        g: &Given,
        library: &str,
        declared: &BTreeMap<String, Declared>,
    ) -> Result<(), String> {
        self.checked(g, library, declared).pages
    }

    /// What `atlas-cli generate` and `manuals` refuse of `library` now, its headers and its
    /// pages: the check [`Preview::refusal`] keeps, made once per revision (ATL-56.1). What a
    /// function's result says of whether what it shows is written.
    pub fn verdict(&mut self, g: &Given, library: &str) -> Verdict {
        match self.declared(g) {
            Ok(declared) => self.checked(g, library, &declared),
            Err(why) => Verdict {
                headers: Ok(()),
                pages: Err(why),
            },
        }
    }

    fn checked(
        &mut self,
        g: &Given,
        library: &str,
        declared: &BTreeMap<String, Declared>,
    ) -> Verdict {
        let sig = signature(declared);
        if let Some((s, v)) = &self.lib(g, library).refused {
            if *s == sig {
                return v.clone();
            }
        }
        let v = self.check(g, library, declared);
        self.lib(g, library).refused = Some((sig, v.clone()));
        self.refusals.push(library.to_string());
        v
    }

    /// [`atlas_generate::manuals::library_refusal`] in its two parts: the headers' refusals, then
    /// the pages' (a page is refused wherever its header is).
    fn check(
        &mut self,
        g: &Given,
        library: &str,
        declared: &BTreeMap<String, Declared>,
    ) -> Verdict {
        let both = |why: String| Verdict {
            headers: Err(why.clone()),
            pages: Err(why),
        };
        let docs = match self.docs(g) {
            Ok(d) => d,
            Err(why) => return both(why),
        };
        let pages = atlas_generate::manuals::Pages {
            names: g.names(),
            external: &g.paths.external,
            docs: &docs,
            headers: g.pinned.headers(),
            declared,
        };
        let m = match self.read(g, library) {
            Ok(r) => r.m.clone(),
            Err(why) => return both(why),
        };
        let checks = self
            .checks
            .entry(library.to_string())
            .or_insert_with(|| {
                Arc::new(atlas_choices::scopes::Versions::of(
                    Some(&m.measured),
                    None,
                    &[],
                    &[],
                ))
            })
            .clone();
        let r = match self.read(g, library) {
            Ok(r) => r,
            Err(why) => return both(why),
        };
        match atlas_generate::manuals::headers_refusal_over(&pages, r, Some(&checks)) {
            Err(why) => both(why.0),
            Ok(()) => Verdict {
                headers: Ok(()),
                pages: atlas_generate::manuals::pages_refusal(&pages, r).map_err(|r| r.0),
            },
        }
    }

    /// `nid`'s manual page as [`atlas_generate::manuals::function_manual`] writes it, by the name
    /// `library`'s headers declare it under, or why none is written: where they declare none, the
    /// generator's own reason ([`atlas_generate::manuals::page`]'s). What a function's result
    /// shows (ATL-55.4): its page alone, without its library's refusal, which the manual view
    /// ([`Preview::manual`]) holds, so the result stays as cheap as a read of the names after
    /// every edit and every edit tried (ATL-38, ATL-56.1).
    pub fn page_alone(&mut self, g: &Given, library: &str, nid: &str) -> Result<String, String> {
        let decided = atlas_generate::manuals::declared_entry(self.read(g, library)?, nid);
        let name = match decided {
            Some(name) => name,
            None => self
                .declared_in(g, library)?
                .into_iter()
                .find(|(_, n)| n == nid)
                .map(|(name, _)| name),
        };
        let docs = self.docs(g)?;
        let r = self.read(g, library)?;
        let Some(name) = name else {
            let why = atlas_generate::manuals::page(&r.library(Some(&docs)), nid).err();
            return Err(why.unwrap_or_else(|| {
                format!("{nid}: no page: {library}'s headers declare no such function")
            }));
        };
        atlas_generate::manuals::function_manual(r, &docs, name, nid.to_string())
            .map(|m| m.text)
            .map_err(|r| r.0)
    }

    /// The block `library`'s header carries for `nid`, or why it carries none, generated alone by
    /// the code that writes the header ([`atlas_generate::generate::function_block`]) from the
    /// inputs the header is generated from now (ATL-56.1). Where FreeBSD's pages cannot be read,
    /// without the `/** */` block they give.
    pub fn header_block(
        &mut self,
        g: &Given,
        library: &str,
        nid: &str,
    ) -> Result<Vec<String>, String> {
        let docs = self.docs(g).ok();
        let r = self.read(g, library)?;
        atlas_generate::generate::function_block(
            &r.m.measured,
            &r.n.names_doc,
            nid,
            &r.n.known,
            &r.n.shown,
            &r.m.shown,
            docs.as_deref(),
        )
    }

    fn fixed(&mut self, g: &Given) -> Result<&Fixed, String> {
        if self.fixed.is_none() {
            self.fixed = Some(Fixed::load(g.paths, g.pinned));
        }
        match &self.fixed {
            Some(Ok(f)) => Ok(f),
            Some(Err(e)) => Err(e.clone()),
            None => Err("not read".into()),
        }
    }

    fn part(
        &mut self,
        g: &Given,
        library: &str,
        others: &atlas_generate::progress::OnDisk,
    ) -> Result<Part, String> {
        let sig = signature(&self.declared(g)?);
        if let Some((s, p)) = &self.lib(g, library).part {
            if *s == sig {
                return p.clone();
            }
        }
        let manuals = self.manuals(g, library)?;
        let measured = self
            .measured(g, library, others)?
            .map(|m| m.as_ref().clone());
        let names = g.names();
        let p = {
            let fixed = self.fixed(g)?;
            atlas_generate::reader::part(
                fixed,
                names,
                &g.paths.external,
                library,
                manuals,
                measured,
            )
        };
        self.lib(g, library).part = Some((sig, p.clone()));
        p
    }

    /// The headers as `atlas-cli generate` writes them: every library's headers, the availability
    /// of every measured export and the kernel errors, which no names file changes.
    fn include(&mut self, g: &Given) -> Result<BTreeMap<String, String>, String> {
        let mut out = BTreeMap::new();
        for library in self.libraries(g)? {
            for (name, text) in self.headers(g, &library)? {
                if name == atlas_generate::generate::TYPES_FILE || !out.contains_key(&name) {
                    out.insert(name, text);
                } else {
                    // A system image's header: each library's section added, as one run adds it.
                    atlas_generate::generate::put(&mut out, name, text).map_err(|r| r.0)?;
                }
            }
        }
        // The availability and the kernel errors (decision-17; decision-20: the session's platform's
        // tree), as atlas-cli generate writes them.
        let roots = self.roots(g)?;
        let files = kept(&mut self.availability, || {
            atlas_generate::outputs::tree_files(
                &roots,
                &g.paths.external,
                g.pinned,
                atlas_format::firmware::ROWS,
            )
        })?;
        out.extend(files);
        Ok(out)
    }

    /// The headers' archive as `atlas-cli site` makes it: `include`, and the libc report, which no
    /// names file changes.
    fn archive(
        &mut self,
        g: &Given,
        include: &BTreeMap<String, Vec<u8>>,
    ) -> Result<Vec<u8>, String> {
        let report = self.fixed(g)?.libc_markdown.clone();
        let mut h = DefaultHasher::new();
        include.hash(&mut h);
        let sig = h.finish();
        if let Some((s, a)) = &self.archive {
            if *s == sig {
                return a.clone();
            }
        }
        let a = atlas_generate::reader::archive_of(include, report.as_bytes());
        self.archive = Some((sig, a.clone()));
        a
    }

    /// The site as `atlas-cli site` reads it, over the headers generated now.
    pub fn site(&mut self, g: &Given) -> Result<Site, String> {
        let libraries = self.libraries(g)?;
        let declared = self.declared(g)?;
        let roots = self.roots(g)?;
        let newest = roots.last().ok_or("no root to read")?;
        let others =
            atlas_generate::progress::OnDisk::new(&newest.dir, g.names(), &g.paths.external);
        let mut parts = Vec::new();
        for library in &libraries {
            parts.push(self.part(g, library, &others)?);
        }
        let include = atlas_generate::reader::include_of(
            atlas_generate::platform::Target::of_dir(&g.paths.measured),
            &self.include(g)?,
        );
        let archive = self.archive(g, &include)?;
        let named: BTreeSet<String> = atlas_generate::generate::libraries(g.names())
            .into_iter()
            .collect();
        let fixed = self.fixed(g)?;
        atlas_generate::reader::assemble(
            fixed,
            &named,
            &declared,
            include,
            archive,
            &parts.iter().collect::<Vec<_>>(),
            g.pinned,
        )
    }
}

/// FreeBSD's prototypes, as a library's progress reads them, read the first time they are asked.
type Prototypes = Arc<std::sync::OnceLock<Result<atlas_generate::reader::Prototypes, String>>>;

fn prototypes<'p>(
    kept: &'p Prototypes,
    pinned: &atlas_generate::Pinned,
    freebsd_man: &std::path::Path,
) -> &'p Result<atlas_generate::reader::Prototypes, String> {
    kept.get_or_init(|| {
        atlas_external::freebsd_doc::Docs::load(&pinned.trees, freebsd_man).map(|d| d.prototypes())
    })
}

/// Each of `stale` (a library and the key its names are at) computed into `kept`, on the thread
/// [`Preview::summary`] starts: the libraries flows reach read once for them all.
#[allow(clippy::too_many_arguments)]
fn compute(
    roots: &[atlas_generate::roots::Root],
    (prototypes, freebsd_man): (&Prototypes, &std::path::Path),
    names: &std::path::Path,
    edited: &atlas_generate::names_dir::Edited,
    external: &std::path::Path,
    tools: &crate::settings::Tools,
    stale: &[(String, Option<u64>)],
    kept: &Kept,
    progressed: &Mutex<Vec<String>>,
) {
    let Some(newest) = roots.last() else {
        return;
    };
    let names = NamesDir::with(names, edited);
    let others = atlas_generate::progress::OnDisk::new(&newest.dir, names, external);
    for (library, key) in stale {
        let m = tools.pinned().and_then(|pinned| {
            let prototypes = self::prototypes(prototypes, pinned, freebsd_man).as_ref()?;
            Inputs {
                roots,
                prototypes,
                external,
                pinned,
            }
            .measured(names, library, &others)
        });
        lock(progressed).push(library.clone());
        lock(kept).insert(library.clone(), (*key, m));
    }
}

/// The media type a file of the site is served as, by its extension.
pub fn content_type(path: &str) -> &'static str {
    match path.rsplit_once('.').map_or("", |(_, e)| e) {
        "html" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "json" => "application/json",
        "gz" => "application/gzip",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        _ => "text/plain; charset=utf-8",
    }
}
