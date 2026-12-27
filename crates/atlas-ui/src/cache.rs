//! The one way atlas-ui reaches atlas-api (ATL-13): every query answered once per (query,
//! arguments, revision) and kept, so a view that asks each frame asks the backend once; every
//! command passed through. [`Cached::inline`] asks on the caller's thread; [`Cached::background`]
//! asks on a worker thread that owns the backend, and a query that has not answered within the
//! budget is [`Refusal::Loading`] until it has.
//!
//! ATL-38: a new revision keeps what was answered. A query asked at it is asked again in the
//! background, and until its answer comes the one before is shown, the view that shows it marked
//! as updating ([`Views`]); a command made from a view showing such an answer carries that
//! answer's revision, so it is refused as `Stale`. The queries of the view the last command was
//! made from are answered first, and a query whose view is no longer drawn is dropped unasked.

use std::any::Any;
use std::cell::Cell;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use atlas_api::{
    Applied, ArgValues, ArgumentDetails, Atlas, CallAt, CallCard, CarryView, CheckAsk, Checked,
    CodeLine, Command, Configure, Configured, ConstantList, ConstantSet, CustomizeForm,
    Declaration, EvidenceEntry, Family, FamilyYield, FillIn, FormFor, FunctionC, FunctionId,
    FunctionList, FunctionPages, GlobalProposal, HeaderPreview, HeaderProposal, History, JobId,
    KnownPullRequests, Layout, Layouts, ListQuery, Listing, LocalId, ManualPage, PageId,
    PreviewFile, Project, ProjectProgress, Proposals, Range, Refusal, Revision, SourceForm,
    StartJob, Started, StepAt, StepList, Steps, TokenAt, TokenMenu, TrialAsk, TypeAt, TypeCard,
    Versions, View,
};

/// Milliseconds since the epoch, as [`LOG_VAR`]'s lines carry them, so a script can time them from
/// the launch.
pub fn epoch_ms() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis())
}

/// Whether `answer` is [`Refusal::Loading`]: a view that keeps an answer asks again while it is.
pub fn loading<T>(answer: &Result<T, Refusal>) -> bool {
    matches!(answer, Err(Refusal::Loading))
}

thread_local! {
    /// The revision the last answer [`Cached`] gave on this thread answers for.
    static ANSWERED: Cell<Option<Revision>> = const { Cell::new(None) };
}

/// `ask`'s answer and the revision it answers for (ATL-38): `at`, or an older one while the
/// answer at `at` is being asked. A view that keeps an answer keeps it with this revision, so it
/// asks again until it holds the answer at the revision now.
pub fn answered<T>(at: Revision, ask: impl FnOnce() -> T) -> (T, Revision) {
    ANSWERED.with(|c| c.set(None));
    let got = ask();
    (got, ANSWERED.with(Cell::take).unwrap_or(at))
}

/// How long a query asked for the first time is waited for before the frame goes on without it.
pub const BUDGET: Duration = Duration::from_millis(8);

/// How long a query whose last answer took at most this is waited for, beyond [`BUDGET`], and the
/// most a frame waits so for all of them (ATL-38): an answer that cheap is shown in the frame that
/// asks it, never marked updating.
pub const CHEAP: Duration = Duration::from_millis(50);

/// The environment variable that, set, has the worker print each query's time to stderr and each
/// time it has nothing left to answer (ATL-13's measurement).
pub const LOG_VAR: &str = "ORBATLAS_LOG_QUERIES";

struct Clock(Arc<dyn Fn() -> Instant + Send + Sync>);

impl Default for Clock {
    fn default() -> Self {
        Self(Arc::new(Instant::now))
    }
}

type Answer = Box<dyn Any + Send>;
type Query = Box<dyn FnOnce(&dyn Atlas) -> Answer + Send>;
type Change = Box<dyn FnOnce(&mut dyn Atlas) + Send>;

/// What is kept of one query (its name and arguments).
#[derive(Default)]
struct Slot {
    /// The newest answer, and the revision it answers for.
    answer: Option<(Revision, Answer)>,
    /// The revision it is asked at on the worker, not answered yet.
    asked: Option<Revision>,
    /// The frame it was last asked in ([`Views::frame`]).
    frame: u64,
    /// How long its last answer took.
    took: Option<Duration>,
}

/// The queries the worker answers only when no other is waiting (ATL-31): what takes long and
/// no interaction waits for, so the function list and the code are never asked after it.
const LAST: &[&str] = &["progress", "pull_requests"];

/// How often a progress still computing is asked again.
pub const PROGRESS_AGAIN: Duration = Duration::from_millis(250);

/// How often a function of the review not read yet is asked again (atl-107.65).
pub const READY_AGAIN: Duration = Duration::from_millis(100);

/// How often a review whose checks or open items are still to come is asked again (atl-107.65).
pub const REVIEW_AGAIN: Duration = Duration::from_millis(500);

struct Queued {
    key: String,
    at: Revision,
    run: Query,
    /// Asked by the view the last command was made from: answered before the others.
    first: bool,
    /// The first the edited view asked after the change: what it shows is built on this one (the
    /// steps, before their other sides), so it is answered before the view's others.
    lead: bool,
    /// Asked with no answer kept to show meanwhile: its view shows Loading.
    blank: bool,
}

/// A query's name: its key's first word.
fn name_of(key: &str) -> &str {
    key.split(' ').next().unwrap_or(key)
}

#[derive(Default)]
struct Jobs {
    /// Commands first: an edit never waits behind the queries asked before it.
    changes: VecDeque<Change>,
    queries: VecDeque<Queued>,
    closed: bool,
    /// After a change that moved the revision, or an answer to the edited view, until the window
    /// has drawn the frame after the one it came in (its count) or [`SETTLE`] has passed: only the
    /// edited view's queries are started, so one a view drawn before it asked does not hold them
    /// (ATL-38).
    settle: Option<(u64, Instant)>,
    lead: Lead,
}

/// Where the edited view's lead stands ([`Queued::lead`]). The frame after its answer asks what it
/// says the view shows next (the step the edit moved to), with nothing to show meanwhile, so no
/// other query of the view that has an answer to show starts before that frame: what its last
/// answer cost does not say what this one will (atl-107.61).
#[derive(Clone, Copy, Default, PartialEq)]
enum Lead {
    /// The view has asked nothing since the change.
    Open,
    /// Asked, and the frame after its answer not drawn yet.
    Asked,
    /// Answered in the frame that asked it, or that frame after it is drawn.
    #[default]
    Done,
}

/// The longest the worker waits after an edit for the window to ask what the edited view shows.
pub const SETTLE: Duration = Duration::from_millis(50);

/// What the views drawn are shown (ATL-38).
#[derive(Default)]
struct Drawn {
    /// The view being drawn.
    view: Option<egui::Id>,
    /// The view the last command was made from.
    edited: Option<egui::Id>,
    /// Each view shown an answer older than the revision now, this frame and the one before: the
    /// oldest revision shown.
    older: HashMap<egui::Id, Revision>,
    before: HashMap<egui::Id, Revision>,
    /// How long this frame waited for cheap answers.
    waited: Duration,
}

