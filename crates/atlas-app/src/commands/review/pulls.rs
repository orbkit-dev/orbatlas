// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Open PRs use the same fetched trees and entry reader as an opened review.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use atlas_api::{PullRequestReview, ReviewFunction};

use super::entries::Changes;
use super::{asked, Service};

/// The entries last read of each pull request, by its name, and its functions without their
/// marks. The list is asked again after every mark and edit, and the history of the same two
/// commits, read with the same modules of the store, is the same (atl-107.64). The list and a
/// review's job share them (atl-107.65).
pub(crate) type Kept = Arc<Mutex<BTreeMap<String, Arc<Read>>>>;

fn lock(kept: &Kept) -> MutexGuard<'_, BTreeMap<String, Arc<Read>>> {
    kept.lock().unwrap_or_else(|e| e.into_inner())
}

/// What a pull request's entries were read from, the entries and the functions.
pub(crate) struct Read {
    pub of: From,
    /// Of the pull request read last alone.
    pub changes: Option<Arc<Changes>>,
    pub functions: Vec<ReviewFunction>,
}

/// The base, the head, and the store as it was.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct From {
    pub base: String,
    pub head: String,
    store: Option<String>,
}

impl From {
    fn of(sides: &super::git::Sides, store: Option<&Path>) -> From {
        From {
            base: sides.base.clone(),
            head: sides.head.clone(),
            store: store.map(stamp),
        }
    }
}

/// The files of the store at `top`, each with its size and when it was written, as one digest: a
/// module added or replaced, by this session or by another program, can give a function of
/// another image its address.
pub(super) fn stamp(top: &Path) -> String {
    let mut files = Vec::new();
    let mut seen = BTreeSet::new();
    let mut dirs = vec![top.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        // By its own path: a link back up is walked once.
        let Ok(real) = dir.canonicalize() else {
            continue;
        };
        if !seen.insert(real) {
            continue;
        }
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            match std::fs::metadata(&path) {
                Ok(m) if m.is_dir() => dirs.push(path),
                Ok(m) => files.push(format!(
                    "{}\t{}\t{:?}",
                    path.display(),
                    m.len(),
                    m.modified().ok()
                )),
                Err(_) => {}
            }
        }
    }
    files.sort();
    atlas_shared::sha256(files.join("\n").as_bytes())
}

/// How long a merge may read the pull request again, its fetch included.
const MERGE_LIMIT: std::time::Duration = std::time::Duration::from_secs(600);

/// What a reading is stopped by: an error once it is to end.
type Stop<'a> = &'a dyn Fn() -> Result<(), String>;

/// The functions of pull request `pr`, whose sides are `sides`, without their marks: as `kept`
/// has them, or read.
pub(crate) fn functions(
    root: &Path,
    cache: &Path,
    store: Option<&Path>,
    kept: &Kept,
    pr: &str,
    sides: &super::git::Sides,
    stop: Stop<'_>,
) -> Result<Vec<ReviewFunction>, String> {
    let of = From::of(sides, store);
    if let Some(read) = lock(kept).get(pr).filter(|read| read.of == of) {
        return Ok(read.functions.clone());
    }
    read_entries(root, cache, store, kept, pr, sides, stop).map(|(_, functions)| functions)
}

/// The entries of pull request `pr`, and its [`functions`]. The entries are kept of the pull
/// request read last alone: another's are compared again, its history not read again.
pub(crate) fn read_entries(
    root: &Path,
    cache: &Path,
    store: Option<&Path>,
    kept: &Kept,
    pr: &str,
    sides: &super::git::Sides,
    stop: Stop<'_>,
) -> Result<(Arc<Changes>, Vec<ReviewFunction>), String> {
    let of = From::of(sides, store);
    let found = lock(kept).get(pr).filter(|read| read.of == of).cloned();
    if let Some(read) = &found {
        if let Some(changes) = &read.changes {
            return Ok((Arc::clone(changes), read.functions.clone()));
        }
    }
    let changes = super::entries::changes(&sides.base_dir, &sides.head_dir, &sides.files, store);
    let changes = Arc::new(changes);
    stop()?;
    let functions = match found {
        Some(read) => read.functions.clone(),
        None => super::functions(root, cache, sides, &changes, store, stop)?,
    };
    let mut kept = lock(kept);
    for other in kept.values_mut().filter(|read| read.changes.is_some()) {
        *other = Arc::new(Read {
            of: other.of.clone(),
            changes: None,
            functions: other.functions.clone(),
        });
    }
    let read = Read {
        of,
        changes: Some(Arc::clone(&changes)),
        functions: functions.clone(),
    };
    kept.insert(pr.to_string(), Arc::new(read));
    Ok((changes, functions))
}

/// The functions kept of a pull request at `head`, whatever it was compared with.
pub(super) fn kept_at(kept: &Kept, pr: &str, head: &str) -> Option<Vec<ReviewFunction>> {
    let kept = lock(kept);
    let read = kept.get(pr).filter(|read| read.of.head == head)?;
    Some(read.functions.clone())
}

/// What is kept of a pull request the host no longer names let go of.
pub(super) fn only(kept: &Kept, pulls: &[atlas_api::PullRequestHead]) {
    lock(kept).retain(|pr, _| pulls.iter().any(|p| &p.pr == pr));
}

/// Every open pull request with its functions, all of them waited for.
pub(crate) fn list(
    root: &Path,
    cache: &Path,
    store: Option<&Path>,
    service: &Service,
    kept: &Kept,
) -> Result<Vec<PullRequestReview>, String> {
    let pulls = asked(service).list(root, &|| false)?;
    only(kept, &pulls);
    let turn = super::git::Turn::first(&|| Ok(()));
    pulls
        .into_iter()
        .map(|pull| marked(root, cache, store, kept, pull, &turn).map(|(read, _)| read))
        .collect()
}

