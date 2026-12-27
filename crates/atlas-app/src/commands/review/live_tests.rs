// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! atl-107.65: a pull request opens once its entries are read, its checks and its open items
//! after; its sides stay open between functions; what makes it stop ends the work behind it. The
//! project is synthetic and measures no module, so no C is read here: `tests/review.rs` compares
//! that.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::time::{Duration, Instant};

use atlas_api::{Atlas, Job, JobState, MarkReview, Refusal, ReviewAsk, ReviewMark, StartJob};
use serde_json::json;

use super::history_tests::git_in;
use super::live::{Live, Shown, KEPT, MOVED};
use super::sides::{Open, VERSIONS};
use super::*;

const NAMES: [&str; 4] = ["alpha", "beta", "gamma", "delta"];
const PR: &str = "batch";

/// The projects whose reviews wait before their first check, and the review caches whose names
/// and open items are not read yet.
static HELD: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());
static LET_GO: Condvar = Condvar::new();

/// Called by a review before its first check: waits while its project is held.
pub(super) fn held(root: &Path, stop: &dyn Fn() -> Result<(), String>) -> Result<(), String> {
    let mut held = HELD.lock().unwrap();
    while held.contains(root) {
        stop()?;
        held = LET_GO
            .wait_timeout(held, Duration::from_millis(10))
            .unwrap()
            .0;
    }
    Ok(())
}

/// Where a review of a project is made to panic, or what is seen of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Plant {
    Reader,
    Ahead,
    Task,
    Check,
}

/// By a project's review cache, where its reviews panic, and how often they did.
static PLANTED: Mutex<BTreeMap<(PathBuf, Plant), usize>> = Mutex::new(BTreeMap::new());

/// Called where a review reads, of the side at `dir`: panics where the test planted it, and a task
/// waits while its cache is held.
pub(super) fn planted(dir: &Path, at: Plant) {
    let task = at == Plant::Task;
    while task && HELD.lock().unwrap().iter().any(|h| dir.starts_with(h)) {
        std::thread::sleep(Duration::from_millis(5));
    }
    let mut planted = PLANTED.lock().unwrap();
    let here = planted
        .iter_mut()
        .find(|((cache, plant), _)| *plant == at && dir.starts_with(cache));
    if let Some((_, times)) = here {
        *times += 1;
        drop(planted);
        panic!("a panic planted in {at:?}");
    }
}

fn plant(project: &Project, at: Plant) {
    let key = (project.cache.clone(), at);
    PLANTED.lock().unwrap().insert(key, 0);
}

fn unplant(project: &Project, at: Plant) {
    let key = (project.cache.clone(), at);
    PLANTED.lock().unwrap().remove(&key);
}

fn panics(project: &Project, at: Plant) -> usize {
    PLANTED.lock().unwrap()[&(project.cache.clone(), at)]
}

/// What the list's thread did.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Seen {
    /// A pull request to read, and a review being made.
    Waited,
    Began,
    /// Its fetch holds the cache's repository.
    Fetching,
    /// Its fetch was told to end.
    Told,
    /// Its fetch has ended, and the history is to be read.
    Reading,
    GaveUp,
    /// The checks of a review wait for another's.
    Queued,
}

static SEEN: Mutex<BTreeMap<(PathBuf, Seen), usize>> = Mutex::new(BTreeMap::new());

/// `what` happened to the project at `root`, or to its review cache.
pub(super) fn saw(root: &Path, what: Seen) {
    let key = (root.to_path_buf(), what);
    *SEEN.lock().unwrap().entry(key).or_default() += 1;
}

fn seen(project: &Project, what: Seen) -> usize {
    let key = (project.root.clone(), what);
    SEEN.lock().unwrap().get(&key).copied().unwrap_or(0)
}

/// How the list's fetch of a project does not end by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pace {
    /// Until the test lets it.
    Deaf,
    /// Until it is told to.
    Hears,
    /// Told to end, it ends only once the test lets it, as git takes a while to.
    Late,
    /// The history read after it is what does not end.
    History,
}

static FETCH: Mutex<BTreeMap<PathBuf, Pace>> = Mutex::new(BTreeMap::new());

fn pace(root: &Path) -> Option<Pace> {
    FETCH.lock().unwrap().get(root).copied()
}

