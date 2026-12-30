// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A function's cross-references (ps4-abi ABI-65, doc-5 §3.5): every site that calls it, each with whether a
//! ceiling run reached it, and a caller's code at the call, read only, with what the run saw there.
//! The index is atlas-measure's `xrefs`, built on first use and cached outside the repository. ⚠ Nothing
//! here is written anywhere: a caller's code, like the function's own, is shown and dropped.

mod function_graph;
pub(crate) use function_graph::FunctionGraph;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;

use atlas_choices::see_also::callers::SharedCaller;
use atlas_decomp::listing::{Line, Naming};
use atlas_measure::module_cache::ImageNames;
use atlas_measure::xrefs::{self, Index, Site};
use serde::Serialize;
use serde_json::Value;

use crate::Session;

/// The function `[start, end)` of `image` listed from its file, read only, which must still be the
/// bytes the index read.
pub fn caller_listing(
    image: &xrefs::Image,
    start: u64,
    end: u64,
    naming: &Naming,
) -> Result<Vec<Line>, String> {
    let raw = std::fs::read(&image.path).map_err(|e| format!("{}: {e}", image.path.display()))?;
    let found = atlas_shared::sha256(&raw);
    if found != image.sha256 {
        return Err(format!(
            "{} has changed since it was indexed (sha256 {found}, not {}): reopen the project to index it again",
            image.path.display(),
            image.sha256
        ));
    }
    let listed = atlas_image::image::Image::read(raw)
        .map_err(|e| format!("{}: {e}", image.path.display()))?;
    // Of this one function; an image is read again for each caller shown.
    let listed = std::sync::Arc::new(listed);
    let tables = atlas_decomp::tables::Tables::new(std::sync::Arc::clone(&listed), &[(start, end)]);
    let naming = Naming {
        tables: Some(&tables),
        ..naming.clone()
    };
    atlas_decomp::listing::list_range(&listed, start, end, &naming)
}

/// Where the index and the runs are read from.
#[derive(Debug, Clone)]
pub struct Config {
    /// The store whose modules are indexed, `<store>/<platform>/firmware/<firmware>` (ps4-abi
    /// decision-32, ATL-66.2).
    pub modules: PathBuf,
    /// The store whose corpora are indexed with them, `<store>/<platform>/callers` (a platform's
    /// callers only, ps4-abi decision-31); `None` indexes the system modules alone.
    pub corpora: Option<PathBuf>,
    /// Where each image's sites are kept, `~/.cache/ps4-abi-xrefs`; `None` keeps nothing.
    pub cache: Option<PathBuf>,
    /// `measured/`, whose `callers/<id>/<lib>.json` hold the runs in each corpus; `None` shows only
    /// the runs over the system modules, which the session's own measurement holds.
    pub measured_dir: Option<PathBuf>,
}

/// One site that calls the function.
#[derive(Debug, Clone, Serialize)]
pub struct Row {
    #[serde(skip)]
    pub site: Site,
    /// The corpus and the image, as the index names them.
    pub corpus: String,
    pub image: String,
    /// The function the site lies in: its label, `fn_<start>`, or `no function`.
    pub function: String,
    pub at: u64,
    pub class: String,
    /// In an image that exports the function itself.
    pub own: bool,
    /// In the image the library was measured from: the addresses there are the measurement's.
    #[serde(skip)]
    pub measured_image: bool,
    /// A ceiling run reached the site.
    pub reached: bool,
    /// The site as one line: `● run  system libX.sprx fn_1234 0x1240 call (own image)`.
    pub text: String,
}

impl Row {
    /// The site as the source form offers it (ATL-84): its corpus where it lies in one, not the
    /// system modules.
    pub fn offer(&self) -> crate::source_form::SiteOffer {
        crate::source_form::SiteOffer {
            label: self.text.clone(),
            corpus: (self.corpus != xrefs::SYSTEM).then(|| self.corpus.clone()),
            image: self.image.clone(),
            at: self.at,
        }
    }
}

/// Every site of a function.
#[derive(Debug, Clone, Serialize)]
pub struct Sites {
    /// The function as named: names/'s, else ps4libdoc's, else its NID.
    pub shown: String,
    pub library: String,
    pub rows: Vec<Row>,
    /// How long building the index took, when this call built it, and how many images it holds and
    /// how many of them came from the cache.
    pub built: Option<(f64, usize, usize)>,
}

impl Sites {
    /// `N site(s) of <name> (<library>) — ● a ceiling run reached it`.
    pub fn title(&self) -> String {
        format!(
            "{} site(s) of {} ({}) — ● a ceiling run reached it",
            self.rows.len(),
            self.shown,
            self.library
        )
    }
}

