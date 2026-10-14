// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `measured/<lib>.json` (schema `orbatlas/1`, ps4-abi's `ps4-abi/4` renamed by decision-11; ps4-abi's
//! `docs/measured-schema.md`) as a reader reads it, and the conventions it is written in. The rules
//! measuring and reading share (atlas-format's `conventions`, `facts`, `images`, `schema`) read these
//! models, so this module is hashed into the measuring digest with them.
//!
//! ⚠ A floor and a ceiling are different types, each with the basis it rests on ([`Basis`]); nothing
//! here collapses them into one number. What a model does not type it keeps in `rest`, so nothing is
//! lost; a key that may be written as `null` is a [`Nullable`], so a null is not confused with an
//! absent key. A model requires what identifies a fact and its number; the prose around it (a
//! basis, a source) the validator requires of a file, and a reader of a fragment shows what is there.

use std::borrow::Cow;
use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

/// A key that is either absent (`None`), written as `null` (`Some(None)`), or a value.
pub type Nullable<T> = Option<Option<T>>;

/// Reads a present key, `null` included, as `Some`: with `#[serde(default)]` an absent key is `None`.
pub(crate) fn present<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

/// `T` read from a fragment of a document, `None` where the fragment is absent, `null` or not a `T`:
/// how a reader that indexes a `Value` meets the typed model.
pub fn read<'v, T: Deserialize<'v>>(fragment: &'v Value) -> Option<T> {
    if fragment.is_null() {
        return None;
    }
    T::deserialize(fragment).ok()
}

/// A fact as a document holds it, for [`crate::conventions::measured_differ`]: `None` where it is
/// absent or written as null, which is missing coverage.
pub fn fact(v: &Value) -> Option<&Value> {
    (!v.is_null()).then_some(v)
}

/// Every function and layout record of a measured document that does not read as its model, as
/// `(where, why)`: `functions.<nid>` or `structures.<key>`, and the reason serde gives. A reader
/// reports each as a fault and takes nothing of the document (the checker, the generator), so an
/// ill-typed record is never read as an empty one that establishes nothing (ATL-7.5).
pub fn unreadable(doc: &Value) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut each = |key: &str, why: &dyn Fn(&Value) -> Option<String>| {
        for (at, record) in doc
            .get(key)
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            if let Some(why) = why(record) {
                out.push((format!("{key}.{at}"), why));
            }
        }
    };
    each("functions", &|r| {
        Function::deserialize(r).err().map(|e| e.to_string())
    });
    each("structures", &|r| {
        Structure::deserialize(r).err().map(|e| e.to_string())
    });
    out
}

/// A function's record as a reader holds it: the typed model, or a document's fragment read into it
/// ([`read`]), so a reader that still indexes a `Value` and one that holds the model call one rule.
/// An absent fragment reads as an empty record, which establishes nothing; a document whose records
/// do not read as the model is refused before a rule sees it ([`unreadable`]).
pub trait FunctionRecord {
    fn function(&self) -> Cow<'_, Function>;
}

impl FunctionRecord for Function {
    fn function(&self) -> Cow<'_, Function> {
        Cow::Borrowed(self)
    }
}

impl FunctionRecord for Value {
    fn function(&self) -> Cow<'_, Function> {
        Cow::Owned(read(self).unwrap_or_default())
    }
}

impl<T: FunctionRecord + ?Sized> FunctionRecord for &T {
    fn function(&self) -> Cow<'_, Function> {
        (**self).function()
    }
}

/// A layout's record as a reader holds it, as [`FunctionRecord`] a function's.
pub trait StructureRecord {
    fn structure(&self) -> Cow<'_, Structure>;
}

impl StructureRecord for Structure {
    fn structure(&self) -> Cow<'_, Structure> {
        Cow::Borrowed(self)
    }
}

impl StructureRecord for Value {
    fn structure(&self) -> Cow<'_, Structure> {
        Cow::Owned(read(self).unwrap_or_default())
    }
}

impl<T: StructureRecord + ?Sized> StructureRecord for &T {
    fn structure(&self) -> Cow<'_, Structure> {
        (**self).structure()
    }
}

