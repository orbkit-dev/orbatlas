//! ATL-2.6: the constants view's types (ps4-abi decision-41 of ps4-abi). A set names the values of a type,
//! a parameter, a field or a return; its values come from a FreeBSD header by prefix or are a
//! person's, each with its source; a value callers pass that no name covers is a gap.

use serde::{Deserialize, Serialize};

use crate::{FunctionId, Source, StepList};

/// One value at a time, or values OR'd together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SetKind {
    Enum,
    Flags,
}

/// A family of `#define`s: the pinned tree, a header of it and the names' prefix.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Family {
    /// A `[freebsd.<tree>]` of the pins: `11`, `9`.
    pub tree: String,
    /// Relative to the tree: `sys/sys/time.h`.
    pub header: String,
    pub prefix: String,
}

/// What a set names.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "target", rename_all = "snake_case")]
pub enum BindTarget {
    /// Every parameter and field of a type, everywhere.
    Type { ty: String },
    /// One parameter of a function.
    Param { function: FunctionId, param: usize },
    /// One field of a structure, by its offset.
    Field { structure: String, offset: u64 },
    /// What a function returns.
    Returns { function: FunctionId },
    /// A parameter of a libc function, by its name.
    LibcParam { function: String, param: String },
}

/// A row of the constants list: a set, or an argument callers pass constants to with no set.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConstantRow {
    pub name: String,
    /// What it is bound to, or what callers pass.
    pub sub: String,
    /// `FreeBSD`, `FreeBSD + yours`, `yours`, `no set`.
    pub badge: String,
    pub values: u32,
    /// A proposed row's argument.
    pub argument: Option<(FunctionId, usize)>,
}

/// A group of the list: `type`, `param`, `unbound` or `proposed`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConstantGroup {
    pub id: String,
    pub label: String,
    pub rows: Vec<ConstantRow>,
}

/// The library's constant sets, by what they are bound to, and every argument callers pass
/// constants to or a set is bound to, one row each (ATL-15).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConstantList {
    pub library: String,
    pub groups: Vec<ConstantGroup>,
    #[serde(default)]
    pub arguments: Vec<ArgumentRow>,
}

/// One argument of the list: the function, the argument, its parameter, and the set bound to it or
/// the best proposal for it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArgumentRow {
    pub argument: (FunctionId, usize),
    /// The function's name.
    pub function: String,
    /// The parameter's name and type, where names/ or the libc page gives them.
    pub param: Option<String>,
    pub ty: Option<String>,
    /// How many distinct values callers pass it.
    pub passed: u32,
    /// The set bound to it, and `type` or `own`.
    pub set: Option<String>,
    pub via: Option<String>,
    /// What is proposed where no set is: an existing set's name, or a FreeBSD family (`CLOCK_*`).
    pub proposal: Option<String>,
    /// What callers pass it, as the C writes each value (ATL-55.9: what the queue's row says is
    /// left of it).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<String>,
    /// What they pass that the set bound to it does not name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gaps: Vec<String>,
}

/// A value callers pass an argument: how many sites, and the name the bound set gives it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PassedValue {
    pub value: i64,
    pub words: String,
    pub sites: u32,
    pub name: Option<String>,
    /// `(base, in words)` for each base that reads it as another number than the one proposed, no
    /// set bound: a 32-bit `0x80002200` is `-0x7fffde00` for `int32_t`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub by_base: Vec<(String, String)>,
}

impl PassedValue {
    /// The number a set of `base` names it by, as a row takes it.
    pub fn words_for(&self, base: &str) -> &str {
        let other = self.by_base.iter().find(|(b, _)| b == base.trim());
        other.map_or(&self.words, |(_, words)| words)
    }
}

/// A FreeBSD family proposed for an argument: what proposed it, what it covers of the values
/// callers pass, and the source a binding made from it cites (its first `#define`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FamilyProposal {
    pub family: Family,
    /// `the parameter's type clockid_t`, `the parameter's name clock_id`.
    pub why: String,
    pub defines: u32,
    pub covers: Vec<String>,
    pub misses: Vec<String>,
    pub source: Option<Source>,
    /// Why nothing was read, where nothing was.
    pub none: Option<String>,
}

/// A set that exists, proposed for an argument: how many of the values passed it names.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetProposal {
    pub set: String,
    pub covers: u32,
    /// The source a binding of it is offered first.
    pub source: Option<Source>,
}

/// What a dialog that makes a set for an argument is filled with: an existing set that names
/// every value passed, else the best FreeBSD family; the name from the parameter's type; the
/// binding to the type where the parameter has one, else to the parameter.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MakeProposal {
    pub existing: Option<String>,
    pub name: String,
    pub kind: SetKind,
    /// The base proposed for a new set (decision-24): the width the argument is measured at, else
    /// its declared type's; `None` where neither gives one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    pub from: Option<Family>,
    pub source: Option<Source>,
    pub target: Option<BindTarget>,
    /// What it may be bound to, `(target, in words)`, the proposed first.
    pub targets: Vec<(BindTarget, String)>,
}