/// A caller's code at the call.
#[derive(Debug, Clone)]
pub struct Caller {
    pub title: String,
    /// What the ceiling run saw at the call, or that none reached it.
    pub run: Vec<String>,
    /// The caller's listing, or why there is none.
    pub lines: Result<Vec<Line>, String>,
    /// The line of the call.
    pub mark: Option<usize>,
}

impl Caller {
    /// The caller as plain text: the title, the run, then the listing with the call marked `▶`.
    pub fn text(&self) -> Vec<String> {
        let mut out = vec![self.title.clone()];
        out.extend(self.run.iter().cloned());
        out.push(String::new());
        match &self.lines {
            Err(e) => out.extend(e.lines().map(str::to_string)),
            Ok(lines) => out.extend(lines.iter().enumerate().map(|(i, l)| {
                let gutter = if Some(i) == self.mark { "▶ " } else { "  " };
                format!("{gutter}{}", l.text())
            })),
        }
        out
    }
}

/// The labels that hold in `image`: the library's, in the image it was measured from (`own_image`,
/// its sha256); none in any other, whose addresses they do not name.
fn labels_in(
    own_image: &str,
    labels: &BTreeMap<u64, String>,
    image: &xrefs::Image,
) -> BTreeMap<u64, String> {
    if is_own(own_image, image) {
        labels.clone()
    } else {
        BTreeMap::new()
    }
}

/// The platform and firmware `session`'s image was measured on.
fn place_of(session: &Session) -> (String, String) {
    let image = &session.measured()["image"];
    let platform = image["platform"]
        .as_str()
        .unwrap_or(atlas_format::conventions::DEFAULT_PLATFORM);
    let firmware = image["firmware"].as_str().unwrap_or("");
    (platform.to_string(), firmware.to_string())
}

/// Whether the name of `library` opens the code of `image` without a measurement. Where one is there,
/// the name opens the image measured, whichever file that is.
fn opens_unmeasured(
    session: &Session,
    names: &mut ImageNames,
    library: &str,
    image: &xrefs::Image,
) -> bool {
    session.with_library(library, |_| ()).is_none() && names.opens(library, &image.path)
}

/// Which of the libraries `could`, the names that an image may be known by, a site of the image is
/// shown under: the one that is measured from it, else the one whose code opens from it, else the
/// first.
fn library_of_image(
    could: &[String],
    mut measured: impl FnMut(&str) -> bool,
    mut opens: impl FnMut(&str) -> bool,
) -> String {
    let found = could.iter().find(|l| measured(l));
    let found = found.or_else(|| could.iter().find(|l| opens(l)));
    found.or(could.first()).cloned().unwrap_or_default()
}

/// Whether `image` is the library's own, the one it was measured from (`own_image`, its sha256).
fn is_own(own_image: &str, image: &xrefs::Image) -> bool {
    !own_image.is_empty() && image.sha256 == own_image
}

/// The function `start` of an image as a row or a title shows it: its label, or `fn_<start>`.
fn function_name(labels: &BTreeMap<u64, String>, start: u64) -> String {
    labels
        .get(&start)
        .cloned()
        .unwrap_or_else(|| format!("fn_{start:x}"))
}

/// Shared by indexed and image-scanned GUI call sites. Exports keep their existing name or NID;
/// internal labels belong to the exact annotations image, otherwise only a start is known.
pub(crate) fn caller_name(
    name: Option<&str>,
    nid: Option<&str>,
    labels: &BTreeMap<u64, String>,
    start: u64,
) -> String {
    match nid {
        Some(nid) => name.unwrap_or(nid).to_string(),
        None => function_name(labels, start),
    }
}

/// Each function of a library, by NID, to the callers that call it, each named as a caller's title
/// names it (`<corpus>/<image> <function>`): what SEE ALSO's shared caller is chosen from (ATL-63).
pub type Callers = BTreeMap<String, BTreeSet<String>>;

/// A caller as [`Callers`] names it: the function the site lies in, in its image of its corpus.
fn caller_id(image: &xrefs::Image, function: &str) -> String {
    format!("{}/{} {function}", image.corpus, image.label)
}

/// The callers read for a library, by the library, its own image and the labels naming its callers
/// in it, and the shared callers chosen from them for each function asked.
struct CallersRead {
    key: (String, String, BTreeMap<u64, String>),
    map: Callers,
    proposed: BTreeMap<String, Arc<Vec<SharedCaller>>>,
}

/// The run file of each corpus: its id, its path and its document.
type Runs = std::sync::Arc<Vec<(String, String, Value)>>;

/// The run files of every corpus, the sha256 of the library's own image, and its labels.
type Context = (Runs, String, BTreeMap<u64, String>);