/// One library's measurement: `measured/<lib>.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Measured {
    pub schema: String,
    pub library: String,
    pub module: String,
    pub image: Image,
    /// By NID.
    pub functions: BTreeMap<String, Function>,
    /// By `<library>:<nid>:arg<N>`.
    pub structures: BTreeMap<String, Structure>,
    /// The tools that measured it, with their revisions.
    #[serde(default)]
    pub tools: Vec<Tool>,
    /// The pinned inputs it was measured with.
    #[serde(default)]
    pub pins: Vec<Pin>,
    /// The library's other images, measured beside this one (ps4-abi ABI-149), by file name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other_images: Option<BTreeMap<String, OtherImage>>,
    /// The image's global data and the accesses to it (ps4-abi ABI-76).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub globals: Option<Globals>,
    /// Each data object the library exports, by NID (ATL-59.24, decision-19): its address and,
    /// where the image's symbol table gives one, its size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub objects: Option<BTreeMap<String, ExportedObject>>,
    /// `reproduce`, `caller_relocations`.
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// A data object the library exports (ATL-59.24): where it is, and its size where it is
/// established.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExportedObject {
    pub address: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<Extent>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// The size of the object `nid` exports in `measured`, where it is measured.
pub fn object_size(measured: &Value, nid: &str) -> Option<u64> {
    measured["objects"][nid]["size"]["bytes"].as_u64()
}

/// A tool that measured a file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tool {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// A pinned input a file was measured with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pin {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// An other image of the library (ps4-abi ABI-149, ABI-154): the image, and what it is to a program.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct OtherImage {
    #[serde(flatten)]
    pub image: Image,
    /// `variant` or `system` ([`crate::images::Role`]); a variant where absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// By what was compared (`same`, `differ`, `only_there`), how many.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub functions: Option<BTreeMap<String, u64>>,
}

impl OtherImage {
    /// What the image is to a program: a variant where none is recorded ([`crate::images::role`]).
    pub fn role(&self) -> crate::images::Role {
        crate::images::role(Some(self))
    }
}

/// The image's global data (ps4-abi ABI-76): each address, and the accesses to it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Globals {
    #[serde(default)]
    pub addresses: Vec<GlobalAddress>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// One address of global data.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GlobalAddress {
    /// `0x<hex>`.
    pub address: String,
    #[serde(default)]
    pub accesses: Vec<GlobalAccess>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// One access to an address of global data.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GlobalAccess {
    pub access: String,
    /// Where, `0x<hex>`.
    pub at: String,
    /// In bytes, `null` where only the address was taken.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub width: Nullable<u64>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// The image a measurement is of. The validator requires its name, sha256 and firmware.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Image {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub firmware: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// One exported function's record. The key it is filed under identifies it; its `nid`, `address`
