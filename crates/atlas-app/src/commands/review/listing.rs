// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The open pull requests as the window is shown them (atl-107.65): what is known is answered at
//! once, and a thread of its own asks the host and reads one pull request's history after another,
//! while the list is asked for and no review is being made. The thread holds one pull request's
//! documents at a time, and none once it has ended.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use atlas_api::ReviewFunction;
use atlas_api::{KnownPullRequests, PullRequestHead, PullRequestReview, Refusal, Revision};

use super::{pulls, Ask};

/// How long after the list was last asked for another pull request is still begun.
const WANTED: Duration = Duration::from_secs(2);

/// How often a thread that waits for a review to end looks again.
const LOOK: Duration = Duration::from_millis(50);

/// The list of one project. Dropped, its thread ends at the next file or commit it would read.
#[derive(Default)]
pub(crate) struct Listing {
    state: Arc<Mutex<State>>,
    /// How many reviews are being made ([`Ask::reviewing`]).
    pub reviewing: Arc<AtomicUsize>,
}

#[cfg(test)]
impl Listing {
    pub fn is_running(&self) -> bool {
        lock(&self.state).running
    }
}

#[derive(Default)]
struct State {
    /// The asking the rows answer, and the revision it was made at.
    asked: Option<(u64, Revision)>,
    /// The host is to be asked, or has not answered.
    asking: bool,
    /// How often the list was begun anew: a history read for one before it is given up.
    anew: u64,
    rows: Option<Result<Vec<Row>, String>>,
    /// The store's modules as they were when the rows were read.
    store: Option<String>,
    wanted: Option<Instant>,
    running: bool,
    closed: bool,
}

struct Row {
    pull: PullRequestHead,
    /// Read at this head, and nothing it was read from is known to have moved since.
    checked: bool,
    read: Option<Result<Vec<ReviewFunction>, String>>,
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(|e| e.into_inner())
}

impl Drop for Listing {
    fn drop(&mut self) {
        lock(&self.state).closed = true;
    }
}

/// Says that the thread ended where it did not say so itself ([`next`]).
struct Running(Arc<Mutex<State>>);

impl Drop for Running {
    fn drop(&mut self) {
        if std::thread::panicking() {
            let mut state = lock(&self.0);
            state.running = false;
            state.asking = false;
            state.rows = Some(Err(
                "listing the pull requests failed: refresh the list".into()
            ));
        }
    }
}

impl Listing {
    /// Every pull request read again, what is known of each shown meanwhile.
    pub fn read_again(&self) {
        let mut state = lock(&self.state);
        state.anew += 1;
        if let Some(Ok(rows)) = &mut state.rows {
            for row in rows {
                row.checked = false;
            }
        }
    }

    /// What is known now, and the rest begun where it is not.
    pub fn known(&self, ask: Ask, asked: (u64, Revision)) -> Result<KnownPullRequests, Refusal> {
        let (root, cache, kept) = (ask.place.root.clone(), ask.cache.clone(), ask.kept.clone());
        let mut state = lock(&self.state);
        if state.asked != Some(asked) {
            // Another asking begins anew; a new revision alone shows what was named meanwhile.
            if state.asked.is_none_or(|(number, _)| number != asked.0) {
                state.rows = None;
                state.anew += 1;
            }
            state.asked = Some(asked);
            state.asking = true;
        }
        state.wanted = Some(Instant::now());
        let unread = |rows: &Vec<Row>| rows.iter().any(|r| !r.checked);
        let more = state.asking || matches!(&state.rows, Some(Ok(rows)) if unread(rows));
        if more && !state.running {
            state.running = true;
            let running = Running(Arc::clone(&self.state));
            let started = std::thread::Builder::new()
                .name("pull requests".into())
                .spawn(move || work(&running.0, &ask));
            if let Err(e) = started {
                state.running = false;
                state.asking = false;
                state.rows = Some(Err(format!("no thread lists the pull requests: {e}")));
            }
        }
        let rows: Vec<_> = match &state.rows {
            None => return Err(Refusal::Loading),
            Some(Err(why)) if !state.asking => {
                return Err(Refusal::Refused {
                    field: None,
                    why: why.clone(),
                })
            }
            Some(Err(_)) => return Err(Refusal::Loading),
            Some(Ok(rows)) => rows
                .iter()
                .map(|r| (r.pull.clone(), r.read.clone()))
                .collect(),
        };
        let asking = state.asking;
        drop(state);
        let pulls = rows
            .into_iter()
            .map(|(pull, read)| {
                // The review of it may have read it already.
                let read = read.or_else(|| pulls::kept_at(&kept, &pull.pr, &pull.head).map(Ok));
                shown(&root, &cache, pull, read)
            })
            .collect();
        Ok(KnownPullRequests { pulls, asking })
    }
}

