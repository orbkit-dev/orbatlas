// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-51: an orbdata pull request reviewed, as atlas-api's Review job. The job fetches it apart
//! from the working tree ([`git`]), reads what it changes entry by entry ([`entries`]), opens each
//! side as a project of its own, read only (an [`App`] each: one path for the check, the
//! generation and the C), runs the checks ([`checks`]) and says a verdict. Finishing the job keeps
//! the review in the project's session; a change opened is answered from the two sides then, its
//! function's header, manual page and C before and after.
//!
//! ⚠ What the pull request holds is never run: git runs no hook and checks nothing out, nothing
//! of it is built, and what is read of it is read by the readers the check reads.

mod checks;
mod entries;
pub(crate) mod git;
pub(crate) mod lines;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use atlas_api::{
    Atlas, DiffKind, DiffLine, Outcome, Review, ReviewChange, ReviewCheck, ReviewDetail, Verdict,
};

use crate::api::App;
use crate::commands::jobs::Place;
use crate::launch::Inputs;

/// The directory under the home where reviews are fetched and laid out.
pub const CACHE: &str = ".cache/orbatlas-review";

/// What a review job is given when it starts: the pull request, and where the project, its store
/// and the review cache are.
pub(crate) struct Ask {
    pub pr: String,
    pub place: Place,
    /// The project's inputs: each side is opened with them, at its own root.
    pub inputs: Inputs,
    pub cache: PathBuf,
}

/// A review made: the answer, and the two sides open.
pub(crate) struct Made {
    pub review: Review,
    pub base: App,
    pub head: App,
    pub base_dir: PathBuf,
    pub head_dir: PathBuf,
}

/// A review the session holds: what the job made, and each change opened, kept.
pub(crate) struct Held {
    pub made: Made,
    details: RefCell<BTreeMap<usize, ReviewDetail>>,
}

impl Held {
    pub fn new(made: Made) -> Held {
        Held {
            made,
            details: RefCell::default(),
        }
    }

    pub fn review(&self) -> &Review {
        &self.made.review
    }
}

/// How many steps a review takes, as its progress counts them.
pub(crate) const STEPS: u32 = 6;

/// A side of the pull request opened as a project, read only: `library` open first (one it
/// measures), shown as `shown`.
fn open_side(inputs: &Inputs, dir: &Path, library: &str, shown: &str) -> Result<App, String> {
    let side = Inputs {
        root: dir.to_path_buf(),
        ..inputs.clone()
    };
    App::open(side, None, library, shown).map_err(|e| format!("the {shown} side: {e}"))
}

/// The library a side opens at: the first the pull request changes that it measures, else the
/// first it measures.
fn first_library(dir: &Path, changed: &std::collections::BTreeSet<String>) -> Option<String> {
    let measured = atlas_generate::generate::measured_libraries(&dir.join("measured"));
    changed
        .iter()
        .find(|l| measured.contains(l))
        .cloned()
        .or_else(|| measured.into_iter().next())
}