/// and `library` the validator requires of a file, and a reader of a fragment reads what is there.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Function {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nid: Option<String>,
    /// `0x<hex>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library: Option<String>,
    /// The integer arguments.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arity: Option<Bounds>,
    /// The float arguments.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub float_arity: Option<Bounds>,
    /// The stack arguments.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stack_arity: Option<Bounds>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variadic: Option<Variadic>,
    /// Every `ret` the run reached, and what it returned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub returns: Option<Vec<Return>>,
    /// How the callers used the return value (ps4-abi ABI-28).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub return_use: Option<ReturnUse>,
    /// The constants each way out of its code leaves in rax (ATL-86).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub returned_values: Option<ReturnedValues>,
    /// The constants its callers compare its result with (ATL-86).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result_compares: Option<ResultCompares>,
    /// The errno-wrapper template (ps4-abi ABI-43, ABI-92).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub errno_wrapper: Option<ErrnoWrapper>,
    /// The SDK gates the function branches on (ps4-abi ABI-121).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sdk_gates: Option<Gates>,
    /// What a use in the function showed each argument to be (`pointer`, `int`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub classes: Option<Vec<Class>>,
    /// What the callers passed each argument as (ps4-abi ABI-41).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caller_classes: Option<Vec<Class>>,
    /// The width each argument was read at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub widths: Option<Vec<Width>>,
    /// The thin-wrapper verdict.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrapper: Option<Wrapper>,
    /// The syscalls the run issued.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub syscalls: Option<Vec<Syscall>>,
    /// The calls through a syscall stub.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stub_calls: Option<StubCalls>,
    /// The syscall number a PS5 export's stub makes, read from its bytes (ATL-68).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub syscall_stub: Option<SyscallStub>,
    /// What the function forwards to, by its shape.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forwarder: Option<Forwarder>,
    /// Where each argument went.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flows: Option<Flows>,
    /// Where each argument went, through a computed value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub derived_flows: Option<Flows>,
    /// The constants the callers passed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call_constants: Option<CallConstants>,
    /// The fields of an ioctl's argument a run saw stored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ioctl_fields: Option<IoctlFields>,
    /// Where each argument register was used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uses: Option<Uses>,
    /// The usage protocol: what the callers call before and after it (ps4-abi ABI-54).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<Usage>,
    /// Each call site the callers' facts rest on, untyped: its readers count them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub callers: Option<Vec<Value>>,
    /// What the run did not establish, by fact: a sentence, or a list of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_established: Option<Map<String, Value>>,
    /// The other image the record comes from, when the base image lacks it (ps4-abi ABI-149).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only_in: Option<String>,
    /// What each other image shows of it (ps4-abi ABI-149).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other_images: Option<BTreeMap<String, Verdict>>,
    /// ⚠ Laid over by the generator, never in a measured/ file: what older roots show (ps4-abi decision-29
    /// §3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub versions: Option<Versions>,
    /// ⚠ Laid over by the checker and the generator, never in a measured/ file: each caller
    /// corpus's usage protocol, strongest first (ps4-abi ABI-54).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage_by_corpus: Option<Vec<Value>>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl Function {
    /// The class argument `i` was shown to have, `pointer` or `int`: by a use in the callee, or
    /// where the callee showed nothing, as its callers passed it (ps4-abi ABI-41). Never `unknown`.
    pub fn class_of(&self, i: u64) -> Option<&str> {
        class_in(&self.classes, i).or_else(|| class_in(&self.caller_classes, i))
    }

    /// The class a use in the callee showed argument `i` to have.
    pub fn callee_class(&self, i: u64) -> Option<&str> {
        class_in(&self.classes, i)
    }

    /// The class the callers passed argument `i` as.
    pub fn callers_class(&self, i: u64) -> Option<&str> {
        class_in(&self.caller_classes, i)
    }
}

/// The class `classes` records for argument `i`, `pointer` or `int`.
fn class_in(classes: &Option<Vec<Class>>, i: u64) -> Option<&str> {
    classes
        .iter()
        .flatten()
        .find(|c| c.position == i)
        .map(|c| c.class.as_str())
        .filter(|c| matches!(*c, "pointer" | "int"))
}

/// What one argument was shown to be.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Class {
    pub position: u64,
    /// `pointer`, `int`, or `unknown`.
    pub class: String,
    #[serde(flatten)]
    pub basis: Basis,
    /// How many call sites passed it so (a caller's class).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sites: Option<u64>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// The width one argument was read at.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Width {
    pub position: u64,
    pub bits: u64,
    #[serde(flatten)]
    pub basis: Basis,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// The thin-wrapper verdict: one syscall, every argument unmoved, the floor its arity.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Wrapper {
    /// Absent where the verdict was not reached.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<bool>,
    /// The syscall it wraps, `null` where it issues none or several.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub syscall: Nullable<u64>,
    /// Why it is not one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failing: Option<Vec<String>>,
    #[serde(flatten)]
    pub basis: Basis,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl Wrapper {
    /// The syscall a thin wrapper wraps.
    pub fn wrapped(&self) -> Option<u64> {
        self.syscall.flatten().filter(|_| self.value == Some(true))
    }
}

/// One syscall the run issued.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Syscall {
    pub nr: u64,
    /// FreeBSD's arity for it, `null` where its table has no row.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub kernel_arity: Nullable<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    #[serde(flatten)]
    pub basis: Basis,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// The calls through a syscall stub.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StubCalls {
    #[serde(default)]
    pub calls: Vec<StubCall>,
    #[serde(flatten)]
    pub basis: Basis,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// An export that is a syscall stub, and the number it puts in rax (ATL-68): a number only, no
