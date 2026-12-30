//! ATL-2.5: the layouts view's types. An API structure (a measured argument or return layout,
//! named in names/, reaching the headers) and a range of module state (a module's global data,
//! named in annotations/, this image only), each settled by a list of steps.

use serde::{Deserialize, Serialize};

use crate::{Edit, FunctionId, Origin, Source, SourceLine, StepState};

/// A source as a chip shows it: a short label, its whole text on hover, and its kind, which the
/// chip's tone is drawn from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cited {
    /// `reading`, `measurement`, `freebsd`, `argument-flow`, …
    pub kind: String,
    pub label: String,
    pub text: String,
}

/// What a step of a structure, a range or a set is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    /// A structure's name: an API structure's in names/, a range's in annotations/.
    Structure,
    /// A structure's measured size.
    Size,
    /// A field: its name and type.
    Field,
    /// A run of bytes no access divides yet.
    Filler,
    /// The layouts one object reaches with it (ps4-abi decision-22).
    Same,
    /// A range of module state as measured (ps4-abi ABI-152).
    Range,
    /// A range a function hands out: bind it to the names/ structure (ps4-abi ABI-136.9).
    Bind,
    /// A set's name, kind, values and gaps (ATL-2.6).
    SetName,
    SetKind,
    Values,
    Gaps,
    Ready,
    Done,
}

/// Why a step is where it is: a line of the layout's findings, a measured access of the range,
/// or the candidate ranges it was proposed from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Evidence {
    Finding { text: String },
    Access { index: usize },
    Candidates,
}

/// What would settle a step, and whether a person or a measurement gives it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Open {
    /// What is open, and what would settle it, in the backend's words: the precise wording.
    pub what: String,
    pub methods: String,
    pub person: bool,
    /// What is open, as a fact (ATL-55.12).
    #[serde(default = "other_element")]
    pub element: crate::Element,
    /// What could settle it (ATL-55.12).
    #[serde(default)]
    pub ways: Vec<crate::Way>,
}

fn other_element() -> crate::Element {
    crate::Element::Other {
        what: String::new(),
    }
}

/// One step of a structure, a range or a set.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepItem {
    pub kind: StepKind,
    pub label: String,
    pub text: String,
    pub state: StepState,
    pub why: String,
    /// The sources of what it holds, as chips.
    pub cited: Vec<Cited>,
    pub evidence: Vec<Evidence>,
    pub open: Vec<Open>,
    /// Whether a person fills it in; a step without a form is settled by a measurement.
    pub form: bool,
    /// A field's or a filler's bytes, from the structure's start.
    pub offset: Option<u64>,
    pub size: Option<u64>,
    /// What the tool proposes for it, taken in one click from the step card (ATL-55.9): an API
    /// structure's name, a field's name and type, a filler split where an access begins, ready.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proposal: Option<StepProposal>,
}

/// What a step of a structure proposes (ATL-55.9): the value as the card shows it, the edits that
/// take it (one or a few, in order, each its own command), who says so, and the source it is
/// written with; what else fits, where something does.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepProposal {
    pub value: String,
    pub edits: Vec<Edit>,
    pub origin: Origin,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    /// Where it comes from, in the backend's words.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub what: String,
    /// Other values that fit as well, in the backend's words (`uint32_t`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<String>,
}

/// The steps that settle one subject, in order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepList {
    pub name: String,
    /// untouched, in_progress, ready, …
    pub group: String,
    pub done: usize,
    pub total: usize,
    /// The step to do next.
    pub current: Option<usize>,
    pub steps: Vec<StepItem>,
    /// The sources an edit of this subject may cite, the one offered first first.
    pub sources: Vec<SourceLine>,
}

/// A measured argument or return layout of a library, by its key (`<library>:<nid>:arg<n>`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LayoutRow {
    pub key: String,
    pub name: Option<String>,
    pub group: String,
    /// How much of it is settled, 0 to 100, where known.
    pub percent: Option<f32>,
    /// A name file contradicts the measurement.
    pub contradiction: bool,
    /// What is left of it (ATL-55.9), as its progress counts it open, in order: its name, its
    /// size (waiting on a console run where `console`), each field by its offset, ready; read from
    /// the library's progress once per revision, never from its steps (which read its findings).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left: Vec<crate::Left>,
}

/// A library's API structures, in list order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layouts {
    pub library: String,
    /// The progress line: ready, exhausted, mean.
    pub progress: String,
    pub rows: Vec<LayoutRow>,
}

/// A byte of the grid: its mark (`W` written, `0` zero, `R` read, `·` reached by nothing) and
/// whether a field begins there.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GridCell {
    pub symbol: String,
    pub boundary: bool,
}

/// Sixteen bytes of the grid from `base`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GridRow {
    pub base: u64,
    pub cells: Vec<GridCell>,
}

/// A field of an API structure: its name, its type and the sources of each.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutField {
    pub index: usize,
    pub offset: u64,
    pub name: String,
    pub ty: String,
    /// A run of bytes no access divides: `uint8_t[N]` until a person splits it.
    pub filler: bool,
    pub cited: Vec<Cited>,
    /// What check refuses of it.
    pub faults: Vec<String>,
}

