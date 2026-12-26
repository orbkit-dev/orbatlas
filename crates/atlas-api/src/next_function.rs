// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

use crate::{FunctionId, ReviewFunctionId};
use serde::{Deserialize, Serialize};

/// Libraries retain the whole-library queue. Sets and explicit identities select ordered roots
/// and their transitive callees within the project's libraries, on the selected session.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NextFunctionSelection {
    Libraries(Vec<String>),
    Set(String),
    Functions(Vec<FunctionId>),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NextFunction {
    /// Counts for this selection, including the group in `functions`.
    pub counts: NextFunctionCounts,
    /// One answerable recursion group. All three lists empty means “nothing left”.
    pub functions: Vec<NextFunctionItem>,
    /// Returned work whose image identity the app cannot read, write and open consistently.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub not_answerable: Vec<NextFunctionUnavailable>,
    /// Images whose functions could not be enumerated. Other images still contribute work.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unavailable_images: Vec<crate::UnavailableImage>,
    /// Pull requests with returned functions that could not be read now. Their returns are in the
    /// queue as they were last known.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unread_pull_requests: Vec<UnreadPullRequest>,
}

/// A pull request that could not be read again, and why.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct UnreadPullRequest {
    pub pr: String,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NextFunctionCounts {
    /// Exact unreturned functions not satisfying `Reading::may_submit`, or null when
    /// candidates beyond the next group have not been read. Unavailable functions are excluded.
    pub pending: Option<usize>,
    /// Upper bound on pending functions: includes unread candidates beyond the next group.
    /// Returned functions are counted separately, even when their reading is incomplete.
    pub pending_candidates: usize,
    /// Functions with current owner returns, counted once regardless of PR/comment count.
    /// Includes returned `not_answerable` items.
    pub returned: usize,
    /// Enumerated identities in scope, including settled and unavailable functions.
    /// Images that could not be enumerated contribute no guessed functions. The run cursor
    /// excludes attempted graph identities; unavailable diagnostics remain included.
    pub total: usize,
}

impl Default for NextFunctionCounts {
    fn default() -> Self {
        Self {
            pending: Some(0),
            pending_candidates: 0,
            returned: 0,
            total: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NextFunctionItem {
    pub id: ReviewFunctionId,
    /// Every current return for this function, with the owner's words unchanged.
    pub returned: Vec<FunctionReturn>,
    #[serde(default)]
    pub callers: crate::CallerSummary,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FunctionReturn {
    pub pr: String,
    pub comment: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NextFunctionUnavailable {
    pub id: ReviewFunctionId,
    pub returned: Vec<FunctionReturn>,
    pub reason: String,
}
