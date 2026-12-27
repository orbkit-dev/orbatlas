//! ATL-66.5 (decision-20, one project, both platforms): the platforms a project holds, the one its
//! session is on, what selects another, the queue narrowed by where a function is exported, and a
//! function's side on the other platform. Ids and facts only: a front end words them.

use serde::{Deserialize, Serialize};

use crate::{Compared, FactDiffers, FunctionId, Revision};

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
/// where the NID is on both; ATL-66.7: the entry there, taken across in one step).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct OtherSide {
    pub platform: String,
    pub firmware: Option<String>,
    pub is: OtherIs,
    /// Each fact that differs, this platform's value as `here`; none unless `is` is `Differs`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub facts: Vec<FactDiffers>,
    /// ATL-66.7: the other platform's entry of the function, where it is measured there and its
    /// entry holds more than its name: what a take writes here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<EntryThere>,
    /// ATL-73 (decision-20, a take sent from this side): this platform's entry, offered to take
    /// there in one step ([`crate::Edit::TakeThere`]), where that platform measures every fact the
    /// same and holds no entry of its own of the function.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub send: Option<EntrySend>,
    /// ATL-100.7 (decision-31 point 7): its code there against its code here, read from both
    /// platforms' images when asked, never written; none where either image is not read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<crate::CodeThere>,
}

/// ATL-73: what a take of this platform's entry into the other platform's names writes there.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EntrySend {
    /// What of this entry would be taken there.
    pub holds: EntryHolds,
    /// Ready there too: every fact is the same, the entry is ready here and its reading there,
    /// checked, is complete.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ready: bool,
    /// How the other platform's entry stands to this one: nothing, or this one taken there before
    /// and changed here since.
    pub there: HereHolds,
    /// What the take there waits on ([`EntryThere::needs`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<Needed>,
    /// What the take would leave to read there, where it was checked.
    pub reading: TakeReading,
}

/// atl-107.68: what a take would leave to read on the platform it writes to. The check tries the
/// entry there and reads the function's C, so an offer makes it only once the entry it starts from
/// is marked ready; a take always makes it. The states are apart in the type, and an answer without
/// one is refused: neither "not checked yet" nor "its C could not be read" is ever read as
/// "nothing left to read".
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum TakeReading {
    /// Not checked yet: the entry is not marked ready.
    NotChecked,
    /// Checked: what would be left to read, empty where the check found nothing.
    Checked { open: Vec<crate::ReadingItem> },
    /// Tried, and the function's C could not be read there: `open` is what its names alone leave to
    /// read, and what the C would add is not known.
    Unread { open: Vec<crate::ReadingItem> },
}

impl TakeReading {
    /// What was found left to read; `None` where it was not checked, or not whole.
    pub fn open(&self) -> Option<&[crate::ReadingItem]> {
        match self {
            TakeReading::NotChecked | TakeReading::Unread { .. } => None,
            TakeReading::Checked { open } => Some(open),
        }
    }
}

/// ATL-66.7 (decision-20, an entry taken across platforms in one step): what the other
/// platform's entry of a function holds, which [`crate::Edit::Take`] writes as this platform's
/// entry, recorded as taken from there, its portable sources kept. Offered where the NID is measured on
/// both and the other platform's entry holds more than its name.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EntryThere {
    /// What of it would be taken.
    pub holds: EntryHolds,
    /// Judged ready there: a judgement of that platform's, never taken.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ready: bool,
    /// How this platform's entry stands to it.
    pub here: HereHolds,
    /// ATL-73 (decision-20): what the take waits on: each function its `see_also` names that this
    /// platform does not declare yet. The take is refused until each is taken first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<Needed>,
    /// What the take would leave to read here, where it was checked.
    pub reading: TakeReading,
}

/// ATL-73: a function a take depends on, which the platform taken to does not declare yet.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Needed {
    /// The `see_also` that names it: `sceKernelGetProcessTimeCounter(3)`.
    pub page: String,
    /// Its name.
    pub name: String,
    /// The function, where this library measures it on the session's platform: what opens it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub function: Option<crate::FunctionId>,
}

/// What an entry holds, part by part, as a take writes it: no part's text, only what there is.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EntryHolds {
    /// The return type.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub returns: bool,
    /// How many parameters it lists.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub params: usize,
    /// A chosen integer arity.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub arity: bool,
    /// The function's documentation, its manual page's text beyond the prototype: the doc, what
    /// it returns, its errors, SEE ALSO, a FreeBSD page matched and what is carried of it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub documentation: bool,
    /// The structures bound to its arguments or what it returns that this platform has no entry
    /// of yet, taken with it.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub structures: usize,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// This platform's entry of the function beside the other platform's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HereHolds {
    /// Nothing but, at most, its name: the take adds what the other holds.
    Nothing,
    /// Its own parts, which the take replaces.
    Own,
    /// What the other holds, as a take wrote it: there is nothing to take.
    Taken,
    /// ATL-70 (decision-20, a take is a copy): taken from the other platform (`from` names it),
    /// and the other's entry changed since: taken again, the take writes it as it is now.
    Changed,
}

/// ATL-66.8 (decision-20, PS4 and PS5 compared): one measured fact of a function on the
/// platform the session is on (`here`) and on the other (`there`), as measured/ writes it: its key
/// as the firmware comparison names it (`arity floor`, `classes[0]`, `returns`), or a layout's
/// reached through an argument (`arg0 access_extent`). It differs where both measured it and
/// measured it otherwise: a fact one side did not measure never differs.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FactOnBoth {
    pub fact: String,
    pub here: Option<String>,
    pub there: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub differs: bool,
}

/// One function of a library on either platform, compared.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PlatformFunction {
    pub function: FunctionId,
    /// As the function list names it: names/, else a list's name, else its NID; one exported on
    /// the other platform alone, by that platform's names/, else a list's name, else its NID.
    pub name: String,
    /// Named in names/ of the platform it is listed by.
    pub named: bool,
    /// `Same` and `Differs` on both, `Absent` on this platform only, `Only` on the other only.
    pub compared: Compared,
    /// Every fact either platform measured, in its key's order; on one platform only, its own.
    pub facts: Vec<FactOnBoth>,
}

/// ATL-66.8: a library's functions on the platform the session is on beside another the project
/// holds: those of this platform in the function list's order first, those of the other alone
/// after, by NID.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PlatformComparison {
    pub library: String,
    pub platform: String,
    pub firmware: Option<String>,
    pub other: String,
    pub other_firmware: Option<String>,
    pub functions: Vec<PlatformFunction>,
}
