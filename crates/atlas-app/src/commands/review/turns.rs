// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What one at a time may do with a review cache, waited for without being deaf to a cancel
//! (atl-107.65). Reviews of two caches do not wait for each other.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

/// What is waited for: the cache's repository with the sides laid out from it, or the side the
/// checks have open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Of {
    Repository,
    Checks,
}

type Key = (PathBuf, Of);

#[derive(Default)]
struct Turns {
    taken: bool,
    /// How many wait for it, those that give way aside.
    waiting: usize,
}

static TURNS: Mutex<BTreeMap<Key, Turns>> = Mutex::new(BTreeMap::new());

fn turns() -> MutexGuard<'static, BTreeMap<Key, Turns>> {
    TURNS.lock().unwrap_or_else(|e| e.into_inner())
}

fn key(cache: &Path, of: Of) -> Key {
    (cache.canonicalize().unwrap_or_else(|_| cache.into()), of)
}

/// Taken until it is dropped.
pub(super) struct Taken(Key);

impl Drop for Taken {
    fn drop(&mut self) {
        if let Some(turns) = turns().get_mut(&self.0) {
            turns.taken = false;
        }
    }
}

struct Waiting(Key);

impl Drop for Waiting {
    fn drop(&mut self) {
        if let Some(turns) = turns().get_mut(&self.0) {
            turns.waiting -= 1;
        }
    }
}

/// `of` of the review cache `cache` taken once nobody else has it; `go_on`'s error while it is
/// waited for. One that does not give way is seen by [`waited`].
pub(super) fn take(
    cache: &Path,
    of: Of,
    gives_way: bool,
    go_on: &dyn Fn() -> Result<(), String>,
) -> Result<Taken, String> {
    let key = key(cache, of);
    let _waiting = (!gives_way).then(|| {
        turns().entry(key.clone()).or_default().waiting += 1;
        Waiting(key.clone())
    });
    loop {
        {
            let mut turns = turns();
            let turns = turns.entry(key.clone()).or_default();
            if !turns.taken {
                turns.taken = true;
                return Ok(Taken(key));
            }
        }
        go_on()?;
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Whether anyone who does not give way waits for `of` of `cache`.
pub(super) fn waited(cache: &Path, of: Of) -> bool {
    turns().get(&key(cache, of)).is_some_and(|t| t.waiting > 0)
}
