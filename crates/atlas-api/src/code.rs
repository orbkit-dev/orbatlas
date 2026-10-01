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
    /// The measured candidate range that holds the address, `[start, end)`, inferred from the
    /// accesses around it (ATL-16); `None` where none does.
    #[serde(default)]
    pub candidate: Option<(u64, u64)>,
    /// The single variable a person laid at the address, in annotations/ (ATL-16).
    #[serde(default)]
    pub variable: Option<Variable>,
    /// The data object exported or imported there (ATL-16), named in names/ by its NID.
    #[serde(default)]
    pub object: Option<DataObject>,
}

/// A single variable at an address of the image's data: its name, and its type where given.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Variable {
    pub name: String,
    pub ty: Option<String>,
}

/// A data object an image exports, or imports from another library (ATL-16): a person names it in
/// names/ by its NID ([`crate::Edit::Object`]), and that name wins over ps4libdoc's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataObject {
    pub nid: String,
    /// An import of another library's, not an export of the image shown, and that library where
    /// the image names it: [`crate::Edit::Object`]'s `library`.
    pub imported: bool,
    pub imported_from: Option<String>,
    /// In bytes, where the export's table says.
    pub size: Option<u64>,
    /// As the C prints it, and its type where a person gave one.
    pub name: String,
    pub ty: Option<String>,
    /// Whether the name is a person's, in names/, and where it comes from, in words.
    pub person: bool,
    pub from: String,
    /// The address a reading of it cites.
    pub reading_at: u64,
}