#[derive(Default)]
struct Shared {
    clock: Clock,
    /// External publication does not move the project's revision. Review explicitly revalidates.
    pull_requests_generation: AtomicU64,
    slots: Mutex<HashMap<String, Slot>>,
    answered: Condvar,
    jobs: Mutex<Jobs>,
    work: Condvar,
    /// What is asked to draw again when an answer arrives.
    wake: Option<egui::Context>,
    /// The backend's revision, as the last command left it: what an [`Asker`] reads without
    /// waiting on the worker.
    revision: Mutex<u64>,
    /// The frame drawn now: none are counted until [`Views::frame`] is called.
    frame: AtomicU64,
    /// How many frames were drawn whole ([`Views::drawn`]).
    frames_drawn: AtomicU64,
    /// A new revision drops every answer, as before ATL-38: a test's control ([`Views::keep`]).
    forget: std::sync::atomic::AtomicBool,
    drawn: Mutex<Drawn>,
    /// How long the last answer of each query, by its name, took (ATL-38): a query of a kind that
    /// answers cheap is waited for and answered before those that take long.
    took: Mutex<HashMap<String, Duration>>,
    /// The commands answered since the window last took them (ATL-55.3): what its confirmation
    /// strip says, beside the view each was made from.
    edits: Mutex<Vec<Edited>>,
}

/// A command answered: the view it was made from, the edit, and its answer.
#[derive(Clone, Debug)]
pub struct Edited {
    pub view: Option<egui::Id>,
    pub edit: atlas_api::Edit,
    pub answer: Result<Applied, Refusal>,
}

impl Shared {
    fn now(&self) -> Instant {
        (self.clock.0)()
    }

    /// A view was shown `kept`, an answer older than the revision asked.
    fn shown_older(&self, kept: Revision) {
        let mut d = lock(&self.drawn);
        if let Some(v) = d.view {
            let r = d.older.entry(v).or_insert(kept);
            *r = older(*r, kept);
        }
    }
}

enum Backend {
    Inline(Box<dyn Atlas>),
    Worker {
        thread: Option<JoinHandle<()>>,
        budget: Duration,
    },
}

/// atlas-api's [`Atlas`], each query kept by (query, arguments, revision).
pub struct Cached {
    backend: Backend,
    shared: Arc<Shared>,
    revision: Revision,
    /// When each query asked again was last asked ([`Cached::again`]).
    asked_again: Mutex<HashMap<(String, Revision), Instant>>,
}

/// The older of two revisions.
fn older(a: Revision, b: Revision) -> Revision {
    if a.0 <= b.0 {
        a
    } else {
        b
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn answer<T: Clone + 'static>(a: &Answer) -> Result<T, Refusal> {
    a.downcast_ref::<Result<T, Refusal>>()
        .cloned()
        .unwrap_or_else(|| {
            Err(Refusal::Refused {
                field: None,
                why: "the cache holds another answer under this query's key".into(),
            })
        })
}

/// The answer kept in `slot` for `at`, said to answer for `at`.
fn kept<T: Clone + 'static>(slot: &Slot, at: Revision) -> Option<Result<T, Refusal>> {
    match &slot.answer {
        Some((r, a)) if *r == at => {
            ANSWERED.with(|c| c.set(Some(at)));
            Some(answer(a))
        }
        _ => None,
    }
}

/// What the window tells the cache of its frames and views (ATL-38): which view is drawn, so an
/// answer older than the revision now marks it updating and a command made from it carries that
/// answer's revision; when a frame begins, so a query no view asked in the last two frames is
/// dropped unasked.
#[derive(Clone)]
pub struct Views {
    shared: Arc<Shared>,
}

impl Views {
    /// Whether any cached slot is waiting for its answer from the worker.
    pub fn pending(&self) -> bool {
        lock(&self.shared.slots).values().any(|s| s.asked.is_some())
    }

    /// Re-ask the API's pull request list, including at the same local revision. A distinct key
    /// also prevents an in-flight answer from before Refresh from replacing the new answer.
    pub fn refresh_pull_requests(&self) {
        self.shared
            .pull_requests_generation
            .fetch_add(1, Ordering::SeqCst);
        lock(&self.shared.slots).retain(|key, _| name_of(key) != "pull_requests");
    }

    /// A frame begins.
    pub fn frame(&self) {
        self.shared.frame.fetch_add(1, Ordering::SeqCst);
        let mut d = lock(&self.shared.drawn);
        d.before = std::mem::take(&mut d.older);
        d.waited = Duration::ZERO;
        d.view = None;
    }

    /// Whether a new revision keeps the answers before it, to show until the new ones come; `false`
    /// drops them, each view Loading until its answer comes, as before ATL-38: a test's control.
    pub fn keep(&self, keep: bool) {
        self.shared.forget.store(!keep, Ordering::SeqCst);
    }

    /// A frame is drawn whole: every view drawn asked what it shows.
    pub fn drawn(&self) {
        self.shared.frames_drawn.fetch_add(1, Ordering::SeqCst);
        self.shared.work.notify_all();
    }

    /// View `id` is drawn now.
    pub fn begin(&self, id: egui::Id) {
        lock(&self.shared.drawn).view = Some(id);
    }

    /// View `id` is drawn: the oldest revision of an answer it was shown in place of the revision
    /// now, where it was shown one.
    pub fn end(&self, id: egui::Id) -> Option<Revision> {
        let mut d = lock(&self.shared.drawn);
        d.view = None;
        d.older.get(&id).copied()
    }

    /// The commands answered since this was last asked, the first first (ATL-55.3).
    pub fn edits(&self) -> Vec<Edited> {
        std::mem::take(&mut *lock(&self.shared.edits))
    }

    /// Whether view `id` was shown an answer older than the revision now, this frame or the last.
    pub fn updating(&self, id: egui::Id) -> Option<Revision> {
        let d = lock(&self.shared.drawn);
        match (d.older.get(&id), d.before.get(&id)) {
            (Some(a), Some(b)) => Some(older(*a, *b)),
            (a, b) => a.or(b).copied(),
        }
    }
}

impl Cached {
    /// Over `atlas`, asked on the caller's thread: each query once per revision.
    pub fn inline(atlas: Box<dyn Atlas>) -> Cached {
        Cached {
            revision: atlas.revision(),
            backend: Backend::Inline(atlas),
            shared: Arc::new(Shared::default()),
            asked_again: Mutex::default(),
        }
    }

    /// Over `atlas`, moved to a worker thread that answers one query at a time, commands first.
    /// A query first asked is waited for `budget`; after that it is [`Refusal::Loading`] until it
    /// has answered, and `wake` is asked to repaint when it has.
    pub fn background(
        atlas: Box<dyn Atlas>,
        wake: Option<egui::Context>,
        budget: Duration,
    ) -> Cached {
        Self::background_with_clock(atlas, wake, budget, Arc::new(Instant::now))
    }

    /// Like [`Self::background`], with a monotonic clock for answer costs, frame budgets and
    /// settling. Tests can advance it in their backend instead of sleeping. A condition-variable
    /// timeout only wakes the waiter: this clock alone decides whether its deadline has passed.
    pub fn background_with_clock(
        atlas: Box<dyn Atlas>,
        wake: Option<egui::Context>,
        budget: Duration,
        clock: Arc<dyn Fn() -> Instant + Send + Sync>,
    ) -> Cached {
        let revision = atlas.revision();
        let shared = Arc::new(Shared {
            clock: Clock(clock),
            wake,
            revision: Mutex::new(revision.0),
            ..Shared::default()
        });
        let log = std::env::var_os(LOG_VAR).map(|_| Instant::now());
        let worker = shared.clone();
        let thread = std::thread::Builder::new()
            .name("atlas".into())
            .spawn(move || work(atlas, &worker, log))
            .ok();
        Cached {
            backend: Backend::Worker { thread, budget },
            shared,
            revision,
            asked_again: Mutex::default(),
        }
    }