/// The index, built on first use for the firmware the session's image was measured on.
pub struct Xrefs {
    config: Config,
    /// The index and the firmware it was built for, once built.
    index: Option<((String, String), Result<Index, String>)>,
    /// The run files of the library they were read for, by its image's sha256 (ATL-38): read once,
    /// not for every site listed; measured/ changed under the session opens another workbench.
    runs: Option<((String, String), Runs)>,
    /// The callers of the library's functions and what was chosen from them (ATL-63).
    callers: Option<CallersRead>,
    /// atl-107.91: the library names that open the system images, for the platform and firmware
    /// they were read for.
    names: Option<((String, String), ImageNames)>,
}

impl Xrefs {
    /// The store whose caller corpora are indexed, where one is (ATL-84: a corpus source is held
    /// to it).
    pub fn store(&self) -> Option<&std::path::Path> {
        self.config.corpora.as_deref()
    }

    pub fn new(config: Config) -> Xrefs {
        Xrefs {
            config,
            index: None,
            runs: None,
            callers: None,
            names: None,
        }
    }

    /// The names of the system images of the platform and firmware `session`'s image was measured
    /// on, taken out with what was read of them; the caller puts them back in [`Self::names`].
    fn names_of(&mut self, session: &Session) -> ((String, String), ImageNames) {
        let key = place_of(session);
        match self.names.take() {
            Some((k, names)) if k == key => (k, names),
            _ => {
                let names = ImageNames::new(&self.config.modules, &key.0, &key.1);
                (key, names)
            }
        }
    }

    /// The index for `platform` at `firmware`, built on first use, and how long building took when
    /// it was built. The system modules are the store's `modules`; the corpora, `corpora`'s, are
    /// the same platform's.
    fn index(&mut self, platform: &str, firmware: &str) -> Result<(&Index, Option<f64>), String> {
        let mut took = None;
        let key = (platform.to_string(), firmware.to_string());
        if self.index.as_ref().is_none_or(|(k, _)| *k != key) {
            let started = std::time::Instant::now();
            let built = atlas_image::sce::Platform::named(platform)
                .ok_or_else(|| format!("{platform:?} is not a platform"))
                .and_then(|p| {
                    xrefs::sources(
                        &self.config.modules,
                        p,
                        firmware,
                        self.config.corpora.as_deref(),
                    )
                })
                .map(|s| Index::build(&s, self.config.cache.as_deref()));
            took = Some(started.elapsed().as_secs_f64());
            self.index = Some((key, built));
        }
        match &self.index {
            Some((_, Ok(index))) => Ok((index, took)),
            Some((_, Err(e))) => Err(e.clone()),
            None => Err("no index".into()),
        }
    }

    /// The runs, the library's own image and its labels, for `session`.
    fn context(&mut self, session: &Session) -> Result<Context, String> {
        let measured = session.measured();
        let library = measured["library"].as_str().unwrap_or("");
        let own_image = measured["image"]["sha256"]
            .as_str()
            .unwrap_or("")
            .to_string();
        let key = (library.to_string(), own_image.clone());
        let files = match &self.runs {
            Some((k, files)) if *k == key => files.clone(),
            _ => {
                let corpora = match self.config.measured_dir.as_deref() {
                    Some(dir) => atlas_generate::inputs::read_corpora(dir, library)?,
                    None => Vec::new(),
                };
                let files = Runs::new(xrefs::run_files(measured, corpora));
                self.runs = Some((key, files.clone()));
                files
            }
        };
        Ok((files, own_image, session.labels_of(session.measured())))
    }

    /// The index for the platform and firmware `session`'s image was measured on.
    fn index_of(&mut self, session: &Session) -> Result<(&Index, Option<f64>), String> {
        let (platform, firmware) = place_of(session);
        self.index(&platform, &firmware)
    }

