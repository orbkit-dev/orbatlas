//! ATL-42: the Structures view's side of an image's structures (annotations/, this image only, a
//! reading aid that reaches no header): each listed with its size and its instances, one shown as
//! a field table over its bytes, every gap with the fields its measured accesses propose, and every
//! change of it one edit ([`crate::Edit::Restructure`]).

use serde::{Deserialize, Serialize};

use crate::{Edit, FunctionId, Instance, Source};

/// A structure of an image's annotations/, by its name; the image is the one `function` is in.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct StructureAt {
    pub function: FunctionId,
    pub name: String,
}

/// A type typed for a field of a structure of the image `function` is in, by its spelling
/// (ATL-44): `const char *`, `int [11]`, a structure of the image.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TypeSizeAt {
    pub function: FunctionId,
    pub spelling: String,
}

/// The structures of the image `function` is in, as its annotations/ defines them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageStructures {
    pub function: FunctionId,
    /// Where they are saved: `annotations/<platform>/<firmware>/<library>.yaml`.
    pub path: String,
    pub structures: Vec<ImageStructureRow>,
    /// The globals a person named (ATL-55.9, Module state's Named globals): each instance of a
    /// structure of the image and each one value, by address.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub globals: Vec<NamedGlobal>,
    /// The image, as a reading of it names it (`libkernel.sprx`): what a global renamed in Module
    /// state is read at.
    #[serde(default)]
    pub image: String,
}

impl ImageStructures {
    /// The source a global at `at` is renamed or retyped with: a reading of the image there.
    pub fn reading(&self, at: u64) -> Source {
        Source::Reading {
            corpus: None,
            image: self.image.clone(),
            at: format!("{at:#x}"),
        }
    }
}

/// A global of the image's data a person named: its name, where it is, how many bytes it takes,
/// the structure it is an instance of (`count` of them one after the other) or the one value's
/// type.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NamedGlobal {
    pub name: String,
    pub at: u64,
    pub size: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub structure: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ty: Option<String>,
    pub count: u64,
}

/// One structure of the list: its name, its size, how many fields it names and how many globals
/// are instances of it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageStructureRow {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub union: bool,
    pub name: String,
    pub size: u64,
    pub fields: usize,
    pub instances: usize,
    /// No size is given yet (owner, 2026-10-16): `size` is as far as its fields reach.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub size_unknown: bool,
    /// The globals typed a pointer to it, by name: what a structure with no instance is reached
    /// through.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pointed_by: Vec<String>,
}

/// A structure made with the global that points to it, in one edit (owner, 2026-10-16): a
/// structure of the image with no instance, its size given or not yet known. ATL-92's observed
/// proposal creates its first fields from the instruction accesses and leaves its size unknown.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct NewStructure {
    /// Create the fields observed through this global's loaded pointer (ATL-92).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub observed: bool,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
}

/// One structure of an image as the field table shows it: its rows in the order of their offsets,
/// a field or a gap each, its instances, and what the check says of it now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageStructure {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub union: bool,
    pub at: StructureAt,
    pub size: u64,
    /// Where it is saved.
    pub path: String,
    /// The image it is of, as a reading of it names it: `libkernel.sprx`.
    pub image: String,
    /// Evidence already cited for this type, used when no access, instance or pointer is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reading_at: Option<u64>,
    pub rows: Vec<FieldRow>,
    pub instances: Vec<Instance>,
    /// The check's contradictions of the structure, each with the field it is about (`+0xc`) or
    /// `None` for the whole.
    pub faults: Vec<StructureFault>,
    /// The functions that touch it, through any instance, in the order of their first access
    /// (ATL-55.9: the C Module state shows as its result is the first one's).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub users: Vec<FunctionId>,
    /// No size is given yet: `size` is as far as its fields reach (owner, 2026-10-16).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub size_unknown: bool,
    /// The globals typed a pointer to it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pointed_by: Vec<NamedGlobal>,
}

