// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A review as it is being made (atl-107.65). Once its entries are read it is listed, and its
//! functions can be opened while the job's thread runs the checks. Two threads beside it read the
//! functions, each over sides of its own ([`super::sides::Open`]), so none waits for another:
//!
//! - the reader answers what the person opens, the last asked first, and nothing else;
//! - the one ahead reads the next unread function while the person reads this one, and between
//!   those each function's name and open items, which the job waits for.
//!
//! What is let go of, and when: a thread's sides on a version when it opens a third
//! ([`super::sides`]), an opened function when [`KEPT`] others were asked after it, the checks'
//! own sides when the checks end, and everything when the review is closed, by a new review or the
//! project closing. Cancelling, and a head that moved, stop the checks and the reading ahead; what
//! the person opens is still answered.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use atlas_api::{
    Atlas, CallSites, Reading, Refusal, Review, ReviewAsk, ReviewCheck, ReviewDetail,
    ReviewFunction, ReviewFunctionId, StepState, Verdict,
};

use atlas_api::words::REVIEW_READ_FAILED;
use atlas_api::ReviewSide;

use super::sides::{Laid, Open};

/// How many answers are kept: opening another lets go of the one asked least recently.
pub(super) const KEPT: usize = 64;

/// How long a query not waited for is wanted after it was asked last: the person went elsewhere.
const WANTED: Duration = Duration::from_secs(2);

/// What a stopped review says of a head that moved.
pub(crate) const MOVED: &str = "the pull request changed: review it again";

#[derive(Clone)]
enum Answer {
    Detail(ReviewDetail),
    Callers(Result<CallSites, Refusal>),
}

/// A query of the person's, not answered yet.
struct Asked {
    ask: ReviewAsk,
    /// Which of the things the person opened it is of: the last is answered first.
    opened: u64,
    /// How many callers wait for it: it is never dropped then.
    waiting: usize,
    last: Instant,
}

/// What the thread ahead does for the job, in order.
#[derive(Clone)]
enum Task {
    Name(ReviewFunctionId),
    Read(ReviewFunctionId),
}

/// The two threads that read functions.
#[derive(Clone, Copy)]
enum Thread {
    Reader,
    Ahead,
}

struct State {
    review: Review,
    functions: Vec<ReviewFunction>,
    unread: BTreeSet<ReviewFunctionId>,
    /// The changed functions whose reasoned items the review keeps ([`Review::readings`]).
    reasoned: BTreeSet<ReviewFunctionId>,
    readings: BTreeMap<ReviewFunctionId, Reading>,
    /// How many functions' open items could not be read, and how many of those for an error of
    /// orbatlas's own.
    failed: usize,
    panicked: usize,
    tasks: VecDeque<Task>,
    /// The thread ahead is doing the task it took last.
    busy: bool,
    asks: Vec<Asked>,
    opened: u64,
    /// The function the person opened last.
    at: Option<ReviewFunctionId>,
    next: Option<ReviewFunctionId>,
    /// What each thread is reading now.
    reading: [Option<ReviewAsk>; 2],
    answers: BTreeMap<ReviewAsk, (u64, Answer)>,
    clock: u64,
    /// Why the checks and the reading ahead stopped before they ended.
    stopped: Option<String>,
    closed: bool,
}

pub(crate) struct Live {
    pub laid: Arc<Laid>,
    /// The working tree as it was reviewed (ATL-72): what a commit from it is held to.
    pub working: Option<super::git::Changed>,
    state: Mutex<State>,
    moved: Condvar,
}

/// A review held: by the job making it, and by the session it is open in. Its threads end when
/// the last lets go of it.
pub(crate) struct Shown(pub Arc<Live>);

impl Drop for Shown {
    fn drop(&mut self) {
        self.0.lock().closed = true;
        self.0.moved.notify_all();
    }
}

fn function_of(ask: &ReviewAsk) -> Option<&ReviewFunctionId> {
    match ask {
        ReviewAsk::After(id) | ReviewAsk::Compared(id) | ReviewAsk::Callers(id) => Some(id),
        ReviewAsk::Change(_) => None,
    }
}

/// Whether `a` and `b` read the same function's C.
fn same_read(a: &ReviewAsk, b: &ReviewAsk) -> bool {
    let c = |ask: &ReviewAsk| match ask {
        ReviewAsk::After(id) | ReviewAsk::Compared(id) => Some(id.clone()),
        _ => None,
    };
    a == b || (c(a).is_some() && c(a) == c(b))
}