    /// Each function `session`'s current library measures, by NID, to the callers whose sites
    /// call it (ATL-63), a caller named as its code's title names it; a site in no function is
    /// no caller. Read once for the library and the labels that name its callers, from the index
    /// [`Self::sites`] lists, so an edit that leaves them is answered from what was read.
    fn callers(&mut self, session: &Session) -> Result<&mut CallersRead, String> {
        let (_, own_image, labels) = self.context(session)?;
        let key = (session.library().to_string(), own_image, labels);
        if self.callers.as_ref().is_none_or(|c| c.key != key) {
            let (index, _) = self.index_of(session)?;
            let (library, own_image, labels) = (&key.0, &key.1, &key.2);
            let none = BTreeMap::new();
            let mut named: BTreeMap<(u32, u64), String> = BTreeMap::new();
            let mut map = Callers::new();
            for nid in session.measured()["functions"]
                .as_object()
                .into_iter()
                .flat_map(|f| f.keys())
            {
                let mut set = BTreeSet::new();
                for s in index.sites.get(nid).into_iter().flatten() {
                    if index.library(s).is_some_and(|l| l != library) {
                        continue;
                    }
                    let Some((start, _)) = s.function() else {
                        continue;
                    };
                    let id = named.entry((s.image, start)).or_insert_with(|| {
                        let image = &index.images[s.image as usize];
                        let labels = if is_own(own_image, image) {
                            labels
                        } else {
                            &none
                        };
                        caller_id(image, &function_name(labels, start))
                    });
                    set.insert(id.clone());
                }
                map.insert(nid.clone(), set);
            }
            self.callers = Some(CallersRead {
                key,
                map,
                proposed: BTreeMap::new(),
            });
        }
        self.callers.as_mut().ok_or_else(|| "no callers".into())
    }

    /// The functions of `session`'s current library that share a caller with `nid`, the narrowest
    /// shared caller named, most shared first (`atlas_choices::see_also::callers`, ATL-63): every
    /// one, uncut, for SEE ALSO to keep those it may name. Chosen once per function for the
    /// callers read.
    pub fn shared_callers(
        &mut self,
        session: &Session,
        nid: &str,
    ) -> Result<Arc<Vec<SharedCaller>>, String> {
        let read = self.callers(session)?;
        if let Some(p) = read.proposed.get(nid) {
            return Ok(Arc::clone(p));
        }
        let p = Arc::new(atlas_choices::see_also::callers::shared_caller_proposals(
            nid,
            &read.map,
            usize::MAX,
        ));
        read.proposed.insert(nid.to_string(), Arc::clone(&p));
        Ok(p)
    }

    /// Every site of `nid` of `session`'s current library, or why there is none.
    pub fn sites(&mut self, session: &Session, nid: &str) -> Result<Sites, String> {
        let library = session.library().to_string();
        let (files, own_image, labels) = self.context(session)?;
        let (index, took) = self.index_of(session)?;
        let shown = session
            .functions()
            .into_iter()
            .find(|r| r.nid == nid)
            .and_then(|r| r.name)
            .or_else(|| session.known_name(nid).map(|k| k.name.clone()))
            .unwrap_or_else(|| nid.to_string());
        let runs = xrefs::RunsOf::new(nid, &files);
        let rows = index
            .of(nid, Some(&library))
            .into_iter()
            .map(|s| {
                let image = &index.images[s.image as usize];
                let function = s.function().map_or_else(
                    || "no function".to_string(),
                    |(f, _)| function_name(&labels_in(&own_image, &labels, image), f),
                );
                let reached = matches!(runs.at(index, s), xrefs::RunAt::Reached { .. });
                Row {
                    site: *s,
                    corpus: image.corpus.clone(),
                    image: image.label.clone(),
                    at: s.at,
                    class: s.class.name().to_string(),
                    own: s.own,
                    measured_image: is_own(&own_image, image),
                    reached,
                    text: format!(
                        "{:<5} {:<10} {} {function} {:#x} {}{}",
                        if reached { "● run" } else { "○" },
                        image.corpus,
                        image.label,
                        s.at,
                        s.class.name(),
                        if s.own { " (own image)" } else { "" }
                    ),
                    function,
                }
            })
            .collect();
        Ok(Sites {
            shown,
            library,
            rows,
            built: took.map(|t| (t, index.images.len(), index.cached)),
        })
    }

