// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A function's cross-references (ps4-abi ABI-65, doc-5 §3.5): every site that calls it, each with whether a
//! ceiling run reached it, and a caller's code at the call, read only, with what the run saw there.
//! The index is atlas-measure's `xrefs`, built on first use and cached outside the repository. ⚠ Nothing
//! here is written anywhere: a caller's code, like the function's own, is shown and dropped.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;

use atlas_choices::see_also::callers::SharedCaller;
use atlas_decomp::listing::{Line, Naming};
use atlas_measure::xrefs::{self, Index, Run, Site};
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
    atlas_decomp::listing::list_range(&listed, start, end, naming)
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
    /// In the library's own image.
    pub own: bool,
    /// A ceiling run reached the site.
    pub reached: bool,
    /// The site as one line: `● run  system libX.sprx fn_1234 0x1240 call (own image)`.
    pub text: String,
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
}

impl Xrefs {
    pub fn new(config: Config) -> Xrefs {
        Xrefs {
            config,
            index: None,
            runs: None,
            callers: None,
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
        let image = &session.measured()["image"];
        let firmware = image["firmware"].as_str().unwrap_or("").to_string();
        let platform = image["platform"]
            .as_str()
            .unwrap_or(atlas_format::conventions::DEFAULT_PLATFORM)
            .to_string();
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
        let rows = index
            .of(nid, Some(&library))
            .into_iter()
            .map(|s| {
                let image = &index.images[s.image as usize];
                let function = s.function().map_or_else(
                    || "no function".to_string(),
                    |(f, _)| function_name(&labels_in(&own_image, &labels, image), f),
                );
                let reached = matches!(xrefs::run_at(index, s, nid, &files), Run::Reached { .. });
                Row {
                    site: *s,
                    corpus: image.corpus.clone(),
                    image: image.label.clone(),
                    at: s.at,
                    class: s.class.name().to_string(),
                    own: s.own,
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

#[cfg(test)]
mod tests {
    use super::*;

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
