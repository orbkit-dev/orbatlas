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
pub(crate) mod choices;
pub(crate) mod commit;
mod entries;
#[cfg(test)]
mod history_tests;
pub(crate) mod listing;
pub(crate) mod live;
#[cfg(test)]
mod live_tests;
pub(crate) mod marks;
#[cfg(test)]
mod ownership_tests;
pub(crate) mod pulls;
pub use marks::{returned, Returned, ReturnedWork};
pub(crate) mod git;
pub(crate) mod lines;
pub(crate) mod mine;
mod sides;
mod turns;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};
use std::time::Duration;

use atlas_api::{Outcome, Review, ReviewChange, ReviewCheck, Verdict};

use crate::api::App;
use crate::commands::jobs::Place;
use crate::launch::Inputs;

/// The other platform a review checks beside PS4 where its files change (ATL-72).
const OTHER: &str = "ps5";

/// The directory under the home where reviews are fetched and laid out.
pub const CACHE: &str = ".cache/orbatlas-review";

/// What is reviewed: a pull request, or the working tree (ATL-72) with the session's unsaved
/// edits, which are not in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Of {
    Pull(String),
    WorkingTree { unsaved: Vec<String> },
}

/// What a review job is given when it starts: what it reviews, and where the project, its store
/// and the review cache are.
pub(crate) struct Ask {
    pub of: Of,
    pub place: Place,
    /// The project's inputs: each side is opened with them, at its own root.
    pub inputs: Inputs,
    pub cache: PathBuf,
    /// Who hosts the pull requests: asked which branch one merges into (atl-107.64).
    pub service: Service,
    /// The entries the list of pull requests read (atl-107.65).
    pub kept: pulls::Kept,
    /// How many reviews are being made: the list reads no history meanwhile (atl-107.65).
    pub reviewing: Arc<AtomicUsize>,
}

impl Ask {
    fn is_pull(&self) -> bool {
        matches!(self.of, Of::Pull(_))
    }
}

/// The project's pull request service, asked by the session and by a review's own thread.
/// It answers one asking at a time; the list gives way to any other (atl-107.65).
#[derive(Clone)]
pub(crate) struct Service {
    host: Arc<Mutex<Host>>,
    /// How many askings other than the list wait for it.
    waiting: Arc<AtomicUsize>,
}

type Host = Box<dyn crate::model_batch::PullRequests + Send>;

/// One more of `count` until it is dropped.
pub(crate) struct Counted<'a>(&'a AtomicUsize);

impl<'a> Counted<'a> {
    fn one(count: &'a AtomicUsize) -> Counted<'a> {
        count.fetch_add(1, Ordering::SeqCst);
        Counted(count)
    }
}

impl Drop for Counted<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Service {
    pub fn new(host: impl crate::model_batch::PullRequests + Send + 'static) -> Service {
        Service {
            host: Arc::new(Mutex::new(Box::new(host))),
            waiting: Arc::default(),
        }
    }

