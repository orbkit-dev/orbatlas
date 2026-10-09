// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The live preview (ATL-17): a library's headers, manual pages and site pages generated from the
//! session's names as they are now, unsaved edits included, by atlas-generate's own code (what
//! `atlas-cli generate`, `manuals` and `site` run), read in memory and written nowhere.
//!
//! Each library's part is kept by the revision of its names and generated again only when that
//! changes, and its pages also when the functions every library declares change. What never
//! depends on names/ (the roots, FreeBSD's descriptions, the libc report, the availability) is
//! read once. docs/preview.md.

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

/// One library's progress: how many rows it has and their mean percentage, or why the generator
/// refuses to compute it.
#[derive(Clone, Debug, PartialEq)]
pub enum Progress {
    Shown { entries: usize, mean_percent: f64 },
    Refused(String),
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
    part: Option<(u64, Result<Part, String>)>,
}

/// FreeBSD's pages kept by the key of the transposition they read: what a trial sets aside and
/// puts back (ATL-55.4).
pub type KeptDocs = Option<(u64, Result<Arc<atlas_external::freebsd_doc::Docs>, String>)>;

impl Preview {
    /// The pages kept now, to [`Preview::put_back`] after an edit tried.
    pub fn kept(&self) -> KeptDocs {
        self.docs.clone()
    }

    /// The pages as [`Preview::kept`] found them: what a trial read for names of its own, which no
    /// later query reads, gone.
    pub fn put_back(&mut self, docs: KeptDocs) {
        self.docs = docs;
    }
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
    availability: Option<Result<String, String>>,
    /// The headers' archive, by a hash of what it holds: made again only when a header changes.
    archive: Option<(u64, Result<Vec<u8>, String>)>,
    libs: BTreeMap<String, Lib>,
    /// Each library read again, in order: what a test counts.
    pub generated: Vec<String>,
    /// Each library whose progress was computed again, in order (ATL-31): what a test counts.
    pub progressed: Arc<Mutex<Vec<String>>>,
}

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
            atlas_generate::roots::of_platform(
                &g.paths.measured,
                atlas_format::conventions::REFERENCE,
            )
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

    fn read(&mut self, g: &Given, library: &str) -> Result<&Read, String> {
        let roots = self.roots(g)?;
        let fresh = self.lib(g, library).read.is_none();
        if fresh {
            self.generated.push(library.to_string());
            let read = atlas_generate::manuals::read_library(
                g.names(),
                &roots,
                &g.paths.external,
                library,
            )
            .map_err(|r| r.0);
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
                        summary.libraries.insert(
                            library.clone(),
                            Progress::Shown {
                                entries: m.1.library.queued(),
                                mean_percent: m.1.library.mean_percent(),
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
        self.transpositions.settle();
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

    /// `library`'s headers as `atlas-cli generate --library <library>` writes them, by file name.
    pub fn headers(
        &mut self,
        g: &Given,
        library: &str,
    ) -> Result<BTreeMap<String, String>, String> {
        if let Some(h) = &self.lib(g, library).headers {
            return h.clone();
        }
        let roots = self.roots(g)?;
        let docs = self.docs(g)?;
        let h = atlas_generate::generate::generate_roots(
            g.names(),
            &roots,
            Some(&g.paths.external),
            Some(&*docs),
            g.pinned.headers(),
            &[library.to_string()],
        )
        .map_err(|r| r.0);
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
                match atlas_generate::compile::compile_alone(&g.pinned.bin, &files, &header) {
                    Ok(Ok(count)) => atlas_api::Asserts::Hold { count, by },
                    Ok(Err((count, error))) => atlas_api::Asserts::Fail { count, by, error },
                    Err(why) => atlas_api::Asserts::NotRun { why },
                }
            }
        };
        self.lib(g, library).asserts = Some(a.clone());
        a
    }

    /// `library`'s manual pages as `atlas-cli manuals` writes them.
    pub fn manuals(&mut self, g: &Given, library: &str) -> Result<Vec<Manual>, String> {
        let declared = self.declared(g)?;
        let sig = signature(&declared);
        if let Some((s, m)) = &self.lib(g, library).manuals {
            if *s == sig {
                return m.clone();
            }
        }
        let docs = self.docs(g)?;
        let names = g.names();
        let pages = atlas_generate::manuals::Pages {
            names,
            external: &g.paths.external,
            docs: &docs,
            headers: g.pinned.headers(),
            declared: &declared,
        };
        let m = atlas_generate::manuals::library_manuals(&pages, self.read(g, library)?)
            .map_err(|r| r.0);
        self.lib(g, library).manuals = Some((sig, m.clone()));
        m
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

    /// The headers as `atlas-cli generate` writes them: every library's headers, and the
    /// availability of every measured export, which no names file changes.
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
        let roots = self.roots(g)?;
        let availability = kept(&mut self.availability, || {
            let newest = roots.last().ok_or("no root to read")?;
            let doc = atlas_generate::availability::availability(
                &roots,
                &atlas_generate::generate::measured_libraries(&newest.dir),
                Some(&g.paths.external),
                atlas_format::firmware::ROWS,
                atlas_format::conventions::DEFAULT_PLATFORM,
            )?;
            Ok(atlas_generate::availability::render(&doc))
        })?;
        out.insert(atlas_generate::availability::FILE.to_string(), availability);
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
        let include = atlas_generate::reader::include_of(&self.include(g)?);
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
