//! Reading completeness, independent of export progress and of who made a choice.
use crate::FunctionId;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadingNeed {
    Name,
    Prototype,
    Description,
    Type,
    ImageReading,
}

impl ReadingNeed {
    pub fn words(self) -> &'static str {
        match self {
            Self::Name => "a chosen name",
            Self::Prototype => "a prototype",
            Self::Description => "a description",
            Self::Type => "a type",
            Self::ImageReading => "a reading in this platform's image",
        }
    }
}

/// Why a saved variable reason cannot apply to the current C.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadingOpenStatus {
    Orphan,
    Moved,
    Unverified,
}
impl ReadingOpenStatus {
    pub fn words(self) -> &'static str {
        match self {
            Self::Orphan => "orphan: key absent from the current C",
            Self::Moved => "moved: key means a different variable",
            Self::Unverified => "unverified: re-read and save the reason again",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct StaleReadingOpen {
    pub status: ReadingOpenStatus,
    pub reason: String,
}

/// Storage keys are stable; generated variable names require a saved fingerprint.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ReadingItem {
    pub key: String,
    pub label: String,
    /// Choices still missing from the current C. Stale reasons independently need re-reading.
    /// A reason never removes a need.
    pub needs: Vec<ReadingNeed>,
    pub left_open: Option<String>,
    /// Retained for display only. Never grants submission, including for a settled item.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stale: Option<StaleReadingOpen>,
}
impl ReadingItem {
    pub fn settled(&self) -> bool {
        self.needs.is_empty() && self.stale.is_none()
    }
    /// A saved reason, whether it applies or is stale.
    pub fn has_reason(&self) -> bool {
        self.left_open.is_some() || self.stale.is_some()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reading {
    pub function: FunctionId,
    pub image: String,
    pub address: u64,
    pub items: Vec<ReadingItem>,
}
impl Reading {
    pub fn complete(&self) -> bool {
        self.items.iter().all(ReadingItem::settled)
    }
    /// The common submit gate: every remaining need has an explicit, nonblank reason.
    pub fn may_submit(&self) -> bool {
        self.items.iter().all(|i| {
            i.stale.is_none()
                && (i.settled() || i.left_open.as_ref().is_some_and(|r| !r.trim().is_empty()))
        })
    }
    /// Items with a saved reason, applied or stale: what a review reads this function's C for.
    pub fn has_reasons(&self) -> bool {
        self.items.iter().any(ReadingItem::has_reason)
    }
    pub fn open(&self) -> usize {
        self.items.iter().filter(|i| !i.settled()).count()
    }
}