    /// What the window tells this cache of its frames and views.
    pub fn views(&self) -> Views {
        Views {
            shared: self.shared.clone(),
        }
    }

    /// The answer of `run` for `key` at `at`: kept, else asked; while it is asked, the answer
    /// before it, where one was kept.
    fn ask<T, F>(&self, key: String, at: Revision, run: F) -> Result<T, Refusal>
    where
        T: Clone + Send + 'static,
        F: FnOnce(&dyn Atlas) -> Result<T, Refusal> + Send + 'static,
    {
        let frame = self.shared.frame.load(Ordering::SeqCst);
        let mut slots = lock(&self.shared.slots);
        let slot = slots.entry(key.clone()).or_default();
        slot.frame = frame;
        if let Some(got) = kept(slot, at) {
            return got;
        }
        let budget = match &self.backend {
            Backend::Inline(atlas) => {
                let got = run(atlas.as_ref());
                slot.answer = Some((at, Box::new(got.clone())));
                ANSWERED.with(|c| c.set(Some(at)));
                return got;
            }
            Backend::Worker { thread: None, .. } => {
                return Err(Refusal::Refused {
                    field: None,
                    why: "the thread that asks the project did not start".into(),
                })
            }
            Backend::Worker { budget, .. } => *budget,
        };
        // Asked at a revision that is not the one now: only what was kept for it answers.
        if at != self.revision {
            return Err(Refusal::Stale { now: self.revision });
        }
        // Asked already: not waited for again.
        let asked = slot.asked == Some(at);
        // ATL-38: an answer that came cheap last time is waited for longer, within what the frame
        // has left of [`CHEAP`]: one with nothing to show meanwhile as long as that, one with the
        // answer before it about as long as it took.
        let took = slot
            .took
            .or_else(|| lock(&self.shared.took).get(name_of(&key)).copied());
        let left = CHEAP.saturating_sub(lock(&self.shared.drawn).waited);
        let cheap = match took.filter(|t| !asked && *t <= CHEAP) {
            None => Duration::ZERO,
            Some(_) if slot.answer.is_none() => left,
            Some(t) => (t * 2 + Duration::from_millis(5)).min(left),
        };
        let first = {
            let d = lock(&self.shared.drawn);
            d.view.is_some() && d.view == d.edited
        };
        // While the worker answers only the edited view's (after an edit), another view's query
        // with an answer to show is not waited for: the frame would spend its time on what is not
        // answered meanwhile, and the worker, its wait over, on that query before the edited
        // view's (ATL-99: the list, drawn first, before the steps). Nor is one of the edited
        // view's behind its lead ([`Lead`]).
        let (lead, settling) = {
            let jobs = lock(&self.shared.jobs);
            let lead = first && jobs.lead == Lead::Open;
            let settling = if first {
                jobs.lead == Lead::Asked
            } else {
                jobs.settle.is_some()
            };
            (lead, settling)
        };
        let wait = match (asked, &slot.answer) {
            (true, _) => Duration::ZERO,
            (false, Some(_)) if settling => Duration::ZERO,
            (false, Some(_)) => cheap,
            (false, None) => budget.max(cheap),
        };
        if asked && first {
            // Asked first by another view, and now by the edited one: answered as the edited
            // view's, not after what that other view asked before it (ATL-99: the function's
            // notes, which the list asks too, waited behind the list).
            let mut jobs = lock(&self.shared.jobs);
            if lead {
                jobs.lead = Lead::Asked;
            }
            if let Some(q) = jobs.queries.iter_mut().find(|q| q.key == key && q.at == at) {
                q.first = true;
                q.lead |= lead;
            }
        }
        if !asked {
            slot.asked = Some(at);
            let blank = slot.answer.is_none();
            let mut jobs = lock(&self.shared.jobs);
            if lead {
                jobs.lead = Lead::Asked;
            }
            jobs.queries.push_back(Queued {
                key: key.clone(),
                at,
                run: Box::new(move |a: &dyn Atlas| Box::new(run(a)) as Answer),
                first,
                lead,
                blank,
            });
            drop(jobs);
            self.shared.work.notify_one();
        }
        let started = self.shared.now();
        let deadline = started + wait;
        let waited = |shared: &Shared| {
            if !cheap.is_zero() {
                lock(&shared.drawn).waited += shared.now().duration_since(started);
            }
        };
        loop {
            let Some(slot) = slots.get(&key) else {
                waited(&self.shared);
                return Err(Refusal::Loading);
            };
            if let Some(got) = kept(slot, at) {
                waited(&self.shared);
                if lead {
                    lock(&self.shared.jobs).lead = Lead::Done;
                }
                return got;
            }
            let now = self.shared.now();
            if now >= deadline {
                waited(&self.shared);
                let Some((r, a)) = &slot.answer else {
                    return Err(Refusal::Loading);
                };
                let (r, got) = (*r, answer(a));
                drop(slots);
                self.shared.shown_older(r);
                ANSWERED.with(|c| c.set(Some(r)));
                return got;
            }
            slots = self
                .shared
                .answered
                .wait_timeout(slots, deadline - now)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }

    /// `run` for `key` at `at` asked again, its answer kept shown until the new one comes, at most
    /// once each `every` (ATL-31: a progress still computing).
    fn again<T, F>(&self, key: String, at: Revision, every: Duration, run: F)
    where
        T: Send + 'static,
        F: FnOnce(&dyn Atlas) -> Result<T, Refusal> + Send + 'static,
    {
        {
            let mut asked = lock(&self.asked_again);
            let k = (key.clone(), at);
            if asked
                .get(&k)
                .is_some_and(|t| self.shared.now().duration_since(*t) < every)
            {
                return;
            }
            asked.insert(k, self.shared.now());
        }
        let mut slots = lock(&self.shared.slots);
        let Some(slot) = slots.get_mut(&key) else {
            return;
        };
        match &self.backend {
            Backend::Inline(atlas) => {
                slot.answer = Some((at, Box::new(run(atlas.as_ref()))));
            }
            Backend::Worker { .. } => {
                if !matches!(&slot.answer, Some((r, _)) if *r == at) || slot.asked.is_some() {
                    return;
                }
                slot.asked = Some(at);
                drop(slots);
                lock(&self.shared.jobs).queries.push_back(Queued {
                    key,
                    at,
                    run: Box::new(move |a: &dyn Atlas| Box::new(run(a)) as Answer),
                    first: false,
                    lead: false,
                    blank: false,
                });
                self.shared.work.notify_one();
            }
        }
    }

    /// `run`'s answer once the review has it ([`Atlas::review_ready`], atl-107.65): until then it
    /// is [`Refusal::Loading`] and asked again, and the worker is held by none of it.
    fn once_ready<T, F>(
        &self,
        key: String,
        at: Revision,
        ask: atlas_api::ReviewAsk,
        run: F,
    ) -> Result<T, Refusal>
    where
        T: Clone + Send + 'static,
        F: FnOnce(&dyn Atlas) -> Result<T, Refusal> + Clone + Send + 'static,
    {
        if matches!(self.backend, Backend::Inline(_)) {
            return self.ask(key, at, run);
        }
        let run = move |a: &dyn Atlas| match a.review_ready(at, &ask)? {
            true => run(a),
            false => Err(Refusal::Loading),
        };
        let got = self.ask(key.clone(), at, run.clone());
        if loading(&got) {
            self.again(key, at, READY_AGAIN, run);
            self.draw_after(READY_AGAIN);
        }
        got
    }

    /// A function's detail or callers that could not be read are let go of once no view showed them for two
    /// frames: opened again, they are read again (atl-107.65).
    fn read_again(&self, key: &str) {
        let frame = self.shared.frame.load(Ordering::SeqCst);
        let mut slots = lock(&self.shared.slots);
        let left = slots.get(key).is_some_and(|s| {
            let answer = s.answer.as_ref().map(|(_, answer)| answer);
            let detail =
                answer.and_then(|a| a.downcast_ref::<Result<atlas_api::ReviewDetail, Refusal>>());
            let callers =
                answer.and_then(|a| a.downcast_ref::<Result<atlas_api::CallSites, Refusal>>());
            let failed = atlas_api::words::REVIEW_READ_FAILED;
            let unread = matches!(detail, Some(Ok(d)) if !d.c_unread.is_empty())
                || matches!(callers, Some(Err(Refusal::NotFound { why })) if why == failed);
            unread && s.asked.is_none() && s.frame + 2 < frame
        });
        if left {
            slots.remove(key);
        }
    }

    fn draw_after(&self, wait: Duration) {
        if let Some(ctx) = &self.shared.wake {
            ctx.request_repaint_after(wait);
        }
    }

    /// `change` applied to the backend, waited for. A new revision keeps every answer, to be shown
    /// until its view asks it again (ATL-38); what was asked for the revision before is dropped, and
    /// so is the answer of a query no view asked in the last two frames.
    fn change<T, F>(&mut self, change: F) -> Result<T, Refusal>
    where
        T: Send + 'static,
        F: FnOnce(&mut dyn Atlas) -> Result<T, Refusal> + Send + 'static,
    {
        {
            let mut d = lock(&self.shared.drawn);
            if d.view.is_some() {
                d.edited = d.view;
            }
        }
        let (got, revision) = match &mut self.backend {
            Backend::Inline(atlas) => {
                let got = change(atlas.as_mut());
                (got, atlas.revision())
            }
            Backend::Worker { .. } => {
                let (tx, rx) = mpsc::channel();
                lock(&self.shared.jobs)
                    .changes
                    .push_back(Box::new(move |a: &mut dyn Atlas| {
                        let got = change(a);
                        let _ = tx.send((got, a.revision()));
                    }));
                self.shared.work.notify_one();
                rx.recv().unwrap_or_else(|_| {
                    let why = "the thread that asks the project stopped".to_string();
                    (Err(Refusal::Refused { field: None, why }), self.revision)
                })
            }
        };
        if revision != self.revision {
            let frame = self.shared.frame.load(Ordering::SeqCst);
            {
                let mut jobs = lock(&self.shared.jobs);
                jobs.queries.clear();
            }
            // What a view shows now: an answer at the revision before, or one a view asked again
            // in the last two frames (a view that keeps its answer asks it only when it moved).
            let before = self.revision;
            let forget = self.shared.forget.load(Ordering::SeqCst);
            lock(&self.shared.slots).retain(|_, s| {
                if forget {
                    return false;
                }
                s.asked = None;
                s.answer
                    .as_ref()
                    .is_some_and(|(r, _)| *r == before || s.frame + 2 > frame)
            });
            self.revision = revision;
            *lock(&self.shared.revision) = revision.0;
            lock(&self.asked_again).clear();
            self.shared.answered.notify_all();
        }
        got
    }
}

/// A handle another thread asks the backend through (ATL-17: the preview's server), on the worker
/// that owns it, each query waited for and nothing kept: it asks for what a view never shows.
#[derive(Clone)]
pub struct Asker {
    shared: Arc<Shared>,
}

fn stopped() -> Refusal {
    Refusal::Refused {
        field: None,
        why: "the thread that asks the project stopped".into(),
    }
}

impl Asker {
    /// The backend's revision as the last command left it, read without waiting on the worker.
    pub fn revision(&self) -> Revision {
        Revision(*lock(&self.shared.revision))
    }