/// An API structure: its definition as the header would carry it, its bytes and its fields.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Layout {
    pub key: String,
    pub name: Option<String>,
    /// The definition, as lines of C.
    pub block: Vec<String>,
    pub grid: Vec<GridRow>,
    pub fields: Vec<LayoutField>,
    /// The structure bound to it is declared opaque: no fields (ATL-6).
    #[serde(default)]
    pub opaque: bool,
    /// The named structures that may be the argument's type, with their evidence, where none is
    /// bound yet (ATL-6).
    #[serde(default)]
    pub candidates: Vec<StructureCandidate>,
    /// The structure bound to it is judged ready, a person's judgement in names/ (ATL-8).
    #[serde(default)]
    pub ready: bool,
    /// The structure bound to it is marked unsure (ATL-8).
    #[serde(default)]
    pub unsure: bool,
    /// What FreeBSD's headers propose for it, where every measured access and the extent agree
    /// with the structure its prototype names (ps4-abi decision-20, ATL-8).
    #[serde(default)]
    pub freebsd: Option<FreebsdLayout>,
    /// Every measured access to it, by offset (ATL-55.9): what its byte map and field table say,
    /// and its fields' evidence.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub accesses: Vec<LayoutAccess>,
    /// Where its fields' values go: passed to a function, printed by a log string (ATL-55.9).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub uses: Vec<FieldUse>,
    /// The function whose argument (or return) it is (ATL-55.9).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<LayoutOf>,
    /// The image its accesses are read from: `libSceTiny.sprx`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub image: String,
}

/// A measured access to an API structure (ATL-55.9): its bytes, what it does (`read`, `write`,
/// `zero`, `clear`) and the instruction, where the measurement gives one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutAccess {
    pub offset: u64,
    pub width: u64,
    pub access: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<u64>,
    /// Where only the code was read making it: where, and through which calls (atl-107.87).
    /// `None` for one a run saw.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read: Option<String>,
}

/// Where a field's value goes (ATL-55.9): its bytes, the instruction, and what it reaches.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldUse {
    pub offset: u64,
    pub width: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<u64>,
    pub goes: FieldGoes,
}

/// What a field's value reaches.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "goes", rename_all = "snake_case")]
pub enum FieldGoes {
    /// An argument of a function (counted from 0), by the name the function goes by.
    Passed { function: String, argument: usize },
    /// A log string of the image prints it, under the word before its format.
    Printed { word: String, text: String },
}

/// The function an API structure is the argument of, by its id and the name it goes by, and the
/// argument (counted from 0); `None` for a return.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutOf {
    pub function: FunctionId,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub argument: Option<usize>,
}

/// What an edit tried is seen in (ATL-55.9): an API structure's definition, by its layout key, or
/// a function's C.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "of", rename_all = "snake_case")]
pub enum TrialOf {
    Layout { key: String },
    Code { function: FunctionId },
}

/// Edits tried in order and put back (ATL-55.9: the step card's after-preview of a structure, a
/// range or a family): what `of` would read after them.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EditTrial {
    pub of: TrialOf,
    pub edits: Vec<Edit>,
}

/// What an edit trial reads: the lines before and after, every one kept.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tried {
    pub lines: Vec<crate::DiffLine>,
}

/// A FreeBSD structure proposed for a layout: its tag, where it is declared, and its members as
/// taking it would write them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FreebsdLayout {
    /// `struct timespec`.
    pub structure: String,
    /// The header's line and the tree: `sys/sys/_timespec.h:46 at FreeBSD 11`.
    pub at: String,
    pub fields: Vec<FreebsdField>,
}

/// A member of a FreeBSD structure, laid out for amd64 by the pinned clang.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FreebsdField {
    pub offset: u64,
    pub name: String,
    pub ty: String,
}

/// A structure already named that may be the type of the argument a layout is of: its evidence,
/// and what binding it would contradict (empty where nothing).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StructureCandidate {
    /// 1-based, as listed and bound.
    pub rank: u32,
    pub structure: String,
    pub evidence: Vec<String>,
    pub contradictions: Vec<String>,
}

/// A name proposed for a structure or a field, with the source taking it would write.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NameProposal {
    pub rank: u32,
    pub name: String,
    /// Where it comes from, in words.
    pub what: String,
    pub source: Source,
}

/// A type proposed for a field from the accesses under it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypeProposal {
    pub rank: u32,
    pub ty: String,
    pub why: String,
}

/// What is proposed for a structure's name (`field: None`) or a field's name and type.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Proposals {
    pub names: Vec<NameProposal>,
    pub types: Vec<TypeProposal>,
}

/// A measured candidate range of a module's global data (ps4-abi ABI-152): `[start, end)`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Range {
    pub start: u64,
    pub end: u64,
    pub addresses: u32,
    pub functions: u32,
    /// The structure a person laid over it, where there is one.
    pub structure: Option<String>,
    /// A function returns a pointer into it: it reaches a caller, so it is API too.
    pub api: bool,
}

/// A candidate range of module state whole (ATL-55.9): its accesses, the functions that make them
/// (in the order of their first access), the function that hands a pointer into it out where one
/// does, by its name, and the structure a person laid over it, where one is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RangeDetail {
    pub start: u64,
    pub end: u64,
    pub accesses: Vec<crate::Access>,
    pub users: Vec<FunctionId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hands_out: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub structure: Option<String>,
    /// The image its accesses are read from: `libSceTiny.sprx`.
    pub image: String,
    /// What the function that hands it out returns, as measured (decision-18): where moving it
    /// to Structures stands. `None` where nothing hands it out, or the measurement has no layout
    /// of what is returned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub returned: Option<Returned>,
}

/// The layout measured of what a function returns into module state (decision-18), as a range's
/// move to Structures needs it: its key, the address the returned pointer holds, the structure of
/// the image laid there (what moves), and the API structure names/ binds to the layout already
/// (what it moved as).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Returned {
    /// `<library>:<nid>:ret`.
    pub layout: String,
    /// The function, by its identity.
    pub function: FunctionId,
    pub address: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub structure: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moved: Option<String>,
    /// The function has no name in names/ and none its NID is known to hash from: its return type,
    /// written on its entry, waits for one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unnamed: bool,
}
