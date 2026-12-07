// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Open PRs use the same fetched trees and entry reader as an opened review.

use std::path::Path;

use atlas_api::PullRequestReview;

use crate::model_batch::PullRequests;

pub(crate) fn list(
    root: &Path,
    cache: &Path,
    store: Option<&Path>,
    service: &mut dyn PullRequests,
) -> Result<Vec<PullRequestReview>, String> {
    let pulls = service.list(root)?;
    pulls
        .into_iter()
        .map(|pull| read(root, cache, store, pull))
        .collect()
}

fn read(
    root: &Path,
    cache: &Path,
    store: Option<&Path>,
    pull_request: atlas_api::PullRequestHead,
) -> Result<PullRequestReview, String> {
    std::fs::create_dir_all(cache).map_err(|e| e.to_string())?;
    let cache = cache.canonicalize().map_err(|e| e.to_string())?;
    let sides = super::git::fetch(root, &pull_request.pr, &cache, &mut |_| {})?;
    if sides.head != pull_request.head {
        return Err(format!(
            "pull request {} changed while listing it: refresh the list",
            pull_request.pr
        ));
    }
    let changes = super::entries::changes(&sides.base_dir, &sides.head_dir, &sides.files, store);
    let functions = super::functions(root, &cache, &sides, &changes, store)?;
    let functions = super::marks::get(
        &super::marks::path(&cache, root),
        &pull_request.pr,
        functions,
    )?;
    Ok(PullRequestReview {
        pull_request,
        functions,
    })
}

pub(crate) fn merge(
    root: &Path,
    cache: &Path,
    store: Option<&Path>,
    review: &atlas_api::Review,
    request: &atlas_api::MergeReview,
    service: &mut dyn PullRequests,
) -> Result<String, String> {
    if review.mine.is_some()
        || review.merged
        || review.pr != request.pr
        || review.head != request.head
    {
        return Err("open and review this pull request's current head before merging it".into());
    }
    let pulls = service.list(root)?;
    let pull = pulls
        .into_iter()
        .find(|p| p.pr == request.pr)
        .ok_or("the pull request is no longer open")?;
    let pull = read(root, cache, store, pull)?;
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
    let message = service.merge(root, &request.pr, &request.head)?;
    Ok(if message.trim().is_empty() {
        format!("Merged pull request {}", request.pr)
    } else {
        message
    })
}
