// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Open PRs use the same fetched trees and entry reader as an opened review.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use atlas_api::{PullRequestReview, ReviewFunction};

use super::{asked, Service};

/// The functions last read of each pull request, by its name, without their marks. The list is
/// asked again after every mark and edit, and the history of the same two commits, read with the
/// same modules of the store, is the same (atl-107.64).
pub(crate) type Kept = RefCell<BTreeMap<String, Read>>;

/// What a pull request's functions were read from, and the functions.
pub(crate) struct Read {
    pub of: From,
    pub functions: Vec<ReviewFunction>,
}

/// The base, the head, and the store as it was.
#[derive(PartialEq, Eq)]
pub(crate) struct From {
    pub base: String,
    pub head: String,
    store: Option<String>,
}

/// The files of the store at `top`, each with its size and when it was written, as one digest: a
/// module added or replaced, by this session or by another program, can give a function of
/// another image its address.
fn stamp(top: &Path) -> String {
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

/// The functions of pull request `pr`, whose sides are `sides`, without their marks: as `kept`
/// has them, or read.
pub(crate) fn functions(
    root: &Path,
    cache: &Path,
    store: Option<&Path>,
    kept: &Kept,
    pr: &str,
    sides: &super::git::Sides,
) -> Result<Vec<ReviewFunction>, String> {
    let of = From {
        base: sides.base.clone(),
        head: sides.head.clone(),
        store: store.map(stamp),
    };
    if let Some(read) = kept.borrow().get(pr).filter(|read| read.of == of) {
        return Ok(read.functions.clone());
    }
    let changes = super::entries::changes(&sides.base_dir, &sides.head_dir, &sides.files, store);
    let functions = super::functions(root, cache, sides, &changes, store)?;
    let read = Read {
        of,
        functions: functions.clone(),
    };
    kept.borrow_mut().insert(pr.to_string(), read);
    Ok(functions)
}

pub(crate) fn list(
    root: &Path,
    cache: &Path,
    store: Option<&Path>,
    service: &Service,
    kept: &Kept,
) -> Result<Vec<PullRequestReview>, String> {
    let pulls = asked(service).list(root)?;
    kept.borrow_mut()
        .retain(|pr, _| pulls.iter().any(|p| &p.pr == pr));
    pulls
        .into_iter()
        .map(|pull| read(root, cache, store, kept, pull).map(|(read, _)| read))
        .collect()
}

fn read(
    root: &Path,
    cache: &Path,
    store: Option<&Path>,
    kept: &Kept,
    pull_request: atlas_api::PullRequestHead,
) -> Result<(PullRequestReview, super::git::Sides), String> {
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
    )?;
    if sides.head != pull_request.head {
        return Err(format!(
            "pull request {} changed while listing it: refresh the list",
            pull_request.pr
        ));
    }
    let functions = functions(root, &cache, store, kept, &pull_request.pr, &sides)?;
    let functions = super::marks::get(
        &super::marks::path(&cache, root),
        &pull_request.pr,
        functions,
    )?;
    let read = PullRequestReview {
        pull_request,
        functions,
    };
    Ok((read, sides))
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
    if let atlas_api::Verdict::Nothing { why } = &review.verdict {
        return Err(format!("there is nothing to merge: {why}"));
    }
    let pulls = asked(service).list(root)?;
    let pull = pulls
        .into_iter()
        .find(|p| p.pr == request.pr)
        .ok_or("the pull request is no longer open")?;
    let (pull, sides) = read(root, cache, store, kept, pull)?;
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