    /// `query` asked of the backend on its worker, before the queries the views asked, and its
    /// answer waited for.
    pub fn ask<T, F>(&self, query: F) -> Result<T, Refusal>
    where
        T: Send + 'static,
        F: FnOnce(&dyn Atlas) -> T + Send + 'static,
    {
        let (tx, rx) = mpsc::channel();
        {
            let mut jobs = lock(&self.shared.jobs);
            if jobs.closed {
                return Err(stopped());
            }
            jobs.changes.push_back(Box::new(move |a: &mut dyn Atlas| {
                let _ = tx.send(query(&*a));
            }));
        }
        self.shared.work.notify_one();
        rx.recv().map_err(|_| stopped())
    }
}

impl Cached {
    /// A handle another thread asks the backend through, where it is asked on a worker; none
    /// where it is asked on the caller's thread, which no other thread may reach.
    pub fn asker(&self) -> Option<Asker> {
        match &self.backend {
            Backend::Worker {
                thread: Some(_), ..
            } => Some(Asker {
                shared: self.shared.clone(),
            }),
            _ => None,
        }
    }
}

impl Drop for Cached {
    fn drop(&mut self) {
        if let Backend::Worker { thread, .. } = &mut self.backend {
            lock(&self.shared.jobs).closed = true;
            self.shared.work.notify_all();
            // The worker finishes the query it is on and stops; it is not waited for, so a slow
            // query never holds the window open.
            drop(thread.take());
        }
    }
}

/// The next query to answer, each in the order asked: those no interaction waits for after every
/// other (ATL-31); before them, the edited view's first, its lead before its others, then those whose
/// view shows Loading, then those of a kind that answered cheap last time, then the rest (ATL-38).
/// Of the edited view's, cheap or not says nothing: it asks its steps before their other sides,
/// whichever of its queries is the lead (atl-107.61).
fn next(queries: &mut VecDeque<Queued>, took: &HashMap<String, Duration>) -> Option<Queued> {
    let rank = |q: &Queued| {
        let last = LAST.contains(&name_of(&q.key));
        let slow = !q.first && took.get(name_of(&q.key)).is_some_and(|t| *t > CHEAP);
        (last, !q.first, !q.lead, !q.blank, slow)
    };
    let i = (0..queries.len()).min_by_key(|i| rank(&queries[*i]))?;
    queries.remove(i)
}

/// The worker: one job at a time, commands first; a query asked for a revision before the one now,
/// or that no view asked in the last two frames, is dropped unasked.
fn work(mut atlas: Box<dyn Atlas>, shared: &Shared, log: Option<Instant>) {
    loop {
        let job = {
            let mut jobs = lock(&shared.jobs);
            loop {
                if jobs.closed {
                    // What is left is dropped, so whoever waits on it is told the worker stopped.
                    jobs.changes.clear();
                    jobs.queries.clear();
                    return;
                }
                if let Some(c) = jobs.changes.pop_front() {
                    break Err(c);
                }
                let drawn = shared.frames_drawn.load(Ordering::SeqCst);
                if let Some((at, until)) = jobs.settle {
                    if drawn >= at || shared.now() >= until {
                        jobs.settle = None;
                    }
                }
                if jobs.settle.is_none()
                    && jobs.lead == Lead::Asked
                    && !jobs.queries.iter().any(|q| q.lead)
                {
                    jobs.lead = Lead::Done;
                }
                if let Some((_, until)) = jobs.settle {
                    // The edited view's, and one a view shows Loading for that answers cheap: what
                    // the edit moved the selection to. Behind the view's lead, only what it
                    // shows Loading for.
                    let led = jobs.lead == Lead::Done;
                    let took = lock(&shared.took);
                    let now = |q: &Queued| {
                        (q.first && (q.lead || q.blank || led))
                            || (q.blank && took.get(name_of(&q.key)).is_some_and(|t| *t <= CHEAP))
                    };
                    let found = jobs.queries.iter().position(now);
                    drop(took);
                    if let Some(i) = found {
                        if let Some(q) = jobs.queries.remove(i) {
                            break Ok(q);
                        }
                    }
                    let wait = until.saturating_duration_since(shared.now());
                    jobs = shared
                        .work
                        .wait_timeout(jobs, wait)
                        .unwrap_or_else(|e| e.into_inner())
                        .0;
                    continue;
                }
                if let Some(q) = next(&mut jobs.queries, &lock(&shared.took)) {
                    break Ok(q);
                }
                jobs = shared.work.wait(jobs).unwrap_or_else(|e| e.into_inner());
            }
        };
        let q = match job {
            Err(change) => {
                let before = atlas.revision();
                // A window that counts its frames asks what the edited view shows next (ATL-38).
                // Said before the change answers, so the frame that has its answer finds it: it
                // does not wait for another view's query that is held here.
                let settle = || {
                    let frame = shared.frame.load(Ordering::SeqCst);
                    (frame > 0).then(|| (frame + 1, shared.now() + SETTLE))
                };
                let kept = {
                    let mut jobs = lock(&shared.jobs);
                    let kept = (jobs.settle, jobs.lead);
                    jobs.settle = settle();
                    jobs.lead = Lead::Open;
                    kept
                };
                change(atlas.as_mut());
                let changed = atlas.revision() != before;
                let mut jobs = lock(&shared.jobs);
                if changed {
                    jobs.settle = settle();
                } else {
                    (jobs.settle, jobs.lead) = kept;
                }
                continue;
            }
            Ok(q) => q,
        };
        {
            let frame = shared.frame.load(Ordering::SeqCst);
            let mut slots = lock(&shared.slots);
            let Some(slot) = slots.get_mut(&q.key) else {
                continue;
            };
            if slot.asked != Some(q.at) {
                continue;
            }
            // ATL-38: its view is no longer drawn.
            if slot.frame + 2 <= frame {
                slot.asked = None;
                if slot.answer.is_none() {
                    slots.remove(&q.key);
                }
                continue;
            }
        }
        let started = shared.now();
        let got = (q.run)(atlas.as_ref());
        let took = shared.now().duration_since(started);
        {
            let mut slots = lock(&shared.slots);
            if let Some(slot) = slots.get_mut(&q.key) {
                if slot.asked == Some(q.at) {
                    slot.answer = Some((q.at, got));
                    slot.asked = None;
                    slot.took = Some(took);
                }
            }
        }
        lock(&shared.took).insert(name_of(&q.key).to_string(), took);
        // The edited view answered: what it shows now (a step moved on) is asked in the frame
        // after, before the other views' (ATL-38).
        let frame = shared.frame.load(Ordering::SeqCst);
        if q.first && frame > 0 {
            lock(&shared.jobs).settle = Some((frame + 1, shared.now() + SETTLE));
        }
        shared.answered.notify_all();
        if let Some(ctx) = &shared.wake {
            ctx.request_repaint();
        }
        if let Some(since) = log {
            eprintln!(
                "query {:>8.1} ms  {} @{}{}",
                took.as_secs_f64() * 1e3,
                q.key,
                q.at.0,
                if q.first { " (first)" } else { "" }
            );
            let jobs = lock(&shared.jobs);
            if jobs.queries.is_empty() && jobs.changes.is_empty() {
                eprintln!(
                    "idle: every query asked answered, {:.1} ms after the worker started, at {}",
                    since.elapsed().as_secs_f64() * 1e3,
                    epoch_ms()
                );
            }
        }
    }
}

/// A query's key: its name and its arguments as Debug spells them.
macro_rules! key {
    ($name:literal $(, $arg:expr)*) => {{
        let k = String::from($name);
        $( let k = k + &format!(" {:?}", $arg); )*
        k
    }};
}

impl Atlas for Cached {
    fn revision(&self) -> Revision {
        match &self.backend {
            Backend::Inline(atlas) => atlas.revision(),
            Backend::Worker { .. } => self.revision,
        }
    }

