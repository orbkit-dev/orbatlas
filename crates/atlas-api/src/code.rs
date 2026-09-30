//! ATL-2.4, the code view: the listing beside the C, where a call leads, the C after a pending
//! name and type tried, the values of a merged variable, and what a global proposes.

use serde::{Deserialize, Serialize};

use crate::{CodeLine, FunctionId, LocalId, SourceLine, Storage};

/// The two readings of a function the code view shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum View {
    #[default]
    C,
    Listing,
}

/// A line of the listing: its address, where it has one, and its spans as tokens. A line that
/// leads somewhere (a call, a branch) has it as its one call, and its name token is about it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListingLine {
    pub address: Option<u64>,
    pub line: CodeLine,
}

/// The listing from the person's own image.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listing {
    pub function: FunctionId,
    pub lines: Vec<ListingLine>,
    /// Why its code is read-only, for a library nothing measures.
    pub banner: Option<String>,
}

/// Where a call or a branch leads: never gone to by the application; the front end goes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Followed {
    /// A function: an export, an import of another library, an unexported start.
    Place {
        function: FunctionId,
        message: String,
    },
    /// A branch's target in the same listing.
    Line { line: usize },
}

/// One value of a variable the decompiler merged from several: the register and usepoint a
/// name for it alone is keyed by, the instructions writing it, the first line printing it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergedValue {
    pub variable: String,
    pub storage: Option<Storage>,
    pub writes: Vec<String>,
    pub line: usize,
}

/// The C of a function with a local's pending name and type tried and put back.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TrialAsk {
    pub local: LocalId,
    pub name: String,
    /// As the C declares it: `uint8_t [16]` for an array.
    pub ty: String,
}

/// A measured access to a range of the image's data.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Access {
    pub address: u64,
    pub offset: u64,
    pub width: Option<u64>,
    /// `read`, `write`, `address`.
    pub access: String,
    /// The function making it, by its name.
    pub function: String,
    pub at: u64,
}

/// What selecting a global proposes, nothing changed: the range a structure over it covers and
/// where it comes from, and the field the widest access there gives.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlobalProposal {
    pub address: u64,
    pub start: u64,
    pub size: u64,
    /// The person's structure, a measured candidate range, or the address alone, in words.
    pub from: String,
    pub structure: Option<String>,
    pub offset: u64,
    pub width: Option<u64>,
    pub field: Option<String>,
    pub field_type: Option<String>,
    /// How many accesses to the range were measured, and the first of them.
    pub access_count: usize,
    pub accesses: Vec<Access>,
    /// The source a structure over it is written with, as one line.
    pub source: Option<SourceLine>,
}