    /// ATL-84: every site of `nid` of `session`'s current library as the code view's Call sites
    /// lists it: by source (its own image, the other libraries of the store, each corpus), each
    /// site with what the measurement records there, or why it records nothing (no direct call,
    /// no run, left out for a relocation the sweep could not apply), and each image of a source
    /// the sweep did not run. Read from the index and the measurement; nothing is decompiled.
    pub fn call_sites(
        &mut self,
        session: &Session,
        nid: &str,
        function: &atlas_api::FunctionId,
    ) -> Result<atlas_api::CallSites, String> {
        use atlas_api::{CallSite, CorpusImage, CorpusKind, SiteGroup, SiteSource};
        let library = session.library().to_string();
        let (files, own_image, labels) = self.context(session)?;
        let (names_key, mut names_of) = self.names_of(session);
        let (index, _) = self.index_of(session)?;
        let runs = xrefs::RunsOf::new(nid, &files);
        let none = BTreeMap::new();

        // The groups: its own image, the other libraries, then each corpus measured, then any
        // corpus only the index holds.
        let mut groups = vec![
            SiteGroup {
                source: SiteSource::Own,
                name: None,
                sites: Vec::new(),
                not_run: Vec::new(),
            },
            SiteGroup {
                source: SiteSource::Libraries,
                name: None,
                sites: Vec::new(),
                not_run: Vec::new(),
            },
        ];
        let corpus_group = |corpus: &str, name: Option<String>| SiteGroup {
            source: SiteSource::Corpus {
                corpus: corpus.to_string(),
                kind: CorpusKind::of(corpus),
            },
            name,
            sites: Vec::new(),
            not_run: Vec::new(),
        };
        let group_of = |groups: &[SiteGroup], corpus: &str| {
            groups.iter().position(
                |g| matches!(&g.source, SiteSource::Corpus { corpus: c, .. } if c == corpus),
            )
        };
        // What each file says the sweep left out (ps4-abi ABI-95): sites by their id, and the images
        // it did not run.
        let mut excluded: BTreeMap<(&str, &str), Vec<u64>> = BTreeMap::new();
        for (corpus, _, doc) in files.iter() {
            let record = if corpus == xrefs::SYSTEM {
                &doc["caller_relocations"]
            } else {
                if group_of(&groups, corpus).is_none() {
                    let name = doc["corpus"]["name"].as_str().map(str::to_string);
                    groups.push(corpus_group(corpus, name));
                }
                &doc["corpus"]["relocations"]
            };
            let at = if corpus == xrefs::SYSTEM {
                Some(1)
            } else {
                group_of(&groups, corpus)
            };
            for image in record["images"].as_array().into_iter().flatten() {
                if image["refused"] == true {
                    if let Some(g) = at {
                        groups[g].not_run.push(atlas_api::ImageNotRun {
                            image: image["image"].as_str().unwrap_or("?").to_string(),
                            nowhere: image["applied_nowhere"].as_u64().unwrap_or(0),
                        });
                    }
                }
                for e in image["excluded_sites"].as_array().into_iter().flatten() {
                    if let (Some(site), true) = (e["site"].as_str(), e["nid"] == nid) {
                        let read = e["read"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|a| a.as_str().and_then(atlas_format::conventions::address))
                            .collect();
                        excluded.insert((corpus.as_str(), site), read);
                    }
                }
            }
        }
        // The functions a library of the project measures, by their address: a caller there opens
        // as that library's function.
        let mut measured: BTreeMap<(String, PathBuf), Option<CallerImage>> = BTreeMap::new();
        for s in index.of(nid, Some(&library)) {
            let image = &index.images[s.image as usize];
            // A person's label names a function of the library's own image alone.
            // atl-107.91: an image that exports the function, and is not one of the library's
            // measured images, is another file of the same library: its addresses are its own.
            let in_own = is_own(&own_image, image)
                || s.own
                    && measured
                        .entry((library.clone(), image.path.clone()))
                        .or_insert_with(|| caller_image(session, &library, image))
                        .is_some();
            let names = if in_own { &labels } else { &none };
            let start = s.function().map(|(f, _)| f);
            let mut caller = start.map(|f| (function_name(names, f), f));
            let id = index.id(s);
            let record = match runs.at(index, s) {
                xrefs::RunAt::Reached { caller, .. } => record_of(caller),
                xrefs::RunAt::NotReached(missed) => {
                    let left_out = id
                        .as_deref()
                        .and_then(|id| excluded.get(&(image.corpus.as_str(), id)));
                    atlas_api::SiteRecord::NotReached(match (left_out, missed) {
                        (Some(read), _) => atlas_api::NotReached::Excluded { read: read.clone() },
                        (None, m) => not_reached(m),
                    })
                }
            };
            let kind = match s.class {
                atlas_image::callsites::Class::Call => atlas_api::SiteKind::Call,
                atlas_image::callsites::Class::Tail => atlas_api::SiteKind::Tail,
                atlas_image::callsites::Class::Indirect => atlas_api::SiteKind::Indirect,
                atlas_image::callsites::Class::Ref => atlas_api::SiteKind::Reference,
            };
            let fn_of = |start: u64| format!("fn_{start:x}");
            let (g, library_of, title, opens) = if image.corpus == xrefs::SYSTEM {
                let lib = if in_own {
                    library.clone()
                } else {
                    let could = names_of.libraries(&image.path);
                    let measures = |l: &str| {
                        measured
                            .entry((l.to_string(), image.path.clone()))
                            .or_insert_with(|| caller_image(session, l, image))
                            .is_some()
                    };
                    let opens = |l: &str| opens_unmeasured(session, &mut names_of, l, image);
                    library_of_image(&could, measures, opens)
                };
                let map = measured
                    .entry((lib.clone(), image.path.clone()))
                    .or_insert_with(|| caller_image(session, &lib, image))
                    .as_ref();
                // Navigation retains the export identity even when no name has been chosen.
                let export = start.and_then(|f| map.and_then(|m| m.exports.get(&f)));
                if let Some((shown, start)) = caller.as_mut() {
                    *shown = caller_name(
                        export.and_then(|(_, name)| name.as_deref()),
                        export.map(|(nid, _)| nid.as_str()),
                        map.map_or(&none, |m| &m.labels),
                        *start,
                    );
                }
                // The id opens the image that the site lies in, never another file of the library.
                let place = match map {
                    Some(m) => Some((lib.clone(), m.other.clone())),
                    None if opens_unmeasured(session, &mut names_of, &lib, image) => {
                        Some((lib.clone(), None))
                    }
                    None => names_of
                        .console_path(&image.path)
                        .map(|path| (atlas_api::SystemImage { path }.library(), None)),
                };
                let opens = start
                    .zip(place)
                    .map(|(f, (library, image))| atlas_api::FunctionId {
                        library,
                        function: export.map_or_else(|| fn_of(f), |(nid, _)| nid.clone()),
                        image,
                    });
                let g = if in_own { 0 } else { 1 };
                (g, Some((lib, map.is_some())), None, opens)
            } else {
                let g = match group_of(&groups, &image.corpus) {
                    Some(g) => g,
                    None => {
                        groups.push(corpus_group(&image.corpus, None));
                        groups.len() - 1
                    }
                };
                let at = CorpusImage {
                    corpus: image.corpus.clone(),
                    image: image.label.clone(),
                };
                let opens = start.map(|f| atlas_api::FunctionId::base(at.library(), fn_of(f)));
                (g, None, at.title(), opens)
            };
            groups[g].sites.push(CallSite {
                image: image.label.clone(),
                library: library_of,
                title,
                caller,
                caller_nid: opens
                    .as_ref()
                    .filter(|id| !id.function.starts_with("fn_"))
                    .map(|id| id.function.clone()),
                at: s.at,
                kind,
                record,
                opens,
            });
        }
        let problems = index.problems.clone();
        self.names = Some((names_key, names_of));
        Ok(atlas_api::CallSites {
            function: function.clone(),
            groups,
            problems,
        })
    }

