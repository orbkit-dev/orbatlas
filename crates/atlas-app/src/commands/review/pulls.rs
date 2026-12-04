// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Open PRs use the same fetched trees and entry reader as an opened review.

use std::path::Path;

use atlas_api::PullRequestReview;

use crate::model_batch::PullRequests;

pub(crate) fn list(
    root: &Path,
    cache: &Path,
    service: &mut dyn PullRequests,
) -> Result<Vec<PullRequestReview>, String> {
    let pulls = service.list(root)?;
    std::fs::create_dir_all(cache).map_err(|e| e.to_string())?;
    let cache = cache.canonicalize().map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for pull_request in pulls {
        let sides = super::git::fetch(root, &pull_request.pr, &cache, &mut |_| {})?;
        if sides.head != pull_request.head {
            return Err(format!(
                "pull request {} changed while listing it: refresh the list",
                pull_request.pr
            ));
        }
        let changes = super::entries::changes(&sides.base_dir, &sides.head_dir, &sides.files);
        let functions = super::functions(root, &cache, &sides, &changes.changes)?;
        let functions = super::marks::get(
            &super::marks::path(&cache, root),
            &pull_request.pr,
            functions,
        )?;
        out.push(PullRequestReview {
            pull_request,
            functions,
        });
    }
    Ok(out)
}