/// The review of `ask.pr`: each step told to `line`, `step` told how many are done, `cancelled`
/// asked between them.
pub(crate) fn run(
    ask: &Ask,
    line: &mut dyn FnMut(String),
    step: &dyn Fn(u32),
    cancelled: &dyn Fn() -> bool,
) -> Result<Made, String> {
    let stop = || {
        if cancelled() {
            Err("cancelled".to_string())
        } else {
            Ok(())
        }
    };
    std::fs::create_dir_all(&ask.cache).map_err(|e| format!("the review cache: {e}"))?;
    let cache = ask
        .cache
        .canonicalize()
        .map_err(|e| format!("the review cache: {e}"))?;
    let sides = git::fetch(&ask.place.root, &ask.pr, &cache, line)?;
    step(1);
    stop()?;
    line(format!(
        "{} file(s) changed; reading names/, annotations/ and sets/ on each side",
        sides.files.len()
    ));
    let changed = entries::changes(&sides.base_dir, &sides.head_dir, &sides.files);
    step(2);
    stop()?;
    line("opening each side as a project, read only".into());
    let library = first_library(&sides.head_dir, &changed.libraries)
        .ok_or("the pull request's side measures no library")?;
    let base_library =
        first_library(&sides.base_dir, &changed.libraries).ok_or("the base measures no library")?;
    let mut inputs = ask.inputs.clone();
    // The sides' cross-references are kept apart from the project's.
    inputs.xrefs_cache = Some(cache.join("xrefs"));
    let base = open_side(&inputs, &sides.base_dir, &base_library, "base")?;
    let head = open_side(&inputs, &sides.head_dir, &library, "head")?;
    step(3);
    stop()?;
    let touched: Vec<String> = sides.files.iter().map(|f| f.path.clone()).collect();
    let refused: Vec<String> = sides
        .refused
        .iter()
        .filter(|r| touched.iter().any(|t| r.starts_with(&format!("{t}:"))))
        .cloned()
        .collect();
    let mut found: Vec<ReviewCheck> = vec![checks::files(&sides.files, &refused)];
    line("checking each side".into());
    found.push(checks::contradictions(
        (&base, &sides.base_dir),
        (&head, &sides.head_dir),
        &changed.libraries,
        &sides.files,
        &changed.unreadable,
    ));
    step(4);
    stop()?;
    line("generating include/ and man/ from each side".into());
    found.push(checks::generated(
        &checks::outputs(&base),
        &checks::outputs(&head),
    ));
    step(5);
    stop()?;
    line("measured/ and the console's runs".into());
    found.push(checks::measured(
        &sides.files,
        &sides.head_dir,
        &ask.place,
        cancelled,
        line,
    ));
    stop()?;
    found.push(checks::hardware(&sides.files, &sides.head_dir));
    step(6);
    let shown = |s: String| {
        s.replace(&format!("{}/", sides.head_dir.display()), "")
            .replace(&format!("{}/", sides.base_dir.display()), "")
            .replace(&cache.display().to_string(), "<review cache>")
    };
    for c in &mut found {
        c.said = shown(std::mem::take(&mut c.said));
        c.lines = std::mem::take(&mut c.lines)
            .into_iter()
            .map(shown)
            .collect();
    }
    let why: Vec<String> = found
        .iter()
        .filter(|c| c.outcome != Outcome::Pass)
        .map(|c| format!("{} {}: {}", c.check, c.outcome.words(), c.said))
        .collect();
    let verdict = if why.is_empty() {
        Verdict::Accept
    } else {
        Verdict::Reject { why }
    };
    let mut review = Review {
        pr: ask.pr.trim().to_string(),
        head: sides.head.clone(),
        base: sides.base.clone(),
        verdict,
        checks: found,
        changes: changed.changes,
        files: sides.files.clone(),
        summary: String::new(),
    };
    review.summary = summary(&review);
    line(review.verdict.words());
    Ok(Made {
        review,
        base,
        head,
        base_dir: sides.base_dir,
        head_dir: sides.head_dir,
    })
}

/// The review as text to copy: the verdict, each check, and a note per change.
pub fn summary(r: &Review) -> String {
    let mut out = vec![
        format!(
            "Review of {}: base {} (the merge base), head {}",
            r.pr,
            git::short(&r.base),
            git::short(&r.head)
        ),
        format!("Verdict: {}", r.verdict.words()),
        String::new(),
        "Checks:".to_string(),
    ];
    for c in &r.checks {
        out.push(format!("  [{}] {}: {}", c.outcome.words(), c.check, c.said));
        if c.outcome != Outcome::Pass {
            out.extend(c.lines.iter().map(|l| format!("      {l}")));
        }
    }
    out.push(String::new());
    out.push(format!("Changes ({}):", r.changes.len()));
    let mut library = None;
    for c in &r.changes {
        if library != Some(&c.library) {
            out.push(format!("  {}", c.library));
            library = Some(&c.library);
        }
        out.push(format!(
            "    {} {}: {}",
            c.kind.words(),
            c.subject,
            c.state.words()
        ));
        for f in &c.fields {
            let side = |s: &Option<String>| s.clone().unwrap_or_else(|| "(none)".into());
            out.push(format!(
                "      {}: {} -> {}",
                f.field,
                side(&f.before),
                side(&f.after)
            ));
        }
        for s in &c.sources {
            out.push(format!("      source: {s}"));
        }
    }
    out.push(String::new());
    out.push(
        "Reviewed locally by orbatlas: the pull request was read and checked, nothing of it was \
         run."
            .to_string(),
    );
    let mut text = out.join("\n");
    text.push('\n');
    text
}