    /// The row of `sites` that is the call site `id` of `corpus`, a usage line's sample call (ps4-abi ABI-54).
    pub fn find(&self, sites: &Sites, corpus: &str, id: &str) -> Option<usize> {
        let Some((_, Ok(index))) = &self.index else {
            return None;
        };
        sites
            .rows
            .iter()
            .position(|r| r.corpus == corpus && index.id(&r.site).as_deref() == Some(id))
    }

    /// The caller at `row`, listed from its image through `atlas_decomp::listing`, read only.
    pub fn caller(&mut self, session: &Session, nid: &str, row: &Row) -> Result<Caller, String> {
        let (files, own_image, all_labels) = self.context(session)?;
        let Some((_, Ok(index))) = &self.index else {
            return Err("no index: list the sites first".into());
        };
        let site = row.site;
        let image = &index.images[site.image as usize];
        let id = index.id(&site).unwrap_or_default();
        let run = xrefs::describe(&xrefs::run_at(index, &site, nid, &files), &id);
        let labels = labels_in(&own_image, &all_labels, image);
        let mut names = BTreeMap::new();
        if let Some(n) = session
            .functions()
            .into_iter()
            .find(|r| r.nid == nid)
            .and_then(|r| r.name)
            .or_else(|| session.known_name(nid).map(|k| k.name.clone()))
        {
            names.insert(nid.to_string(), n);
        }
        let lines = match site.function() {
            None => Err(format!(
                "{:#x} lies in no function .eh_frame lists, so there is nothing to list",
                site.at
            )),
            Some((start, end)) => caller_listing(
                image,
                start,
                end,
                &Naming {
                    image: atlas_image::image::Naming {
                        names,
                        labels: labels.clone(),
                        ..Default::default()
                    },
                    ..Default::default()
                },
            ),
        };
        let mark = lines
            .as_ref()
            .ok()
            .and_then(|l| l.iter().position(|l| l.address == Some(site.at)));
        Ok(Caller {
            title: format!(
                "{} — the call at {:#x}, from your own image, never saved",
                caller_id(
                    image,
                    &site
                        .function()
                        .map_or_else(String::new, |(f, _)| function_name(&labels, f))
                ),
                site.at
            ),
            run,
            mark,
            lines,
        })
    }
}

