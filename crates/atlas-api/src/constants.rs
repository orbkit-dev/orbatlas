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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConstantList {
    pub library: String,
    pub groups: Vec<ConstantGroup>,
}

/// A value of a set: its name, where it comes from and who passes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConstantValue {
    pub value: i64,
    /// The value as the C writes it.
    pub words: String,
    pub name: String,
    /// `freebsd` or `yours`.
    pub origin: String,
    /// The chip: the header's line, or the person's source.
    pub from: String,
    /// How many call sites pass it, and to which functions.
    pub sites: u32,
    pub passed_to: Vec<String>,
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

/// Where a set applies: `via` its type or its own binding.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsedBy {
    pub label: String,
    /// `type` or `own`.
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