impl State {
    fn keep(&mut self, ask: ReviewAsk, answer: Answer) {
        self.clock += 1;
        self.answers.insert(ask, (self.clock, answer));
        while self.answers.len() > KEPT {
            let oldest = self
                .answers
                .iter()
                .min_by_key(|(_, (at, _))| *at)
                .map(|(ask, _)| ask.clone());
            if let Some(oldest) = oldest {
                self.answers.remove(&oldest);
            }
        }
    }

    fn kept(&mut self, ask: &ReviewAsk) -> Option<Answer> {
        self.clock += 1;
        let clock = self.clock;
        let (at, answer) = self.answers.get_mut(ask)?;
        *at = clock;
        let answer = answer.clone();
        // What was not read, for its C or a panic, is told once: asked again, it is read again.
        let unread = |a: &Answer| match a {
            Answer::Detail(d) => !d.c_unread.is_empty(),
            Answer::Callers(Err(Refusal::NotFound { why })) => why == REVIEW_READ_FAILED,
            Answer::Callers(_) => false,
        };
        if unread(&answer) {
            // With the view the other is made from.
            let of = function_of(ask);
            self.answers.retain(|other, (_, a)| {
                !(unread(a) && (other == ask || (of.is_some() && function_of(other) == of)))
            });
        }
        Some(answer)
    }

    /// The person opened `ask`: it is wanted, and the unread function after it read ahead, as
    /// Next unread goes ([`atlas_api::Atlas::review_functions`]' order, from the end to the start).
    fn open(&mut self, ask: &ReviewAsk) {
        let Some(id) = function_of(ask) else { return };
        if self.at.as_ref() != Some(id) {
            self.at = Some(id.clone());
        }
        let from = self.functions.iter().position(|f| &f.id == id).unwrap_or(0);
        let (before, after) = self.functions.split_at(from);
        self.next = after
            .iter()
            .skip(1)
            .chain(before)
            .find(|f| self.unread.contains(&f.id))
            .map(|f| f.id.clone());
    }

    fn want(&mut self, ask: &ReviewAsk, waiting: bool) {
        let now = Instant::now();
        if let Some(asked) = self.asks.iter_mut().find(|a| &a.ask == ask) {
            asked.last = now;
            asked.waiting += usize::from(waiting);
            return;
        }
        let same =
            |a: &&Asked| function_of(&a.ask).is_some() && function_of(&a.ask) == function_of(ask);
        let opened = self.asks.iter().find(same).map(|a| a.opened);
        let opened = opened.unwrap_or_else(|| {
            self.opened += 1;
            self.opened
        });
        self.asks.push(Asked {
            ask: ask.clone(),
            opened,
            waiting: usize::from(waiting),
            last: now,
        });
    }

    /// The person's query to answer next: of what they opened last, its C first. One the thread
    /// ahead is reading already is left to it.
    fn take(&mut self) -> Option<ReviewAsk> {
        let now = Instant::now();
        let answers = &self.answers;
        self.asks.retain(|a| {
            !answers.contains_key(&a.ask) && (a.waiting > 0 || now.duration_since(a.last) < WANTED)
        });
        let ahead = self.reading[Thread::Ahead as usize].as_ref();
        self.asks
            .iter()
            .filter(|a| !ahead.is_some_and(|r| same_read(r, &a.ask)))
            .max_by(|a, b| (a.opened, &b.ask).cmp(&(b.opened, &a.ask)))
            .map(|a| a.ask.clone())
    }

    /// The function to read ahead, where nobody reads it and it is not read.
    fn ahead(&mut self) -> Option<ReviewFunctionId> {
        let id = self.next.clone()?;
        let ask = ReviewAsk::After(id.clone());
        let read = self.answers.contains_key(&ask)
            || self.asks.iter().any(|a| same_read(&a.ask, &ask))
            || self.reading.iter().flatten().any(|r| same_read(r, &ask));
        if read {
            // Done, or the person's own by now.
            self.next = None;
            return None;
        }
        Some(id)
    }

    /// A function with the changes it is of, as the sides read it.
    fn function(
        &self,
        id: &ReviewFunctionId,
    ) -> Option<(ReviewFunction, Vec<atlas_api::ReviewChange>)> {
        let f = self.functions.iter().find(|f| &f.id == id)?;
        let changes = f
            .changes
            .iter()
            .filter_map(|c| self.review.changes.get(*c).cloned())
            .collect();
        Some((f.clone(), changes))
    }