/// ATL-84: the functions a library measures, by their address: each NID, and its name there
/// from names/, else ps4libdoc's (the GUI's existing known-name fallback).
type Exports = BTreeMap<u64, (String, Option<String>)>;

struct CallerImage {
    /// The image's name in the measurement, where it is not the library's base image: an id
    /// without it means the base image.
    other: Option<String>,
    exports: Exports,
    labels: BTreeMap<u64, String>,
}

/// Chosen names and labels of this exact project image at the selected firmware.
fn caller_image(session: &Session, library: &str, image: &xrefs::Image) -> Option<CallerImage> {
    let (exports, measured, other) = session.with_library(library, |l| {
        let complete = std::iter::once(&l.measured)
            .chain(l.older.iter().map(|(_, m)| m))
            .find(|m| m["image"]["firmware"] == session.selection().firmware)?;
        let measured = crate::code::measured_image(complete, &image.label)
            .ok()?
            .into_owned();
        if measured["image"]["sha256"] != image.sha256 {
            return None;
        }
        let named: BTreeMap<String, String> = atlas_choices::entries::Names::functions_of(&l.names)
            .into_iter()
            .map(|e| (e.nid(), e.function))
            .collect();
        let name_of = |nid: &String| {
            let known = || l.known.get(nid).map(|k| k.name.clone());
            named.get(nid).cloned().or_else(known)
        };
        let name = crate::code::record_image(&measured, &Value::Null);
        let base = crate::code::record_image(complete, &Value::Null);
        let other = (name != base).then(|| name.to_string());
        let mut exports: Exports = measured["functions"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(nid, r)| {
                let at = r["address"]
                    .as_str()
                    .and_then(atlas_format::conventions::address)?;
                Some((at, (nid.clone(), name_of(nid))))
            })
            .collect();
        if other.is_some() {
            // The measurement has no address here of an export that the base image has too. The
            // image's own table has it, and an export's id is its NID.
            let read = std::fs::read(&image.path).map_err(|e| e.to_string());
            let read = read.and_then(atlas_image::sce::unwrap_self);
            if let Ok(binary) = read.and_then(atlas_image::image::Image::read) {
                for (at, nids) in binary.exports() {
                    let measured = |nid: &&String| {
                        complete["functions"].get(nid.as_str()).is_some()
                            && binary.export_address(nid) == Some(*at)
                    };
                    if let Some(nid) = nids.iter().filter(measured).min() {
                        exports.insert(*at, (nid.clone(), name_of(nid)));
                    }
                }
            }
        }
        Some((exports, measured, other))
    })??;
    Some(CallerImage {
        other,
        exports,
        labels: session.labels_of(&measured),
    })
}

/// ATL-84: what a run recorded at a site (its `callers[]` entry), as atlas-api carries it: each
/// argument register the caller wrote (one it left as the run found it is no argument it set),
/// with whether it held an address or zero; the result's first use; whether the site counts.
fn record_of(caller: &Value) -> atlas_api::SiteRecord {
    use atlas_api::{ArgumentAt, Extension, ResultAt, WrittenBy};
    let address = |v: &Value| v.as_str().and_then(atlas_format::conventions::address);
    let flag = |key: &str, p: usize| caller[key][p].as_bool() == Some(true);
    let arguments = (0..6)
        .filter_map(|p| {
            let w = &caller["arg_writers"][p];
            let written = match w["by"].as_str()? {
                "instruction" => WrittenBy::Instruction {
                    at: address(&w["at"])?,
                    bits: u32::try_from(w["bits"].as_u64()?).ok()?,
                    from: w["source_bits"]
                        .as_u64()
                        .and_then(|b| u32::try_from(b).ok()),
                },
                "callee" => WrittenBy::Callee {
                    call: address(&w["call_at"])?,
                },
                _ => return None,
            };
            Some(ArgumentAt {
                position: p as u32,
                written,
                address: flag("arg_address", p),
                zero: flag("arg_zero", p),
            })
        })
        .collect();
    let u = &caller["result_use"];
    let result = match u["by"].as_str() {
        Some("read") => address(&u["at"]).map(|at| ResultAt::Read {
            at,
            bits: u["bits"].as_u64().unwrap_or(0) as u32,
            extend: match u["extend"].as_str() {
                Some("sign") => Some(Extension::Sign),
                Some("zero") => Some(Extension::Zero),
                _ => None,
            },
            address: u["address"] == true,
        }),
        Some("overwritten") => address(&u["at"]).map(|at| ResultAt::Overwritten { at }),
        Some("returned") => address(&u["at"]).map(|at| ResultAt::Returned { at }),
        Some("call_before") => address(&u["call_at"]).map(|call| ResultAt::CallFirst { call }),
        _ => None,
    };
    atlas_api::SiteRecord::Reached {
        arguments,
        result,
        counted: caller["accepted"] == true,
    }
}