/// name and no arity (decision-20).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SyscallStub {
    pub nr: u64,
    #[serde(flatten)]
    pub basis: Basis,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// One call through a syscall stub.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StubCall {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nr: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// What a function forwards to.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Forwarder {
    /// `call-ud2`, `errno-return`, …
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<String>,
    /// Where, `0x<hex>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub callee: Option<String>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub callee_nid: Nullable<String>,
    #[serde(flatten)]
    pub basis: Basis,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// Where the arguments went: each edge from an argument to a callee's.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Flows {
    #[serde(default)]
    pub edges: Vec<Edge>,
    #[serde(flatten)]
    pub basis: Basis,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// One edge: argument `position` reached argument `callee_position` of what `to` names.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Edge {
    /// `syscall`, `import`, `internal`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub callee_position: Option<u64>,
    /// Where, `0x<hex>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    /// A syscall's number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nr: Option<u64>,
    /// An import's NID and library.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library: Option<String>,
    /// An internal call's exports.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nids: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bits: Option<u64>,
    /// Whether the value was moved on the way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moved: Option<bool>,
    /// A derived flow's steps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<Vec<String>>,
    /// A derived flow's argument positions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub args: Option<Vec<u64>>,
    /// A derived flow with more steps than recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub more: Option<bool>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// The constants the callers passed, by argument.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CallConstants {
    #[serde(default)]
    pub arguments: Vec<ConstantArgument>,
    #[serde(flatten)]
    pub basis: Basis,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// The constants passed as one argument.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConstantArgument {
    pub position: u64,
    #[serde(default)]
    pub values: Vec<Constant>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// One constant, and the call sites that passed it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Constant {
    /// `0x<hex>`.
    pub value: String,
    #[serde(default)]
    pub sites: Vec<ConstantSite>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// One call site that passed a constant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConstantSite {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bits: Option<u64>,
    /// A site inside the library itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub internal: Option<bool>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// The fields of an ioctl's argument a run saw stored.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct IoctlFields {
    #[serde(default)]
    pub fields: Vec<IoctlField>,
    #[serde(flatten)]
    pub basis: Basis,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// One field of an ioctl's argument.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IoctlField {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<u64>,
    /// The command, `0x<hex>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bits: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// Where each argument register was used.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Uses {
    #[serde(default)]
    pub sites: Vec<UseSite>,
    #[serde(flatten)]
    pub basis: Basis,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// One use of an argument register.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UseSite {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub register: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub how: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<u64>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// The usage protocol (ps4-abi ABI-54): what the callers call before and after the function.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Usage {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sites: Option<u64>,
    #[serde(default)]
    pub before: Vec<Neighbour>,
    #[serde(default)]
    pub after: Vec<Neighbour>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// A function called before or after, and how often.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Neighbour {
    pub nid: String,
    pub count: u64,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// What an other image shows of a function or a layout (ps4-abi ABI-149).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Verdict {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equal: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub differs: Option<Vec<String>>,
    /// `false` where the base image exports the function and this one does not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exported: Option<bool>,
    /// `false` where the base image accessed the layout and this one did not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accessed: Option<bool>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// What older roots show of a function, as the generator lays it over (ps4-abi decision-29 §3).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Versions {
    /// The lowest firmware that exports it, where an older root lacks it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
    /// ps4libdoc's range for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ps4libdoc: Option<String>,
    /// Each fact an older root measured otherwise.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub differs: Vec<Difference>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// A fact an older root measured otherwise.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Difference {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub firmware: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub what: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// What bounds a count of arguments from below and from above, each with its own basis.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Bounds {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub floor: Option<Floor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ceiling: Option<Ceiling>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// How a fact was learned: the method, what it assumes, what it was read from, and the task. The
/// validator requires each in a measured/ file; a reader shows what is there.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Basis {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assumes: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
}

