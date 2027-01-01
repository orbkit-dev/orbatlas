//! One model submission, below every front end. Acceptance edits the session; it does not save,
//! commit, or judge anything ready.
use crate::{Applied, Edit, FunctionId, Refusal, Revision, Source};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubmitFunction {
    pub against: Revision,
    pub function: FunctionId,
    pub model: String,
    /// Must be an Edit::Batch, including when there is only one choice.
    pub batch: Edit,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "item", rename_all = "snake_case")]
pub enum SubmitItem {
    Step {
        kind: String,
        position: Option<usize>,
    },
    Reading {
        key: String,
    },
    Choice {
        key: String,
    },
    /// Indices through nested batches, counted from zero.
    Edit {
        path: Vec<usize>,
        field: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubmitIssue {
    pub item: SubmitItem,
    /// The same vocabulary as the GUI's step and reading rows.
    pub label: String,
    pub why: String,
    pub source: Option<Source>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "refusal", rename_all = "snake_case")]
pub enum SubmitRefusal {
    Request { why: Refusal },
    Items { items: Vec<SubmitIssue> },
}

impl From<Refusal> for SubmitRefusal {
    fn from(why: Refusal) -> Self {
        Self::Request { why }
    }
}

pub type SubmitResult = Result<Applied, SubmitRefusal>;

/// The gate and model-facing views of the pending batch. Nothing is adopted or saved.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubmitPreview {
    /// None means the same batch would pass the ordinary submission gate.
    pub refusal: Option<SubmitRefusal>,
    /// Rendered by the same function as MCP function_c, while the trial is active.
    pub c: String,
    pub steps: Option<crate::Steps>,
    pub reading: crate::Reading,
    /// What the submitter and who accepts the choices have to know and is no refusal: what a
    /// console's run leaves out of the field a number is of (atl-107.119).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

pub type SubmitPreviewResult = Result<SubmitPreview, SubmitRefusal>;
