//! ATL-55.11 (board `Firmware`): the library at another firmware beside the project's, for
//! reading only. The project's firmware is the one its names are for and is fixed when the
//! project is made (docs/ui/redesign.md 11.7); another one is compared with it and never named.
//! Ids and facts only: a front end words them.

use serde::{Deserialize, Serialize};

use crate::FunctionId;

/// How one function of the library compares between the project's firmware and another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Compared {
    /// Exported at both, and every fact both measured agrees.
    Same,
    /// Exported at both, and a fact both measured differs.
    Differs,
    /// Exported at the project's firmware, not at the other.
    Absent,
    /// Exported at the other firmware only.
    Only,
}

/// A measured fact both firmwares measured otherwise: its key as atlas-format's comparison names
/// it (`arity floor`, `classes[0]`, `returns`), and each side's value as measured/ writes it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FactDiffers {
    pub fact: String,
    pub here: Option<String>,
    pub there: Option<String>,
}

/// One function of either firmware, compared.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ComparedFunction {
    pub function: FunctionId,
    /// As the function list names it: names/, else ps4libdoc's, else its NID.
    pub name: String,
    /// Named in names/.
    pub named: bool,
    pub compared: Compared,
    /// Each fact that differs; none unless `compared` is `Differs`.
    pub facts: Vec<FactDiffers>,
}

/// A library at the project's firmware beside another: every function of either, the project's
/// in the function list's order first, those only at the other after.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FirmwareComparison {
    pub library: String,
    /// The project's firmware: the one its names are for.
    pub firmware: String,
    /// The firmware compared with it.
    pub other: String,
    pub functions: Vec<ComparedFunction>,
}

/// One line of a function's C at both firmwares, aligned: a line one side lacks is `None` there.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ComparedLine {
    pub here: Option<String>,
    pub there: Option<String>,
    pub differs: bool,
}

/// A function's C at the project's firmware beside its C at another, line by line; or, ATL-66.8,
/// on the session's platform beside another platform's, `firmware` and `other` naming the two
/// platforms.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CodeComparison {
    pub function: FunctionId,
    pub firmware: String,
    pub other: String,
    pub lines: Vec<ComparedLine>,
}
