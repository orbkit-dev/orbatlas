//! ATL-66.5 (decision-20, one project, both platforms): the platforms a project holds, the one its
//! session is on, what selects another, the queue narrowed by where a function is exported, and a
//! function's side on the other platform. Ids and facts only: a front end words them.

use serde::{Deserialize, Serialize};

use crate::{FactDiffers, Revision};

/// A platform the project holds, with the firmware its names are for there, fixed when the
/// platform joined the project (docs/ui/redesign.md 11.7).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct HeldPlatform {
    pub platform: String,
    pub firmware: Option<String>,
}

/// What the session looks at: the platform every query answers for until another is selected.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Selection {
    pub platform: String,
}

/// A selection made against the revision it was read at, as a command is; applied, it bumps the
/// revision, so every view asks again and answers for the platform selected.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Select {
    pub against: Revision,
    pub selection: Selection,
}

/// The queue narrowed by where a function's NID is exported (decision-20: PS4 only, PS5 only,
/// both): on the platform given and on no other the project holds, or on every one it holds.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "on", rename_all = "snake_case")]
pub enum OnPlatforms {
    Only { platform: String },
    Both,
}

/// How a function stands on another platform the project holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OtherIs {
    /// Measured there, and every fact both platforms measured agrees.
    Same,
    /// Measured there, and a fact both measured differs.
    Differs,
    /// Its NID is exported by the store's images of that platform, which nothing measured yet.
    NotMeasured,
    /// Its NID is exported there by no image the store holds, or by no library measured.
    Absent,
}

/// A function's side on another platform the project holds (decision-20: the step card shows it
/// where the NID is on both; taking an entry across is ATL-66.7's).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct OtherSide {
    pub platform: String,
    pub firmware: Option<String>,
    pub is: OtherIs,
    /// Each fact that differs, this platform's value as `here`; none unless `is` is `Differs`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub facts: Vec<FactDiffers>,
}