/// A floor: the function's own code was seen using at least `value` arguments.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Floor {
    pub value: u64,
    #[serde(flatten)]
    pub basis: Basis,
    /// The route the fact came by (a forwarder's callee, a thin wrapper's syscall).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
    /// FreeBSD's syscall table raised it (ps4-abi ABI-89, decision-28): see
    /// [`corroborated_floor`](crate::conventions::corroborated_floor).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kernel_table: Option<KernelTable>,
    /// What of it uses through memory give (ps4-abi ABI-125).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub through_memory: Option<ThroughMemory>,
    /// What of it reads as an operand give (ps4-abi ABI-130).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub through_operands: Option<ThroughOperands>,
    /// A run that answered calls instead of running them (ps4-abi ABI-144): the calls it answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answered_calls: Option<Vec<AnsweredCall>>,
    /// The ordinary run's floor beside the planted one, `null` where it saw none.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub ordinary_run: Nullable<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub planted: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// What a floor owes FreeBSD's syscall table (ps4-abi ABI-89, decision-28).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KernelTable {
    /// What the function's own code gives, `null` where it gives none.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub own_floor: Nullable<u64>,
    #[serde(default)]
    pub syscalls: Vec<KernelSyscall>,
    #[serde(flatten)]
    pub basis: Basis,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// One syscall a floor rests on, as FreeBSD's table has it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KernelSyscall {
    pub nr: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub freebsd_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kernel_arity: Option<u64>,
    /// The export that issues it and no other, `null` where none does.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub corroborated_by: Nullable<String>,
    /// The arguments it reached, by position.
    #[serde(default)]
    pub arguments: Vec<u64>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// What a floor owes stores passed on by address (ps4-abi ABI-125).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThroughMemory {
    /// What the uses in registers give.
    pub register_floor: u64,
    #[serde(default)]
    pub arguments: Vec<MemoryArgument>,
    #[serde(flatten)]
    pub basis: Basis,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// One argument a store passed on by address reached.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoryArgument {
    pub argument: u64,
    #[serde(default)]
    pub uses: Vec<MemoryUse>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// One store of an argument passed on by address.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoryUse {
    pub bits: u64,
    pub offset: u64,
    /// The position of the callee's argument that points at it.
    pub position: u64,
    pub to: UseTarget,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// Where a store passed on by address went: a syscall, or a call.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UseTarget {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub syscall: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// What a floor owes reads as an operand (ps4-abi ABI-130).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThroughOperands {
    /// What the other uses in registers give.
    pub other_floor: u64,
    #[serde(default)]
    pub arguments: Vec<OperandArgument>,
    #[serde(flatten)]
    pub basis: Basis,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// One argument read as an operand.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OperandArgument {
    pub argument: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    pub bits: u64,
    /// Where the move that made the copy read is, `null` where it read the register itself.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub copied_at: Nullable<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// A call a run answered with 0 instead of running it (ps4-abi ABI-144).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnsweredCall {
    pub at: String,
    pub target: String,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// A ceiling: callers compiled against the prototype set at most `value` arguments.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ceiling {
    pub value: u64,
    #[serde(flatten)]
    pub basis: Basis,
    /// The call sites it rests on, by site id.
    #[serde(default)]
    pub callers: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// Whether the function is variadic, and how that was learned.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Variadic {
    pub value: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// One `ret` the run reached.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Return {
    /// What wrote rax last: `instruction`, a call, …
    pub by: String,
    /// Where it wrote it, `0x<hex>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bits: Option<u64>,
    /// The value came back from an import the run did not run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub import_value: Option<bool>,
    /// The value is the thread's (fs-relative), not the function's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_value: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl Return {
    /// Written by the function's own instruction, not an import's or the thread's value.
    pub fn by_own_instruction(&self) -> bool {
        self.by == "instruction"
            && self.import_value != Some(true)
            && self.thread_value != Some(true)
    }
}

/// How the callers used the return value (ps4-abi ABI-28).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReturnUse {
    /// By width in bits, how many sites read rax at it.
    #[serde(default)]
    pub reads: BTreeMap<String, u64>,
    /// How many sites used it as an address.
    #[serde(default)]
    pub address: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// The constants each way out of a function leaves in `rax`, read from its code (ATL-86).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReturnedValues {
    #[serde(default)]
    pub exits: Vec<ReturnExit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assumes: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// One way out of a function (ATL-86): a `ret` or a jump (`at`), in the code of the function