/// Why no run is recorded at a site, as atlas-api carries it.
fn not_reached(m: xrefs::Missed) -> atlas_api::NotReached {
    use atlas_api::NotReached;
    match m {
        xrefs::Missed::NotACall(_) => NotReached::NotACall,
        xrefs::Missed::NoFunction => NotReached::NoFunction,
        xrefs::Missed::NoFile { .. } => NotReached::NotMeasured,
        xrefs::Missed::OtherImage { recorded, .. } => NotReached::OtherImage { sha256: recorded },
        xrefs::Missed::NotRecorded { .. } => NotReached::NotRecorded,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names read for one firmware are not the next one's. The control is the same firmware
    /// asked again, whose names are kept.
    #[test]
    fn the_names_of_the_images_are_of_the_firmware_asked_for() {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let store = dir.join("store");
        let session = |firmware: &str| {
            Session::from_parts(
                crate::NamesPath::new(dir.join("names/libSynthetic.yaml")).expect("a names path"),
                serde_json::json!({"library": "libSynthetic", "functions": {}, "structures": {},
                    "image": {"firmware": firmware, "platform": "ps5", "name": "a.sprx",
                        "source_path": "/system/common/lib/a.sprx", "sha256": "a".repeat(64)}}),
                None,
            )
            .expect("a session")
        };
        let file = |firmware: &str| {
            let root = atlas_measure::module_cache::firmware_dir(&store, "ps5", firmware);
            root.join("system/common/lib/a.sprx")
        };
        let mut x = Xrefs::new(Config {
            modules: store.clone(),
            corpora: None,
            cache: None,
            measured_dir: None,
        });
        for (asked, other) in [("2.00", "1.00"), ("2.00", "1.00"), ("1.00", "2.00")] {
            let (key, names) = x.names_of(&session(asked));
            assert_eq!(("ps5", asked), (key.0.as_str(), key.1.as_str()));
            assert!(names.console_path(&file(asked)).is_some(), "{asked}");
            assert!(names.console_path(&file(other)).is_none(), "{asked}");
            x.names = Some((key, names));
        }
    }

    #[test]
    fn an_image_with_several_libraries_is_shown_under_the_one_measured_from_it() {
        let could = ["libA", "libB", "libC"].map(String::from);
        let is = |name: &'static str| move |l: &str| l == name;
        assert_eq!("libC", library_of_image(&could, is("libC"), is("libB")));
        // The controls: none is measured from it, and the name of none opens it.
        assert_eq!("libB", library_of_image(&could, |_| false, is("libB")));
        assert_eq!("libA", library_of_image(&could, |_| false, |_| false));
    }

    #[test]
    fn export_caller_uses_names_and_internal_caller_uses_annotations_with_removal_controls() {
        let labels = BTreeMap::from([(0x100, "internal_label".into())]);
        assert_eq!(
            caller_name(Some("chosen_export"), Some("export-nid"), &labels, 0x100),
            "chosen_export"
        );
        assert_eq!(
            caller_name(None, Some("export-nid"), &labels, 0x100),
            "export-nid",
            "control: removing the name preserves the NID, never an address or annotation"
        );
        assert_eq!(caller_name(None, None, &labels, 0x100), "internal_label");
        assert_eq!(
            caller_name(None, None, &BTreeMap::new(), 0x100),
            "fn_100",
            "control: removing the internal annotation exposes the address name"
        );
    }

    fn image(sha256: &str) -> xrefs::Image {
        xrefs::Image {
            corpus: "system".into(),
            label: "libkernel.sprx".into(),
            path: PathBuf::from("libkernel.sprx"),
            sha256: sha256.into(),
        }
    }

    /// ps4-abi ABI-76: a caller in the library's own image is shown by its label; the controls, the same
    /// address in another image and an unlabelled address in the own image, stay `fn_<address>`.
    #[test]
    fn a_label_names_a_caller_in_the_own_image_only() {
        let labels = BTreeMap::from([(0x30db0, "mutex_destroy_common".to_string())]);
        let own = "a".repeat(64);
        let in_own = labels_in(&own, &labels, &image(&own));
        assert_eq!("mutex_destroy_common", function_name(&in_own, 0x30db0));
        assert_eq!("fn_30dc0", function_name(&in_own, 0x30dc0));
        let other = labels_in(&own, &labels, &image(&"b".repeat(64)));
        assert_eq!("fn_30db0", function_name(&other, 0x30db0));
        // An image the index could not read has no sha256, and none matches it.
        assert!(labels_in("", &labels, &image("")).is_empty());
    }
}