    /// The open pull requests of the project at `root`, for the list the window shows: stopped
    /// where another asking waits, and asked again after it.
    fn list(
        &self,
        root: &Path,
        stop: &dyn Fn() -> bool,
    ) -> Result<Vec<atlas_api::PullRequestHead>, String> {
        let waited = || self.waiting.load(Ordering::SeqCst) > 0;
        loop {
            if stop() {
                return Err("cancelled".into());
            }
            if !waited() {
                let host = match self.host.try_lock() {
                    Ok(host) => Some(host),
                    Err(TryLockError::Poisoned(e)) => Some(e.into_inner()),
                    Err(TryLockError::WouldBlock) => None,
                };
                if let Some(mut host) = host {
                    let gave_way = std::cell::Cell::new(false);
                    let got = host.list(root, &|| {
                        gave_way.set(gave_way.get() || waited());
                        gave_way.get() || stop()
                    });
                    if got.is_ok() || !gave_way.get() {
                        return got;
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// The branch pull request `n` of the project at `root` merges into, by its service. Neither the
/// wait for another asking to end nor the service's own outlasts `stop`.
pub(crate) fn merges_into(
    service: &Service,
    root: &Path,
    n: u64,
    stop: &dyn Fn() -> bool,
) -> Result<String, String> {
    let _waiting = Counted::one(&service.waiting);
    let mut asked = loop {
        match service.host.try_lock() {
            Ok(asked) => break asked,
            Err(TryLockError::Poisoned(e)) => break e.into_inner(),
            Err(TryLockError::WouldBlock) if stop() => return Err("cancelled".into()),
            Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(20)),
        }
    };
    asked.base(root, &n.to_string(), stop)
}

/// The service, one asking at a time.
pub(crate) fn asked(service: &Service) -> MutexGuard<'_, Host> {
    let _waiting = Counted::one(&service.waiting);
    service.host.lock().unwrap_or_else(|e| e.into_inner())
}

/// A commit asked of the review: its message and its files.
pub(crate) type Asked = (String, Vec<String>);
/// Why a commit is refused, and the field it is about.
pub(crate) type Unasked = (Option<&'static str>, String);

/// A review the session holds, made or still being made ([`live`]).
pub(crate) struct Held {
    shown: Arc<live::Shown>,
}

impl Held {
    /// The review `shown` open in the session: its functions are read as they are asked.
    pub fn new(shown: Arc<live::Shown>) -> Result<Held, String> {
        shown.0.answer()?;
        Ok(Held { shown })
    }

    pub fn live(&self) -> &live::Live {
        &self.shown.0
    }

    /// Whether this is the review `shown` is.
    pub fn is(&self, shown: &Arc<live::Shown>) -> bool {
        Arc::ptr_eq(&self.shown, shown)
    }

    pub fn review(&self) -> Review {
        self.live().review()
    }

    /// The commits made from it kept (ATL-72), after the ones made before.
    pub fn committed(&mut self, made: Vec<atlas_api::Committed>) {
        self.live().change(|r| {
            if let Some(m) = r.mine.as_mut() {
                m.committed.extend(made);
            }
        });
    }

    /// ATL-72: what a commit from this review commits, `now` the working tree as it is: the HEAD
    /// the first is made on, and each commit's message and files (one of every file, or one per
    /// library; a message `edited` by its place). Refused, with the field it is about, when this
    /// is no review of the working tree, when a check fails, when a file outside the data is
    /// changed (named, and left alone), when HEAD moved or a file changed since the review, when
    /// a commit was made from it already, and for a message with no first line.
    pub fn commits(
        &self,
        now: &git::Changed,
        per_library: bool,
        edited: &[(usize, String)],
    ) -> Result<(String, Vec<Asked>), Unasked> {
        let r = &self.review();
        let (Some(mine), Some(then)) = (&r.mine, &self.live().working) else {
            return Err((
                None,
                "only what you changed is committed from here: Review what I changed first".into(),
            ));
        };
        if !mine.committed.is_empty() {
            return Err((
                None,
                "committed already: review what you changed again to commit more".into(),
            ));
        }
        let failing: Vec<&str> = r
            .checks
            .iter()
            .filter(|c| c.outcome != Outcome::Pass)
            .map(|c| c.check.as_str())
            .collect();
        if !failing.is_empty() {
            return Err((
                None,
                format!(
                    "a check fails ({}): nothing is committed while one does",
                    failing.join(", ")
                ),
            ));
        }
        if !now.outside.is_empty() {
            return Err((
                None,
                format!(
                    "files outside the data are changed, and left alone: {}. Commit them yourself, \
                     or put them back, then review again",
                    now.outside.join(", ")
                ),
            ));
        }
        if now.head != then.head {
            return Err((
                None,
                format!(
                    "HEAD moved since the review ({} then, {} now): review what you changed again",
                    git::short(&then.head),
                    git::short(&now.head)
                ),
            ));
        }
        if now.digest != then.digest {
            return Err((
                None,
                "the working tree changed since the review: review what you changed again".into(),
            ));
        }
        let asked: Vec<(String, Vec<String>)> = if per_library {
            mine.parts
                .iter()
                .map(|p| (p.message.clone(), p.files.clone()))
                .collect()
        } else {
            vec![(
                mine.message.clone(),
                r.files.iter().map(|f| f.path.clone()).collect(),
            )]
        };
        if asked.iter().all(|(_, f)| f.is_empty()) {
            return Err((None, "nothing to commit: the working tree is HEAD".into()));
        }
        let mut out = Vec::new();
        for (i, (message, files)) in asked.into_iter().enumerate() {
            let message = edited
                .iter()
                .rev()
                .find(|(k, _)| *k == i)
                .map_or(message, |(_, m)| m.clone());
            if message.lines().next().is_none_or(|l| l.trim().is_empty()) {
                return Err((
                    Some("message"),
                    "a commit message begins with a line saying what it does".into(),
                ));
            }
            out.push((message, files));
        }
        Ok((then.head.clone(), out))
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
fn first_library(
    dir: &Path,
    platform: &str,
    changed: &std::collections::BTreeSet<String>,
) -> Option<String> {
    let measured =
        atlas_generate::generate::measured_libraries(&dir.join("measured").join(platform));
    changed
        .iter()
        .find(|l| measured.contains(l))
        .cloned()
        .or_else(|| measured.into_iter().next())
}

/// The checks of a review, in the order they run.
const CHECKS: [&str; 5] = ["files", "check", "generated", "measured", "hardware"];

/// The review of `ask.pr`: each step told to `line`, `step` told how many are done, `cancelled`
/// asked between them. It is given to `listed` once its entries are read, and changes as the
/// checks and the open items are done ([`live`]): it is made when this returns.
pub(crate) fn run(
    ask: &Ask,
    line: &mut dyn FnMut(String),
    step: &dyn Fn(u32),
    cancelled: &dyn Fn() -> bool,
    listed: &dyn Fn(&Arc<live::Shown>),
) -> Result<Arc<live::Shown>, String> {
    let _reviewing = Counted::one(&ask.reviewing);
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
    let (pr, sides, working) = match &ask.of {
        Of::Pull(pr) => {
            let sides = git::fetch(
                &ask.place.root,
                pr,
                &cache,
                &mut |n| merges_into(&ask.service, &ask.place.root, n, cancelled),
                line,
                &git::Turn::first(&stop),
            )?;
            let pr = match git::from(pr)? {
                git::From::Pull(number) => number.to_string(),
                _ => pr.trim().to_string(),
            };
            (pr, sides, None)
        }
        Of::WorkingTree { .. } => {
            let (sides, changed) = git::working(&ask.place.root, &cache, line)?;
            (atlas_api::WORKING_TREE.to_string(), sides, Some(changed))
        }
    };
    step(1);
    stop()?;
    line(format!(
        "{} file(s) changed; reading names/, annotations/ and sets/ on each side",
        sides.files.len()
    ));
    let store = Some(ask.inputs.modules.as_path());
    let (changed, functions) = if working.is_none() {
        let root = &ask.place.root;
        pulls::read_entries(root, &cache, store, &ask.kept, &pr, &sides, &stop)?
    } else {
        let changed = entries::changes(&sides.base_dir, &sides.head_dir, &sides.files, store);
        (Arc::new(changed), Vec::new())
    };
    step(2);
    stop()?;
    let laid = laid(ask, &cache, &sides, &changed)?;
    let shown = list(ask, &pr, &sides, working, &changed, functions, laid)?;
    if ask.is_pull() {
        listed(&shown);
    }
    let made = checked(ask, &cache, &sides, &changed, &shown.0, line, step, &|| {
        shown.0.stopped().map_or_else(stop, Err)
    });
    if let Err(why) = made {
        shown.0.stop(&why);
        return Err(why);
    }
    if ask.is_pull() {
        marks::remember(
            &marks::path(&ask.cache, &ask.place.root),
            &pr,
            shown.0.functions(),
        )?;
    }
    Ok(shown)
}

/// What the sides are opened from: the platform measured on both, and each side's first library.
fn laid(
    ask: &Ask,
    cache: &Path,
    sides: &git::Sides,
    changed: &entries::Changes,
) -> Result<sides::Laid, String> {
    let primary = [atlas_format::conventions::DEFAULT_PLATFORM, OTHER]
        .into_iter()
        .find(|platform| {
            first_library(&sides.head_dir, platform, &changed.libraries).is_some()
                && first_library(&sides.base_dir, platform, &changed.libraries).is_some()
        })
        .ok_or("no platform measures a library on both sides of the review")?;
    let library = first_library(&sides.head_dir, primary, &changed.libraries)
        .ok_or("the pull request's side measures no library")?;
    let base_library = first_library(&sides.base_dir, primary, &changed.libraries)
        .ok_or("the base measures no library")?;
    let mut inputs = Inputs {
        platform: Some(primary.into()),
        firmware: None,
        ..ask.inputs.clone()
    };
    // The sides' cross-references are kept apart from the project's.
    inputs.xrefs_cache = Some(cache.join("xrefs"));
    // ATL-72: PS5's files changed, each side opened on PS5 too (the base may have none).
    let other: BTreeSet<String> = sides
        .files
        .iter()
        .filter(|_| primary != OTHER)
        .filter_map(|f| mine::of_file(&f.path))
        .filter(|(p, _)| p == OTHER)
        .map(|(_, l)| l)
        .collect();
    Ok(sides::Laid::new(
        inputs,
        (sides.base_dir.clone(), base_library),
        (sides.head_dir.clone(), library),
        changed.libraries.clone(),
        other,
    ))
}

/// The review with its entries read and nothing checked: no check has a verdict yet, and no
/// function its open items.
fn list(
    ask: &Ask,
    pr: &str,
    sides: &git::Sides,
    working: Option<git::Changed>,
    changed: &entries::Changes,
    mut functions: Vec<atlas_api::ReviewFunction>,
    laid: sides::Laid,
) -> Result<Arc<live::Shown>, String> {
    // Nothing changed is nothing to check: no check passes of it (atl-107.64).
    let (verdict, pending) = match &sides.nothing {
        Some(why) => (Verdict::Nothing { why: why.clone() }, Vec::new()),
        None => (
            Verdict::Checking,
            CHECKS.iter().map(ToString::to_string).collect(),
        ),
    };
    let mut review = Review {
        pr: pr.to_string(),
        head: sides.head.clone(),
        base: sides.base.clone(),
        against: sides.against.clone(),
        verdict,
        checks: Vec::new(),
        pending,
        changes: changed.changes.clone(),
        readings: Vec::new(),
        readings_pending: true,
        readings_unread: None,
        files: sides.files.clone(),
        summary: String::new(),
        mine: None,
        merged: false,
    };
    match (&ask.of, &working) {
        (Of::WorkingTree { unsaved }, Some(changed)) => {
            let mut m = mine::mine(&review.changes, &review.files);
            m.unsaved = unsaved.clone();
            m.outside = changed.outside.clone();
            review.summary = m.message.clone();
            review.mine = Some(m);
        }
        _ => review.summary = summary(&review),
    }
    let mut unread = BTreeSet::new();
    if ask.is_pull() {
        let path = marks::path(&ask.cache, &ask.place.root);
        marks::remember(&path, pr, functions.clone())?;
        unread = marks::get(&path, pr, functions.clone())?
            .into_iter()
            .filter(|f| f.mark == atlas_api::ReviewMark::Unread)
            .map(|f| f.id)
            .collect();
    }
    for f in &mut functions {
        f.open_items_pending = true;
    }
    let reasoned = changed
        .reading_functions
        .iter()
        .filter(|(_, firmware, _)| !firmware.is_empty())
        .map(
            |(platform, firmware, function)| atlas_api::ReviewFunctionId {
                platform: platform.clone(),
                firmware: firmware.clone(),
                function: function.clone(),
            },
        )
        .collect();
    live::Live::list(laid, working, review, functions, unread, reasoned).map(Arc::new)
}

/// The base and the head, checked and generated from.
type Pair = (checks::Checked, checks::Checked);

/// Both sides on the platform the review is of, then both on PS5 where its files changed beside:
/// one side is open at a time over the review cache `cache`, and none once this returns (atl-107.65).
fn platforms(
    cache: &Path,
    laid: &sides::Laid,
    sides: &git::Sides,
    line: &mut dyn FnMut(String),
    stop: &dyn Fn() -> Result<(), String>,
) -> Result<(Pair, Option<Pair>), String> {
    // A review that took another's place waits for the side that one still has open.
    let _open = turns::take(cache, turns::Of::Checks, false, &|| {
        #[cfg(test)]
        live_tests::saw(cache, live_tests::Seen::Queued);
        stop()
    })?;
    line("opening each side as a project, read only".into());
    let (mut checking, mut generating) = (false, false);
    let mut side = |app: App, platform: &str, dir: &Path, libraries, files: &[_]| {
        stop()?;
        if !std::mem::replace(&mut checking, true) {
            line("checking each side".into());
        }
        checks::Checked::of(platform, &app, dir, libraries, files, &mut || {
            if !std::mem::replace(&mut generating, true) {
                line("generating include/ and man/ from each side".into());
            }
            stop()
        })
    };
    let (platform, files) = (laid.inputs.platform(), &sides.files);
    let changed = &laid.changed;
    let base = side(laid.base()?, platform, &sides.base_dir, changed, files)?;
    let head = side(laid.head()?, platform, &sides.head_dir, changed, files)?;
    if laid.other.is_empty() {
        return Ok(((base, head), None));
    }
    // The base may measure nothing on PS5.
    let before = match laid.other_base() {
        Ok(app) => side(app, OTHER, &sides.base_dir, &laid.other, &[])?,
        Err(_) => checks::Checked::none("HEAD measures nothing on PS5"),
    };
    let after = side(laid.other_head()?, OTHER, &sides.head_dir, &laid.other, &[])?;
    Ok(((base, head), Some((before, after))))
}

/// Every check of the review run and said to `live` as it ends, then its verdict, and every
/// function's open items waited for.
#[allow(clippy::too_many_arguments)]
fn checked(
    ask: &Ask,
    cache: &Path,
    sides: &git::Sides,
    changed: &entries::Changes,
    live: &live::Live,
    line: &mut dyn FnMut(String),
    step: &dyn Fn(u32),
    stop: &dyn Fn() -> Result<(), String>,
) -> Result<(), String> {
    let cancelled = || stop().is_err();
    #[cfg(test)]
    {
        live_tests::held(&ask.place.root, stop)?;
        live_tests::planted(&sides.head_dir, live_tests::Plant::Check);
    }
    let laid = &live.laid;
    // A side's path as a job's lines say it from the home (`~/…`) is taken off too.
    let home = ask.place.home.as_deref();
    let tilde = |p: &Path| {
        home.and_then(|h| p.strip_prefix(h).ok())
            .map(|r| format!("~/{}/", r.display()))
    };
    let shown = |s: String| {
        let mut s = s
            .replace(&format!("{}/", sides.head_dir.display()), "")
            .replace(&format!("{}/", sides.base_dir.display()), "");
        for dir in [&sides.head_dir, &sides.base_dir] {
            if let Some(t) = tilde(dir) {
                s = s.replace(&t, "");
            }
        }
        s.replace(&cache.display().to_string(), "<review cache>")
    };
    let mut why: Vec<String> = Vec::new();
    let mut ended = |mut c: ReviewCheck| {
        c.said = shown(std::mem::take(&mut c.said));
        c.lines = std::mem::take(&mut c.lines)
            .into_iter()
            .map(shown)
            .collect();
        if c.outcome != Outcome::Pass {
            why.push(format!("{} {}: {}", c.check, c.outcome.words(), c.said));
        }
        live.checked(c);
    };
    if sides.nothing.is_none() {
        let touched: Vec<String> = sides.files.iter().map(|f| f.path.clone()).collect();
        let refused: Vec<String> = sides
            .refused
            .iter()
            .filter(|r| touched.iter().any(|t| r.starts_with(&format!("{t}:"))))
            .chain(&sides.together)
            .cloned()
            .collect();
        ended(checks::files(&sides.files, &refused));
        let (review, ps5) = platforms(cache, laid, sides, line, stop)?;
        let mut check = checks::contradictions(
            &review.0,
            &review.1,
            &changed.libraries,
            &changed.unreadable,
        );
        let mut generated = checks::generated(&review.0, &review.1);
        if let Some((base, head)) = &ps5 {
            let on = checks::contradictions(base, head, &laid.other, &[]);
            check = checks::merged(check, on, OTHER);
            generated = checks::merged(generated, checks::generated(base, head), OTHER);
        }
        drop((review, ps5));
        ended(check);
        step(4);
        ended(generated);
        step(5);
        stop()?;
        line("measured/ and the console's runs".into());
        let measured =
            checks::measured(&sides.files, &sides.head_dir, &ask.place, &cancelled, line);
        // One cancelled is not one that ended.
        stop()?;
        ended(measured);
        ended(checks::hardware(&sides.files, &sides.head_dir));
    }
    stop()?;
    live.decided(match &sides.nothing {
        Some(why) => Verdict::Nothing { why: why.clone() },
        None if why.is_empty() => Verdict::Accept,
        None => Verdict::Reject { why },
    });
    step(6);
    live.read_all(&cancelled)?;
    line(live.with(|r| r.verdict.words()));
    Ok(())
}

/// The review as text to copy: the verdict, each check, and a note per change.
pub fn summary(r: &Review) -> String {
    let mut out = vec![
        format!(
            "Review of {}: base {} (the merge base with {}), head {}",
            r.pr,
            git::short(&r.base),
            r.against,
            git::short(&r.head)
        ),
        format!("Verdict: {}", r.verdict.words()),
        String::new(),
    ];
    if !r.checks.is_empty() {
        out.push("Checks:".to_string());
    }
    for c in &r.checks {
        out.push(format!("  [{}] {}: {}", c.outcome.words(), c.check, c.said));
        // What the runs do not count is no failure, and who accepts has to see it (atl-107.119).
        if c.outcome != Outcome::Pass || c.check == "hardware" {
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
            c.state_words()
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

/// The functions of a pull request, by its history ([`owned`]).
fn functions(
    root: &Path,
    cache: &Path,
    sides: &git::Sides,
    changes: &entries::Changes,
    store: Option<&Path>,
    stop: &dyn Fn() -> Result<(), String>,
) -> Result<Vec<atlas_api::ReviewFunction>, String> {
    Ok(owned(
        git::history(root, cache, sides, store, stop)?,
        sides,
        changes,
    ))
}

/// The owners of each entry's old key given to its new one, all as they were before the commit: one
/// entry may take the key another gives up.
fn inherit<K: Ord + Clone, F: Ord + Clone>(
    owners: &mut BTreeMap<K, BTreeSet<F>>,
    transitions: &[(K, K)],
) {
    let inherited: Vec<_> = transitions
        .iter()
        .filter_map(|(old, new)| Some((new.clone(), owners.get(old)?.clone())))
        .collect();
    for (new, inherited) in inherited {
        // A disjoint variant may still use the old ID after a copied entry moves.
        owners.entry(new).or_default().extend(inherited);
    }
}

/// Group the existing entry diff by function. A model commit describes its submitted function;
/// its globals and internal callees are owned by that submission too.
fn owned(
    history: Vec<git::CommitEntries>,
    sides: &git::Sides,
    changes: &entries::Changes,
) -> Vec<atlas_api::ReviewFunction> {
    use atlas_api::{ReviewFunction, ReviewFunctionId};
    let mut functions: BTreeMap<ReviewFunctionId, ReviewFunction> = BTreeMap::new();
    let mut owners: BTreeMap<_, BTreeSet<ReviewFunctionId>> = BTreeMap::new();
    let mut model_ids = BTreeSet::new();
    for (commit, message, changed) in history {
        let model = model_function(&message, &changed, &sides.head_dir);
        let (mut model_run, mut unreadable) = crate::model_batch::read_model_run(&message);
        unreadable |= has_model_metadata(&message)
            && (model.is_none() || model_run.is_none() || model_image(&message).is_err());
        if unreadable {
            if let Some(run) = &mut model_run {
                run.escalations.clear();
            }
        }
        if let Some(id) = &model {
            model_ids.insert(id.clone());
        }
        inherit(&mut owners, &changed.transitions);
        let mut affected: BTreeSet<_> = model.iter().cloned().collect();
        for change in &changed.changes {
            // A correction need not be a model commit. Globals have no direct owner, and
            // internal callees may belong to the submitted caller rather than themselves.
            let entry_owners = owners.entry(changed.key(change)).or_default();
            if entry_owners.is_empty() && model.is_none() {
                entry_owners.extend(changed.owners(change));
            }
            // A new submission shares ownership; it cannot replace previous owners, even
            // when removing their entry. Keep removed keys for the batch's removal diff too.
            entry_owners.extend(model.iter().cloned());
            affected.extend(entry_owners.iter().cloned());
        }
        // Damaged identity metadata falls back to the entry diff's owners. It cannot hide
        // those entries or stop other functions in the batch from being reviewed.
        advance_heads(&mut functions, affected.iter().cloned(), &commit);
        let provenance_ids = match model {
            Some(id) => BTreeSet::from([id]),
            None if unreadable => affected,
            None => BTreeSet::new(),
        };
        for id in provenance_ids {
            let function = functions.get_mut(&id).unwrap();
            function.model_run.clone_from(&model_run);
            function.model_run_unreadable = unreadable;
        }
    }
    for change in &changes.changes {
        let ids = owners
            .get(&changes.key(change))
            .cloned()
            .unwrap_or_else(|| changes.owners(change));
        for id in ids {
            if !functions.contains_key(&id) {
                advance_heads(&mut functions, [id.clone()], &sides.head);
            }
            functions.get_mut(&id).unwrap().changes.push(change.id);
        }
    }
    functions.retain(|id, f| !f.changes.is_empty() || model_ids.contains(id));
    for function in functions.values_mut() {
        summarize(function, changes);
    }
    functions.into_values().collect()
}

/// Summaries count changed entries once and take only the subject function's own name.
fn summarize(function: &mut atlas_api::ReviewFunction, changes: &entries::Changes) {
    use atlas_api::{ChangeKind, ReviewChoiceKind};
    for change in function
        .changes
        .iter()
        .filter_map(|id| changes.changes.get(*id))
    {
        let own = changes.owners(change).contains(&function.id);
        match change.kind {
            ChangeKind::Local => function.summary.locals += 1,
            ChangeKind::Global => function.summary.globals += 1,
            ChangeKind::Structure | ChangeKind::ImageStructure => function.summary.structures += 1,
            _ => {}
        }
        if own {
            for choice in &change.choices {
                if choice.kind == ReviewChoiceKind::Name {
                    if let Some(name) = &choice.after {
                        function.name.clone_from(name);
                    }
                    function.summary.name |= choice.before != choice.after;
                }
                function.summary.prototype |= choice.before != choice.after
                    && (choice.kind == ReviewChoiceKind::Returns
                        || (matches!(choice.kind, ReviewChoiceKind::Parameter { .. })
                            && matches!(choice.field.rsplit('.').next(), Some("name" | "type")))
                        || matches!(choice.field.as_str(), "params" | "arity" | "variadic"));
            }
        }
    }
}

/// Both model submissions and ordinary corrections invalidate every affected function.
/// Decisions are reapplied only at the resulting head by marks::get; older ones stay history.
fn advance_heads(
    functions: &mut BTreeMap<atlas_api::ReviewFunctionId, atlas_api::ReviewFunction>,
    ids: impl IntoIterator<Item = atlas_api::ReviewFunctionId>,
    commit: &str,
) {
    for id in ids {
        functions
            .entry(id.clone())
            .and_modify(|f| f.head = commit.into())
            .or_insert_with(|| atlas_api::ReviewFunction {
                name: id.function.function.clone(),
                id,
                head: commit.into(),
                changes: vec![],
                mark: atlas_api::ReviewMark::Unread,
                history: vec![],
                model_run: None,
                summary: Default::default(),
                open_items: None,
                open_items_pending: false,
                model_run_unreadable: false,
            });
    }
}

/// An unmeasured names entry still names a changed function. Its image is unknown, explicitly.
fn owner(change: &ReviewChange) -> Option<atlas_api::ReviewFunctionId> {
    change.owner.clone().or_else(|| {
        let function = change.function.clone()?;
        let parts: Vec<_> = change.file.split('/').collect();
        let platform = match parts.as_slice() {
            ["names", p, _] => *p,
            ["names", _] => "ps4",
            _ => return None,
        };
        Some(atlas_api::ReviewFunctionId {
            platform: platform.into(),
            firmware: String::new(),
            function,
        })
    })
}

fn has_model_metadata(message: &str) -> bool {
    message.lines().any(|line| {
        ["Model:", "Platform:", "Firmware:", "Atlas-Model-Run-v1:"]
            .iter()
            .any(|key| line.starts_with(key))
    })
}

fn model_image(message: &str) -> Result<Option<(&str, &str)>, ()> {
    let platform = crate::model_batch::model_commit_field(message, "Platform:")?;
    let firmware = crate::model_batch::model_commit_field(message, "Firmware:")?;
    match (platform, firmware) {
        (None, None) => Ok(None),
        (Some(p), Some(fw))
            if atlas_shared::platforms::is_platform(p)
                && atlas_format::conventions::is_firmware(fw) =>
        {
            Ok(Some((p, fw)))
        }
        _ => Err(()),
    }
}

fn model_function(
    message: &str,
    changed: &entries::Changes,
    head: &Path,
) -> Option<atlas_api::ReviewFunctionId> {
    if !has_model_metadata(message) {
        return None;
    }
    let subject = message.lines().next()?.strip_prefix("data: ")?;
    let (library, function) = subject.split_once(' ')?;
    let identifier = |s: &str| {
        !s.is_empty()
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_+.-".contains(&b))
    };
    if !identifier(library) || !identifier(function) {
        return None;
    }
    // Metadata carries the image independently of the platform/firmware. Inferring a
    // legacy context must not turn a readable explicit image into a base identity.
    let function = atlas_api::FunctionId {
        library: library.into(),
        function: function.into(),
        image: crate::model_batch::model_commit_field(message, "Image:")
            .ok()?
            .map(str::to_string),
    };
    if let Some((platform, firmware)) = model_image(message).ok().flatten() {
        return Some(atlas_api::ReviewFunctionId {
            platform: platform.into(),
            firmware: firmware.into(),
            function,
        });
    }
    // Older batches did not record their image. An annotation path is exact; a names
    // entry's reference-image identity cannot override it. Ambiguous images stay unowned.
    let images: BTreeSet<_> = changed
        .changes
        .iter()
        .filter_map(|change| {
            let parts: Vec<_> = change.file.split('/').collect();
            match parts.as_slice() {
                ["annotations", platform, firmware, _] => {
                    Some((platform.to_string(), firmware.to_string()))
                }
                _ => None,
            }
        })
        .collect();
    let images = if images.is_empty() {
        changed
            .reading_functions
            .iter()
            .filter(|(_, _, f)| f.library == library && f.function == function.function)
            .map(|(p, fw, _)| (p.clone(), fw.clone()))
            .collect()
    } else {
        images
    };
    if images.len() > 1 {
        return None;
    }
    if let Some((platform, firmware)) = images.into_iter().next() {
        return Some(atlas_api::ReviewFunctionId {
            platform,
            firmware,
            function,
        });
    }
    // Legacy metadata supplies no requested firmware. Infer a declared context only when
    // every changed names document agrees on the platform, never from the first file.
    let platforms: BTreeSet<_> = changed
        .changes
        .iter()
        .filter_map(|change| {
            let parts: Vec<_> = change.file.split('/').collect();
            match parts.as_slice() {
                ["names", p, _] => Some((*p).to_string()),
                ["names", _] => Some("ps4".to_string()),
                _ => None,
            }
        })
        .collect();
    if platforms.len() != 1 {
        return None;
    }
    let platform = platforms.into_iter().next()?;
    let measured = atlas_format::layout::read(
        &atlas_format::layout::root(&head.join("measured"), &platform),
        library,
    )
    .ok()?;
    let firmware = measured["image"]["firmware"].as_str()?.to_string();
    Some(atlas_api::ReviewFunctionId {
        platform,
        firmware,
        function,
    })
}

#[cfg(test)]
mod function_tests {
    use super::history_tests::functions;
    use super::*;
    use serde_json::json;

    fn summary_row(
        id: atlas_api::ReviewFunctionId,
        changes: &entries::Changes,
    ) -> atlas_api::ReviewFunction {
        atlas_api::ReviewFunction {
            name: id.function.function.clone(),
            id,
            head: "synthetic-head".into(),
            changes: changes.changes.iter().map(|c| c.id).collect(),
            summary: Default::default(),
            open_items: None,
            open_items_pending: false,
            mark: atlas_api::ReviewMark::Unread,
            history: vec![],
            model_run: None,
            model_run_unreadable: false,
        }
    }

    #[test]
    fn shared_firmware_summaries_use_all_subject_owners_with_callee_and_scope_controls() {
        let root = atlas_testkit::temp::TempDir::new().unwrap();
        let library = "libSyntheticSummary";
        let name = "sceSyntheticSummary";
        let nid = atlas_shared::nid(name);
        let base = "libSyntheticSummary.sprx";
        let alternate = "libSyntheticSummary_sys.sprx";
        for (dir, firmware, image) in [
            ("ps4", "11.00", base),
            ("ps4/firmware/10.00", "10.00", alternate),
        ] {
            atlas_format::layout::write(
                &root.join("measured").join(dir).join(library),
                &json!({"schema": atlas_format::schema::MEASURED, "library": library,
                    "image": {"name":base,"source_path":base,"platform":"ps4","firmware":firmware},
                    "other_images": {(alternate): {"name":alternate,"source_path":alternate,"platform":"ps4","firmware":firmware}},
                    "functions": {(&nid): {"address":"0x100","only_in":image}}}),
                atlas_format::layout::Family::Library, &atlas_format::layout::unmeasured, None,
            ).unwrap();
        }
        let file = format!("names/{library}.yaml");
        for dir in [root.join("before/names"), root.join("names")] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let before = json!({"library":library,"functions":[{"function":name,"returns":"void"}]});
        std::fs::write(
            root.join("before").join(&file),
            atlas_choices::names::write(before.as_object().unwrap(), ""),
        )
        .unwrap();
        for (returns, scope) in [("int", None), ("void", None), ("int", Some("10.00"))] {
            let mut after = before.clone();
            after["functions"][0]["returns"] = json!(returns);
            if let Some(firmware) = scope {
                after["functions"][0]["when"] = json!({"firmware":[firmware]});
            }
            std::fs::write(
                root.join(&file),
                atlas_choices::names::write(after.as_object().unwrap(), ""),
            )
            .unwrap();
            let changes = entries::changes(
                &root.join(if scope.is_some() { "absent" } else { "before" }),
                &root,
                &[atlas_api::ChangedFile {
                    path: file.clone(),
                    status: "M".into(),
                }],
                None,
            );
            assert!(changes.unreadable.is_empty(), "{:?}", changes.unreadable);
            if scope.is_none() && returns == "int" {
                let entry = changes
                    .changes
                    .iter()
                    .find(|c| c.kind == atlas_api::ChangeKind::Function)
                    .unwrap();
                assert!(entry.owner.is_none(), "shared entries have no single owner");
                assert_eq!(changes.owners(entry).len(), 2);
            }
            for firmware in ["10.00", "11.00"] {
                let id = atlas_api::ReviewFunctionId {
                    platform: "ps4".into(),
                    firmware: firmware.into(),
                    function: atlas_api::FunctionId {
                        library: library.into(),
                        function: nid.clone(),
                        image: (firmware == "10.00").then(|| alternate.into()),
                    },
                };
                let mut row = summary_row(id.clone(), &changes);
                summarize(&mut row, &changes);
                assert_eq!(
                    row.summary.prototype,
                    returns == "int" && scope.is_none_or(|s| s == firmware),
                    "{firmware}, {returns}, {scope:?}"
                );
                assert_eq!(row.summary.name, scope == Some(firmware));
                // A submission may own a callee entry, but its declaration is not the caller's.
                let mut caller = id.clone();
                caller.function.function = "synthetic-caller".into();
                let mut row = summary_row(caller, &changes);
                summarize(&mut row, &changes);
                assert_eq!(row.summary, Default::default());
                // Same export in an unrelated context must not acquire either flag.
                for wrong in ["platform", "firmware", "image"] {
                    let mut other = id.clone();
                    match wrong {
                        "platform" => other.platform = "ps5".into(),
                        "firmware" => other.firmware = "0.00".into(),
                        _ => other.function.image = Some("synthetic-other.sprx".into()),
                    }
                    let mut row = summary_row(other, &changes);
                    summarize(&mut row, &changes);
                    assert_eq!(row.summary, Default::default());
                }
            }
        }
    }

    #[test]
    fn parameter_list_presence_and_count_flag_prototypes_with_unchanged_controls() {
        let id = atlas_api::ReviewFunctionId {
            platform: "ps4".into(),
            firmware: "0.00".into(),
            function: atlas_api::FunctionId::base("libSynthetic", "synthetic-nid"),
        };
        for annotations in [false, true] {
            let absent = json!({"function":"sceSynthetic", "name":"read_port", "returns":"int"});
            let mut empty = absent.clone();
            empty["params"] = json!([]);
            let mut one = empty.clone();
            one["params"] = json!([{"name":"port","type":"int"}]);
            for (before, after, expected) in [
                (&absent, &empty, true),
                (&empty, &absent, true),
                (&empty, &empty, false),
                (&absent, &absent, false),
                (&empty, &one, true),
                (&one, &empty, true),
                (&one, &one, false),
            ] {
                let mut changes = entries::Changes::default();
                changes.changes.push(ReviewChange {
                    id: 0,
                    library: "libSynthetic".into(),
                    file: "names/libSynthetic.yaml".into(),
                    kind: if annotations {
                        atlas_api::ChangeKind::InternalFunction
                    } else {
                        atlas_api::ChangeKind::Function
                    },
                    subject: "synthetic".into(),
                    state: atlas_api::ChangeState::Changed,
                    function: Some(id.function.clone()),
                    owner: Some(id.clone()),
                    fields: vec![],
                    sources: vec![],
                    choices: choices::of(
                        annotations,
                        "functions",
                        "synthetic-nid",
                        Some(before),
                        Some(after),
                    ),
                });
                let mut row = summary_row(id.clone(), &changes);
                summarize(&mut row, &changes);
                assert_eq!(row.summary.prototype, expected, "{before} -> {after}");
                assert!(!row.summary.name);
                // Removing the list choice must remove the empty-list change from the summary.
                if before.get("params").is_none() || after.get("params").is_none() {
                    changes.changes[0].choices.retain(|c| c.field != "params");
                    let mut control = summary_row(id.clone(), &changes);
                    summarize(&mut control, &changes);
                    assert!(!control.summary.prototype);
                }
            }
        }
    }

    #[test]
    fn prototype_flags_follow_signature_values_with_documentation_and_evidence_controls() {
        let id = atlas_api::ReviewFunctionId {
            platform: "ps4".into(),
            firmware: "0.00".into(),
            function: atlas_api::FunctionId::base("libSynthetic", "synthetic-nid"),
        };
        let old = json!({"function":"sceSynthetic", "returns":"int", "params":[{"name":"value","type":"int","doc":"Old parameter prose."}],
            "arity":{"value":1}, "variadic":false, "doc":"Old prose.", "returns_doc":"Old return prose."});
        for (path, value, prototype, name) in [
            ("/params/0/doc", json!("New parameter prose."), false, false),
            ("/doc", json!("New prose."), false, false),
            ("/returns_doc", json!("New return prose."), false, false),
            ("/params/0/name", json!("port"), true, false),
            ("/params/0/type", json!("unsigned int"), true, false),
            ("/params", json!([]), true, false),
            ("/returns", json!("void"), true, false),
            ("/arity/value", json!(2), true, false),
            ("/variadic", json!(true), true, false),
            ("/function", json!("sceSyntheticRenamed"), false, true),
            (
                "/params/0",
                json!({"name":"value","type":"int","doc":"Old parameter prose.","sources":[{"kind":"reading","image":"synthetic.sprx","at":"0x100","for":["type"]}]}),
                false,
                false,
            ),
        ] {
            let mut new = old.clone();
            *new.pointer_mut(path).unwrap() = value;
            for (after, expected) in [(&new, (prototype, name)), (&old, (false, false))] {
                let change = ReviewChange {
                    id: 0,
                    library: "libSynthetic".into(),
                    file: "names/libSynthetic.yaml".into(),
                    kind: atlas_api::ChangeKind::Function,
                    subject: "synthetic".into(),
                    state: atlas_api::ChangeState::Changed,
                    function: Some(id.function.clone()),
                    owner: Some(id.clone()),
                    fields: vec![],
                    sources: vec![],
                    choices: choices::of(
                        false,
                        "functions",
                        "synthetic-nid",
                        Some(&old),
                        Some(after),
                    ),
                };
                let mut changes = entries::Changes::default();
                changes.changes.push(change);
                let mut row = summary_row(id.clone(), &changes);
                summarize(&mut row, &changes);
                assert_eq!(
                    (row.summary.prototype, row.summary.name),
                    expected,
                    "{path}: {after}"
                );
                assert_eq!(
                    (
                        row.summary.locals,
                        row.summary.globals,
                        row.summary.structures
                    ),
                    (0, 0, 0)
                );
            }
        }
    }

    #[test]
    fn rows_use_the_head_internal_name_and_count_entries_with_removed_choice_controls() {
        use atlas_api::{ChangeKind, ReviewFunction, ReviewFunctionId, ReviewFunctionSummary};
        let id = ReviewFunctionId {
            platform: "ps4".into(),
            firmware: "0.00".into(),
            function: atlas_api::FunctionId::base("libSynthetic", "fn_100"),
        };
        let row = || ReviewFunction {
            id: id.clone(),
            name: "fn_100".into(),
            head: "synthetic-head".into(),
            changes: vec![0, 1, 2, 3],
            summary: ReviewFunctionSummary::default(),
            open_items: None,
            open_items_pending: false,
            mark: atlas_api::ReviewMark::Unread,
            history: vec![],
            model_run: None,
            model_run_unreadable: false,
        };
        let change_rows: Vec<_> = [
            ChangeKind::InternalFunction,
            ChangeKind::Local,
            ChangeKind::Global,
            ChangeKind::ImageStructure,
        ]
        .into_iter()
        .enumerate()
        .map(|(index, kind)| ReviewChange {
            id: index,
            library: "libSynthetic".into(),
            file: "annotations/ps4/0.00/libSynthetic.yaml".into(),
            kind,
            subject: "synthetic".into(),
            state: atlas_api::ChangeState::Changed,
            function: Some(id.function.clone()),
            owner: Some(id.clone()),
            fields: vec![],
            sources: vec![],
            choices: vec![],
        })
        .collect();
        let mut changes = entries::Changes::default();
        changes.changes.extend(change_rows);
        let old = serde_json::json!({"name":"old_name","returns":"void","params":[]});
        let new = serde_json::json!({"name":"read_port","returns":"int","params":[{"name":"port_value","type":"int"}]});
        changes.changes[0].choices =
            choices::of(true, "functions", "0x100", Some(&old), Some(&new));
        let mut function = row();
        summarize(&mut function, &changes);
        assert_eq!(function.name, "read_port");
        assert_eq!(function.id.function.function, "fn_100");
        assert_eq!(
            function.summary,
            ReviewFunctionSummary {
                name: true,
                prototype: true,
                locals: 1,
                globals: 1,
                structures: 1
            }
        );
        // Removing the actual function choices removes both flags and the chosen name.
        changes.changes[0].choices.clear();
        let mut control = row();
        summarize(&mut control, &changes);
        assert_eq!(control.name, "fn_100");
        assert!(!control.summary.name && !control.summary.prototype);
        // Owned callee names cannot replace the submitted caller's name.
        changes.changes[0].choices = choices::of(true, "functions", "0x200", None, Some(&new));
        changes.changes[0].owner.as_mut().unwrap().function.function = "fn_200".into();
        let mut control = row();
        summarize(&mut control, &changes);
        assert_eq!(control.name, "fn_100");
        control = row();
        control.changes = vec![0];
        summarize(&mut control, &changes);
        assert_eq!(control.summary, ReviewFunctionSummary::default());
    }

    #[test]
    fn legacy_model_context_requires_one_platform_with_mixed_documents_control() {
        let root = atlas_testkit::temp::TempDir::new().unwrap();
        let library = "libSynthetic";
        let measured = serde_json::json!({"schema": atlas_format::schema::MEASURED,
            "library": library, "image": {"firmware": "11.00"}, "functions": {}});
        atlas_format::layout::write(
            &root.join("measured/ps4").join(library),
            &measured,
            atlas_format::layout::Family::Library,
            &atlas_format::layout::unmeasured,
            None,
        )
        .unwrap();
        let mut changed = entries::Changes::default();
        let entry = |file: &str| ReviewChange {
            id: 0,
            library: library.into(),
            file: file.into(),
            kind: atlas_api::ChangeKind::Function,
            subject: "synthetic-nid".into(),
            state: atlas_api::ChangeState::Changed,
            function: None,
            owner: None,
            fields: vec![],
            choices: Vec::new(),
            sources: vec![],
        };
        let message = "data: libSynthetic synthetic-nid\n\nModel: synthetic/model";
        changed.changes.push(entry("names/libSynthetic.yaml"));
        let resolved = model_function(message, &changed, &root).unwrap();
        assert_eq!(
            (resolved.platform.as_str(), resolved.firmware.as_str()),
            ("ps4", "11.00")
        );
        assert_eq!(resolved.function.image, None);
        let explicit = format!("{message}\nImage: synthetic_sys.sprx");
        assert_eq!(
            model_function(&explicit, &changed, &root)
                .unwrap()
                .function
                .image
                .as_deref(),
            Some("synthetic_sys.sprx")
        );
        // The annotation-derived legacy context also retains a readable explicit image.
        changed.changes.clear();
        changed
            .changes
            .push(entry("annotations/ps4/11.00/synthetic_sys.sprx.yaml"));
        assert_eq!(
            model_function(&explicit, &changed, &root)
                .unwrap()
                .function
                .image
                .as_deref(),
            Some("synthetic_sys.sprx")
        );
        assert_eq!(
            model_function(message, &changed, &root)
                .unwrap()
                .function
                .image,
            None
        );
        changed.changes.clear();
        changed.changes.push(entry("names/libSynthetic.yaml"));
        changed.changes.push(entry("names/ps5/libSynthetic.yaml"));
        // Control: either document order is ambiguous, never whichever file came first.
        assert!(model_function(message, &changed, &root).is_none());
        changed.changes.reverse();
        assert!(model_function(message, &changed, &root).is_none());
    }

    #[test]
    fn model_function_uses_the_commits_image_instead_of_the_first_library_identity() {
        let function = atlas_api::FunctionId::base("libSynthetic", "synthetic-nid");
        let mut changed = entries::Changes::default();
        changed.reading_functions.extend([
            ("ps4".into(), "11.00".into(), function.clone()),
            ("ps4".into(), "9.00".into(), function.clone()),
        ]);
        let message = "data: libSynthetic synthetic-nid\n\nModel: synthetic/model\nPlatform: ps4\nFirmware: 9.00\n";
        let exact = model_function(message, &changed, Path::new("unused")).unwrap();
        assert_eq!(exact.firmware, "9.00");
        assert_eq!(exact.function, function);
        // Control: another submitted image is authoritative even with the same reading set.
        assert_eq!(
            model_function(
                &message.replace("Firmware: 9.00", "Firmware: 11.00"),
                &changed,
                Path::new("unused")
            )
            .unwrap()
            .firmware,
            "11.00"
        );
        // Controls: ambiguous legacy identities, incomplete image metadata, and a person's
        // commit cannot stand in for an explicitly submitted model/image/function tuple.
        assert!(model_function(
            "data: libSynthetic synthetic-nid\n\nModel: synthetic/model",
            &changed,
            Path::new("unused")
        )
        .is_none());
        assert!(model_function(
            &message.replace("Firmware: 9.00\n", ""),
            &changed,
            Path::new("unused")
        )
        .is_none());
        assert_eq!(
            model_function(
                &message.replace("Model: synthetic/model\n", ""),
                &changed,
                Path::new("unused")
            )
            .unwrap()
            .function,
            function,
            "a missing model still allows the submitted identity to be read"
        );
    }

    #[test]
    fn function_heads_follow_entry_commits_and_a_correction_resets_only_its_function() {
        heads_follow_corrections(false, false, false);
    }

    #[test]
    fn ordinary_global_corrections_reset_the_submitting_functions_approval() {
        heads_follow_corrections(true, false, false);
    }

    /// Control: a key that nothing gives up keeps its owners alone.
    #[test]
    fn a_chain_of_new_keys_gives_each_the_owners_of_one_old_key() {
        let set = |of: &[&'static str]| of.iter().copied().collect::<BTreeSet<_>>();
        let mut owners = BTreeMap::from([(1, set(&["a"])), (2, set(&["b"])), (9, set(&["z"]))]);
        inherit(&mut owners, &[(1, 2), (2, 3), (7, 8)]);
        assert_eq!(
            owners[&3],
            set(&["b"]),
            "not the owner that key 2 has just got"
        );
        assert_eq!(owners[&2], set(&["a", "b"]));
        assert_eq!((&owners[&9], owners.get(&8)), (&set(&["z"]), None));
    }

    #[test]
    fn renaming_a_global_preserves_ownership_for_later_type_corrections() {
        heads_follow_corrections(true, true, false);
    }

    #[test]
    fn renaming_an_owned_global_to_a_duplicate_name_resets_approval() {
        heads_follow_corrections(true, false, true);
    }

    fn heads_follow_corrections(global: bool, rename: bool, duplicate: bool) {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let root = dir.join("repo");
        let cache = dir.join("review");
        std::fs::create_dir_all(root.join("names")).unwrap();
        let run = |args: &[&str]| {
            let out = atlas_shared::git::git()
                .current_dir(&root)
                .args([
                    "-c",
                    "user.name=Synthetic Reviewer",
                    "-c",
                    "user.email=reviewer@example.invalid",
                    "-c",
                    "commit.gpgsign=false",
                ])
                .args(args)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8(out.stdout).unwrap().trim().to_string()
        };
        let write = |a: &str, b: &str| {
            if global {
                let name = if duplicate && a == "corrected" {
                    "state"
                } else if rename && ["renamed", "corrected"].contains(&a) {
                    "renamed_global"
                } else {
                    "synthetic_global"
                };
                let mut globals = vec![
                    serde_json::json!({"name": name, "at": if duplicate { "0x40" } else { "0x30" },
                    "type": if a == "corrected" && !duplicate { "int64_t" } else if ["first", "renamed", "corrected"].contains(&a) { "uint32_t" } else { "int32_t" }}),
                ];
                if duplicate {
                    globals.insert(
                        0,
                        serde_json::json!({"name": "state", "at": "0x30", "type": "int32_t"}),
                    );
                }
                let annotations = serde_json::json!({"schema": atlas_choices::annotations::SCHEMA,
                    "library": "libSynthetic", "globals": globals});
                let file = root.join("annotations/ps4/11.00/libSynthetic.yaml");
                std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                std::fs::write(
                    file,
                    atlas_choices::annotations::write(annotations.as_object().unwrap(), ""),
                )
                .unwrap();
            }
            let a = if global && ["renamed", "corrected"].contains(&a) {
                "first"
            } else {
                a
            };
            let names = serde_json::json!({"schema": atlas_choices::names::SCHEMA, "library": "libSynthetic", "functions": [{"function": "alpha", "doc": a}, {"function": "beta", "doc": b}]});
            std::fs::write(
                root.join("names/libSynthetic.yaml"),
                atlas_choices::names::write(names.as_object().unwrap(), ""),
            )
            .unwrap();
        };
        let library = "libSynthetic";
        let doc = serde_json::json!({"schema": atlas_format::schema::MEASURED, "library": library, "image": {"firmware": "11.00"}, "functions": { (atlas_shared::nid("alpha")): {"address": "0x10"}, (atlas_shared::nid("beta")): {"address": "0x20"}}});
        atlas_format::layout::write(
            &root.join("measured/ps4").join(library),
            &doc,
            atlas_format::layout::Family::Library,
            &atlas_format::layout::unmeasured,
            None,
        )
        .unwrap();
        run(&["init", "--quiet", "-b", "base"]);
        write("before", "before");
        run(&["add", "."]);
        run(&["commit", "--quiet", "-m", "initial synthetic data"]);
        run(&["checkout", "--quiet", "-b", "batch"]);
        write("first", "before");
        run(&["add", "."]);
        if global {
            // The first submission owns both alpha's names and the otherwise ownerless global.
            run(&[
                "commit",
                "--quiet",
                "-m",
                &format!(
                    "data: libSynthetic {}\n\nModel: synthetic/model",
                    atlas_shared::nid("alpha")
                ),
            ]);
        } else {
            run(&["commit", "--quiet", "-m", "alpha choice"]);
        }
        let mut first = run(&["rev-parse", "HEAD"]);
        write("first", "second");
        run(&["add", "."]);
        run(&["commit", "--quiet", "-m", "beta choice"]);
        let second = run(&["rev-parse", "HEAD"]);
        if rename {
            write("renamed", "second");
            run(&["add", "."]);
            run(&["commit", "--quiet", "-m", "Rename the submitted global"]);
            first = run(&["rev-parse", "HEAD"]);
        }
        run(&["checkout", "--quiet", "base"]);
        let sides = git::fetch(
            &root,
            "batch",
            &cache,
            &mut history_tests::no_host,
            &mut |_| {},
            &git::Turn::first(&|| Ok(())),
        )
        .unwrap();
        let changes = entries::changes(&sides.base_dir, &sides.head_dir, &sides.files, None);
        let before = functions(&root, &cache, &sides, &changes, None).unwrap();
        assert_eq!(before.len(), 2);
        let alpha = before
            .iter()
            .find(|f| f.id.function.function == atlas_shared::nid("alpha"))
            .unwrap();
        let beta = before
            .iter()
            .find(|f| f.id.function.function == atlas_shared::nid("beta"))
            .unwrap();
        assert_eq!(alpha.head, first);
        if global {
            assert!(alpha
                .changes
                .iter()
                .any(|id| changes.changes[*id].kind == atlas_api::ChangeKind::Global));
        }
        assert_eq!(beta.head, second);
        let path = marks::path(&cache, &root);
        for f in &before {
            marks::set(
                &path,
                &atlas_api::MarkReview {
                    against: atlas_api::Revision(0),
                    pr: "batch".into(),
                    function: f.id.clone(),
                    head: f.head.clone(),
                    mark: atlas_api::ReviewMark::Ok,
                },
                before.clone(),
            )
            .unwrap();
        }
        run(&["checkout", "--quiet", "batch"]);
        write("corrected", "second");
        run(&["add", "."]);
        run(&["commit", "--quiet", "-m", "alpha correction"]);
        let correction = run(&["rev-parse", "HEAD"]);
        run(&["checkout", "--quiet", "base"]);
        let sides = git::fetch(
            &root,
            "batch",
            &cache,
            &mut history_tests::no_host,
            &mut |_| {},
            &git::Turn::first(&|| Ok(())),
        )
        .unwrap();
        let changes = entries::changes(&sides.base_dir, &sides.head_dir, &sides.files, None);
        let after = marks::get(
            &path,
            "batch",
            functions(&root, &cache, &sides, &changes, None).unwrap(),
        )
        .unwrap();
        let alpha = after
            .iter()
            .find(|f| f.id.function.function == atlas_shared::nid("alpha"))
            .unwrap();
        let beta = after
            .iter()
            .find(|f| f.id.function.function == atlas_shared::nid("beta"))
            .unwrap();
        assert_eq!(alpha.head, correction);
        assert_eq!(alpha.mark, atlas_api::ReviewMark::Unread);
        if global {
            assert_eq!(
                alpha
                    .changes
                    .iter()
                    .filter(|id| changes.changes[**id].kind == atlas_api::ChangeKind::Global)
                    .count(),
                1
            );
        }
        assert_eq!(alpha.history[0].head, first);
        // Control: sharing the very same names file does not reset beta's approval.
        assert_eq!(beta.head, second);
        assert_eq!(beta.mark, atlas_api::ReviewMark::Ok);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