    /// Asked as every query is; while it is loading, no function is listed.
    fn functions(&self) -> Vec<(FunctionId, String)> {
        self.ask(key!("functions"), self.revision(), |a| Ok(a.functions()))
            .unwrap_or_default()
    }

    fn function_c(&self, at: Revision, function: &FunctionId) -> Result<FunctionC, Refusal> {
        let f = function.clone();
        self.ask(key!("function_c", function), at, move |a| {
            a.function_c(at, &f)
        })
    }

    fn call_card(&self, at: Revision, call: &CallAt) -> Result<CallCard, Refusal> {
        let c = call.clone();
        self.ask(key!("call_card", call), at, move |a| a.call_card(at, &c))
    }

    fn token_menu(&self, at: Revision, token: &TokenAt) -> Result<TokenMenu, Refusal> {
        let t = token.clone();
        self.ask(key!("token_menu", token), at, move |a| a.token_menu(at, &t))
    }

    fn customize_form(&self, at: Revision, local: &LocalId) -> Result<CustomizeForm, Refusal> {
        let l = local.clone();
        self.ask(key!("customize_form", local), at, move |a| {
            a.customize_form(at, &l)
        })
    }

    fn next_function(
        &self,
        at: Revision,
        libraries: &[String],
    ) -> Result<atlas_api::NextFunction, Refusal> {
        let libs = libraries.to_vec();
        self.ask(key!("next_function", libraries), at, move |a| {
            a.next_function(at, &libs)
        })
    }

    fn reading(&self, at: Revision, function: &FunctionId) -> Result<atlas_api::Reading, Refusal> {
        let f = function.clone();
        self.ask(key!("reading", function), at, move |a| a.reading(at, &f))
    }

    fn steps(&self, at: Revision, function: &FunctionId) -> Result<Steps, Refusal> {
        let f = function.clone();
        self.ask(key!("steps", function), at, move |a| a.steps(at, &f))
    }

    fn manual(&self, at: Revision, page: &PageId) -> Result<ManualPage, Refusal> {
        let p = page.clone();
        self.ask(key!("manual", page), at, move |a| a.manual(at, &p))
    }

    fn versions(&self, at: Revision, library: &str) -> Result<Versions, Refusal> {
        let l = library.to_string();
        self.ask(key!("versions", library), at, move |a| a.versions(at, &l))
    }

    fn layouts(&self, at: Revision, library: &str) -> Result<Layouts, Refusal> {
        let l = library.to_string();
        self.ask(key!("layouts", library), at, move |a| a.layouts(at, &l))
    }

    fn layout(&self, at: Revision, key: &str) -> Result<Layout, Refusal> {
        let k = key.to_string();
        self.ask(key!("layout", key), at, move |a| a.layout(at, &k))
    }

    fn layout_steps(&self, at: Revision, key: &str) -> Result<StepList, Refusal> {
        let k = key.to_string();
        self.ask(key!("layout_steps", key), at, move |a| {
            a.layout_steps(at, &k)
        })
    }

