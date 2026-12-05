// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

use crate::ReviewFunctionId;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NextFunction {
    /// One recursion group. Empty is the ordinary “nothing left” answer.
    pub functions: Vec<NextFunctionItem>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NextFunctionItem {
    pub id: ReviewFunctionId,
    /// Every current return for this function, with the owner's words unchanged.
    pub returned: Vec<FunctionReturn>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FunctionReturn {
    pub pr: String,
    pub comment: String,
}
