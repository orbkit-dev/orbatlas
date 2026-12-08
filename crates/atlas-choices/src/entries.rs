// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A names file's entries, typed (decision-8): what [`names::read`](crate::names::read) gives as a
//! map, read into a model a reader can rely on. A key the model does not type is kept in `rest`, an
//! unknown one included, so a file read, typed and written back is the file byte for byte
//! (tests/entries.rs, over the reference data's names/).
//!
//! ⚠ The model is lenient where the checker is strict: a names file is hand-written, and a key of the
//! wrong type is the checker's to report with its code ([`names::check_all`](crate::names::check_all)).
//! [`Names::from_map`] refuses such a file; the checker still reads it.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

mod kinds;
pub use kinds::SourceEntryKind;
pub(crate) use kinds::ANNOTATION_SECTION_KEYS;

/// A names file: `names/<lib>.yaml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Names {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library: Option<String>,
    /// Always present: the reader starts every file with it.
    #[serde(default)]
    pub functions: Vec<FunctionEntry>,
    /// Always present, as `functions`.
    #[serde(default)]
    pub structures: Vec<StructureEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub labels: Option<Vec<Label>>,
    /// `note`, `constants`, `bindings` and any key not typed.
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl Names {
    /// The file `names::read` gave, typed; refused where a typed key holds another type.
    pub fn from_map(doc: &Map<String, Value>) -> Result<Self, String> {
        Self::deserialize(&Value::Object(doc.clone())).map_err(|e| e.to_string())
    }

    /// The map `names::write` writes.
    pub fn to_map(&self) -> Map<String, Value> {
        match serde_json::to_value(self) {
            Ok(Value::Object(map)) => map,
            _ => Map::new(),
        }
    }

    /// The function entries of `doc` that type, in order. One that does not is left out: the
    /// checker reports it with its code.
    pub fn functions_of(doc: &Map<String, Value>) -> Vec<FunctionEntry> {
        typed_list(doc, "functions")
    }

    /// The structure entries of `doc` that type, in order, as [`Names::functions_of`].
    pub fn structures_of(doc: &Map<String, Value>) -> Vec<StructureEntry> {
        typed_list(doc, "structures")
    }

    /// The objects of `doc` that type (ATL-16), as [`Names::functions_of`].
    pub fn objects_of(doc: &Map<String, Value>) -> Vec<ObjectEntry> {
        typed_list(doc, "objects")
    }
}

/// A person's name for a data object an image exports or imports (ATL-16), keyed by its NID and,
/// for an object of another library, that library.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectEntry {
    pub nid: String,
    /// The library that exports it, where it is not the file's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library: Option<String>,
    pub name: String,
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub ty: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// The entries of `section` of `doc` that read as `T`.
fn typed_list<T: for<'v> Deserialize<'v>>(doc: &Map<String, Value>, section: &str) -> Vec<T> {
    doc.get(section)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(atlas_format::measured::read)
        .collect()
}

/// What every entry and part of one answers: its sources, and the parts it writes.
pub trait Entry {
    /// Its sources, in order.
    fn sources(&self) -> &[Source];
    /// The keys the model does not type.
    fn rest(&self) -> &Map<String, Value>;
    /// Whether it writes the typed key `part`; `None` where the model does not type `part`.
    fn writes_typed(&self, part: &str) -> Option<bool>;

    /// Whether it writes `part`, typed or not.
    fn writes(&self, part: &str) -> bool {
        self.writes_typed(part)
            .unwrap_or_else(|| self.rest().contains_key(part))
    }

    /// A key the model does not type, as text.
    fn text(&self, key: &str) -> Option<&str> {
        self.rest().get(key).and_then(Value::as_str)
    }

    /// Whether a key the model does not type is `true` (`ready`, `unsure`, `variadic`, `opaque`).
    fn flag(&self, key: &str) -> bool {
        self.rest().get(key) == Some(&Value::Bool(true))
    }

    /// The parts of `parts` it writes and none of its sources backs.
    fn unbacked(&self, parts: &[&str]) -> Vec<String> {
        parts
            .iter()
            .filter(|p| self.writes(p) && !self.sources().iter().any(|s| s.backs(p)))
            .map(|p| p.to_string())
            .collect()
    }
}

fn listed(sources: &Option<Vec<Source>>) -> &[Source] {
    sources.as_deref().unwrap_or_default()
}