    fn layout_proposals(
        &self,
        at: Revision,
        key: &str,
        field: Option<usize>,
    ) -> Result<Proposals, Refusal> {
        let k = key.to_string();
        self.ask(key!("layout_proposals", key, field), at, move |a| {
            a.layout_proposals(at, &k, field)
        })
    }

    fn module_state(&self, at: Revision, library: &str) -> Result<Vec<Range>, Refusal> {
        let l = library.to_string();
        self.ask(key!("module_state", library), at, move |a| {
            a.module_state(at, &l)
        })
    }

    fn range_steps(
        &self,
        at: Revision,
        library: &str,
        start: u64,
        end: u64,
    ) -> Result<StepList, Refusal> {
        let l = library.to_string();
        self.ask(key!("range_steps", library, start, end), at, move |a| {
            a.range_steps(at, &l, start, end)
        })
    }

    fn function_list(&self, at: Revision, query: &ListQuery) -> Result<FunctionList, Refusal> {
        let q = query.clone();
        self.ask(key!("function_list", query), at, move |a| {
            a.function_list(at, &q)
        })
    }

    fn declaration(&self, at: Revision, function: &FunctionId) -> Result<Declaration, Refusal> {
        let f = function.clone();
        self.ask(key!("declaration", function), at, move |a| {
            a.declaration(at, &f)
        })
    }

    fn step_evidence(&self, at: Revision, step: &StepAt) -> Result<Vec<EvidenceEntry>, Refusal> {
        let s = step.clone();
        self.ask(key!("step_evidence", step), at, move |a| {
            a.step_evidence(at, &s)
        })
    }

    fn fill_in(&self, at: Revision, step: &StepAt) -> Result<FillIn, Refusal> {
        let s = step.clone();
        self.ask(key!("fill_in", step), at, move |a| a.fill_in(at, &s))
    }

    fn carry(&self, at: Revision, function: &FunctionId) -> Result<CarryView, Refusal> {
        let f = function.clone();
        self.ask(key!("carry", function), at, move |a| a.carry(at, &f))
    }

    fn source_form(&self, at: Revision, of: &FormFor) -> Result<SourceForm, Refusal> {
        let o = of.clone();
        self.ask(key!("source_form", of), at, move |a| a.source_form(at, &o))
    }

    fn check_source(&self, at: Revision, ask: &CheckAsk) -> Result<Checked, Refusal> {
        let c = ask.clone();
        self.ask(key!("check_source", ask), at, move |a| {
            a.check_source(at, &c)
        })
    }

    fn constants(&self, at: Revision, library: &str) -> Result<ConstantList, Refusal> {
        let l = library.to_string();
        self.ask(key!("constants", library), at, move |a| a.constants(at, &l))
    }

    fn constant_set(&self, at: Revision, library: &str, set: &str) -> Result<ConstantSet, Refusal> {
        let (l, s) = (library.to_string(), set.to_string());
        self.ask(key!("constant_set", library, set), at, move |a| {
            a.constant_set(at, &l, &s)
        })
    }

    // ATL-85: the rows of a set of one's own, checked as they are typed.
    fn value_rows(
        &self,
        at: Revision,
        ask: &atlas_api::RowsAsk,
    ) -> Result<atlas_api::RowsChecked, Refusal> {
        let k = ask.clone();
        self.ask(key!("value_rows", ask), at, move |a| a.value_rows(at, &k))
    }

    fn constant_family(
        &self,
        at: Revision,
        library: &str,
        family: &Family,
        argument: Option<&(FunctionId, usize)>,
    ) -> Result<FamilyYield, Refusal> {
        let (l, f, g) = (library.to_string(), family.clone(), argument.cloned());
        self.ask(
            key!("constant_family", library, family, argument),
            at,
            move |a| a.constant_family(at, &l, &f, g.as_ref()),
        )
    }

    fn constant_argument(
        &self,
        at: Revision,
        argument: &(FunctionId, usize),
    ) -> Result<ArgumentDetails, Refusal> {
        let g = argument.clone();
        self.ask(key!("constant_argument", argument), at, move |a| {
            a.constant_argument(at, &g)
        })
    }

    fn constant_headers(
        &self,
        at: Revision,
        library: &str,
        tree: &str,
        argument: &(FunctionId, usize),
    ) -> Result<Vec<HeaderProposal>, Refusal> {
        let (l, t, g) = (library.to_string(), tree.to_string(), argument.clone());
        self.ask(
            key!("constant_headers", library, tree, argument),
            at,
            move |a| a.constant_headers(at, &l, &t, &g),
        )
    }

    fn arg_values(&self, at: Revision, function: &FunctionId) -> Result<Vec<ArgValues>, Refusal> {
        let f = function.clone();
        self.ask(key!("arg_values", function), at, move |a| {
            a.arg_values(at, &f)
        })
    }

    fn project(&self, at: Revision) -> Result<Project, Refusal> {
        self.ask(key!("project"), at, move |a| a.project(at))
    }

    fn progress(&self, at: Revision) -> Result<ProjectProgress, Refusal> {
        let got = self.ask(key!("progress"), at, move |a| a.progress(at));
        if got.as_ref().is_ok_and(|p| !p.computing.is_empty()) {
            self.again(key!("progress"), at, PROGRESS_AGAIN, move |a| {
                a.progress(at)
            });
        }
        got
    }

    fn configure(&mut self, configure: Configure) -> Configured {
        self.change(move |a| a.configure(configure))
    }

    fn store_at(&self, at: Revision, path: &str) -> Result<atlas_api::Store, Refusal> {
        let p = path.to_string();
        self.ask(key!("store_at", path), at, move |a| a.store_at(at, &p))
    }

    fn dump_at(&self, at: Revision, path: &str) -> Result<atlas_api::DumpRead, Refusal> {
        let p = path.to_string();
        self.ask(key!("dump_at", path), at, move |a| a.dump_at(at, &p))
    }

    fn pages_of(&self, at: Revision, function: &FunctionId) -> Result<FunctionPages, Refusal> {
        let f = function.clone();
        self.ask(key!("pages_of", function), at, move |a| a.pages_of(at, &f))
    }

    fn history(&self, at: Revision) -> Result<History, Refusal> {
        self.ask(key!("history"), at, move |a| a.history(at))
    }

    fn notes(
        &self,
        at: Revision,
        library: Option<&str>,
    ) -> Result<Vec<atlas_api::FunctionNote>, Refusal> {
        let l = library.map(str::to_string);
        self.ask(key!("notes", library), at, move |a| {
            a.notes(at, l.as_deref())
        })
    }

    fn result(
        &self,
        at: Revision,
        function: &FunctionId,
    ) -> Result<atlas_api::FunctionResult, Refusal> {
        let f = function.clone();
        self.ask(key!("result", function), at, move |a| a.result(at, &f))
    }

    fn preview_edit(
        &self,
        at: Revision,
        edit: &atlas_api::Edit,
    ) -> Result<atlas_api::EditPreview, Refusal> {
        let e = edit.clone();
        self.ask(key!("preview_edit", edit), at, move |a| {
            a.preview_edit(at, &e)
        })
    }

    fn range_detail(
        &self,
        at: Revision,
        library: &str,
        start: u64,
        end: u64,
    ) -> Result<atlas_api::RangeDetail, Refusal> {
        let l = library.to_string();
        self.ask(key!("range_detail", library, start, end), at, move |a| {
            a.range_detail(at, &l, start, end)
        })
    }

