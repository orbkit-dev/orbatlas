// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! SEE ALSO by a shared caller (ATL-63, docs/ui/redesign.md 12.10): the functions of the same
//! library that one function of the code calls together with this one, the caller named. The
//! callers are measured (the call sites of the store's images); this takes them as given, a
//! function of the library to the callers that call it, and only chooses, orders and cuts.

use std::collections::{BTreeMap, BTreeSet};

/// A function proposed for `own`'s SEE ALSO because a caller calls both.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedCaller {
    /// The function proposed, as `callers` names it.
    pub function: String,
    /// The caller named with it: of the callers both share, the one that calls the fewest of the
    /// library's functions (the most particular to them), then the first by its id.
    pub caller: String,
    /// How many callers both share.
    pub shared: usize,
}

/// How many functions of `callers` the caller `caller` calls: the breadth the named caller is
/// chosen by and the proposals are ordered by.
pub fn breadth(caller: &str, callers: &BTreeMap<String, BTreeSet<String>>) -> usize {
    callers.values().filter(|set| set.contains(caller)).count()
}

/// Breadth of every caller that appears in `callers`, in one pass.
fn caller_breadths(callers: &BTreeMap<String, BTreeSet<String>>) -> BTreeMap<&str, usize> {
    let mut breadths = BTreeMap::new();
    for set in callers.values() {
        for c in set {
            *breadths.entry(c.as_str()).or_insert(0) += 1;
        }
    }
    breadths
}

/// The functions that share a caller with `own`, from `callers` (each function of the library to
/// the ids of the callers that call it; an id is opaque here, the same caller the same id): every
/// function other than `own` that has a caller in common with `own`, most shared callers first,
/// then the one whose named caller calls the fewest functions, then by function, at most `limit`.
/// None when `callers` has no caller of `own`.
pub fn shared_caller_proposals(
    own: &str,
    callers: &BTreeMap<String, BTreeSet<String>>,
    limit: usize,
) -> Vec<SharedCaller> {
    let Some(mine) = callers.get(own) else {
        return Vec::new();
    };
    if mine.is_empty() {
        return Vec::new();
    }

    let breadths = caller_breadths(callers);

    let mut proposals = Vec::new();
    for (f, set) in callers {
        if f == own {
            continue;
        }
        let both = mine.iter().filter(|c| set.contains(*c));
        let shared: Vec<&String> = both.collect();
        if shared.is_empty() {
            continue;
        }
        let best = shared
            .iter()
            .min_by_key(|c| (breadths.get(c.as_str()).copied().unwrap_or(0), c.as_str()))
            .unwrap();
        proposals.push(SharedCaller {
            function: f.clone(),
            caller: best.to_string(),
            shared: shared.len(),
        });
    }

    proposals.sort_by(|a, b| {
        b.shared
            .cmp(&a.shared)
            .then_with(|| {
                let ba = breadths.get(a.caller.as_str()).copied().unwrap_or(0);
                let bb = breadths.get(b.caller.as_str()).copied().unwrap_or(0);
                ba.cmp(&bb)
            })
            .then_with(|| a.function.cmp(&b.function))
    });

    proposals.truncate(limit);
    proposals
}