/// `pull_request` read, and its functions with their marks.
fn marked(
    root: &Path,
    cache: &Path,
    store: Option<&Path>,
    kept: &Kept,
    pull_request: atlas_api::PullRequestHead,
    turn: &super::git::Turn<'_>,
) -> Result<(PullRequestReview, super::git::Sides), String> {
    let (functions, sides) = read(root, cache, store, kept, &pull_request, turn)?;
    let functions = with_marks(root, cache, &pull_request.pr, functions)?;
    let read = PullRequestReview {
        pull_request,
        functions,
        functions_pending: false,
        unread: None,
    };
    Ok((read, sides))
}

/// `functions` of pull request `pr` with the marks made of them.
pub(super) fn with_marks(
    root: &Path,
    cache: &Path,
    pr: &str,
    functions: Vec<ReviewFunction>,
) -> Result<Vec<ReviewFunction>, String> {
    let cache = cache.canonicalize().map_err(|e| e.to_string())?;
    super::marks::get(&super::marks::path(&cache, root), pr, functions)
}

/// The functions of `pull_request` without their marks, and its sides.
pub(super) fn read(
    root: &Path,
    cache: &Path,
    store: Option<&Path>,
    kept: &Kept,
    pull_request: &atlas_api::PullRequestHead,
    turn: &super::git::Turn<'_>,
) -> Result<(Vec<ReviewFunction>, super::git::Sides), String> {
    std::fs::create_dir_all(cache).map_err(|e| e.to_string())?;
    let cache = cache.canonicalize().map_err(|e| e.to_string())?;
    let base = &pull_request.base;
    let sides = super::git::fetch(
        root,
        &pull_request.pr,
        &cache,
        &mut |_| match base.as_str() {
            "" => Err("the list of pull requests does not say".into()),
            branch => Ok(branch.to_string()),
        },
        &mut |_| {},
        turn,
    )?;
    if sides.head != pull_request.head {
        return Err(format!(
            "pull request {} changed while listing it: refresh the list",
            pull_request.pr
        ));
    }
    // The cache's repository is let go of: nothing gives way from here on.
    let (pr, stop) = (&pull_request.pr, turn.stop);
    stop()?;
    #[cfg(test)]
    super::live_tests::reading(root, stop)?;
    let functions = functions(root, &cache, store, kept, pr, &sides, stop)?;
    Ok((functions, sides))
}

pub(crate) fn merge(
    root: &Path,
    cache: &Path,
    store: Option<&Path>,
    review: &atlas_api::Review,
    request: &atlas_api::MergeReview,
    service: &Service,
    kept: &Kept,
) -> Result<String, String> {
    if review.mine.is_some()
        || review.merged
        || review.pr != request.pr
        || review.head != request.head
    {
        return Err("open and review this pull request's current head before merging it".into());
    }
    match &review.verdict {
        atlas_api::Verdict::Nothing { why } => {
            return Err(format!("there is nothing to merge: {why}"));
        }
        atlas_api::Verdict::Checking | atlas_api::Verdict::Unfinished { .. } => {
            return Err(format!(
                "nothing is merged before every check has ended: {}",
                review.verdict.words()
            ));
        }
        _ => {}
    }
    let pulls = asked(service).list(root, &|| false)?;
    let pull = pulls
        .into_iter()
        .find(|p| p.pr == request.pr)
        .ok_or("the pull request is no longer open")?;
    // The window waits for it, with no Cancel: a line too slow ends it.
    let since = std::time::Instant::now();
    let late = || match since.elapsed() < MERGE_LIMIT {
        true => Ok(()),
        false => Err(
            "reading the pull request took too long, so nothing was merged: review it again, or \
             merge it at its host"
                .to_string(),
        ),
    };
    let turn = super::git::Turn::first(&late);
    let (pull, sides) = marked(root, cache, store, kept, pull, &turn)?;
    // The head alone does not say what was reviewed: it was compared with a base (atl-107.64). A
    // branch that only went on keeps the merge base, so the change is the one reviewed: whether it
    // still applies is the service's to say, as it is for every merge.
    if sides.against != review.against {
        return Err(format!(
            "pull request {} now merges into {}, and was reviewed against {}: review it again \
             before merging",
            request.pr, sides.against, review.against
        ));
    }
    if sides.base != review.base {
        return Err(format!(
            "the base of pull request {} moved from {} to {}: review it again before merging",
            request.pr,
            super::git::short(&review.base),
            super::git::short(&sides.base)
        ));
    }
    let blocked: Vec<_> = pull
        .functions
        .iter()
        .filter(|f| f.mark != atlas_api::ReviewMark::Ok)
        .map(|f| {
            let state = match f.mark {
                atlas_api::ReviewMark::Returned { .. } => "returned",
                _ => "unread",
            };
            format!(
                "{} {} ({}): {state}",
                f.id.function.library, f.name, f.id.platform
            )
        })
        .collect();
    if !blocked.is_empty() {
        return Err(format!("functions not ok: {}", blocked.join("; ")));
    }
    if !pull.all_ok() {
        return Err("the pull request has no changed functions to approve".into());
    }
    if pull.pull_request.head != request.head {
        return Err("the pull request's head moved: review it again before merging".into());
    }
    if !matches!(review.verdict, atlas_api::Verdict::Accept) {
        return Err("a review check fails: fix it and review again before merging".into());
    }
    let message = asked(service).merge(root, &request.pr, &request.head)?;
    Ok(if message.trim().is_empty() {
        format!("Merged pull request {}", request.pr)
    } else {
        message
    })
}
