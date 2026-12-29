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

/// Why a saved reason cannot apply to the function as it is now. Only a variable's reason follows
/// its variable to another key, and only it can be moved: every other one is an orphan or applies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadingOpenStatus {
    Orphan,
    /// The reasons and the open variables of its type and first use are not equally many, so which
    /// is whose is not known, and the C still has a variable of its name.
    Moved,
    Unverified,
}
impl ReadingOpenStatus {
    pub fn words(self) -> &'static str {
        match self {
            Self::Orphan => "orphan: the function no longer has what the key names",
            Self::Moved => {
                "moved: which variable it is of is not known any more; remove it and read again"
            }
            Self::Unverified => "unverified: re-read and save the reason again",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct StaleReadingOpen {
    pub status: ReadingOpenStatus,
    pub reason: String,
}

/// Storage keys are stable; a reason of a generated variable name goes by its saved fingerprint,
/// and the item is the variable it is of now.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ReadingItem {
    pub key: String,
    pub label: String,
    /// Choices still missing from the current C. Stale reasons independently need re-reading.
    /// A reason never removes a need.
    pub needs: Vec<ReadingNeed>,
    pub left_open: Option<String>,
    /// Retained for display only. Never grants submission, including for a settled item. A variable
    /// can have `left_open` beside it: the stale reason is another's, saved under its name.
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

/// Whether what `key` names can leave the function, so that a reason saved for it is an orphan: a
/// variable, a local, a global or a function its C refers to, a step of its form. A `taken:` key is
/// of a part of a choice that is an item only while it has no source, so a missing item does not
/// say that the part is gone.
pub fn can_leave(key: &str) -> bool {
    ["variable:", "local:", "global:", "function:", "step:"]
        .iter()
        .any(|kind| key.starts_with(kind))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reading {
    pub function: FunctionId,
    pub image: String,
    pub address: u64,
    pub items: Vec<ReadingItem>,
    /// The keys with a reason saved that no item says, of the kinds that [`can_leave`]: a step of
    /// the form is no item, and locals that share a name are one, under the first one's key.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unlisted_reasons: Vec<String>,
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
    /// Whether a reason is saved, listed or not, that other choices can make stale.
    pub fn may_go_stale(&self) -> bool {
        !self.unlisted_reasons.is_empty()
            || self
                .items
                .iter()
                .any(|i| can_leave(&i.key) && i.has_reason())
    }
    pub fn open(&self) -> usize {
        self.items.iter().filter(|i| !i.settled()).count()
    }
}