impl ImageStructure {
    /// The source a field typed at `[offset, offset + size)` is written with where nothing better
    /// is offered: a reading of the image at the first measured access there, else at its first
    /// instance's address there, else at the global that points to it, else at the type's
    /// existing evidence in this image. With none of those it retains the offset fallback.
    pub fn reading(&self, offset: u64, size: u64) -> Source {
        let first = self
            .rows
            .iter()
            .flat_map(|r| &r.accesses)
            .filter(|a| a.offset >= offset && a.offset < offset + size.max(1))
            .map(|a| a.at)
            .min();
        // A structure with no instance, reached through a pointer: the pointer's address.
        let at = first.unwrap_or_else(|| match (self.instances.first(), self.pointed_by.first()) {
            (Some(i), _) => i.at + offset,
            (None, Some(g)) => g.at,
            (None, None) => self.reading_at.unwrap_or(offset),
        });
        Source::Reading {
            corpus: None,
            image: self.image.clone(),
            at: format!("{at:#x}"),
        }
    }
}

/// A row of a field table: a field, or a gap no field names (`name` `None`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldRow {
    pub offset: u64,
    pub size: u64,
    pub name: Option<String>,
    /// Its type, an array's count after it (`int [11]`); `None` where none is given.
    pub ty: Option<String>,
    /// Whether every part of it is backed by a source.
    pub sourced: bool,
    /// The measured accesses to it, by every instance.
    pub accesses: Vec<FieldAccess>,
    /// For a gap: the fields its accesses propose, each taken in one edit.
    pub proposals: Vec<FieldProposal>,
}

impl FieldRow {
    pub fn is_gap(&self) -> bool {
        self.name.is_none()
    }

    /// `+0xc`, the key a refusal names it by.
    pub fn key(&self) -> String {
        format!("+{:#x}", self.offset)
    }
}

/// A measured access to a field of a structure, through one of its instances.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldAccess {
    /// Its offset in the structure, and its width (`None`: an address taken).
    pub offset: u64,
    pub width: Option<u64>,
    /// `read`, `write`, `address`.
    pub access: String,
    /// The function making it, by its name, and the instruction.
    pub function: String,
    pub at: u64,
    /// The instance it is to.
    pub instance: String,
}

/// A field a gap's accesses propose: where, how wide, its name and type, the fact it rests on and
/// the edit that takes it; or padding, for a gap no access touches (ATL-59.21).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldProposal {
    pub offset: u64,
    pub size: u64,
    pub name: String,
    pub ty: Option<String>,
    pub fact: String,
    pub edit: Edit,
    /// Padding (ATL-59.21): the gap is no access's, through any instance, and it only rounds
    /// where it begins up to a multiple of this many bytes, where the next field begins or the
    /// structure ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub padding: Option<u64>,
}

/// A contradiction of a structure, by the field it is about.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StructureFault {
    pub field: Option<String>,
    pub code: String,
    pub message: String,
}

/// One change of a structure of an image's annotations/, a field by its offset (ATL-42).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "change", rename_all = "snake_case")]
pub enum StructureChange {
    /// Change the image type's kind; union members are addressed by name.
    Kind { union: bool },
    /// Add a member, or rewrite `old_name`, carrying its old and new name on rename.
    Member {
        old_name: Option<String>,
        name: String,
        size: u64,
        ty: Option<String>,
        source: Source,
    },
    /// Remove precisely this member; offsets cannot identify overlapping members.
    RemoveMember { name: String },
    /// The field at `offset`, `size` bytes, its name and its type (`None`: no type, an array as
    /// `int [11]`): a new one, or the one at `offset` rewritten.
    Field {
        offset: u64,
        size: u64,
        name: String,
        ty: Option<String>,
        source: Source,
    },
    /// The field at `offset` removed: a gap again.
    Remove { offset: u64 },
    /// The field at `offset` split at `at`: it keeps its name before, its type dropped; the rest is
    /// a field `name`.
    Split {
        offset: u64,
        at: u64,
        name: String,
        source: Source,
    },
    /// The field at `offset` and the one after it made one, under the first's name.
    Merge { offset: u64 },
    /// The structure's size in bytes.
    Size { size: u64 },
    /// The structure renamed, every instance of it with it.
    Rename { name: String, source: Source },
    /// The structure removed. Refused while a global is an instance of it, unless `instances`,
    /// which takes those globals away with it (their bytes unnamed again); refused while a local,
    /// a field or a variable is typed by it, naming them.
    Delete { instances: bool },
}