/// starting at `function` (the function's own, or a tail callee's), with the constant it leaves
/// (`value`, its low `bits` bits; `signed`; `set_at` the instruction that set it) or why none.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReturnExit {
    pub at: String,
    #[serde(rename = "in")]
    pub function: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signed: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bits: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set_at: Option<String>,
    /// Why it leaves no constant: `entry`, `call`, `load`, `address`, `computed`, `other`, `paths`,
    /// `indirect_jump`, `jump_out`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub none: Option<String>,
    /// Where a jump out goes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// Over a function's call sites, the constants the callers compare its result with (ATL-86).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ResultCompares {
    /// The call sites read after the call.
    #[serde(default)]
    pub sites: u64,
    /// Of those, how many compare the result with a constant at all.
    #[serde(default)]
    pub compared: u64,
    #[serde(default)]
    pub values: Vec<ComparedValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assumes: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// A constant the result is compared with, and at how many call sites.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ComparedValue {
    pub value: String,
    pub signed: i64,
    pub bits: u8,
    pub sites: u64,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// What one call site compares the result with (`callers[].result_compared`, ATL-86).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ResultCompared {
    #[serde(default)]
    pub compared: Vec<Compare>,
    /// Where reading stopped, on each path: `{"end": "call", "at": …}`.
    #[serde(default)]
    pub ends: Vec<Value>,
    /// Every path was read.
    #[serde(default)]
    pub complete: bool,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// One compare of a result with a constant: the instruction, the register it names and its
/// width, the constant, what was taken off the result before it, and the jump reading its flags.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Compare {
    pub at: String,
    pub register: String,
    pub bits: u8,
    pub value: String,
    pub signed: i64,
    pub offset: String,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub jump: Nullable<Jump>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// A conditional jump: where, its mnemonic (`je`), and its target.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Jump {
    pub at: String,
    pub condition: String,
    pub target: String,
}

/// The errno-wrapper template (ps4-abi ABI-43): the callee's result, or `0x80020000 | errno`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErrnoWrapper {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub success: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub errno_function_nid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub callee: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// The SDK gates a function branches on, and what each arm does (ps4-abi ABI-121).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gates {
    #[serde(default)]
    pub gates: Vec<Gate>,
    #[serde(default)]
    pub arms: Vec<Arm>,
    /// The arm the function takes at the SDK it is declared for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub declared: Option<Sdk>,
    /// The facts in which two arms differ.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub differs: Option<Vec<String>>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// One comparison of the compiled SDK with a threshold.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gate {
    pub at: String,
    #[serde(rename = "in")]
    pub within: String,
    pub threshold: String,
    /// How the branch compares, e.g. `below`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<String>,
    /// The constant compared with, as written in the code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub constant: Option<String>,
    /// The call that read the SDK, the branch on it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// How the record's run went into the function that holds the gate (ATL-60.1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reached: Option<Reached>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// How a record's run went into the function that holds a gate (ATL-60.1): `own`, `call` or
/// `tail_jump`; the calls between the record's entry and that function (a tail jump adds none);
/// the instruction that went in, `None` for `own`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reached {
    pub how: String,
    pub depth: u64,
    #[serde(default)]
    pub from: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// An SDK range: `from` inclusive, `below` exclusive, either `null` where unbounded.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sdk {
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub from: Nullable<String>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub below: Nullable<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// What the function does on one arm of its gates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Arm {
    pub sdk: Sdk,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub floor: Nullable<u64>,
    /// The SDK value planted for the run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub planted: Option<String>,
    /// The syscalls and stub calls the arm's run issued, and how it ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub syscalls: Option<Vec<u64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stub_calls: Option<Vec<u64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// A layout: what one argument points to, as the accesses through it show.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Structure {
    pub from: Argument,
    #[serde(default)]
    pub accesses: Vec<Access>,
    #[serde(default)]
    pub holes: Vec<Hole>,
    /// How far the call wrote (ps4-abi ABI-151).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub write_extent: Option<Extent>,
    /// How far any access reached (ps4-abi ABI-151).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access_extent: Option<Extent>,
    /// Pairs of layouts one object was passed to (ps4-abi ABI-48).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared_objects: Option<SharedObjects>,
    /// `below_pointer` for accesses that end below the pointer, which give no size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// What the callers wrote into the object before the call.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caller_writes: Option<CallerWrites>,
    /// The other image the layout comes from, when the base image lacks it (ps4-abi ABI-149).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only_in: Option<String>,
    /// What each other image shows of the layout (ps4-abi ABI-149).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other_images: Option<BTreeMap<String, Verdict>>,
    /// ⚠ Laid over from a console's run (atlas-choices' `hardware_overlay`), never in a measured/
    /// file: the image's own write extent, beside the console's exact one in `write_extent`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_write_extent: Option<Extent>,
    /// ⚠ Laid over, as `image_write_extent`: the ranges a console saw written, `[first, end]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub console_written: Option<Vec<[u64; 2]>>,
    /// ⚠ Laid over, as `image_write_extent`: what a console's dump corroborates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corroboration: Option<Vec<Corroboration>>,
    /// ⚠ Laid over, as `image_write_extent`: a console's floor on what the call reads, never a size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub console_read_floor: Option<Extent>,
    /// A return layout's (decision-18): where the function's returned pointer points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handed_out: Option<HandedOutRecord>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// Where a return layout's pointer points (decision-18): the address the function's `lea` took,