    fn try_edits(
        &self,
        at: Revision,
        trial: &atlas_api::EditTrial,
    ) -> Result<atlas_api::Tried, Refusal> {
        let t = trial.clone();
        self.ask(key!("try_edits", trial), at, move |a| a.try_edits(at, &t))
    }

    fn unsaved(&self, at: Revision) -> Result<atlas_api::Unsaved, Refusal> {
        self.ask(key!("unsaved"), at, move |a| a.unsaved(at))
    }

    fn listing(&self, at: Revision, function: &FunctionId) -> Result<Listing, Refusal> {
        let f = function.clone();
        self.ask(key!("listing", function), at, move |a| a.listing(at, &f))
    }

    fn listing_card(&self, at: Revision, call: &CallAt) -> Result<CallCard, Refusal> {
        let c = call.clone();
        self.ask(key!("listing_card", call), at, move |a| {
            a.listing_card(at, &c)
        })
    }

    fn listing_menu(&self, at: Revision, token: &TokenAt) -> Result<TokenMenu, Refusal> {
        let t = token.clone();
        self.ask(key!("listing_menu", token), at, move |a| {
            a.listing_menu(at, &t)
        })
    }

    fn follow(
        &self,
        at: Revision,
        view: View,
        call: &CallAt,
    ) -> Result<atlas_api::Followed, Refusal> {
        let c = call.clone();
        self.ask(key!("follow", view, call), at, move |a| {
            a.follow(at, view, &c)
        })
    }

    fn trial(&self, at: Revision, ask: &TrialAsk) -> Result<Vec<CodeLine>, Refusal> {
        let t = ask.clone();
        self.ask(key!("trial", ask), at, move |a| a.trial(at, &t))
    }

    fn global_proposal(&self, at: Revision, token: &TokenAt) -> Result<GlobalProposal, Refusal> {
        let t = token.clone();
        self.ask(key!("global_proposal", token), at, move |a| {
            a.global_proposal(at, &t)
        })
    }

    fn type_card(&self, at: Revision, ty: &TypeAt) -> Result<TypeCard, Refusal> {
        let t = ty.clone();
        self.ask(key!("type_card", ty), at, move |a| a.type_card(at, &t))
    }

    fn pointer_targets(
        &self,
        at: Revision,
        view: View,
        token: &TokenAt,
    ) -> Result<Vec<atlas_api::PointerTarget>, Refusal> {
        let t = token.clone();
        self.ask(key!("pointer_targets", view, token), at, move |a| {
            a.pointer_targets(at, view, &t)
        })
    }
    fn pointer_accesses(
        &self,
        at: Revision,
        target: &atlas_api::PointerTarget,
    ) -> Result<Vec<atlas_api::PointerAccess>, Refusal> {
        let t = target.clone();
        self.ask(key!("pointer_accesses", target), at, move |a| {
            a.pointer_accesses(at, &t)
        })
    }

    fn touches(
        &self,
        at: Revision,
        library: &str,
        address: u64,
    ) -> Result<atlas_api::Touches, Refusal> {
        let l = library.to_string();
        self.ask(key!("touches", library, address), at, move |a| {
            a.touches(at, &l, address)
        })
    }

    fn function_at(
        &self,
        at: Revision,
        library: &str,
        address: u64,
    ) -> Result<atlas_api::FunctionAt, Refusal> {
        let l = library.to_string();
        self.ask(key!("function_at", library, address), at, move |a| {
            a.function_at(at, &l, address)
        })
    }

    fn call_sites(
        &self,
        at: Revision,
        function: &FunctionId,
    ) -> Result<atlas_api::CallSites, Refusal> {
        let f = function.clone();
        self.ask(key!("call_sites", function), at, move |a| {
            a.call_sites(at, &f)
        })
    }

    fn kept_c(&self, at: Revision, function: &FunctionId) -> Result<FunctionC, Refusal> {
        let f = function.clone();
        self.ask(key!("kept_c", function), at, move |a| a.kept_c(at, &f))
    }

    fn kept_current(&self, at: Revision, function: &FunctionId) -> Result<bool, Refusal> {
        let f = function.clone();
        self.ask(key!("kept_current", function), at, move |a| {
            a.kept_current(at, &f)
        })
    }

    fn library_find(
        &self,
        at: Revision,
        ask: &atlas_api::FindAsk,
    ) -> Result<atlas_api::LibraryFound, Refusal> {
        let k = ask.clone();
        self.ask(key!("library_find", ask), at, move |a| {
            a.library_find(at, &k)
        })
    }

    fn summary(&self, at: Revision, function: &FunctionId) -> Result<atlas_api::Summary, Refusal> {
        let f = function.clone();
        self.ask(key!("summary", function), at, move |a| a.summary(at, &f))
    }

    fn split_panel(&self, at: Revision, local: &LocalId) -> Result<atlas_api::SplitPanel, Refusal> {
        let l = local.clone();
        self.ask(key!("split_panel", local), at, move |a| {
            a.split_panel(at, &l)
        })
    }

    fn internal(
        &self,
        at: Revision,
        function: &FunctionId,
    ) -> Result<atlas_api::Internal, Refusal> {
        let f = function.clone();
        self.ask(key!("internal", function), at, move |a| a.internal(at, &f))
    }

    fn image_structures(
        &self,
        at: Revision,
        function: &FunctionId,
    ) -> Result<atlas_api::ImageStructures, Refusal> {
        let f = function.clone();
        self.ask(key!("image_structures", function), at, move |a| {
            a.image_structures(at, &f)
        })
    }

    fn image_structure(
        &self,
        at: Revision,
        of: &atlas_api::StructureAt,
    ) -> Result<atlas_api::ImageStructure, Refusal> {
        let o = of.clone();
        self.ask(key!("image_structure", of), at, move |a| {
            a.image_structure(at, &o)
        })
    }

    fn field_type_size(
        &self,
        at: Revision,
        of: &atlas_api::TypeSizeAt,
    ) -> Result<Option<u64>, Refusal> {
        let o = of.clone();
        self.ask(key!("field_type_size", of), at, move |a| {
            a.field_type_size(at, &o)
        })
    }

    fn header(&self, at: Revision, library: &str) -> Result<HeaderPreview, Refusal> {
        let l = library.to_string();
        self.ask(key!("header", library), at, move |a| a.header(at, &l))
    }

    fn preview_page(&self, at: Revision, path: &str) -> Result<PreviewFile, Refusal> {
        let p = path.to_string();
        self.ask(key!("preview_page", path), at, move |a| {
            a.preview_page(at, &p)
        })
    }

    fn preview_url(&self, at: Revision, function: &FunctionId) -> Result<String, Refusal> {
        let f = function.clone();
        self.ask(key!("preview_url", function), at, move |a| {
            a.preview_url(at, &f)
        })
    }

    fn review(&self, at: Revision) -> Result<atlas_api::Review, Refusal> {
        let got = self.ask(key!("review"), at, move |a| a.review(at));
        if got.as_ref().is_ok_and(atlas_api::Review::is_pending) {
            self.again(key!("review"), at, REVIEW_AGAIN, move |a| a.review(at));
            self.draw_after(REVIEW_AGAIN);
        }
        got
    }

