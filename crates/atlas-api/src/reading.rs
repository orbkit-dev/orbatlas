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

/// Stable within the exact image: keys use storage or addresses, never line positions.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ReadingItem {
    pub key: String,
    pub label: String,
    /// Empty only when settled. A reason never removes a need.
    pub needs: Vec<ReadingNeed>,
    pub left_open: Option<String>,
}
impl ReadingItem {
    pub fn settled(&self) -> bool {
        self.needs.is_empty()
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
        self.items
            .iter()
            .all(|i| i.settled() || i.left_open.as_ref().is_some_and(|r| !r.trim().is_empty()))
    }
    pub fn open(&self) -> usize {
        self.items.iter().filter(|i| !i.settled()).count()
    }
}
