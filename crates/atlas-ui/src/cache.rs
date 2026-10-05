//! The one way atlas-ui reaches atlas-api (ATL-13): every query answered once per (query,
//! arguments, revision) and kept, so a view that asks each frame asks the backend once; every
//! command passed through, and a new revision drops what was kept. [`Cached::inline`] asks on the
//! caller's thread; [`Cached::background`] asks on a worker thread that owns the backend, and a
//! query that has not answered within the budget is [`Refusal::Loading`] until it has.

use std::any::Any;
use std::collections::{HashMap, VecDeque};
use std::sync::{mpsc, Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use atlas_api::{
    Applied, ArgValues, ArgumentDetails, Atlas, CallAt, CallCard, CarryView, CheckAsk, Checked,
    CodeLine, Command, Configure, Configured, ConstantList, ConstantSet, CustomizeForm,
    Declaration, EvidenceBlock, Family, FamilyYield, FillIn, FormFor, FunctionC, FunctionId,
    FunctionList, FunctionPages, GlobalProposal, HeaderPreview, HeaderProposal, History, JobId,
    Layout, Layouts, ListQuery, Listing, LocalId, ManualPage, PageId, PreviewFile, Project,
    ProjectProgress, Proposals, Range, Refusal, Revision, SourceForm, StartJob, Started, StepAt,
    StepList, Steps, TokenAt, TokenMenu, TrialAsk, TypeAt, TypeCard, Versions, View,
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

/// How long a query asked for the first time is waited for before the frame goes on without it.
pub const BUDGET: Duration = Duration::from_millis(8);

/// The environment variable that, set, has the worker print each query's time to stderr and each
/// time it has nothing left to answer (ATL-13's measurement).
pub const LOG_VAR: &str = "ORBATLAS_LOG_QUERIES";

type Answer = Box<dyn Any + Send>;
type Query = Box<dyn FnOnce(&dyn Atlas) -> Answer + Send>;
type Change = Box<dyn FnOnce(&mut dyn Atlas) + Send>;
type Key = (String, Revision);

enum Slot {
    Pending,
    Ready(Answer),
    /// Answered, and asked again (ATL-31: a progress still computing): the answer is shown
    /// until the new one comes.
    Again(Answer),
}

/// The queries the worker answers only when no other is waiting (ATL-31): what takes long and
/// no interaction waits for, so the function list and the code are never asked after it.
const LAST: &[&str] = &["progress"];

/// How often a progress still computing is asked again.
pub const PROGRESS_AGAIN: Duration = Duration::from_millis(250);

#[derive(Default)]
struct Jobs {
    /// Commands first: an edit never waits behind the queries asked before it.
    changes: VecDeque<Change>,
    queries: VecDeque<(Key, Query)>,
    closed: bool,
}

#[derive(Default)]
struct Shared {
    slots: Mutex<HashMap<Key, Slot>>,
    answered: Condvar,
    jobs: Mutex<Jobs>,
    work: Condvar,
    /// What is asked to draw again when an answer arrives.
    wake: Option<egui::Context>,
    /// The backend's revision, as the last command left it: what an [`Asker`] reads without
    /// waiting on the worker.
    revision: Mutex<u64>,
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
    asked_again: Mutex<HashMap<Key, Instant>>,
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
        let revision = atlas.revision();
        let shared = Arc::new(Shared {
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

    /// The answer of `run` for `key` at `at`: kept, else asked.
    fn ask<T, F>(&self, key: String, at: Revision, run: F) -> Result<T, Refusal>
    where
        T: Clone + Send + 'static,
        F: FnOnce(&dyn Atlas) -> Result<T, Refusal> + Send + 'static,
    {
        let key = (key, at);
        let mut slots = lock(&self.shared.slots);
        if let Some(Slot::Ready(a) | Slot::Again(a)) = slots.get(&key) {
            return answer(a);
        }
        let budget = match &self.backend {
            Backend::Inline(atlas) => {
                let got = run(atlas.as_ref());
                slots.insert(key, Slot::Ready(Box::new(got.clone())));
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
        if slots.contains_key(&key) {
            return Err(Refusal::Loading);
        }
        slots.insert(key.clone(), Slot::Pending);
        {
            let mut jobs = lock(&self.shared.jobs);
            jobs.queries.push_back((
                key.clone(),
                Box::new(move |a: &dyn Atlas| Box::new(run(a)) as Answer),
            ));
        }
        self.shared.work.notify_one();
        let deadline = Instant::now() + budget;
        loop {
            match slots.get(&key) {
                Some(Slot::Ready(a) | Slot::Again(a)) => return answer(a),
                None => return Err(Refusal::Loading),
                Some(Slot::Pending) => {}
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(Refusal::Loading);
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
        let key = (key, at);
        {
            let mut asked = lock(&self.asked_again);
            if asked.get(&key).is_some_and(|t| t.elapsed() < every) {
                return;
            }
            asked.insert(key.clone(), Instant::now());
        }
        let mut slots = lock(&self.shared.slots);
        match &self.backend {
            Backend::Inline(atlas) => {
                slots.insert(key, Slot::Ready(Box::new(run(atlas.as_ref()))));
            }
            Backend::Worker { .. } => {
                let Some(Slot::Ready(_)) = slots.get(&key) else {
                    return;
                };
                if let Some(Slot::Ready(a)) = slots.remove(&key) {
                    slots.insert(key.clone(), Slot::Again(a));
                }
                drop(slots);
                lock(&self.shared.jobs).queries.push_back((
                    key,
                    Box::new(move |a: &dyn Atlas| Box::new(run(a)) as Answer),
                ));
                self.shared.work.notify_one();
            }
        }
    }

    /// `change` applied to the backend, waited for; a new revision drops every answer kept.
    fn change<T, F>(&mut self, change: F) -> Result<T, Refusal>
    where
        T: Send + 'static,
        F: FnOnce(&mut dyn Atlas) -> Result<T, Refusal> + Send + 'static,
    {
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
            self.revision = revision;
            *lock(&self.shared.revision) = revision.0;
            lock(&self.shared.slots).clear();
            lock(&self.shared.jobs).queries.clear();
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

/// The worker: one job at a time, commands first; a query whose slot was dropped (a new
/// revision) is skipped.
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
                // ATL-31: a query no interaction waits for is answered after every other.
                let first = jobs
                    .queries
                    .iter()
                    .position(|(k, _)| !LAST.iter().any(|l| k.0 == *l))
                    .unwrap_or(0);
                if let Some(q) = jobs.queries.remove(first) {
                    break Ok(q);
                }
                jobs = shared.work.wait(jobs).unwrap_or_else(|e| e.into_inner());
            }
        };
        let (key, run) = match job {
            Err(change) => {
                change(atlas.as_mut());
                continue;
            }
            Ok(q) => q,
        };
        if !matches!(
            lock(&shared.slots).get(&key),
            Some(Slot::Pending | Slot::Again(_))
        ) {
            continue;
        }
        let started = Instant::now();
        let got = run(atlas.as_ref());
        let took = started.elapsed();
        {
            let mut slots = lock(&shared.slots);
            if let Some(slot @ (Slot::Pending | Slot::Again(_))) = slots.get_mut(&key) {
                *slot = Slot::Ready(got);
            }
        }
        shared.answered.notify_all();
        if let Some(ctx) = &shared.wake {
            ctx.request_repaint();
        }
        if let Some(since) = log {
            eprintln!(
                "query {:>8.1} ms  {} @{}",
                took.as_secs_f64() * 1e3,
                key.0,
                key.1 .0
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

    fn step_evidence(&self, at: Revision, step: &StepAt) -> Result<Vec<EvidenceBlock>, Refusal> {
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

    fn pages_of(&self, at: Revision, function: &FunctionId) -> Result<FunctionPages, Refusal> {
        let f = function.clone();
        self.ask(key!("pages_of", function), at, move |a| a.pages_of(at, &f))
    }

    fn history(&self, at: Revision) -> Result<History, Refusal> {
        self.ask(key!("history"), at, move |a| a.history(at))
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

    fn summary(&self, at: Revision, function: &FunctionId) -> Result<atlas_api::Summary, Refusal> {
        let f = function.clone();
        self.ask(key!("summary", function), at, move |a| a.summary(at, &f))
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

    fn command(&mut self, command: Command) -> Result<Applied, Refusal> {
        self.change(move |a| a.command(command))
    }

    /// Started on the worker, as a command is; its watch is then read without it (ATL-12).
    fn start_job(&mut self, start: StartJob) -> Result<Started, Refusal> {
        self.change(move |a| a.start_job(start))
    }

    fn finish_job(&mut self, id: JobId) -> Result<Applied, Refusal> {
        self.change(move |a| a.finish_job(id))
    }
}