fn shown(
    root: &Path,
    cache: &Path,
    pull_request: PullRequestHead,
    read: Option<Result<Vec<ReviewFunction>, String>>,
) -> PullRequestReview {
    let functions_pending = read.is_none();
    let read = read
        .unwrap_or_else(|| Ok(Vec::new()))
        .and_then(|functions| match functions.is_empty() {
            true => Ok(functions),
            false => pulls::with_marks(root, cache, &pull_request.pr, functions),
        });
    let (functions, unread) = match read {
        Ok(functions) => (functions, None),
        Err(why) => (Vec::new(), Some(why)),
    };
    PullRequestReview {
        pull_request,
        functions,
        functions_pending,
        unread,
    }
}

enum Step {
    Host,
    Read(PullRequestHead, u64),
}

/// What is to be done next; none ends the thread.
fn next(state: &Mutex<State>, ask: &Ask) -> Option<Step> {
    loop {
        {
            let mut state = lock(state);
            if state.closed {
                return None;
            }
            if state.asking {
                return Some(Step::Host);
            }
            let wanted = state.wanted.is_some_and(|w| w.elapsed() < WANTED);
            let row = match &state.rows {
                // What a review has read costs nothing, so its pull request comes first.
                Some(Ok(rows)) if wanted => rows
                    .iter()
                    .filter(|r| !r.checked)
                    .min_by_key(|r| pulls::kept_at(&ask.kept, &r.pull.pr, &r.pull.head).is_none()),
                _ => None,
            };
            let Some(row) = row else {
                // Said under the lock, so an asking after it starts another thread.
                state.running = false;
                return None;
            };
            if ask.reviewing.load(Ordering::SeqCst) == 0 {
                return Some(Step::Read(row.pull.clone(), state.anew));
            }
            #[cfg(test)]
            super::live_tests::saw(&ask.place.root, super::live_tests::Seen::Waited);
        }
        std::thread::sleep(LOOK);
    }
}

fn work(state: &Mutex<State>, ask: &Ask) {
    while let Some(step) = next(state, ask) {
        match step {
            Step::Host => {
                let for_ = lock(state).asked;
                let named = ask.service.list(&ask.place.root, &|| lock(state).closed);
                let store = Some(pulls::stamp(&ask.inputs.modules));
                let mut state = lock(state);
                if state.asked != for_ {
                    continue;
                }
                state.asking = false;
                let same_store = std::mem::replace(&mut state.store, store.clone()) == store;
                state.rows = Some(named.map(|pulls| {
                    pulls::only(&ask.kept, &pulls);
                    let before = match state.rows.take() {
                        Some(Ok(rows)) => rows,
                        _ => Vec::new(),
                    };
                    // One whose head and branch are as they were is not fetched again: the list is
                    // asked for after every mark. A refresh and a merge read each again.
                    let known = |pull: &PullRequestHead| {
                        let same = |r: &&Row| {
                            (&r.pull.pr, &r.pull.head, &r.pull.base)
                                == (&pull.pr, &pull.head, &pull.base)
                        };
                        let row = before.iter().find(same);
                        let read = row.and_then(|r| r.read.clone());
                        (row.is_some_and(|r| r.checked) && same_store, read)
                    };
                    pulls
                        .into_iter()
                        .map(|pull| {
                            let (checked, read) = known(&pull);
                            Row {
                                pull,
                                checked,
                                read,
                            }
                        })
                        .collect()
                }));
            }
            Step::Read(pull, anew) => {
                // Told to end once, whatever is so when it has.
                let stopped = std::cell::Cell::new(false);
                let stop = || {
                    let state = lock(state);
                    let reviewed = ask.reviewing.load(Ordering::SeqCst) > 0;
                    if state.closed || state.anew != anew || reviewed {
                        stopped.set(true);
                        return Err("cancelled".to_string());
                    }
                    Ok(())
                };
                let store = Some(ask.inputs.modules.as_path());
                let root = &ask.place.root;
                #[cfg(test)]
                super::live_tests::saw(root, super::live_tests::Seen::Began);
                // The person's own fetches go first: a review's, a merge's.
                let turn = super::git::Turn {
                    stop: &stop,
                    gives_way: Some(&ask.cache),
                };
                let read = pulls::read(root, &ask.cache, store, &ask.kept, &pull, &turn);
                let gave_way = matches!(&read, Err(why) if why == super::git::GAVE_WAY);
                if gave_way || (read.is_err() && stopped.get()) {
                    #[cfg(test)]
                    super::live_tests::saw(root, super::live_tests::Seen::GaveUp);
                    std::thread::sleep(LOOK);
                    continue;
                }
                let mut state = lock(state);
                if state.anew != anew {
                    continue;
                }
                if let Some(Ok(rows)) = &mut state.rows {
                    let row = rows.iter_mut().find(|r| r.pull == pull);
                    if let Some(row) = row {
                        row.checked = true;
                        row.read = Some(read.map(|(functions, _)| functions));
                    }
                }
            }
        }
    }
}