    fn summarized(&mut self) {
        if self.review.mine.is_none() {
            self.review.summary = super::summary(&self.review);
        }
    }
}

impl Live {
    /// The review `review` listed, with the functions it is of, `unread` those not marked, and
    /// `reasoned` those whose readings it keeps: the thread ahead starts on them.
    pub fn list(
        laid: Laid,
        working: Option<super::git::Changed>,
        review: Review,
        functions: Vec<ReviewFunction>,
        unread: BTreeSet<ReviewFunctionId>,
        reasoned: BTreeSet<ReviewFunctionId>,
    ) -> Result<Shown, String> {
        let ids: BTreeSet<_> = functions.iter().map(|f| &f.id).chain(&reasoned).collect();
        let names = functions.iter().map(|f| Task::Name(f.id.clone()));
        let tasks = names
            .chain(ids.into_iter().map(|id| Task::Read(id.clone())))
            .collect();
        // Next unread opens it first.
        let next = functions
            .iter()
            .find(|f| unread.contains(&f.id))
            .map(|f| f.id.clone());
        let live = Arc::new(Live {
            laid: Arc::new(laid),
            working,
            state: Mutex::new(State {
                review,
                functions,
                unread,
                reasoned,
                readings: BTreeMap::new(),
                failed: 0,
                panicked: 0,
                tasks,
                busy: false,
                asks: Vec::new(),
                opened: 0,
                at: None,
                next,
                reading: [None, None],
                answers: BTreeMap::new(),
                clock: 0,
                stopped: None,
                closed: false,
            }),
            moved: Condvar::new(),
        });
        let shown = Shown(Arc::clone(&live));
        shown.0.settle(&mut shown.0.lock());
        start("atlas-review-ahead", live, Live::read_ahead)?;
        Ok(shown)
    }