    fn pull_requests(&self, at: Revision) -> Result<Vec<atlas_api::PullRequestReview>, Refusal> {
        let generation = self.shared.pull_requests_generation.load(Ordering::SeqCst);
        let key = key!("pull_requests", generation);
        // What is known of them now, never waited for: the worker answers a command meanwhile.
        let run = move |a: &dyn Atlas| a.pull_requests_known(at, generation);
        let got = self.ask(key.clone(), at, run);
        let pending = got
            .as_ref()
            .map_or_else(|e| *e == Refusal::Loading, KnownPullRequests::is_pending);
        if pending {
            self.again(key, at, REVIEW_AGAIN, run);
            self.draw_after(REVIEW_AGAIN);
        }
        got.map(|known| known.pulls)
    }

    fn review_function_detail(
        &self,
        at: Revision,
        function: &atlas_api::ReviewFunctionId,
    ) -> Result<atlas_api::ReviewDetail, Refusal> {
        let function = function.clone();
        let ask = atlas_api::ReviewAsk::Compared(function.clone());
        let key = key!("review_function_detail", &function);
        self.read_again(&key);
        self.once_ready(key, at, ask, move |a| {
            a.review_function_detail(at, &function)
        })
    }

    fn review_function_after(
        &self,
        at: Revision,
        function: &atlas_api::ReviewFunctionId,
    ) -> Result<atlas_api::ReviewDetail, Refusal> {
        let function = function.clone();
        let ask = atlas_api::ReviewAsk::After(function.clone());
        let key = key!("review_function_after", &function);
        self.read_again(&key);
        self.once_ready(key, at, ask, move |a| {
            a.review_function_after(at, &function)
        })
    }

    fn review_call_sites(
        &self,
        at: Revision,
        function: &atlas_api::ReviewFunctionId,
    ) -> Result<atlas_api::CallSites, Refusal> {
        let function = function.clone();
        let ask = atlas_api::ReviewAsk::Callers(function.clone());
        let key = key!("review_call_sites", &function);
        self.read_again(&key);
        self.once_ready(key, at, ask, move |a| a.review_call_sites(at, &function))
    }

    fn merge_review(&mut self, mut merge: atlas_api::MergeReview) -> Result<Applied, Refusal> {
        let view = lock(&self.shared.drawn).view;
        if let Some(shown) = view.and_then(|v| self.views().updating(v)) {
            merge.against = older(merge.against, shown);
        }
        self.change(move |a| a.merge_review(merge))
    }

    fn review_functions(&self, at: Revision) -> Result<Vec<atlas_api::ReviewFunction>, Refusal> {
        // Keep answers across edits of this review, never across reviews or corrected heads.
        // A kept review must use its own revision too, so it cannot ask the new review's list
        // under the previous review's key while the review query itself is still updating.
        let (review, at) = answered(at, || self.review(at));
        let review = review?;
        let key = key!("review_functions", &review.pr, &review.head);
        let got = self.ask(key.clone(), at, move |a| a.review_functions(at));
        let pending = |f: &Vec<atlas_api::ReviewFunction>| f.iter().any(|f| f.open_items_pending);
        if got.as_ref().is_ok_and(pending) {
            self.again(key, at, REVIEW_AGAIN, move |a| a.review_functions(at));
            self.draw_after(REVIEW_AGAIN);
        }
        got
    }

    fn mark_review(&mut self, mut mark: atlas_api::MarkReview) -> Result<Applied, Refusal> {
        let view = lock(&self.shared.drawn).view;
        if let Some(shown) = view.and_then(|v| self.views().updating(v)) {
            mark.against = older(mark.against, shown);
        }
        self.change(move |a| a.mark_review(mark))
    }

    fn review_detail(
        &self,
        at: Revision,
        change: usize,
    ) -> Result<atlas_api::ReviewDetail, Refusal> {
        let ask = atlas_api::ReviewAsk::Change(change);
        let key = key!("review_detail", change);
        self.read_again(&key);
        self.once_ready(key, at, ask, move |a| a.review_detail(at, change))
    }

    /// ATL-38: made from a view that is or was last frame shown an answer older than the revision
    /// now, it is made against that answer's revision, and so refused as `Stale`.
    fn command(&mut self, mut command: Command) -> Result<Applied, Refusal> {
        let view = lock(&self.shared.drawn).view;
        if let Some(shown) = view.and_then(|v| self.views().updating(v)) {
            command.against = older(command.against, shown);
        }
        let edit = command.edit.clone();
        let answer = self.change(move |a| a.command(command));
        let mut edits = lock(&self.shared.edits);
        edits.push(Edited {
            view,
            edit,
            answer: answer.clone(),
        });
        // A window that never takes them keeps only the last few.
        let over = edits.len().saturating_sub(64);
        edits.drain(..over);
        drop(edits);
        answer
    }

    /// Started on the worker, as a command is; its watch is then read without it (ATL-12).
    fn start_job(&mut self, start: StartJob) -> Result<Started, Refusal> {
        self.change(move |a| a.start_job(start))
    }

    fn open_review(&mut self, id: JobId) -> Result<Applied, Refusal> {
        self.change(move |a| a.open_review(id))
    }

    fn finish_job(&mut self, id: JobId) -> Result<Applied, Refusal> {
        self.change(move |a| a.finish_job(id))
    }

    // ATL-55.11: another firmware, for reading only, cached as every query is.
    fn firmware_comparison(
        &self,
        at: Revision,
        library: &str,
        other: &str,
    ) -> Result<atlas_api::FirmwareComparison, Refusal> {
        let (l, o) = (library.to_string(), other.to_string());
        self.ask(key!("firmware_comparison", library, other), at, move |a| {
            a.firmware_comparison(at, &l, &o)
        })
    }

    fn code_comparison(
        &self,
        at: Revision,
        function: &FunctionId,
        other: &str,
    ) -> Result<atlas_api::CodeComparison, Refusal> {
        let (f, o) = (function.clone(), other.to_string());
        self.ask(key!("code_comparison", function, other), at, move |a| {
            a.code_comparison(at, &f, &o)
        })
    }

    // ATL-55.11: a name's NID, checked as a name is typed.
    fn nid_of(&self, at: Revision, name: &str) -> Result<String, Refusal> {
        let n = name.to_string();
        self.ask(key!("nid_of", name), at, move |a| a.nid_of(at, &n))
    }

    fn select(&mut self, select: atlas_api::Select) -> Result<atlas_api::Applied, Refusal> {
        self.change(move |a| a.select(select))
    }

    fn other_sides(
        &self,
        at: Revision,
        function: &FunctionId,
    ) -> Result<Vec<atlas_api::OtherSide>, Refusal> {
        let f = function.clone();
        self.ask(key!("other_sides", function), at, move |a| {
            a.other_sides(at, &f)
        })
    }

    // ATL-66.8: a library on both platforms, cached as every query is.
    fn platform_comparison(
        &self,
        at: Revision,
        library: &str,
        other: &str,
    ) -> Result<atlas_api::PlatformComparison, Refusal> {
        let (l, o) = (library.to_string(), other.to_string());
        self.ask(key!("platform_comparison", library, other), at, move |a| {
            a.platform_comparison(at, &l, &o)
        })
    }

    fn platform_code(
        &self,
        at: Revision,
        function: &FunctionId,
        other: &str,
    ) -> Result<atlas_api::CodeComparison, Refusal> {
        let (f, o) = (function.clone(), other.to_string());
        self.ask(key!("platform_code", function, other), at, move |a| {
            a.platform_code(at, &f, &o)
        })
    }
}