/// One argument, whole: what callers pass, the set bound and its gaps, the sets and the FreeBSD
/// families proposed, and what a new set is filled with.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArgumentDetails {
    pub row: ArgumentRow,
    pub passed: Vec<PassedValue>,
    pub gaps: Vec<String>,
    pub sets: Vec<SetProposal>,
    pub families: Vec<FamilyProposal>,
    pub make: MakeProposal,
}

/// A value a new set names, the person's.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct NamedValue {
    pub value: i64,
    pub name: String,
}

/// A value of a set: its name, where it comes from and who passes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConstantValue {
    pub value: i64,
    /// The value as the C writes it.
    pub words: String,
    pub name: String,
    /// `freebsd`, `yours` or `model`.
    pub origin: String,
    /// The chip: the header's line, or the person's or model's source.
    pub from: String,
    /// How many call sites pass it, and to which functions.
    pub sites: u32,
    pub passed_to: Vec<String>,
    /// The person's note on it (ATL-85), where there is one: no source, said as theirs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// The sources a value of the person's records, as its edit takes them back (the family
    /// panel fills a value edited in place with them); none for a FreeBSD header's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<Source>,
    /// The constant that its name is taken from ([`Source::SonyConstant`]), where it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_source: Option<Source>,
}

/// What of the system's constants is searched for: words that the type or the field has, in any
/// case, the number, or both.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ConstantSearch {
    pub words: String,
    pub value: Option<i64>,
}

/// A constant of the system's files, with the source that a name is taken by.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SonyConstant {
    pub source: Source,
    /// Whether the field has a name of Sony's for C, which is then the name to take, letter for
    /// letter. Another field's name is none, and the spelling is the person's or the model's.
    pub c_name: bool,
}

/// What a [`ConstantSearch`] found: the first of them, how many there are, and the words that it was
/// not searched by, since they find too much. Those order the constants alone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SonyConstants {
    pub constants: Vec<SonyConstant>,
    pub total: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<String>,
}

/// A value callers pass that the set does not name: it stays a number in the C.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gap {
    pub value: i64,
    pub words: String,
    pub sites: u32,
    pub passed_to: Vec<String>,
}

/// A binding as names/ holds it, with its sources.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Binding {
    pub target: BindTarget,
    pub label: String,
    pub sources: Vec<Source>,
}

/// Where a set applies: `via` its type or its own binding, or a place typed as it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsedBy {
    pub label: String,
    /// `type` or `own`; `typed` for a place names/ spells the set's name at (decision-24: a set
    /// is a type): what a function returns, a parameter's type, a field's.
    pub via: String,
    pub argument: Option<(FunctionId, usize)>,
}

/// A set, whole.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConstantSet {
    pub library: String,
    pub name: String,
    pub kind: SetKind,
    pub from: Option<Family>,
    /// Why its family was not read, where it was not.
    pub unread: Option<String>,
    /// Where its values come from, in words.
    pub source: String,
    pub bindings: Vec<Binding>,
    pub values: Vec<ConstantValue>,
    pub gaps: Vec<Gap>,
    pub used_by: Vec<UsedBy>,
    /// Each call as the C reads it with the set.
    pub preview: Vec<String>,
    pub steps: StepList,
    /// Its lines of the library's own header, by the generator's own code (decision-19): its
    /// FreeBSD family's `#include`, each name of a person's as a `#define` with its sources.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub header: Vec<String>,
    /// The `#include` its FreeBSD family is reached by (`<sys/time.h>`), where it takes one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub include: Option<String>,
    /// The base its header's typedef names (decision-24: a set is a type), as names/ records it;
    /// `None` where the header writes no typedef of it (a name a pinned FreeBSD header declares,
    /// or no base yet).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// Whether a pinned FreeBSD header declares its name as a type (`clockid_t`): that header's
    /// type, with no typedef and no base of ours.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub freebsd_type: bool,
    /// The person's note on the family (ATL-85), where there is one: no source, said as theirs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// A constant set of the library as a type a step may spell (decision-24): its name, how its
/// values mix, and its base where it has one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetType {
    pub name: String,
    pub kind: SetKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
}

/// What a family yields: its members `(value, name, line)`, which of the values callers pass it
/// covers and misses, or why nothing was read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FamilyYield {
    pub family: Family,
    pub members: Vec<(i64, String, u64)>,
    pub covers: Vec<String>,
    pub misses: Vec<String>,
    pub none: Option<String>,
    /// The source a binding made from the family cites: its first `#define`'s line (ATL-15).
    #[serde(default)]
    pub source: Option<Source>,
    /// The `#include` the family is reached by in the header (`<sys/time.h>`, decision-19).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub include: Option<String>,
}