    /// The thread that answers the person, once the review is open in a session.
    pub fn answer(self: &Arc<Live>) -> Result<(), String> {
        start("atlas-review-reader", Arc::clone(self), Live::read_asked)
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn wait<'a>(&self, state: MutexGuard<'a, State>) -> MutexGuard<'a, State> {
        self.moved.wait(state).unwrap_or_else(|e| e.into_inner())
    }

    pub fn review(&self) -> Review {
        self.lock().review.clone()
    }

    /// `read` over the review, without a copy of it.
    pub fn with<T>(&self, read: impl FnOnce(&Review) -> T) -> T {
        read(&self.lock().review)
    }

    pub fn change(&self, change: impl FnOnce(&mut Review)) {
        change(&mut self.lock().review);
    }

    pub fn functions(&self) -> Vec<ReviewFunction> {
        self.lock().functions.clone()
    }

    /// The person marked a function: what Next unread opens is read ahead from the marks now.
    pub fn marked(&self, id: &ReviewFunctionId, unread: bool) {
        let mut s = self.lock();
        if unread {
            s.unread.insert(id.clone());
        } else {
            s.unread.remove(id);
        }
        if let Some(at) = s.at.clone() {
            s.open(&ReviewAsk::After(at));
        }
        drop(s);
        self.moved.notify_all();
    }

    /// A check ended.
    pub fn checked(&self, check: ReviewCheck) {
        let mut s = self.lock();
        if s.stopped.is_some() {
            return;
        }
        s.review.pending.retain(|p| *p != check.check);
        s.review.checks.push(check);
        s.summarized();
    }

    /// Every check ended.
    pub fn decided(&self, verdict: Verdict) {
        let mut s = self.lock();
        if s.stopped.is_some() {
            return;
        }
        s.review.pending.clear();
        s.review.verdict = verdict;
        s.summarized();
        drop(s);
        self.moved.notify_all();
    }

    /// The checks not ended and the reading ahead stopped, `why`: what is known stays, there is
    /// no verdict where a check had not ended, and what the person opens is still answered.
    pub fn stop(&self, why: &str) {
        let mut s = self.lock();
        if s.stopped.is_some() {
            return;
        }
        s.stopped = Some(why.to_string());
        let pending = std::mem::take(&mut s.review.pending);
        if s.review.verdict == Verdict::Checking {
            s.review.verdict = Verdict::Unfinished {
                why: format!("{why}; not checked: {}", pending.join(", ")),
            };
            s.summarized();
        }
        s.tasks.clear();
        s.next = None;
        if std::mem::take(&mut s.review.readings_pending) {
            // Those read are shown, and the others are not none.
            s.review.readings = std::mem::take(&mut s.readings).into_values().collect();
            s.review.readings_unread = Some(why.to_string());
        }
        for f in &mut s.functions {
            f.open_items_pending = false;
        }
        drop(s);
        self.moved.notify_all();
    }

    pub fn stopped(&self) -> Option<String> {
        self.lock().stopped.clone()
    }

    /// Until every function's open items are read; why not, where the review stopped or `cancelled`.
    pub fn read_all(&self, cancelled: &dyn Fn() -> bool) -> Result<(), String> {
        loop {
            // Asked with nothing locked: the job asks this review whether it was stopped.
            let cancelled = cancelled();
            let s = self.lock();
            if let Some(why) = &s.stopped {
                return Err(why.clone());
            }
            if cancelled {
                return Err("cancelled".into());
            }
            if s.tasks.is_empty() && !s.busy {
                return Ok(());
            }
            drop(
                self.moved
                    .wait_timeout(s, Duration::from_millis(100))
                    .unwrap_or_else(|e| e.into_inner()),
            );
        }
    }

    /// Whether the review has what `ask` is of.
    fn has(s: &State, ask: &ReviewAsk) -> Result<(), Refusal> {
        let why = match ask {
            ReviewAsk::Change(n) if s.review.changes.get(*n).is_none() => {
                format!("the review has no change {n}")
            }
            _ => match function_of(ask) {
                Some(id) if !s.functions.iter().any(|f| &f.id == id) => {
                    "this review has no such function".into()
                }
                _ => return Ok(()),
            },
        };
        Err(Refusal::NotFound { why })
    }

    /// Whether `ask` is answered now; else it is read from now on.
    pub fn ready(&self, ask: &ReviewAsk) -> Result<bool, Refusal> {
        let mut s = self.lock();
        Self::has(&s, ask)?;
        let ready = s.answers.contains_key(ask);
        if !ready {
            s.want(ask, false);
        }
        s.open(ask);
        drop(s);
        self.moved.notify_all();
        Ok(ready)
    }

    /// The answer of `ask`, waited for.
    fn asked(&self, ask: &ReviewAsk) -> Result<Answer, Refusal> {
        let mut s = self.lock();
        Self::has(&s, ask)?;
        if let Some(answer) = s.kept(ask) {
            s.open(ask);
            drop(s);
            self.moved.notify_all();
            return Ok(answer);
        }
        s.want(ask, true);
        s.open(ask);
        self.moved.notify_all();
        loop {
            s = self.wait(s);
            if let Some(answer) = s.kept(ask) {
                return Ok(answer);
            }
            if s.closed {
                return Err(Refusal::NotFound {
                    why: "the review was closed".into(),
                });
            }
            // Let go of before this caller saw it.
            if !s.asks.iter().any(|a| &a.ask == ask) {
                s.want(ask, true);
                self.moved.notify_all();
            }
        }
    }

    pub fn detail(&self, ask: &ReviewAsk) -> Result<ReviewDetail, Refusal> {
        match self.asked(ask)? {
            Answer::Detail(detail) => Ok(detail),
            Answer::Callers(_) => Err(Refusal::NotFound {
                why: "not a detail".into(),
            }),
        }
    }

    pub fn call_sites(&self, id: &ReviewFunctionId) -> Result<CallSites, Refusal> {
        match self.asked(&ReviewAsk::Callers(id.clone()))? {
            Answer::Callers(sites) => sites,
            Answer::Detail(_) => Err(Refusal::NotFound {
                why: "not callers".into(),
            }),
        }
    }

    /// `ask` read over `open` and kept, with the after view a comparison is made from. A panic is
    /// said, and the sides it was in let go of.
    fn read(&self, open: &mut Open, ask: &ReviewAsk, thread: Thread) {
        let (function, change, after) = {
            let s = self.lock();
            let after = function_of(ask).map(|id| ReviewAsk::After(id.clone()));
            (
                function_of(ask).and_then(|id| s.function(id)),
                match ask {
                    ReviewAsk::Change(n) => s.review.changes.get(*n).cloned(),
                    _ => None,
                },
                after.and_then(|a| match s.answers.get(&a) {
                    Some((_, Answer::Detail(d))) => Some(d.clone()),
                    _ => None,
                }),
            )
        };
        let got = catch_unwind(AssertUnwindSafe(|| {
            #[cfg(test)]
            super::live_tests::planted(&self.laid.head_dir, thread.planted());
            let mut out = Vec::new();
            match (ask, function, change) {
                (ReviewAsk::Callers(id), ..) => {
                    out.push((ask.clone(), Answer::Callers(open.call_sites(id))));
                }
                (ReviewAsk::Change(_), _, Some(change)) => {
                    let detail = open.detail(&change);
                    out.push((ask.clone(), Answer::Detail(open.aligned(detail))));
                }
                (ReviewAsk::After(id) | ReviewAsk::Compared(id), Some((f, changes)), _) => {
                    let detail = after.unwrap_or_else(|| open.function(&f, &changes));
                    out.push((ReviewAsk::After(id.clone()), Answer::Detail(detail.clone())));
                    if matches!(ask, ReviewAsk::Compared(_)) {
                        out.push((ask.clone(), Answer::Detail(open.aligned(detail))));
                    }
                }
                _ => {}
            }
            out
        }));
        let failed = got.is_err();
        let got = got.unwrap_or_else(|_| {
            *open = Open::new(Arc::clone(&self.laid));
            if matches!(thread, Thread::Ahead) {
                // Nobody asked for it: the reader says so to the person who does.
                return Vec::new();
            }
            let why = REVIEW_READ_FAILED.to_string();
            let answer = match ask {
                ReviewAsk::Callers(_) => Answer::Callers(Err(Refusal::NotFound { why })),
                _ => {
                    let mut detail = super::sides::only(0, why);
                    detail.c_unread = vec![ReviewSide::Before, ReviewSide::After];
                    Answer::Detail(detail)
                }
            };
            vec![(ask.clone(), answer)]
        });
        let mut s = self.lock();
        for (ask, answer) in got {
            s.keep(ask, answer);
        }
        s.reading[thread as usize] = None;
        if failed && matches!(thread, Thread::Ahead) {
            s.next = None;
        }
        drop(s);
        self.moved.notify_all();
    }

    /// The reader's thread: the person's queries, and once the checks let go of their sides, its
    /// own opened before it is asked.
    fn read_asked(&self) {
        let mut open = Open::new(Arc::clone(&self.laid));
        let mut warmed = false;
        loop {
            let (ask, warm) = {
                let mut s = self.lock();
                loop {
                    if s.closed {
                        return;
                    }
                    if let Some(ask) = s.take() {
                        s.reading[Thread::Reader as usize] = Some(ask.clone());
                        break (Some(ask), None);
                    }
                    if !warmed && s.review.verdict != Verdict::Checking {
                        warmed = true;
                        break (None, s.functions.first().map(|f| f.id.clone()));
                    }
                    s = self.wait(s);
                }
            };
            if let Some(ask) = ask {
                warmed = true;
                self.read(&mut open, &ask, Thread::Reader);
            } else if let Some(id) = warm {
                let warm = catch_unwind(AssertUnwindSafe(|| open.warm(&id)));
                if warm.is_err() {
                    open = Open::new(Arc::clone(&self.laid));
                }
            }
        }
    }

    /// The thread ahead: the next unread function first, then the names and the open items.
    fn read_ahead(&self) {
        let mut open = Open::new(Arc::clone(&self.laid));
        loop {
            let (ahead, task) = {
                let mut s = self.lock();
                loop {
                    if s.closed || s.stopped.is_some() {
                        return;
                    }
                    if let Some(id) = s.ahead() {
                        let ask = ReviewAsk::Compared(id);
                        s.reading[Thread::Ahead as usize] = Some(ask.clone());
                        break (Some(ask), None);
                    }
                    if let Some(task) = s.tasks.pop_front() {
                        s.busy = true;
                        break (None, Some(task));
                    }
                    s = self.wait(s);
                }
            };
            if let Some(ask) = ahead {
                self.read(&mut open, &ask, Thread::Ahead);
            }
            if let Some(task) = task {
                self.perform(&mut open, &task);
            }
        }
    }

    fn perform(&self, open: &mut Open, task: &Task) {
        let got = catch_unwind(AssertUnwindSafe(|| {
            #[cfg(test)]
            super::live_tests::planted(&self.laid.head_dir, super::live_tests::Plant::Task);
            match task {
                Task::Name(id) => (named(open, id), None),
                Task::Read(id) => (None, read(open, id)),
            }
        }));
        let is_read = matches!(task, Task::Read(_));
        let panicked = is_read && got.is_err();
        let (name, read) = got.unwrap_or_else(|_| {
            *open = Open::new(Arc::clone(&self.laid));
            (None, None)
        });
        let mut s = self.lock();
        let (Task::Name(id) | Task::Read(id)) = task;
        if let Some(f) = s.functions.iter_mut().find(|f| &f.id == id) {
            if let Some(name) = name {
                f.name = name;
            }
            if is_read {
                f.open_items = read.as_ref().map(|(_, open)| *open);
                f.open_items_pending = false;
            }
        }
        s.failed += usize::from(is_read && read.is_none());
        s.panicked += usize::from(panicked);
        if let Some((reading, _)) = read {
            if s.reasoned.contains(id) && reading.has_reasons() {
                s.readings.insert(id.clone(), reading);
            }
        }
        s.busy = false;
        self.settle(&mut s);
        drop(s);
        self.moved.notify_all();
    }

    /// The readings are the review's once every one is made.
    fn settle(&self, s: &mut State) {
        if s.tasks.is_empty() && !s.busy && s.review.readings_pending {
            s.review.readings = std::mem::take(&mut s.readings).into_values().collect();
            s.review.readings_pending = false;
            if s.failed > 0 {
                let mut why = format!("those of {} function(s) could not be read", s.failed);
                if s.panicked > 0 {
                    why += &format!(" ({} for orbatlas's own error)", s.panicked);
                }
                s.review.readings_unread = Some(why);
            }
        }
    }
}