/// Called by a fetch that has the cache's repository to itself.
pub(super) fn fetching(root: &Path, turn: &git::Turn<'_>) -> Result<(), String> {
    if turn.gives_way.is_none() {
        return Ok(());
    }
    saw(root, Seen::Fetching);
    loop {
        match pace(root) {
            None | Some(Pace::History) => return Ok(()),
            Some(Pace::Hears) => turn.go_on()?,
            Some(Pace::Late) => {
                if let Err(why) = turn.go_on() {
                    saw(root, Seen::Told);
                    while pace(root).is_some() {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    return Err(why);
                }
            }
            Some(Pace::Deaf) => {}
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Called before a history is read, the cache's repository let go of.
pub(super) fn reading(root: &Path, stop: &dyn Fn() -> Result<(), String>) -> Result<(), String> {
    while pace(root) == Some(Pace::History) {
        saw(root, Seen::Reading);
        stop()?;
        std::thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}

/// The list's fetches of a project, slow until it is dropped.
struct Slow(PathBuf);

impl Slow {
    fn on(project: &Project, pace: Pace) -> Slow {
        let root = project.root.clone();
        FETCH.lock().unwrap().insert(root.clone(), pace);
        Slow(root)
    }
}

impl Drop for Slow {
    fn drop(&mut self) {
        FETCH.lock().unwrap().remove(&self.0);
    }
}

/// The checks of the reviews of a project, held until it is dropped.
struct Hold(PathBuf);

impl Hold {
    fn on(root: &Path) -> Hold {
        HELD.lock().unwrap().insert(root.to_path_buf());
        Hold(root.to_path_buf())
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        HELD.lock().unwrap().remove(&self.0);
        LET_GO.notify_all();
    }
}

/// The open pull requests a service lists: each branch at its head now.
struct Pulls(PathBuf);

impl crate::model_batch::PullRequests for Pulls {
    fn create(&mut self, _: &crate::model_batch::PullRequest) -> Result<String, String> {
        Err("creates none".into())
    }
    fn list(
        &mut self,
        _: &Path,
        _: &dyn Fn() -> bool,
    ) -> Result<Vec<atlas_api::PullRequestHead>, String> {
        Ok(vec![atlas_api::PullRequestHead {
            pr: PR.into(),
            title: "Synthetic batch".into(),
            head: git_in(&self.0, &["rev-parse", PR]),
            base: String::new(),
            branch: String::new(),
        }])
    }
    fn merge(&mut self, _: &Path, _: &str, _: &str) -> Result<String, String> {
        Ok(String::new())
    }
}

/// A project whose pull request `batch` documents four functions, a commit each.
struct Project {
    _dir: atlas_testkit::temp::TempDir,
    root: PathBuf,
    cache: PathBuf,
}

impl Project {
    fn new() -> Project {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let top = dir.canonicalize().unwrap();
        let project = Project {
            root: top.join("project"),
            cache: top.join("review"),
            _dir: dir,
        };
        std::fs::create_dir_all(project.root.join("names")).unwrap();
        std::fs::create_dir_all(top.join("store")).unwrap();
        project.git(&["init", "--quiet", "-b", "main"]);
        let functions: serde_json::Map<_, _> = NAMES
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let at = format!("{:#x}", 0x100 * (i + 1));
                (atlas_shared::nid(name), json!({ "address": at }))
            })
            .collect();
        let image = "libSynthetic.sprx";
        let doc = json!({"schema": atlas_format::schema::MEASURED, "library": "libSynthetic",
            "image": {"firmware": "11.00", "platform": "ps4", "name": image,
                "source_path": image, "sha256": "a".repeat(64)}, "functions": functions});
        atlas_format::layout::write(
            &project.root.join("measured/ps4/libSynthetic"),
            &doc,
            atlas_format::layout::Family::Library,
            &atlas_format::layout::unmeasured,
            None,
        )
        .unwrap();
        project.names(0);
        project.commit("initial synthetic data");
        project.git(&["checkout", "--quiet", "-b", PR]);
        for changed in 1..=NAMES.len() {
            project.names(changed);
            project.commit("a synthetic choice");
        }
        project.git(&["checkout", "--quiet", "main"]);
        project
    }

    fn git(&self, args: &[&str]) -> String {
        git_in(&self.root, args)
    }

    fn commit(&self, message: &str) {
        self.git(&["add", "--all", "."]);
        self.git(&["commit", "--quiet", "-m", message]);
    }

    /// names/ with the first `changed` functions documented anew.
    fn names(&self, changed: usize) {
        let functions: Vec<_> = NAMES
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let doc = if i < changed { "After." } else { "Before." };
                json!({"function": name, "doc": doc})
            })
            .collect();
        let doc = json!({"schema": atlas_choices::names::SCHEMA, "library": "libSynthetic",
            "functions": functions});
        let text = atlas_choices::names::write(doc.as_object().unwrap(), "");
        std::fs::write(self.root.join("names/libSynthetic.yaml"), text).unwrap();
    }

    /// A correction pushed to the pull request.
    fn push(&self) {
        self.git(&["checkout", "--quiet", PR]);
        self.names(1);
        self.commit("a correction");
        self.git(&["checkout", "--quiet", "main"]);
    }

    fn app(&self) -> App {
        let settings = crate::settings::Settings::located().unwrap_or_else(|e| panic!("{e}"));
        let mut inputs = Inputs::new(&self.root, self.root.join("../store"), settings);
        inputs.pinned_pages = false;
        inputs.review_cache = Some(self.cache.clone());
        App::opened(inputs, None, Some("libSynthetic"), "synthetic review")
            .unwrap_or_else(|e| panic!("{e}"))
            .with_pull_requests(Pulls(self.root.clone()))
    }

    fn ask(&self) -> Ask {
        self.app().review_ask(Of::Pull(PR.into())).unwrap()
    }
}

/// The review of `ask` made here, `listed` called before its first check.
fn made(ask: &Ask, listed: &dyn Fn(&Arc<Shown>)) -> Result<Arc<Shown>, String> {
    run(ask, &mut |_| {}, &|_| {}, &|| false, listed)
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let since = Instant::now();
    while !done() {
        // Long, for the tests run as threads of one process, where every git started stops them all.
        assert!(since.elapsed() < Duration::from_secs(300), "{what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn after(live: &Live, n: usize) -> ReviewAsk {
    ReviewAsk::After(live.functions()[n].id.clone())
}

#[test]
fn a_pull_request_opens_before_its_checks_and_says_what_is_not_known() {
    let project = Project::new();
    let ask = project.ask();
    let early = Mutex::new(None);
    let shown = made(&ask, &|shown| {
        let held = Held::new(Arc::clone(shown)).unwrap();
        let review = held.review();
        assert_eq!(review.verdict, Verdict::Checking);
        assert_eq!(review.pending, CHECKS);
        assert!(review.is_pending() && review.checks.is_empty());
        assert_eq!(review.changes.len(), NAMES.len());
        // Every function opens, and none passes for having nothing open.
        let details: Vec<_> = (0..NAMES.len())
            .map(|n| held.live().detail(&after(held.live(), n)).unwrap())
            .collect();
        for f in held.live().functions() {
            assert!(!(f.open_items_pending && f.open_items.is_some()), "{f:?}");
        }
        assert!(review.summary.contains(&Verdict::Checking.words()));
        *early.lock().unwrap() = Some(details);
    })
    .unwrap();
    // Control: once the checks end nothing is pending, each check is there and has a verdict.
    let review = shown.0.review();
    assert!(!review.is_pending() && !review.readings_pending);
    let checks: Vec<_> = review.checks.iter().map(|c| c.check.as_str()).collect();
    assert_eq!(checks, CHECKS);
    assert!(matches!(
        review.verdict,
        Verdict::Accept | Verdict::Reject { .. }
    ));
    let functions = shown.0.functions();
    assert!(functions.iter().all(|f| !f.open_items_pending));
    // What was opened before the checks is what is opened after them.
    let held = Held::new(shown).unwrap();
    let late: Vec<_> = (0..NAMES.len())
        .map(|n| held.live().detail(&after(held.live(), n)).unwrap())
        .collect();
    assert_eq!(early.into_inner().unwrap().unwrap(), late);
}

#[test]
fn a_function_reads_the_same_from_sides_kept_open_as_from_its_own() {
    let project = Project::new();
    let shown = made(&project.ask(), &|_| {}).unwrap();
    let review = shown.0.review();
    let functions = shown.0.functions();
    let read = |open: &mut Open, n: usize| {
        let f = &functions[n];
        let changes: Vec<_> = f
            .changes
            .iter()
            .map(|c| review.changes[*c].clone())
            .collect();
        let detail = open.function(f, &changes);
        open.aligned(detail)
    };
    let new = || Open::new(Arc::clone(&shown.0.laid));
    let own: Vec<_> = (0..functions.len()).map(|n| read(&mut new(), n)).collect();
    let mut kept = new();
    for n in [2, 0, 3, 1, 2] {
        assert_eq!(read(&mut kept, n), own[n]);
    }
    assert_eq!(kept.opened(), 2, "one base and one head for every function");
    // Controls: the functions differ, and another version is other sides.
    assert_ne!(own[0], own[1]);
    let mut id = functions[0].id.clone();
    for firmware in ["10.00", "9.00", "8.00"] {
        id.firmware = firmware.into();
        kept.head_of(&id).ok();
        assert!(kept.versions() <= VERSIONS);
    }
    read(&mut kept, 0);
    assert_eq!(kept.opened(), 4, "let go of, and opened again");
}

#[test]
fn the_next_unread_function_is_read_ahead_and_the_persons_query_comes_first() {
    let project = Project::new();
    let shown = made(&project.ask(), &|_| {}).unwrap();
    let live = &shown.0;
    until("nothing left to read ahead", || live.idle());
    // Nobody answers the person yet: what they ask waits, the last opened first.
    assert!(live.ready(&after(live, 0)).unwrap(), "the first unread one");
    until("read ahead", || live.answered(&after(live, 1)));
    assert!(live.ready(&after(live, 1)).unwrap());
    assert_eq!(live.taken(), None);
    until("nothing left to read ahead", || live.idle());
    // Control: the one after next is not read until the person is at the one before it.
    assert!(!live.answered(&after(live, 3)));
    live.stop("the reading ahead ended");
    let callers = |n: usize| ReviewAsk::Callers(live.functions()[n].id.clone());
    assert!(!live.ready(&callers(0)).unwrap());
    assert!(!live.ready(&callers(3)).unwrap());
    assert!(!live.ready(&after(live, 3)).unwrap());
    assert_eq!(live.taken(), Some(after(live, 3)), "its C before callers");
    // What the thread ahead reads already is left to it, and the person's next query goes on.
    live.pretend_ahead(Some(ReviewAsk::Compared(live.functions()[3].id.clone())));
    assert_eq!(live.taken(), Some(callers(3)));
    live.pretend_ahead(None);
    // A query nobody waits for and nobody asks again is dropped, one waited for never.
    live.forget_asks();
    assert_eq!(live.taken(), None);
}

#[test]
fn a_mark_moves_what_is_read_ahead() {
    let project = Project::new();
    let shown = made(&project.ask(), &|_| {}).unwrap();
    let live = &shown.0;
    until("nothing left to read ahead", || live.idle());
    let ids: Vec<_> = live.functions().into_iter().map(|f| f.id).collect();
    live.marked(&ids[1], false);
    assert!(live.ready(&after(live, 0)).unwrap());
    until("nothing left to read ahead", || live.idle());
    assert!(live.answered(&after(live, 2)));
    // Control: the one marked was next in the list, and unread again it is read.
    assert!(!live.answered(&after(live, 1)));
    live.marked(&ids[1], true);
    until("nothing left to read ahead", || live.idle());
    assert!(live.answered(&after(live, 1)));
}

#[test]
fn the_answers_kept_are_bounded_and_the_one_used_last_stays() {
    let project = Project::new();
    let shown = made(&project.ask(), &|_| {}).unwrap();
    let live = &shown.0;
    until("nothing left to read ahead", || live.idle());
    let used = after(live, 0);
    assert!(live.answered(&used));
    for n in 0..2 * KEPT {
        live.detail(&used).unwrap();
        live.keep_empty(ReviewAsk::Change(1000 + n));
    }
    assert_eq!(live.kept(), KEPT);
    assert!(live.answered(&used));
    // Control: one not used since is gone.
    assert!(!live.answered(&ReviewAsk::Change(1000)));
}

#[test]
fn a_review_let_go_of_ends_its_threads() {
    let project = Project::new();
    let kept: Mutex<Weak<Live>> = Mutex::default();
    let shown = made(&project.ask(), &|shown| {
        *kept.lock().unwrap() = Arc::downgrade(&shown.0);
    })
    .unwrap();
    let held = Held::new(shown).unwrap();
    let weak = kept.into_inner().unwrap();
    held.live().detail(&after(held.live(), 0)).unwrap();
    // Control: held, its threads hold it too.
    assert!(weak.strong_count() >= 3, "{}", weak.strong_count());
    drop(held);
    until("the threads ended", || weak.upgrade().is_none());
}

#[test]
fn the_list_and_the_review_read_a_pull_requests_entries_once() {
    let project = Project::new();
    let app = project.app();
    let ask = app.review_ask(Of::Pull(PR.into())).unwrap();
    let read = || Arc::clone(ask.kept.lock().unwrap().get(PR).expect("read"));
    app.pull_requests(app.revision()).unwrap();
    let listed = read();
    made(&ask, &|_| {}).unwrap();
    assert!(Arc::ptr_eq(&listed, &read()));
    // Control: a head that moved is read again.
    project.push();
    made(&ask, &|_| {}).unwrap();
    assert!(!Arc::ptr_eq(&listed, &read()));
}

const OWN_ERROR: &str = "orbatlas's own error";

/// The two open pull requests of [`Project`]: `batch`, and `small`, its first commit. The host
/// names them only while it is not held, and says how often it was asked.
struct Two {
    root: PathBuf,
    held: Arc<AtomicBool>,
    asked: Arc<AtomicUsize>,
    base: Arc<Mutex<String>>,
}

const SMALL: &str = "small";

impl crate::model_batch::PullRequests for Two {
    fn create(&mut self, _: &crate::model_batch::PullRequest) -> Result<String, String> {
        Err("creates none".into())
    }
    fn list(
        &mut self,
        _: &Path,
        stop: &dyn Fn() -> bool,
    ) -> Result<Vec<atlas_api::PullRequestHead>, String> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        while self.held.load(Ordering::SeqCst) {
            if stop() {
                return Err("cancelled".into());
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        let named = |pr: &str| atlas_api::PullRequestHead {
            pr: pr.into(),
            title: format!("Synthetic {pr}"),
            head: git_in(&self.root, &["rev-parse", pr]),
            base: self.base.lock().unwrap().clone(),
            branch: pr.into(),
        };
        Ok(vec![named(SMALL), named(PR)])
    }
    fn base(&mut self, _: &Path, _: &str, _: &dyn Fn() -> bool) -> Result<String, String> {
        Ok("main".into())
    }
}

/// `project` with [`Two`] open, its host held.
fn two(project: &Project) -> (App, Arc<AtomicBool>, Arc<AtomicUsize>) {
    two_into(project, Arc::default())
}

/// [`two`], which merge into the branch `base` is now.
fn two_into(
    project: &Project,
    base: Arc<Mutex<String>>,
) -> (App, Arc<AtomicBool>, Arc<AtomicUsize>) {
    project.git(&["branch", SMALL, &format!("{PR}~3")]);
    let (held, asked) = (Arc::new(AtomicBool::new(true)), Arc::default());
    let app = project.app().with_pull_requests(Two {
        root: project.root.clone(),
        held: Arc::clone(&held),
        asked: Arc::clone(&asked),
        base,
    });
    (app, held, asked)
}

/// The list as it is known now, `None` before the host named any.
fn known(app: &App) -> Option<atlas_api::KnownPullRequests> {
    match app.pull_requests_known(app.revision(), 0) {
        Err(Refusal::Loading) => None,
        known => Some(known.unwrap()),
    }
}

#[test]
fn a_review_is_shown_while_the_host_names_no_pull_request() {
    let project = Project::new();
    let (mut app, host, asked) = two(&project);
    assert!(known(&app).is_none());
    until("the host is asked", || asked.load(Ordering::SeqCst) > 0);
    let hold = Hold::on(&project.root);
    let started = opened(&mut app);
    assert_eq!(verdict(&app), Verdict::Checking);
    drop(hold);
    assert!(matches!(ended(&started), JobState::Succeeded { .. }));
    app.finish_job(started.id).unwrap();
    assert!(!app.review(app.revision()).unwrap().is_pending());
    assert!(known(&app).is_none(), "the host has not answered yet");
    // Control: once it does, the same list has every pull request.
    host.store(false, Ordering::SeqCst);
    until("the list is whole", || {
        known(&app).is_some_and(|k| !k.is_pending() && k.pulls.len() == 2)
    });
}

#[test]
fn the_host_answers_another_asking_before_the_list() {
    let project = Project::new();
    let (app, host, asked) = two(&project);
    assert!(known(&app).is_none());
    until("the host is asked", || asked.load(Ordering::SeqCst) > 0);
    let service = app.review_ask(Of::Pull(PR.into())).unwrap().service;
    let since = Instant::now();
    let late = || since.elapsed() > Duration::from_secs(20);
    let into = merges_into(&service, &project.root, 7, &late);
    assert_eq!(into, Ok("main".into()));
    // Control: the list gave way, and is asked again after.
    until("asked again", || asked.load(Ordering::SeqCst) > 1);
    assert!(known(&app).is_none());
    host.store(false, Ordering::SeqCst);
    until("the list is named", || known(&app).is_some());
}

#[test]
fn the_list_names_each_pull_request_at_once_and_reads_none_while_one_is_reviewed() {
    let project = Project::new();
    let (mut app, host, _) = two(&project);
    host.store(false, Ordering::SeqCst);
    let hold = Hold::on(&project.root);
    let started = opened(&mut app);
    until("the host named them", || {
        known(&app).is_some_and(|k| !k.asking)
    });
    // Its thread has a pull request to read, and either waits or reads it.
    until("the list has one to read", || {
        known(&app);
        seen(&project, Seen::Waited) + seen(&project, Seen::Began) > 0
    });
    assert_eq!(seen(&project, Seen::Began), 0);
    let early = known(&app).unwrap();
    let of = |known: &atlas_api::KnownPullRequests, pr: &str| {
        let row = known.pulls.iter().find(|p| p.pull_request.pr == pr);
        row.unwrap().clone()
    };
    // The one reviewed is read by its review; the other, first in the list, is said to be unread.
    assert_eq!(of(&early, PR).functions.len(), NAMES.len());
    let small = of(&early, SMALL);
    assert!(small.functions_pending && small.functions.is_empty() && !small.all_ok());
    assert_eq!(small.pull_request.title, "Synthetic small");
    // Control: the review ended, it is read, and the list is the one waited for whole.
    drop(hold);
    assert!(matches!(ended(&started), JobState::Succeeded { .. }));
    app.finish_job(started.id).unwrap();
    until("the list is whole", || {
        known(&app).is_some_and(|k| !k.is_pending())
    });
    let whole = app.pull_requests(app.revision()).unwrap();
    assert_eq!(known(&app).unwrap().pulls, whole);
    assert_eq!(of(&known(&app).unwrap(), SMALL).functions.len(), 1);
}

#[test]
fn the_entries_of_one_pull_request_alone_are_held_and_its_functions_stay() {
    let project = Project::new();
    let (app, host, _) = two(&project);
    host.store(false, Ordering::SeqCst);
    let whole = app.pull_requests(app.revision()).unwrap();
    let ask = app.review_ask(Of::Pull(SMALL.into())).unwrap();
    let held = || {
        let kept = ask.kept.lock().unwrap();
        let of = |pr: &str| kept[pr].changes.is_some();
        (of(SMALL), of(PR))
    };
    let none = || {
        let kept = ask.kept.lock().unwrap();
        kept.values().filter(|r| r.changes.is_some()).count()
    };
    // The list read both, `batch` last.
    assert_eq!((held(), none()), ((false, true), 1));
    let shown = made(&ask, &|_| {}).unwrap();
    assert_eq!((held(), none()), ((true, false), 1));
    // Control: the entries compared again are those a first reading has.
    let first = made(
        &project.app().review_ask(Of::Pull(SMALL.into())).unwrap(),
        &|_| {},
    )
    .unwrap();
    assert_eq!(shown.0.review(), first.0.review());
    assert_eq!(app.pull_requests(app.revision()).unwrap(), whole);
}

#[test]
fn a_history_is_given_up_before_its_next_commit() {
    let project = Project::new();
    let ask = project.ask();
    let pulls = asked(&ask.service).list(&project.root, &|| false).unwrap();
    let asked = AtomicUsize::new(0);
    let read = |most: usize| {
        asked.store(0, Ordering::SeqCst);
        let stop = || match asked.fetch_add(1, Ordering::SeqCst) < most {
            true => Ok(()),
            false => Err("cancelled".to_string()),
        };
        let root = &project.root;
        super::pulls::read(
            root,
            &ask.cache,
            None,
            &ask.kept,
            &pulls[0],
            &git::Turn::first(&stop),
        )
        .map(|r| r.0.len())
    };
    assert_eq!(read(3), Err("cancelled".into()));
    assert!(ask.kept.lock().unwrap().is_empty());
    // Control: nothing stops it, and every commit is read.
    assert_eq!(read(usize::MAX), Ok(NAMES.len()));
}

/// `app` reviewing the pull request, opened with its checks held.
fn opened(app: &mut App) -> atlas_api::Started {
    let started = app
        .start_job(StartJob {
            against: app.revision(),
            job: Job::Review { pr: PR.into() },
        })
        .unwrap();
    until("listed", || {
        let state = started.watch.progress().state;
        assert!(!state.ended(), "{state:?}");
        started.watch.listed()
    });
    app.open_review(started.id).unwrap();
    started
}

fn verdict(app: &App) -> Verdict {
    app.review(app.revision()).unwrap().verdict
}

fn ended(started: &atlas_api::Started) -> JobState {
    until("the job ended", || started.watch.progress().state.ended());
    started.watch.progress().state
}

#[test]
fn nothing_merges_before_every_check_has_ended() {
    let project = Project::new();
    let mut app = project.app();
    let hold = Hold::on(&project.root);
    let started = opened(&mut app);
    let functions = app.review_functions(app.revision()).unwrap();
    assert_eq!(functions.len(), NAMES.len());
    for f in functions {
        // A mark given before the checks end counts.
        app.mark_review(MarkReview {
            against: app.revision(),
            pr: PR.into(),
            function: f.id,
            head: f.head,
            mark: ReviewMark::Ok,
        })
        .unwrap();
    }
    let merge = |app: &mut App| {
        let review = app.review(app.revision()).unwrap();
        app.merge_review(atlas_api::MergeReview {
            against: app.revision(),
            pr: review.pr,
            head: review.head,
        })
    };
    let why = merge(&mut app).unwrap_err().to_string();
    let unchecked = "nothing is merged before every check has ended";
    assert!(why.contains(unchecked), "{why}");
    assert!(!app.review(app.revision()).unwrap().merged);
    drop(hold);
    assert!(matches!(ended(&started), JobState::Succeeded { .. }));
    app.finish_job(started.id).unwrap();
    assert!(app
        .review_functions(app.revision())
        .unwrap()
        .iter()
        .all(|f| f.mark == ReviewMark::Ok));
    // Control: the same review, its checks ended, merges where they pass and says which fails.
    let checked = verdict(&app);
    let merged = merge(&mut app);
    assert_eq!(merged.is_ok(), checked == Verdict::Accept, "{checked:?}");
}

#[test]
fn cancelling_a_review_leaves_it_open_with_no_verdict() {
    let project = Project::new();
    let mut app = project.app();
    let _hold = Hold::on(&project.root);
    let started = opened(&mut app);
    started.watch.cancel();
    let Verdict::Unfinished { why } = verdict(&app) else {
        panic!("{:?}", verdict(&app))
    };
    for check in CHECKS {
        assert!(why.contains(check), "{why}");
    }
    assert!(matches!(ended(&started), JobState::Cancelled));
    let review = app.review(app.revision()).unwrap();
    assert!(!review.is_pending() && review.checks.is_empty());
    // What is known stays, and a function still opens; its open items are not said to be coming.
    let functions = app.review_functions(app.revision()).unwrap();
    assert!(functions.iter().all(|f| !f.open_items_pending));
    app.review_function_after(app.revision(), &functions[3].id)
        .unwrap();
}

#[test]
fn a_new_review_ends_the_one_being_checked() {
    let project = Project::new();
    let mut app = project.app();
    let hold = Hold::on(&project.root);
    let first = opened(&mut app);
    let second = opened(&mut app);
    assert!(matches!(ended(&first), JobState::Cancelled));
    assert_eq!(verdict(&app), Verdict::Checking);
    // Control: the second goes on to its verdict.
    drop(hold);
    assert!(matches!(ended(&second), JobState::Succeeded { .. }));
    app.finish_job(second.id).unwrap();
    assert!(!app.review(app.revision()).unwrap().is_pending());
}

#[test]
fn a_head_that_moved_ends_the_checks_of_the_old_one() {
    let project = Project::new();
    let _hold = Hold::on(&project.root);
    let mut app = project.app();
    let started = opened(&mut app);
    // Control: the list asked while the head is where it was changes nothing.
    app.pull_requests(app.revision()).unwrap();
    assert_eq!(verdict(&app), Verdict::Checking);
    project.push();
    app.pull_requests(app.revision()).unwrap();
    assert!(matches!(verdict(&app), Verdict::Unfinished { why } if why.contains(MOVED)));
    assert!(matches!(ended(&started), JobState::Failed { why } if why.contains(MOVED)));

    // A decision given on the old head finds it moved as well.
    let started = opened(&mut app);
    let f = app.review_functions(app.revision()).unwrap()[0].clone();
    project.names(0);
    project.git(&["branch", "-f", PR, &format!("{PR}~1")]);
    let refused = app.mark_review(MarkReview {
        against: app.revision(),
        pr: PR.into(),
        function: f.id,
        head: f.head,
        mark: ReviewMark::Ok,
    });
    assert!(refused.unwrap_err().to_string().contains(MOVED));
    assert!(matches!(ended(&started), JobState::Failed { .. }));
}

#[test]
fn closing_the_project_ends_its_review() {
    let project = Project::new();
    let _hold = Hold::on(&project.root);
    let mut app = project.app();
    let started = opened(&mut app);
    assert!(!started.watch.progress().state.ended());
    drop(app);
    assert!(matches!(ended(&started), JobState::Cancelled));
}

#[test]
fn only_a_running_review_that_is_listed_opens() {
    let project = Project::new();
    let mut app = project.app();
    let hold = Hold::on(&project.root);
    let started = opened(&mut app);
    drop(hold);
    assert!(matches!(ended(&started), JobState::Succeeded { .. }));
    // Ended, it is finished as any job is.
    let late: Result<_, Refusal> = app.open_review(started.id);
    assert!(late.is_err());
    app.finish_job(started.id).unwrap();
}

fn mark(app: &mut App, n: usize) -> Result<atlas_api::Applied, Refusal> {
    let f = app.review_functions(app.revision())?[n].clone();
    app.mark_review(MarkReview {
        against: app.revision(),
        pr: PR.into(),
        function: f.id,
        head: f.head,
        mark: ReviewMark::Ok,
    })
}

#[test]
fn a_panic_while_reading_ahead_neither_loops_nor_holds_the_job() {
    let project = Project::new();
    plant(&project, Plant::Ahead);
    let mut app = project.app();
    let started = opened(&mut app);
    assert!(matches!(ended(&started), JobState::Succeeded { .. }));
    app.finish_job(started.id).unwrap();
    assert_eq!(panics(&project, Plant::Ahead), 1, "tried once");
    // The project measures no module, so no open item is read: none is for a panic.
    let review = app.review(app.revision()).unwrap();
    assert!(!review.readings_unread.unwrap().contains(OWN_ERROR));
    // The person who opens it is answered by the other thread.
    let functions = app.review_functions(app.revision()).unwrap();
    let detail = app
        .review_function_after(app.revision(), &functions[0].id)
        .unwrap();
    assert!(
        !detail.notes.iter().any(|n| n.contains("own error")),
        "{:?}",
        detail.notes
    );
}

#[test]
fn open_items_a_panic_left_unread_are_not_none() {
    let project = Project::new();
    // Control: read with no panic, they cannot be read for want of a module, and that is said.
    let shown = made(&project.ask(), &|_| {}).unwrap();
    let whole = &shown.0;
    assert!(whole.functions().iter().all(|f| f.open_items.is_none()));
    let whole = whole.review();
    let why = whole.readings_unread.clone().expect("said");
    let all = format!("those of {} function(s)", NAMES.len());
    assert!(why.contains(&all) && !why.contains(OWN_ERROR), "{why}");
    plant(&project, Plant::Task);
    let review = made(&project.ask(), &|_| {}).unwrap().0.review();
    assert_eq!(panics(&project, Plant::Task), 2 * NAMES.len());
    let why = review.readings_unread.expect("said");
    let own = format!("{} for {OWN_ERROR}", NAMES.len());
    assert!(why.contains(&all) && why.contains(&own), "{why}");
    // Control: the verdict is of the checks, and stays.
    assert_eq!(review.verdict, whole.verdict);
}

#[test]
fn open_items_cancelled_before_they_are_read_are_not_none() {
    let project = Project::new();
    let mut app = project.app();
    let hold = Hold::on(&project.cache);
    let started = opened(&mut app);
    until("the checks ended", || verdict(&app) != Verdict::Checking);
    let checked = app.review(app.revision()).unwrap();
    assert!(checked.readings_pending && checked.readings_unread.is_none());
    started.watch.cancel();
    drop(hold);
    assert!(matches!(ended(&started), JobState::Cancelled));
    let review = app.review(app.revision()).unwrap();
    assert!(!review.readings_pending && review.readings.is_empty());
    assert_eq!(review.readings_unread.as_deref(), Some("cancelled"));
    assert_eq!(review.verdict, checked.verdict, "every check had ended");
}

#[test]
fn a_check_that_panics_fails_the_review_and_merges_nothing() {
    let project = Project::new();
    let mut app = project.app();
    let hold = Hold::on(&project.root);
    let started = opened(&mut app);
    for n in 0..NAMES.len() {
        mark(&mut app, n).unwrap();
    }
    plant(&project, Plant::Check);
    drop(hold);
    let JobState::Failed { why } = ended(&started) else {
        panic!("{:?}", started.watch.progress().state)
    };
    assert!(why.contains("a panic planted in Check"), "{why}");
    assert!(matches!(verdict(&app), Verdict::Unfinished { why } if why.contains("planted")));
    let review = app.review(app.revision()).unwrap();
    assert!(!review.is_pending());
    let merged = app.merge_review(atlas_api::MergeReview {
        against: app.revision(),
        pr: review.pr,
        head: review.head,
    });
    assert!(merged
        .unwrap_err()
        .to_string()
        .contains("before every check has ended"));
    // Control: the next review, its checks not planted, ends with a verdict.
    unplant(&project, Plant::Check);
    let started = opened(&mut app);
    assert!(matches!(ended(&started), JobState::Succeeded { .. }));
    app.finish_job(started.id).unwrap();
    assert!(!matches!(verdict(&app), Verdict::Unfinished { .. }));
}

/// `project`'s pull request reviewed and open, its list being fetched.
fn fetched_beside(project: &Project, pace: Pace) -> (App, Slow) {
    let (mut app, host, _) = two(project);
    host.store(false, Ordering::SeqCst);
    let started = opened(&mut app);
    assert!(matches!(ended(&started), JobState::Succeeded { .. }));
    app.finish_job(started.id).unwrap();
    let slow = Slow::on(project, pace);
    until("the list fetches", || {
        known(&app);
        seen(project, Seen::Fetching) > 0
    });
    (app, slow)
}

#[test]
fn a_mark_waits_for_no_fetch_of_the_list() {
    let project = Project::new();
    // A fetch that hears nothing, as one on a stalled network until its limit.
    let (mut app, slow) = fetched_beside(&project, Pace::Deaf);
    let (told, marked) = std::sync::mpsc::channel();
    let marking = std::thread::spawn(move || {
        let applied = mark(&mut app, 0).map(|_| ());
        let _ = told.send(applied);
        app
    });
    let applied = marked.recv_timeout(Duration::from_secs(30));
    // Control: what needs the cache's repository does wait for that fetch.
    let since = Instant::now();
    let late = || match since.elapsed() > Duration::from_millis(300) {
        true => Err("still waiting".to_string()),
        false => Ok(()),
    };
    let into = &mut |_| Ok("main".to_string());
    let turn = git::Turn::first(&late);
    let fetch = git::fetch(&project.root, PR, &project.cache, into, &mut |_| {}, &turn);
    drop(slow);
    drop(marking.join().unwrap());
    applied.expect("the mark waited for the list").unwrap();
    assert_eq!(fetch.err(), Some("still waiting".into()));
}

#[test]
fn a_review_fetches_before_the_list() {
    let project = Project::new();
    let (mut app, slow) = fetched_beside(&project, Pace::Hears);
    // The list's fetch would not end by itself.
    let started = opened(&mut app);
    assert!(matches!(ended(&started), JobState::Succeeded { .. }));
    app.finish_job(started.id).unwrap();
    assert!(seen(&project, Seen::GaveUp) > 0);
    // Control: what was given up is read once it can be.
    assert!(known(&app).unwrap().is_pending());
    drop(slow);
    until("the list is whole", || {
        known(&app).is_some_and(|k| !k.is_pending())
    });
}

/// How many pull requests the list of `app`, asked as `asked`, has begun to read once it is whole
/// and its thread has nothing left.
fn whole(project: &Project, app: &App, asked: u64) -> usize {
    until("the list is whole", || {
        let known = app.pull_requests_known(app.revision(), asked);
        known.is_ok_and(|k| !k.asking && !k.is_pending()) && !app.listing.is_running()
    });
    seen(project, Seen::Began)
}

#[test]
fn a_mark_fetches_no_pull_request_again() {
    let project = Project::new();
    let base = Arc::new(Mutex::new(String::from("main")));
    let (mut app, host, _) = two_into(&project, Arc::clone(&base));
    host.store(false, Ordering::SeqCst);
    let started = opened(&mut app);
    assert!(matches!(ended(&started), JobState::Succeeded { .. }));
    app.finish_job(started.id).unwrap();
    let before = whole(&project, &app, 0);
    assert!(before >= 2);
    mark(&mut app, 0).unwrap();
    assert_eq!(whole(&project, &app, 0), before);
    // Controls: a mark finds a new head of one, whose functions are then its own; another branch
    // of both; and another store.
    let small = |app: &App| {
        let known = known(app).unwrap();
        let row = known.pulls.into_iter().find(|p| p.pull_request.pr == SMALL);
        row.unwrap().functions.len()
    };
    assert_eq!(small(&app), 1);
    project.git(&["branch", "-f", SMALL, &format!("{PR}~2")]);
    mark(&mut app, 1).unwrap();
    assert_eq!(whole(&project, &app, 0), before + 1, "a new head");
    assert_eq!(small(&app), 2);
    *base.lock().unwrap() = "other".into();
    mark(&mut app, 2).unwrap();
    assert_eq!(whole(&project, &app, 0), before + 3, "a new base");
    std::fs::write(project.root.join("../store/synthetic"), "a module").unwrap();
    mark(&mut app, 3).unwrap();
    assert_eq!(whole(&project, &app, 0), before + 5, "a new store");
    // And so does a refresh, and what a merge asks for.
    assert_eq!(whole(&project, &app, 1), before + 7);
    app.listing.read_again();
    assert_eq!(whole(&project, &app, 1), before + 9);
}

#[test]
fn a_review_that_starts_ends_the_history_the_list_reads() {
    let project = Project::new();
    let (mut app, host, _) = two(&project);
    host.store(false, Ordering::SeqCst);
    let slow = Slow::on(&project, Pace::History);
    until("the list reads a history", || {
        known(&app);
        seen(&project, Seen::Reading) > 0
    });
    // Control: nothing else ends it.
    assert_eq!(seen(&project, Seen::GaveUp), 0);
    let hold = Hold::on(&project.root);
    let started = opened(&mut app);
    until("it is given up", || seen(&project, Seen::GaveUp) > 0);
    drop((slow, hold));
    assert!(matches!(ended(&started), JobState::Succeeded { .. }));
    app.finish_job(started.id).unwrap();
    until("the list is whole", || {
        known(&app).is_some_and(|k| !k.is_pending())
    });
}

/// What made the list's fetch give way is over by the time the fetch has ended: the pull request
/// is read again, and never said to be unreadable.
#[test]
fn a_fetch_given_up_for_a_review_that_was_cancelled_is_made_again() {
    for review in [true, false] {
        let project = Project::new();
        let (app, slow) = fetched_beside(&project, Pace::Late);
        let told = || seen(&project, Seen::Told) > 0;
        if review {
            let reviewing = Counted::one(&app.listing.reviewing);
            until("told", told);
            drop(reviewing);
        } else {
            // Something else that waits for the repository, as a merge does, given up too.
            let give_up = || match told() {
                true => Err("given up".to_string()),
                false => Ok(()),
            };
            let turn = git::Turn::first(&give_up);
            let into = &mut |_| Ok("main".to_string());
            let fetch = git::fetch(&project.root, PR, &project.cache, into, &mut |_| {}, &turn);
            assert_eq!(fetch.err(), Some("given up".into()));
        }
        drop(slow);
        until("the list is whole", || {
            known(&app).is_some_and(|k| !k.is_pending())
        });
        for pull in known(&app).unwrap().pulls {
            assert_eq!(pull.unread, None, "{review}");
            assert!(!pull.functions.is_empty());
        }
    }
}

#[test]
fn a_review_cancelled_while_anothers_checks_run_ends() {
    let project = Project::new();
    let mut app = project.app();
    let nothing = || Ok(());
    let checks = turns::take(&project.cache, turns::Of::Checks, false, &nothing);
    let started = opened(&mut app);
    until("its checks wait", || {
        let key = (project.cache.clone(), Seen::Queued);
        SEEN.lock().unwrap().contains_key(&key)
    });
    let waits = || turns::waited(&project.cache, turns::Of::Checks);
    assert!(waits());
    started.watch.cancel();
    assert!(matches!(ended(&started), JobState::Cancelled));
    // The job says so at once: its thread is to end too, with the checks still another's.
    until("it waits no more", || !waits());
    drop(checks.unwrap());
    // Control: nobody checks, and the next goes on.
    let started = opened(&mut app);
    assert!(matches!(ended(&started), JobState::Succeeded { .. }));
}

#[test]
fn a_merge_of_a_pull_request_put_back_to_an_older_commit_is_refused() {
    let project = Project::new();
    let mut app = project.app();
    let started = opened(&mut app);
    assert!(matches!(ended(&started), JobState::Succeeded { .. }));
    app.finish_job(started.id).unwrap();
    for n in 0..NAMES.len() {
        mark(&mut app, n).unwrap();
    }
    let merge = |app: &mut App| {
        let review = app.review(app.revision()).unwrap();
        app.merge_review(atlas_api::MergeReview {
            against: app.revision(),
            pr: review.pr,
            head: review.head,
        })
        .map(|_| ())
        .map_err(|r| r.to_string())
    };
    // Each function left has the head it was marked at.
    let head = project.git(&["rev-parse", PR]);
    project.git(&["branch", "-f", PR, &format!("{PR}~1")]);
    let why = merge(&mut app).unwrap_err();
    assert!(why.contains("head moved"), "{why}");
    // Control: at the head reviewed it is refused for nothing of the kind.
    project.git(&["branch", "-f", PR, &head]);
    let again = merge(&mut app);
    assert!(!again.is_err_and(|why| why.contains("head moved")));
}

#[test]
fn what_a_panic_left_unread_is_read_when_asked_again() {
    let project = Project::new();
    let shown = made(&project.ask(), &|_| {}).unwrap();
    until("nothing left to read ahead", || shown.0.idle());
    // The thread ahead ended, so the reader answers all.
    shown.0.stop("the reading ahead ended");
    let held = Held::new(shown).unwrap();
    let live = held.live();
    let id = live.functions()[3].id.clone();
    let failed = |detail: &atlas_api::ReviewDetail| detail.notes[0].contains(OWN_ERROR);
    let callers = || live.call_sites(&id).map(|_| ()).unwrap_err().to_string();
    plant(&project, Plant::Reader);
    let detail = live.detail(&after(live, 3)).unwrap();
    assert!(failed(&detail) && detail.c_unread.len() == 2, "{detail:?}");
    assert!(callers().contains(OWN_ERROR));
    // Control: it panics no more, and the same review answers both.
    unplant(&project, Plant::Reader);
    let detail = live.detail(&after(live, 3)).unwrap();
    assert!(!failed(&detail), "{:?}", detail.notes);
    assert!(!live
        .call_sites(&id)
        .is_err_and(|why| why.to_string().contains(OWN_ERROR)));
}

#[test]
fn a_mark_whose_head_could_not_be_asked_says_that_nothing_was_recorded() {
    let project = Project::new();
    let mut app = project.app();
    let started = opened(&mut app);
    assert!(matches!(ended(&started), JobState::Succeeded { .. }));
    app.finish_job(started.id).unwrap();
    project.git(&["branch", "-m", PR, "away"]);
    let why = mark(&mut app, 0).unwrap_err().to_string();
    assert!(why.contains("Nothing was recorded"), "{why}");
    assert!(why.contains("Try again"), "{why}");
    let marks = |app: &App| {
        app.review_functions(app.revision()).unwrap()[0]
            .mark
            .clone()
    };
    assert_eq!(marks(&app), ReviewMark::Unread);
    // Control: it can be asked again, and the same mark is.
    project.git(&["branch", "-m", "away", PR]);
    mark(&mut app, 0).unwrap();
    assert_eq!(marks(&app), ReviewMark::Ok);
}

#[test]
fn the_list_is_named_after_a_service_that_panicked() {
    struct Panics(Arc<AtomicUsize>);
    impl crate::model_batch::PullRequests for Panics {
        fn create(&mut self, _: &crate::model_batch::PullRequest) -> Result<String, String> {
            Err("creates none".into())
        }
        fn list(
            &mut self,
            _: &Path,
            _: &dyn Fn() -> bool,
        ) -> Result<Vec<atlas_api::PullRequestHead>, String> {
            if self.0.fetch_add(1, Ordering::SeqCst) == 0 {
                panic!("a planted panic of the service");
            }
            Ok(Vec::new())
        }
    }
    let asked = Arc::new(AtomicUsize::new(0));
    let service = Service::new(Panics(Arc::clone(&asked)));
    let since = Instant::now();
    let late = || since.elapsed() > Duration::from_secs(20);
    let root = Path::new("/nonexistent");
    let list = || service.list(root, &late);
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(list)).is_err());
    assert_eq!(list(), Ok(Vec::new()));
}

#[test]
fn a_host_that_still_names_the_head_before_moves_nothing() {
    let project = Project::new();
    let named = Arc::new(Mutex::new(String::new()));
    struct Says(Arc<Mutex<String>>);
    impl crate::model_batch::PullRequests for Says {
        fn create(&mut self, _: &crate::model_batch::PullRequest) -> Result<String, String> {
            Err("creates none".into())
        }
        fn list(
            &mut self,
            _: &Path,
            _: &dyn Fn() -> bool,
        ) -> Result<Vec<atlas_api::PullRequestHead>, String> {
            Ok(vec![atlas_api::PullRequestHead {
                pr: PR.into(),
                title: String::new(),
                head: self.0.lock().unwrap().clone(),
                base: String::new(),
                branch: String::new(),
            }])
        }
    }
    let mut app = project.app().with_pull_requests(Says(Arc::clone(&named)));
    let hold = Hold::on(&project.root);
    let started = opened(&mut app);
    let head = app.review(app.revision()).unwrap().head;
    let lists = |app: &App, asked: u64, head: &str| {
        *named.lock().unwrap() = head.to_string();
        until("named", || {
            let known = app.pull_requests_known(app.revision(), asked);
            known.is_ok_and(|k| !k.asking && k.pulls[0].pull_request.head == head)
        });
    };
    lists(&app, 1, &project.git(&["rev-parse", &format!("{head}~1")]));
    assert_eq!(verdict(&app), Verdict::Checking);
    // Control: a head it was not made from is a move.
    project.push();
    lists(&app, 2, &project.git(&["rev-parse", PR]));
    assert!(matches!(verdict(&app), Verdict::Unfinished { why } if why.contains(MOVED)));
    drop(hold);
    ended(&started);
}

#[test]
fn a_side_whose_c_is_not_known_is_compared_with_nothing() {
    let project = Project::new();
    let shown = made(&project.ask(), &|_| {}).unwrap();
    let open = Open::new(Arc::clone(&shown.0.laid));
    let one = || {
        let mut detail = super::sides::only(0, "synthetic".into());
        detail.before_c = vec!["void alpha(void);".into()];
        detail
    };
    let mut unread = one();
    unread.c_unread = vec![atlas_api::ReviewSide::After];
    let aligned = open.aligned(unread.clone());
    assert_eq!(aligned, unread);
    // Control: a side that has none is one whose every line went.
    assert!(!open.aligned(one()).c_rows.is_empty());
}