/// A header proposed for a parameter: it `#define`s names beginning with a word of its name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeaderProposal {
    pub header: String,
    pub prefix: String,
    pub defines: u32,
}

/// An argument's values, as its step in the function view shows them: the set bound to it,
/// through its type or its own, or what callers pass and the sets proposed for it, those covering
/// most first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArgValues {
    pub function: FunctionId,
    pub position: usize,
    pub set: Option<String>,
    /// `type` or `own`, where a set is bound.
    pub via: Option<String>,
    /// How many names the set has.
    pub names: u32,
    /// What callers pass it.
    pub passed: Vec<String>,
    /// What they pass that the set does not name.
    pub gaps: Vec<String>,
    /// `(set, how many of the values passed it covers)`.
    pub proposals: Vec<(String, u32)>,
}

/// ATL-85: a row of a set's values as the family panel holds it: the value as typed (`16`, `0x10`,
/// `-1`), its name, the source it rests on where one is given, and the person's note, which is no
/// source.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ValueRow {
    pub value: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    /// The constant that the name is taken from ([`Source::SonyConstant`]), where it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_source: Option<Source>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// ATL-85: one field of one row refused, before anything is written: the row's index among the
/// rows given (from 0), the field (`value`, `name` or `source`), and why.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RowRefusal {
    pub row: usize,
    pub field: String,
    pub why: String,
}

/// ATL-85: the rows of a set of one's own as typed, asked for their refusals before the edit is
/// made: the library, the base the set is a typedef of, the rows.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RowsAsk {
    pub library: String,
    pub base: String,
    pub rows: Vec<ValueRow>,
    /// The set the rows are values of, where they are of one that exists: a row is held to its
    /// other names and values too (a value of it edited in place, `was` the value it was).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub was: Option<i64>,
}

/// ATL-85: the step of a function a type of one's own is made from: what it returns, or an
/// argument (from 0); or a field of the structure that `layout`, one of the function's, is of
/// (atl-107.96), by the index a [`crate::Edit::Field`] gives.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "of", rename_all = "snake_case")]
pub enum OwnFor {
    Returns {
        function: FunctionId,
    },
    Param {
        function: FunctionId,
        index: usize,
    },
    Field {
        function: FunctionId,
        layout: String,
        index: usize,
    },
}

impl OwnFor {
    pub fn function(&self) -> &FunctionId {
        match self {
            OwnFor::Returns { function }
            | OwnFor::Param { function, .. }
            | OwnFor::Field { function, .. } => function,
        }
    }

    /// The part of the function's entry the type is, as its source form names it: `returns`,
    /// `<index>.type`.
    pub fn part(&self) -> String {
        match self {
            OwnFor::Returns { .. } => "returns".into(),
            OwnFor::Param { index, .. } => format!("{index}.type"),
            OwnFor::Field { index, .. } => format!("fields.{index}.type"),
        }
    }
}

/// ATL-85: what a type of one's own made from a step is filled with: the step it is for, and the
/// base its measured width proposes (decision-24: what a return is established at, the width an
/// argument's register is used at), `None` where nothing measured one.
///
/// ATL-86: for a return, the values the measurement sees it take ([`crate::Fact::ResultValues`]),
/// proposed as rows: each constant a way out of the code leaves and each one a caller compares
/// the result with, one value once, read at the step's width (the base's bits), each with every
/// place it is seen and the source a row may take there; and the ways out that leave no constant,
/// by why, each how many, said, never dropped. Proposals: the person names a value or drops it;
/// what a value means is never read from them. An argument's step proposes none (ATL-86 measures
/// results).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnType {
    pub of: OwnFor,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// The source the step's type is offered to rest on: the measured width it is a typedef of,
    /// as a measurement's fact; the person may give another.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<crate::SourceLine>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<OwnValue>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unsettled: Vec<(crate::NoValue, u64)>,
}

/// ATL-86: a value proposed for a type of one's own, as a signed integer of the step's width, and
/// each place it is seen ([`crate::Where::Code`] where the code sets it before a way out,
/// [`crate::Where::Site`] where a caller compares the result with it) with the source a row of it
/// takes there: a reading of that instruction, in its image (a caller corpus's with its corpus),
/// as citing the line writes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnValue {
    pub value: i64,
    pub seen: Vec<(crate::Where, Source)>,
}

/// ATL-85: the rows asked ([`RowsAsk`]) as atlas-choices reads them: each field refused, in row
/// and field order, and each row's value as read (`None` where it is no value, or the row is
/// empty), by the one rule a value's text is read by.
#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RowsChecked {
    pub refusals: Vec<RowRefusal>,
    pub values: Vec<Option<i64>>,
}