#[cfg(test)]
impl Thread {
    fn planted(self) -> super::live_tests::Plant {
        match self {
            Thread::Reader => super::live_tests::Plant::Reader,
            Thread::Ahead => super::live_tests::Plant::Ahead,
        }
    }
}

/// What a test asks of the threads.
#[cfg(test)]
impl Live {
    /// Whether the thread ahead has nothing to do.
    pub fn idle(&self) -> bool {
        let mut s = self.lock();
        let ahead = s.ahead().is_some() || s.reading[Thread::Ahead as usize].is_some();
        s.tasks.is_empty() && !s.busy && !ahead
    }

    /// Whether `ask` is answered, without asking it.
    pub fn answered(&self, ask: &ReviewAsk) -> bool {
        self.lock().answers.contains_key(ask)
    }

    /// The query the reader's thread would answer next.
    pub fn taken(&self) -> Option<ReviewAsk> {
        self.lock().take()
    }

    pub fn pretend_ahead(&self, reading: Option<ReviewAsk>) {
        self.lock().reading[Thread::Ahead as usize] = reading;
    }

    /// Every query was last asked before the time it is wanted for.
    pub fn forget_asks(&self) {
        for asked in &mut self.lock().asks {
            asked.last -= 2 * WANTED;
        }
    }

