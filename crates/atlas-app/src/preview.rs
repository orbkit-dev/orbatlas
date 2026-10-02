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

use atlas_generate::manuals::{Declared, Manual, Read};
use atlas_generate::names_dir::{Edited, NamesDir};
use atlas_generate::reader::{Fixed, Part, Paths, Site};

/// What a preview is generated from now: the project's trees, the pinned inputs, the names edited
/// and the revision of every library open.
pub struct Given<'a> {
    pub paths: &'a Paths,
    pub pinned: &'a atlas_generate::Pinned,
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

/// What the preview keeps between queries.
#[derive(Default)]
pub struct Preview {
    roots: Option<Result<Vec<atlas_generate::roots::Root>, String>>,
    docs: Option<Result<atlas_external::freebsd_doc::Docs, String>>,
    fixed: Option<Result<Fixed, String>>,
    availability: Option<Result<String, String>>,
    /// The headers' archive, by a hash of what it holds: made again only when a header changes.
    archive: Option<(u64, Result<Vec<u8>, String>)>,
    libs: BTreeMap<String, Lib>,
    /// Each library read again, in order: what a test counts.
    pub generated: Vec<String>,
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

    fn docs(&mut self, g: &Given) -> Result<atlas_external::freebsd_doc::Docs, String> {
        kept(&mut self.docs, || {
            atlas_external::freebsd_doc::Docs::load(&g.pinned.trees, &g.paths.freebsd_man)
        })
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
            Some(&docs),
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

    fn part(&mut self, g: &Given, library: &str) -> Result<Part, String> {
        let sig = signature(&self.declared(g)?);
        if let Some((s, p)) = &self.lib(g, library).part {
            if *s == sig {
                return p.clone();
            }
        }
        let manuals = self.manuals(g, library)?;
        let names = g.names();
        let p = {
            let fixed = self.fixed(g)?;
            atlas_generate::reader::part(
                fixed,
                names,
                &g.paths.external,
                g.pinned,
                library,
                manuals,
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
        let mut parts = Vec::new();
        for library in &libraries {
            parts.push(self.part(g, library)?);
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
        )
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
        _ => "text/plain; charset=utf-8",
    }
}