/// that instruction, the function's start, and the candidate range of module state that holds it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HandedOutRecord {
    pub address: String,
    pub at: String,
    pub function: String,
    pub range: HandedOutRange,
    #[serde(flatten)]
    pub basis: Basis,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// A candidate range of module state, `[start, end)`, as the files write addresses.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HandedOutRange {
    pub start: String,
    pub end: String,
}

/// What a console's dump corroborates at an offset.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Corroboration {
    pub offset: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reads_as: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matches: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// What the callers wrote into an object before passing it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CallerWrites {
    /// How many call sites were read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sites: Option<u64>,
    #[serde(default)]
    pub writes: Vec<CallerWrite>,
    #[serde(flatten)]
    pub basis: Basis,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// One store the callers made.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CallerWrite {
    pub offset: u64,
    pub width: u64,
    /// The values stored, `0x<hex>`.
    #[serde(default)]
    pub values: Vec<String>,
    /// The value came back from an import.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub import_value: Option<bool>,
    /// The callee wrote it, not the caller.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by_callee: Option<bool>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// What a layout is of: an argument of the function (`arg`), or what it returns (`ret`,
/// decision-18): the range of module state it hands out.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Argument {
    pub function_nid: String,
    /// The argument, counted from 0; `None` for a return layout.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arg: Option<u64>,
    /// A return layout (decision-18): what the function hands out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ret: bool,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// One access through the argument.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Access {
    /// `read`, `write` or `execute`.
    pub access: String,
    /// From the pointer; below it for a negative offset.
    pub offset: i64,
    pub width: u64,
    /// Where, `0x<hex>`; the validator requires it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    /// `observed`, …
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence: Option<String>,
    /// A store of zero, `null` where nothing could tell.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub zero: Nullable<bool>,
    #[serde(flatten)]
    pub basis: Basis,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl Access {
    /// A clear: a store of zero wider than 8 bytes, the evidence of an object's extent and never of
    /// a field.
    pub fn is_wide_clear(&self) -> bool {
        self.access == "write" && self.zero == Some(Some(true)) && self.width > 8
    }

    /// The byte past the access, `None` for one that ends below the pointer.
    pub fn end(&self) -> Option<u64> {
        u64::try_from(self.offset.saturating_add_unsigned(self.width)).ok()
    }
}

/// A range inside the written extent the call did not write: a hole, never called padding.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hole {
    pub offset: u64,
    pub bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// An extent in bytes, with its basis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Extent {
    pub bytes: u64,
    #[serde(flatten)]
    pub basis: Basis,
    /// ⚠ Laid over from a console's run (atlas-choices' `hardware_overlay`), never in a measured/
    /// file: the runs that sized it, for an exact size a console measured (ps4-abi decision-9).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub console: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// The layouts one object was passed to (ps4-abi ABI-48).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SharedObjects {
    #[serde(default)]
    pub with: Vec<Shared>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// One other layout the object was passed to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Shared {
    pub key: String,
    /// ⚠ Laid over by atlas-choices' `corpus_overlay`: the corpus file that shows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corpus: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}