    pub fn keep_empty(&self, ask: ReviewAsk) {
        let answer = Answer::Detail(super::sides::only(0, String::new()));
        self.lock().keep(ask, answer);
    }

    pub fn kept(&self) -> usize {
        self.lock().answers.len()
    }
}

fn start(name: &str, live: Arc<Live>, body: fn(&Live)) -> Result<(), String> {
    std::thread::Builder::new()
        .name(name.into())
        .spawn(move || body(&live))
        .map(|_| ())
        .map_err(|e| format!("the review's thread did not start: {e}"))
}

/// The function's name as the reviewed head has it.
fn named(open: &mut Open, id: &ReviewFunctionId) -> Option<String> {
    let head = open.head_of(id).ok()?;
    head.review_function_name(&id.function).ok()?
}

/// The function's reading over the reviewed head, and how many of its items are open. Reason
/// diffs alone cannot tell whether a later choice settled an item, or whether an unchanged reason
/// stays open.
fn read(open: &mut Open, id: &ReviewFunctionId) -> Option<(Reading, usize)> {
    let head = open.head_of(id).ok()?;
    let reading = head.reading(head.revision(), &id.function).ok()?;
    let open = |s: &&atlas_api::Step| s.kind != "ready" && s.state != StepState::Done;
    let steps = match head.steps(head.revision(), &id.function) {
        Ok(steps) => steps.steps.iter().filter(open).count(),
        // A function no library exports has no steps; any other failure leaves them unknown.
        Err(Refusal::NotFound { .. }) => 0,
        Err(_) => return None,
    };
    let items = reading.open() + steps;
    Some((reading, items))
}
