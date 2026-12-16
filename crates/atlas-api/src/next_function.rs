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
    /// One answerable recursion group. All three lists empty means “nothing left”.
    pub functions: Vec<NextFunctionItem>,
    /// Returned work whose image identity the app cannot read, write and open consistently.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub not_answerable: Vec<NextFunctionUnavailable>,
    /// Images whose functions could not be enumerated. Other images still contribute work.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unavailable_images: Vec<crate::UnavailableImage>,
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