impl Entry for FunctionEntry {
    fn sources(&self) -> &[Source] {
        listed(&self.sources)
    }
    fn rest(&self) -> &Map<String, Value> {
        &self.rest
    }
    fn writes_typed(&self, part: &str) -> Option<bool> {
        Some(match part {
            "function" => true,
            "returns" => self.returns.is_some(),
            "params" => self.params.is_some(),
            "arity" => self.arity.is_some(),
            "sources" => self.sources.is_some(),
            "note" => self.note.is_some(),
            _ => return None,
        })
    }
}

impl FunctionEntry {
    /// The NID its name hashes to.
    pub fn nid(&self) -> String {
        atlas_shared::nid(&self.function)
    }

    /// Its parameters, in order.
    pub fn params(&self) -> &[Param] {
        self.params.as_deref().unwrap_or_default()
    }
}

impl Entry for Param {
    fn sources(&self) -> &[Source] {
        listed(&self.sources)
    }
    fn rest(&self) -> &Map<String, Value> {
        &self.rest
    }
    fn writes_typed(&self, part: &str) -> Option<bool> {
        Some(match part {
            "name" => self.name.is_some(),
            "type" => self.spelling.is_some(),
            "sources" => self.sources.is_some(),
            "note" => self.note.is_some(),
            _ => return None,
        })
    }
}

impl Entry for StructureEntry {
    fn sources(&self) -> &[Source] {
        listed(&self.sources)
    }
    fn rest(&self) -> &Map<String, Value> {
        &self.rest
    }
    fn writes_typed(&self, part: &str) -> Option<bool> {
        Some(match part {
            "structure" => true,
            "measured" => self.measured.is_some(),
            "fields" => self.fields.is_some(),
            "sources" => self.sources.is_some(),
            "note" => self.note.is_some(),
            _ => return None,
        })
    }
}

impl StructureEntry {
    /// Its fields, in order.
    pub fn fields(&self) -> &[Field] {
        self.fields.as_deref().unwrap_or_default()
    }
}

impl Entry for Field {
    fn sources(&self) -> &[Source] {
        listed(&self.sources)
    }
    fn rest(&self) -> &Map<String, Value> {
        &self.rest
    }
    fn writes_typed(&self, part: &str) -> Option<bool> {
        Some(match part {
            "offset" => true,
            "name" => self.name.is_some(),
            "type" => self.spelling.is_some(),
            "sources" => self.sources.is_some(),
            "note" => self.note.is_some(),
            _ => return None,
        })
    }
}

/// A function's names and types.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FunctionEntry {
    pub function: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub returns: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<Vec<Param>>,
    /// A person's exact integer arity, within the measured bounds (ps4-abi decision-39).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arity: Option<ChosenArity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sources: Option<Vec<Source>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// `when`, `from`, `ready`, `unmeasured`, `variadic`, `unsure`, the manual's parts and any key
    /// not typed.
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// One parameter, in order.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Param {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub spelling: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sources: Option<Vec<Source>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// A chosen integer arity and what backs it (ps4-abi decision-39).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChosenArity {
    pub value: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sources: Option<Vec<Source>>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// A structure's name, and the layouts it is bound to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StructureEntry {
    /// Persistent identity within this names file; absent in legacy data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub structure: String,
    /// The measured layout's key, or several (ps4-abi decision-22).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measured: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fields: Option<Vec<Field>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sources: Option<Vec<Source>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// `when`, `from`, `ready`, `opaque`, `unmeasured`, `unsure` and any key not typed.
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl StructureEntry {
    /// The measured layouts' keys it names, one or several.
    pub fn measured_keys(&self) -> Vec<&str> {
        match &self.measured {
            Some(Value::String(key)) => vec![key.as_str()],
            Some(Value::Array(keys)) => keys.iter().filter_map(Value::as_str).collect(),
            _ => Vec::new(),
        }
    }
}

/// One field, by offset.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Field {
    pub offset: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub spelling: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sources: Option<Vec<Source>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// A name for an address the image does not export (ps4-abi ABI-76).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Label {
    pub address: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sources: Option<Vec<Source>>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// Where a name or a type came from (ps4-abi decision-18).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Source {
    /// The parts of the entry it backs: `["name", "type"]`.
    #[serde(default, rename = "for", skip_serializing_if = "Option::is_none")]
    pub parts: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// The run a `console-run` source cites.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl Source {
    /// Whether it backs `part` of its entry.
    pub fn backs(&self, part: &str) -> bool {
        self.parts.iter().flatten().any(|p| p == part)
    }
}