/// The C of `f` on a side, as lines of text; why not, where it has none.
fn c_of(side: &App, f: &atlas_api::FunctionId) -> Result<Vec<String>, String> {
    let c = side
        .function_c(side.revision(), f)
        .map_err(|r| r.to_string())?;
    Ok(c.lines
        .iter()
        .map(|l| l.tokens.iter().map(|t| t.text.as_str()).collect::<String>())
        .collect())
}

impl Held {
    /// Change `id` opened: its library's headers and its function's manual page compared, and its
    /// function's C on each side. Read once, then kept.
    pub fn detail(&self, id: usize) -> Result<ReviewDetail, String> {
        if let Some(d) = self.details.borrow().get(&id) {
            return Ok(d.clone());
        }
        let change = self
            .made
            .review
            .changes
            .get(id)
            .ok_or_else(|| format!("the review has no change {id}"))?;
        let d = self.detail_of(change);
        self.details.borrow_mut().insert(id, d.clone());
        Ok(d)
    }

    fn detail_of(&self, change: &ReviewChange) -> ReviewDetail {
        let (base, head) = (&self.made.base, &self.made.head);
        let mut notes = Vec::new();
        let library = change.library.rsplit('/').next().unwrap_or(&change.library);
        let headers = |side: &App| {
            side.with_preview(|p, g| {
                let tree = atlas_generate::platform::Target::of_dir(&g.paths.measured);
                p.headers(g, library).map(|h| (tree, h))
            })
            .map_err(|r| r.to_string())
            .and_then(|h| h)
        };
        let word = change
            .subject
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .to_string();
        let mut header = Vec::new();
        match (headers(base), headers(head)) {
            (Ok((_, b)), Ok((tree, h))) => {
                let mut names: Vec<&String> = b.keys().collect();
                for n in h.keys() {
                    if !names.contains(&n) {
                        names.push(n);
                    }
                }
                for n in names {
                    let (x, y) = (
                        b.get(n).map_or("", String::as_str),
                        h.get(n).map_or("", String::as_str),
                    );
                    let d = lines::mentioning(lines::diff(x, y, 3), &word);
                    if !d.is_empty() {
                        header.push(DiffLine {
                            kind: DiffKind::Skipped,
                            text: format!("include/{}", tree.header(n)),
                        });
                        header.extend(d);
                    }
                }
                if header.is_empty() {
                    notes.push(format!("{library}'s headers are the same on both sides"));
                }
            }
            (b, h) => {
                for (side, r) in [("base", b), ("pull request", h)] {
                    if let Err(e) = r {
                        notes.push(format!("the {side}'s headers: {e}"));
                    }
                }
            }
        }
        let mut manual = Vec::new();
        let mut c = Vec::new();
        if let Some(f) = &change.function {
            let page = |side: &App| -> Option<String> {
                side.with_preview(|p, g| p.manuals(g, library))
                    .ok()?
                    .ok()?
                    .into_iter()
                    .find(|m| m.nid == f.function)
                    .map(|m| m.text)
            };
            match (page(base), page(head)) {
                (None, None) => {
                    notes.push("no manual page is generated for it on either side".into())
                }
                (b, h) => {
                    manual = lines::diff(b.as_deref().unwrap_or(""), h.as_deref().unwrap_or(""), 3);
                    if manual.is_empty() {
                        notes.push("its manual page is the same on both sides".into());
                    }
                }
            }
            let shown = |dir: &Path, l: Vec<String>| -> Vec<String> {
                let d = format!("{}/", dir.display());
                l.into_iter().map(|x| x.replace(&d, "")).collect()
            };
            let mut c_side = |side: &App, dir: &Path, name: &str| match c_of(side, f) {
                Ok(l) => Some(shown(dir, l).join("\n")),
                Err(e) => {
                    notes.push(format!("the {name}'s C: {e}"));
                    None
                }
            };
            let before = c_side(base, &self.made.base_dir, "base");
            let after = c_side(head, &self.made.head_dir, "pull request");
            if before.is_some() || after.is_some() {
                c = lines::diff(
                    before.as_deref().unwrap_or(""),
                    after.as_deref().unwrap_or(""),
                    3,
                );
                if c.is_empty() && before.is_some() && after.is_some() {
                    notes.push("its C is the same on both sides".into());
                }
            }
        } else {
            notes.push(format!(
                "a {} is of no one function: its header is shown",
                change.kind.words()
            ));
        }
        ReviewDetail {
            change: change.id,
            header,
            manual,
            c,
            notes,
        }
    }
}
