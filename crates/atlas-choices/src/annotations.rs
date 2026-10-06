// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `annotations/<platform>/<firmware>/<library>.yaml` (ps4-abi decision-38, ABI-153): a person's names for
//! Sony's code read in the decompiler — locals, unexported functions, global state — keyed to one
//! exact image by its sha256. Read, written and checked here; `docs/annotations-schema.md` is the
//! specification, including the table of every refusal. ⚠ Nothing here reaches a header, and the
//! site never reads it (ps4-abi decision-34).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

use atlas_format::measured::{self as model, Access, GlobalAccess, Image};
use serde_json::{Map, Value};

use crate::names::{self, is_c_identifier, parse_address, Fault, Faults, FormatError};

pub const SCHEMA: &str = "orbatlas-annotations/1";
/// The data directory, at the repository's root.
pub const DIR: &str = "annotations";

const TOP_KEYS: &[&str] = &[
    "schema",
    "library",
    "image",
    "functions",
    "locals",
    "globals",
    "structures",
];
const IMAGE_KEYS: &[&str] = &["path", "sha256"];
const SECTIONS: &[&str] = &["functions", "locals", "globals", "structures"];
/// An image structure (ps4-abi ABI-166): a type of this image, laid out, at no address.
const STRUCTURE_KEYS: &[&str] = &["name", "size", "fields", "sources", "note"];
const FUNCTION_KEYS: &[&str] = &["address", "name", "returns", "params", "sources", "note"];
/// A parameter of an unexported function's prototype (ATL-39).
const PARAM_KEYS: &[&str] = &["name", "type"];
const LOCAL_KEYS: &[&str] = &[
    "function", "register", "at", "stack", "name", "type", "sources", "note",
];
const GLOBAL_KEYS: &[&str] = &[
    "structure",
    "name",
    "type",
    "at",
    "size",
    "fields",
    "sources",
    "note",
];
const FIELD_KEYS: &[&str] = &["offset", "size", "name", "type", "sources", "note"];

/// Where the file of `library`'s image at `firmware` of `platform` is, under `root` (the
/// annotations directory).
pub fn path_for(root: &Path, platform: &str, firmware: &str, library: &str) -> PathBuf {
    root.join(platform)
        .join(firmware)
        .join(format!("{library}.yaml"))
}

// --- storage -----------------------------------------------------------------------------------

/// A general-purpose register, by its 64-bit name, at its offset in the pinned x86-64 Sleigh
/// spec's register space: where decomp keeps a local it prints in `print map` as `%0x…`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Register(u8);

/// The registers, in the spec's order: `RAX..RDI` at 0x0..0x38, `R8..R15` at 0x80..0xb8.
const REGISTERS: &[(&str, u64)] = &[
    ("RAX", 0x0),
    ("RCX", 0x8),
    ("RDX", 0x10),
    ("RBX", 0x18),
    ("RSP", 0x20),
    ("RBP", 0x28),
    ("RSI", 0x30),
    ("RDI", 0x38),
    ("R8", 0x80),
    ("R9", 0x88),
    ("R10", 0x90),
    ("R11", 0x98),
    ("R12", 0xa0),
    ("R13", 0xa8),
    ("R14", 0xb0),
    ("R15", 0xb8),
];

impl Register {
    pub fn named(name: &str) -> Option<Register> {
        REGISTERS
            .iter()
            .position(|(n, _)| n.eq_ignore_ascii_case(name))
            .and_then(|i| u8::try_from(i).ok())
            .map(Register)
    }

    /// The register whose storage begins at `offset` of decomp's register space.
    pub fn at_offset(offset: u64) -> Option<Register> {
        REGISTERS
            .iter()
            .position(|(_, o)| *o == offset)
            .and_then(|i| u8::try_from(i).ok())
            .map(Register)
    }

    pub fn name(self) -> &'static str {
        REGISTERS.get(usize::from(self.0)).map_or("?", |r| r.0)
    }

    pub fn offset(self) -> u64 {
        REGISTERS.get(usize::from(self.0)).map_or(u64::MAX, |r| r.1)
    }
}

/// Where a local lives, which is what keys it: a register from the instruction that first writes
/// it (decomp's usepoint), or a stack slot by its offset from the stack pointer at the function's
/// entry, where the return address is at 0 (Ghidra's `local_40` and `iStack_40` are at -0x40).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Storage {
    Register { register: Register, at: u64 },
    Stack { offset: i64 },
}

impl fmt::Display for Storage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Storage::Register { register, at } => write!(f, "{} from {at:#x}", register.name()),
            Storage::Stack { offset } => write!(f, "stack {}", signed_hex(*offset)),
        }
    }
}

/// `-0x40`, `0x8`.
pub fn signed_hex(v: i64) -> String {
    if v < 0 {
        format!("-{:#x}", v.unsigned_abs())
    } else {
        format!("{v:#x}")
    }
}

/// `-0x40` or `0x8` read back.
pub fn parse_signed(text: &str) -> Option<i64> {
    let (negative, rest) = match text.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, text),
    };
    let v = i64::try_from(parse_address(rest)?).ok()?;
    Some(if negative { -v } else { v })
}

impl Storage {
    /// The keys an entry writes it as: `{"register": "RAX", "at": "0x…"}` or `{"stack": "-0x40"}`.
    pub fn keys(&self) -> Map<String, Value> {
        let mut out = Map::new();
        match self {
            Storage::Register { register, at } => {
                out.insert("register".into(), Value::from(register.name()));
                out.insert("at".into(), Value::from(format!("{at:#x}")));
            }
            Storage::Stack { offset } => {
                out.insert("stack".into(), Value::from(signed_hex(*offset)));
            }
        }
        out
    }

    /// The storage an entry's keys name, or why they name none.
    pub fn of(entry: &Map<String, Value>) -> Result<Storage, String> {
        let text = |k: &str| entry.get(k).and_then(Value::as_str);
        match (text("register"), text("stack")) {
            (Some(r), None) => {
                let register = Register::named(r).ok_or_else(|| {
                    format!(
                        "{r:?} is no register a local is kept in: one of {}",
                        REGISTERS.iter().map(|r| r.0).collect::<Vec<_>>().join(", ")
                    )
                })?;
                let at = text("at").and_then(parse_address).ok_or(
                    "a register's local names `at`, the address of the instruction that first \
                     writes it: a register holds many values in one function",
                )?;
                Ok(Storage::Register { register, at })
            }
            (None, Some(s)) => {
                if entry.contains_key("at") {
                    return Err("a stack slot is one value in the whole function: no `at`".into());
                }
                parse_signed(s)
                    .map(|offset| Storage::Stack { offset })
                    .ok_or_else(|| format!("{s:?} is not an offset: -0x40, 0x8"))
            }
            (Some(_), Some(_)) => Err("a local is in a register or on the stack, not both".into()),
            (None, None) => {
                Err("a local names its storage: `register` and `at`, or `stack`".into())
            }
        }
    }
}

impl serde::Serialize for Storage {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        Value::Object(self.keys()).serialize(s)
    }
}

impl<'de> serde::Deserialize<'de> for Storage {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Storage, D::Error> {
        let v = Map::<String, Value>::deserialize(d)?;
        if let Some(k) = v
            .keys()
            .find(|k| !["register", "at", "stack"].contains(&k.as_str()))
        {
            return Err(serde::de::Error::custom(format!(
                "a storage has no key {k:?}"
            )));
        }
        Storage::of(&v).map_err(serde::de::Error::custom)
    }
}

// --- what a file says, read ----------------------------------------------------------------------

/// A local's name, and its type as names/ spells types, where the person gave one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Local {
    pub function: u64,
    pub storage: Storage,
    pub name: String,
    pub ty: Option<String>,
}

/// A field of a global structure: its offset from the structure's first byte, its size, its name,
/// and its type where the person gave one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobalField {
    pub offset: u64,
    pub size: u64,
    pub name: String,
    pub ty: Option<String>,
}

/// A structure a person laid over `[at, at + size)` of the image's data, or a plain scalar
/// global there (ps4-abi ABI-136.9): one value, its name in `structure`, its type in `ty` where given, no
/// fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Global {
    /// The structure's name, or the scalar's.
    pub structure: String,
    pub at: u64,
    pub size: u64,
    pub fields: Vec<GlobalField>,
    /// A scalar: an entry keyed by `name` rather than `structure`.
    pub scalar: bool,
    /// A scalar's type, as names/ spells types.
    pub ty: Option<String>,
}

impl Global {
    pub fn contains(&self, address: u64) -> bool {
        self.at <= address && address < self.at.saturating_add(self.size)
    }

    /// The field `address` lies in.
    pub fn field_at(&self, address: u64) -> Option<&GlobalField> {
        let offset = address.checked_sub(self.at)?;
        self.fields
            .iter()
            .find(|f| f.offset <= offset && offset < f.offset.saturating_add(f.size))
    }
}

/// A structure of this image a local may be typed as (ps4-abi ABI-166): its name, its size and its fields,
/// laid out as a global structure's are, at no address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageStructure {
    pub name: String,
    pub size: u64,
    pub fields: Vec<GlobalField>,
}

/// A person's prototype of an unexported function (ATL-39): its return type and its parameters,
/// each a type as names/ spells types and a name. It rides on the function's entry, keyed like
/// its name by the address, for this image only, and reaches no header (decision-38).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Prototype {
    pub returns: String,
    /// Each parameter's type and name, in order; none is `(void)`.
    pub params: Vec<(String, String)>,
}

impl Prototype {
    /// The prototype a function entry gives, where it gives a return type and every parameter is
    /// well formed; `None` where it gives none.
    pub fn of(entry: &Map<String, Value>) -> Option<Prototype> {
        let returns = entry.get("returns")?.as_str()?.trim().to_string();
        let params = items(entry, "params")
            .iter()
            .map(|p| {
                Some((
                    p.get("type")?.as_str()?.trim().to_string(),
                    p.get("name")?.as_str()?.trim().to_string(),
                ))
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Prototype { returns, params })
    }

    /// Its keys as an entry writes them: `returns`, and `params` where it has any.
    pub fn keys(&self) -> Map<String, Value> {
        let mut out = Map::new();
        out.insert("returns".into(), Value::from(self.returns.as_str()));
        if !self.params.is_empty() {
            let params = self
                .params
                .iter()
                .map(|(ty, name)| serde_json::json!({"name": name, "type": ty}))
                .collect();
            out.insert("params".into(), Value::Array(params));
        }
        out
    }

    /// As C declares it, under `name`: `int32_t f(void *fn, int32_t x)`, `void f(void)`.
    pub fn declared(&self, name: &str) -> String {
        let params = if self.params.is_empty() {
            "void".to_string()
        } else {
            self.params
                .iter()
                .map(|(ty, n)| join_declarator(ty, n))
                .collect::<Vec<_>>()
                .join(", ")
        };
        format!("{}({params})", join_declarator(&self.returns, name))
    }
}

/// A type and a name as C writes them: `char *p`, `int x`.
fn join_declarator(ty: &str, name: &str) -> String {
    let ty = ty.trim();
    if ty.ends_with('*') {
        format!("{ty}{name}")
    } else {
        format!("{ty} {name}")
    }
}

/// What a file says, as the decompiler applies it: every well-formed entry, whatever else is
/// wrong with the file. Whether to apply it at all is [`for_image`]'s.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Annotations {
    /// Address → name of each unexported function.
    pub labels: BTreeMap<u64, String>,
    /// Address → prototype of each unexported function a person typed (ATL-39).
    pub prototypes: BTreeMap<u64, Prototype>,
    pub locals: Vec<Local>,
    pub globals: Vec<Global>,
    pub structures: Vec<ImageStructure>,
}

impl Annotations {
    /// The structure laid over `address`.
    pub fn global_at(&self, address: u64) -> Option<&Global> {
        self.globals.iter().find(|g| g.contains(address))
    }

    pub fn of(doc: &Map<String, Value>) -> Annotations {
        let labels = items(doc, "functions")
            .iter()
            .filter_map(|l| {
                let address = parse_address(l.get("address")?.as_str()?)?;
                Some((address, l.get("name")?.as_str()?.to_string()))
            })
            .collect();
        let prototypes = items(doc, "functions")
            .iter()
            .filter_map(|l| {
                let o = l.as_object()?;
                let address = parse_address(o.get("address")?.as_str()?)?;
                o.get("name")?.as_str()?;
                Some((address, Prototype::of(o)?))
            })
            .collect();
        let locals = items(doc, "locals")
            .iter()
            .filter_map(|l| {
                let o = l.as_object()?;
                Some(Local {
                    function: parse_address(o.get("function")?.as_str()?)?,
                    storage: Storage::of(o).ok()?,
                    name: o.get("name")?.as_str()?.to_string(),
                    ty: o.get("type").and_then(Value::as_str).map(str::to_string),
                })
            })
            .collect();
        let globals = items(doc, "globals")
            .iter()
            .filter_map(|g| {
                let o = g.as_object()?;
                let fields = fields_of(o);
                let scalar = is_scalar(o);
                let name = o.get(if scalar { "name" } else { "structure" })?;
                Some(Global {
                    structure: name.as_str()?.to_string(),
                    at: parse_address(o.get("at")?.as_str()?)?,
                    size: o.get("size")?.as_u64().filter(|s| *s > 0)?,
                    fields,
                    scalar,
                    ty: if scalar {
                        o.get("type").and_then(Value::as_str).map(str::to_string)
                    } else {
                        None
                    },
                })
            })
            .collect();
        let structures = items(doc, "structures")
            .iter()
            .filter_map(|e| {
                let o = e.as_object()?;
                Some(ImageStructure {
                    name: o.get("name")?.as_str()?.to_string(),
                    size: o.get("size")?.as_u64().filter(|s| *s > 0)?,
                    fields: fields_of(o),
                })
            })
            .collect();
        Annotations {
            labels,
            prototypes,
            locals,
            globals,
            structures,
        }
    }

    /// The image structure named `name`: `rng_req`, or `struct rng_req`.
    pub fn structure(&self, name: &str) -> Option<&ImageStructure> {
        let name = name.trim().strip_prefix("struct ").unwrap_or(name.trim());
        self.structures.iter().find(|s| s.name == name)
    }

    /// The locals of the function at `function`.
    pub fn locals_of(&self, function: u64) -> impl Iterator<Item = &Local> {
        self.locals.iter().filter(move |l| l.function == function)
    }
}

/// The sha256 a file says its image has.
/// The well-formed fields of a structure entry, a global's or an image structure's.
fn fields_of(o: &Map<String, Value>) -> Vec<GlobalField> {
    items(o, "fields")
        .iter()
        .filter_map(|f| {
            Some(GlobalField {
                offset: f["offset"].as_u64()?,
                size: f["size"].as_u64().filter(|s| *s > 0)?,
                name: f["name"].as_str()?.to_string(),
                ty: f["type"].as_str().map(str::to_string),
            })
        })
        .collect()
}

pub fn sha256_of(doc: &Map<String, Value>) -> Option<&str> {
    doc.get("image")?.get("sha256")?.as_str()
}

/// What `doc` says, where it is for the image whose bytes hash to `sha256`; else why it is refused,
/// and then nothing of it applies (ps4-abi decision-38).
pub fn for_image(doc: &Map<String, Value>, sha256: &str) -> Result<Annotations, String> {
    match sha256_of(doc) {
        Some(s) if s == sha256 => Ok(Annotations::of(doc)),
        Some(s) => Err(format!(
            "its sha256 {s} is not this image's {sha256}: an address in it would land on another \
             instruction, so nothing of it is applied (decision-38)"
        )),
        None => Err("it names no image sha256: nothing of it is applied (decision-38)".into()),
    }
}

// --- the file format -----------------------------------------------------------------------------

fn items<'v>(doc: &'v Map<String, Value>, key: &str) -> &'v [Value] {
    doc.get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// The document a file that does not exist yet starts as: the image it is for, and nothing named.
pub fn empty(library: &str, image_path: &str, sha256: &str) -> Map<String, Value> {
    let mut doc = Map::new();
    doc.insert("schema".into(), Value::from(SCHEMA));
    doc.insert("library".into(), Value::from(library));
    doc.insert(
        "image".into(),
        serde_json::json!({"path": image_path, "sha256": sha256}),
    );
    doc
}

/// The comment a new file opens with.
pub fn default_preamble(library: &str) -> String {
    format!(
        "# A person's names for {library}'s code, read in the decompiler. WRITTEN BY A PERSON.\n# \
         ⚠ They hold for the one image whose sha256 is below, and reach no header (decision-38).\n"
    )
}

/// A file: `key: <JSON>` at the top, and under `functions:`, `locals:` and `globals:` one JSON
/// object per line, `- {...}`. Comments and blank lines are kept only above the first key (the
/// preamble): a comment anywhere else is refused, since a save would not keep it — a `note` does.
pub fn read(text: &str) -> Result<Map<String, Value>, FormatError> {
    let mut doc = Map::new();
    let mut section: Option<&str> = None;
    let mut started = false;
    for (n, line) in text.lines().enumerate() {
        let error = |why: &str| FormatError {
            line: n + 1,
            text: line.to_string(),
            why: why.to_string(),
        };
        let blank = line.trim().is_empty();
        if blank || line.trim_start().starts_with('#') {
            if started && !blank {
                return Err(error(
                    "a comment below the first key is not kept by a save: write a \"note\"",
                ));
            }
            continue;
        }
        started = true;
        if let Some(s) = line.strip_suffix(':').filter(|s| SECTIONS.contains(s)) {
            let s = SECTIONS.iter().copied().find(|x| *x == s).unwrap_or("");
            if doc.contains_key(s) {
                return Err(error("a section appears twice"));
            }
            doc.insert(s.into(), Value::Array(Vec::new()));
            section = Some(s);
        } else if let Some(body) = line.strip_prefix("- ") {
            let s = section.ok_or_else(|| error("a list item outside a section"))?;
            let body = body.trim();
            if !body.starts_with('{') {
                return Err(error("an entry is one JSON object on one line: - {...}"));
            }
            let value: Value = serde_json::from_str(body).map_err(|e| error(&e.to_string()))?;
            if let Some(list) = doc.get_mut(s).and_then(Value::as_array_mut) {
                list.push(value);
            }
        } else if line.starts_with(' ') {
            return Err(error(
                "this format has no indentation: an entry is one line",
            ));
        } else {
            let (key, value) = line
                .split_once(": ")
                .ok_or_else(|| error("a line is `key: <JSON>`, a section, or `- {...}`"))?;
            if doc.contains_key(key) {
                return Err(error("a key appears twice"));
            }
            let value: Value = serde_json::from_str(value).map_err(|e| error(&e.to_string()))?;
            doc.insert(key.to_string(), value);
            section = None;
        }
    }
    Ok(doc)
}

/// The comment lines and blank lines above a file's first key.
pub fn preamble(text: &str) -> String {
    names::preamble(text)
}

/// The order entries are written in: by address; locals by function, then storage.
fn order(section: &str, v: &Value) -> (u64, Option<Storage>, String) {
    let at = |k: &str| v[k].as_str().and_then(parse_address).unwrap_or(u64::MAX);
    match section {
        "functions" => (at("address"), None, String::new()),
        "structures" => (0, None, v["name"].as_str().unwrap_or("").to_string()),
        "locals" => (
            at("function"),
            v.as_object().and_then(|o| Storage::of(o).ok()),
            v["name"].as_str().unwrap_or("").to_string(),
        ),
        _ => (at("at"), None, String::new()),
    }
}

/// `doc` as its file, after `preamble`: the top keys, then each non-empty section in order, each
/// entry one line, entries sorted. What [`read`] reads back unchanged.
pub fn write(doc: &Map<String, Value>, preamble: &str) -> String {
    let mut out = String::from(preamble);
    let one = |v: &Value| serde_json::to_string(v).unwrap_or_default();
    for key in ["schema", "library", "image"] {
        if let Some(v) = doc.get(key) {
            out.push_str(&format!("{key}: {}\n", one(v)));
        }
    }
    for (key, v) in doc {
        if !TOP_KEYS.contains(&key.as_str()) {
            out.push_str(&format!("{key}: {}\n", one(v)));
        }
    }
    for section in SECTIONS {
        let mut list: Vec<&Value> = items(doc, section).iter().collect();
        if list.is_empty() {
            continue;
        }
        list.sort_by_key(|v| order(section, v));
        out.push_str(&format!("\n{section}:\n"));
        for v in list {
            out.push_str(&format!("- {}\n", one(v)));
        }
    }
    out
}

// --- the check ----------------------------------------------------------------------------------

/// What `check` says of a file: its contradictions, and what waits for a measurement (exit 0).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub faults: Vec<Fault>,
    pub pending: Vec<Fault>,
}

// The names check's collector, with what an annotations entry adds to it.
impl Faults {
    fn name(&mut self, at: &str, entry: &Map<String, Value>) -> Option<String> {
        match entry.get("name").and_then(Value::as_str) {
            Some(n) if is_c_identifier(n) => Some(n.to_string()),
            other => {
                self.add(
                    at,
                    "bad-name",
                    format!(
                        "{} is not a C identifier",
                        other.map_or("no name".into(), |n| format!("{n:?}"))
                    ),
                );
                None
            }
        }
    }

    fn address(&mut self, at: &str, entry: &Map<String, Value>, key: &str) -> Option<u64> {
        let text = entry.get(key).and_then(Value::as_str);
        let parsed = text.and_then(parse_address);
        if parsed.is_none() {
            self.add(
                format!("{at}.{key}"),
                "bad-address",
                format!(
                    "{} is not an address: \"0x\" followed by hex digits",
                    entry.get(key).unwrap_or(&Value::Null)
                ),
            );
        }
        parsed
    }

    fn ty(&mut self, at: &str, entry: &Map<String, Value>) {
        if let Some(t) = entry.get("type") {
            let ok = t.as_str().is_some_and(is_type_spelling);
            if !ok {
                self.add(
                    format!("{at}.type"),
                    "bad-type",
                    format!(
                        "{t} is not a type as names/ spells one: `int32_t`, `char *`, a structure"
                    ),
                );
            }
        }
    }

    fn sources(&mut self, at: &str, what: &str, entry: &Map<String, Value>) {
        self.0.extend(names::source_faults(at, what, entry));
    }
}

/// A type as names/ spells one: words and stars, the first a word.
fn is_type_spelling(t: &str) -> bool {
    let t = t.trim();
    // ps4-abi ABI-166: a local's array, as names/ spells a field's: `uint8_t [64]`.
    let t = atlas_shared::types::array(t).map_or(t, |(base, _)| base);
    t.chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && t.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | ' ' | '*'))
}

/// Every contradiction in an annotations file, and what waits. `measured` is the measurement of
/// the image it names, where there is one: then its library and its image are held to it, and no
/// unexported function's address may be an export's.
pub fn check(doc: &Map<String, Value>, measured: Option<&Value>) -> Report {
    let mut f = Faults::default();
    for key in doc.keys().filter(|k| !TOP_KEYS.contains(&k.as_str())) {
        f.add(
            key.as_str(),
            "unknown-key",
            format!("an annotations file has no key {key:?}"),
        );
    }
    if !doc
        .get("schema")
        .and_then(Value::as_str)
        .is_some_and(|s| atlas_format::schema::accepts(s, SCHEMA))
    {
        f.add("schema", "bad-schema", format!("the schema is {SCHEMA:?}"));
    }
    let library = doc.get("library").and_then(Value::as_str);
    if library.is_none_or(str::is_empty) {
        f.add("library", "bad-entry", "the file names its library");
    }
    match doc.get("image").and_then(Value::as_object) {
        None => f.add(
            "image",
            "bad-entry",
            "the file names its image: {\"path\": ..., \"sha256\": ...}",
        ),
        Some(image) => {
            f.unknown_keys("image", image, IMAGE_KEYS, "the image");
            let sha = image.get("sha256").and_then(Value::as_str);
            if !sha.is_some_and(|s| {
                s.len() == 64 && s.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'))
            }) {
                f.add(
                    "image.sha256",
                    "bad-sha256",
                    "the image's sha256 is 64 lowercase hex digits",
                );
            }
            let path = image.get("path").and_then(Value::as_str);
            if path.is_none_or(|p| !p.starts_with('/')) {
                f.add(
                    "image.path",
                    "bad-entry",
                    "the image's path is its console path: /system/...",
                );
            }
            if let Some(m) = measured {
                if library.is_some() && m["library"].as_str() != library {
                    f.add(
                        "library",
                        "wrong-library",
                        format!(
                            "this file names {library:?} and the measurement is of {}",
                            m["library"]
                        ),
                    );
                }
                let image = model::read::<Image>(&m["image"]).unwrap_or_default();
                let (msha, mpath) = (image.sha256.as_deref(), image.source_path.as_deref());
                if sha.is_some() && msha != sha {
                    f.add(
                        "image.sha256",
                        "image-mismatch",
                        format!(
                            "{} is not the sha256 of the image measured, {}: the file is for another build \
                             and nothing of it applies (decision-38)",
                            sha.unwrap_or(""),
                            msha.unwrap_or("none")
                        ),
                    );
                }
                if path.is_some() && mpath != path {
                    f.add(
                        "image.path",
                        "image-mismatch",
                        format!(
                            "{} is not the path of the image measured, {}",
                            path.unwrap_or(""),
                            mpath.unwrap_or("none")
                        ),
                    );
                }
            }
        }
    }
    for section in SECTIONS {
        if doc.get(*section).is_some_and(|v| !v.is_array()) {
            f.add(*section, "bad-entry", format!("{section} is a list"));
        }
    }
    let exports: BTreeMap<u64, &str> = measured
        .and_then(|m| m["functions"].as_object())
        .into_iter()
        .flatten()
        .filter_map(|(nid, r)| Some((parse_address(r["address"].as_str()?)?, nid.as_str())))
        .collect();
    check_functions(&mut f, doc, &exports);
    check_structures(&mut f, doc);
    check_locals(&mut f, doc);
    check_globals(&mut f, doc, measured.map(|m| &m["globals"]));
    Report {
        faults: f.0,
        pending: f.1,
    }
}

/// An unexported function's name: not at an export, whose name its NID forces (names/).
fn check_functions(f: &mut Faults, doc: &Map<String, Value>, exports: &BTreeMap<u64, &str>) {
    let (mut addresses, mut seen) = (BTreeSet::new(), BTreeMap::new());
    for (i, entry) in items(doc, "functions").iter().enumerate() {
        let at = format!("functions[{i}]");
        let Some(entry) = entry.as_object() else {
            f.add(
                &at,
                "bad-entry",
                "a function is {\"address\": ..., \"name\": ..., \"sources\": [...]}",
            );
            continue;
        };
        f.unknown_keys(&at, entry, FUNCTION_KEYS, "a function");
        let address = f.address(&at, entry, "address");
        if let Some(a) = address {
            if let Some(nid) = exports.get(&a) {
                f.add(
                    &at,
                    "label-at-an-export",
                    format!(
                        "{a:#x} is the export {nid}: an export is named by the name that hashes to \
                         its NID, in names/"
                    ),
                );
            }
            if !addresses.insert(a) {
                f.add(&at, "duplicate", format!("{a:#x} is named twice"));
            }
        }
        if let Some(name) = f.name(&at, entry) {
            if let Some(first) = seen.insert(name.clone(), address) {
                f.add(
                    &at,
                    "duplicate",
                    match first {
                        Some(a) => format!("{name} already names {a:#x}"),
                        None => format!("{name} names two addresses"),
                    },
                );
            }
        }
        check_prototype(f, &at, entry);
        f.sources(&at, "label", entry);
    }
}

/// An unexported function's prototype (ATL-39): a return type and parameters, each a type as
/// names/ spells one and a C identifier, no name twice; parameters come with a return type.
fn check_prototype(f: &mut Faults, at: &str, entry: &Map<String, Value>) {
    let returns = entry.get("returns");
    if let Some(r) = returns {
        if !r.as_str().is_some_and(is_type_spelling) {
            f.add(
                format!("{at}.returns"),
                "bad-type",
                format!("{r} is not a type as names/ spells one: `void`, `int32_t`, `char *`"),
            );
        }
    }
    let Some(params) = entry.get("params") else {
        return;
    };
    if returns.is_none() {
        f.add(
            format!("{at}.params"),
            "bad-entry",
            "a prototype is whole: its params come with its returns",
        );
    }
    let Some(params) = params.as_array() else {
        f.add(
            format!("{at}.params"),
            "bad-entry",
            "params is a list of {\"name\": ..., \"type\": ...}",
        );
        return;
    };
    let mut seen = BTreeSet::new();
    for (k, p) in params.iter().enumerate() {
        let here = format!("{at}.params[{k}]");
        let Some(p) = p.as_object() else {
            f.add(
                &here,
                "bad-entry",
                "a parameter is {\"name\": ..., \"type\": ...}",
            );
            continue;
        };
        f.unknown_keys(&here, p, PARAM_KEYS, "a parameter");
        let ty = p.get("type").and_then(Value::as_str);
        if !ty.is_some_and(|t| is_type_spelling(t) && t.trim() != "void") {
            f.add(
                format!("{here}.type"),
                "bad-type",
                format!(
                    "{} is not a parameter's type as names/ spells one: `int32_t`, `char *`",
                    p.get("type").unwrap_or(&Value::Null)
                ),
            );
        }
        if let Some(name) = f.name(&here, p) {
            if !seen.insert(name.clone()) {
                f.add(&here, "duplicate", format!("{name} names two parameters"));
            }
        }
    }
}

fn check_locals(f: &mut Faults, doc: &Map<String, Value>) {
    let mut storages = BTreeSet::new();
    let mut names_in = BTreeSet::new();
    let structures: BTreeMap<String, u64> = Annotations::of(doc)
        .structures
        .into_iter()
        .map(|s| (s.name, s.size))
        .collect();
    // Per function, the stack range each typed local covers (ps4-abi ABI-166).
    let mut stack: BTreeMap<u64, Vec<(i64, i64, String)>> = BTreeMap::new();
    for (i, entry) in items(doc, "locals").iter().enumerate() {
        let at = format!("locals[{i}]");
        let Some(entry) = entry.as_object() else {
            f.add(
                &at,
                "bad-entry",
                "a local is {\"function\": ..., \"stack\": ..., \"name\": ..., \"sources\": [...]}",
            );
            continue;
        };
        f.unknown_keys(&at, entry, LOCAL_KEYS, "a local");
        let function = f.address(&at, entry, "function");
        let storage = match Storage::of(entry) {
            Ok(s) => Some(s),
            Err(why) => {
                f.add(&at, "bad-storage", why);
                None
            }
        };
        if let (Some(func), Some(s)) = (function, storage) {
            if !storages.insert((func, s)) {
                f.add(
                    &at,
                    "duplicate",
                    format!("the local at {s} of {func:#x} is named twice"),
                );
            }
        }
        if let (Some(func), Some(name)) = (function, f.name(&at, entry)) {
            if !names_in.insert((func, name.clone())) {
                f.add(
                    &at,
                    "duplicate",
                    format!("{name} names two locals of {func:#x}"),
                );
            }
        }
        f.ty(&at, entry);
        let ty = entry.get("type").and_then(Value::as_str);
        if let Some(t) = ty {
            let text = t.trim();
            let base = atlas_shared::types::array(text)
                .map_or(text, |(b, _)| b)
                .trim_end_matches(['*', ' ']);
            if let Some(tag) = base.strip_prefix("struct ") {
                if !structures.contains_key(tag.trim()) {
                    f.add(
                        format!("{at}.type"),
                        "unknown-structure",
                        format!("no structure of this file is named {}", tag.trim()),
                    );
                }
            }
        }
        // ps4-abi ABI-166: two stack locals of one function that overlap give decomp no C at all.
        if let (Some(func), Some(Storage::Stack { offset }), Some(t)) = (function, storage, ty) {
            let tagless: BTreeMap<String, u64> = structures
                .iter()
                .flat_map(|(n, s)| [(n.clone(), *s), (format!("struct {n}"), *s)])
                .collect();
            if let Some(size) =
                atlas_shared::types::type_size(t, &tagless).and_then(|s| i64::try_from(s).ok())
            {
                let name = entry.get("name").and_then(Value::as_str).unwrap_or("?");
                let taken = stack.entry(func).or_default();
                if let Some((_, _, other)) = taken
                    .iter()
                    .find(|(a, b, _)| offset < *b && *a < offset + size)
                {
                    f.add(
                        &at,
                        "overlap",
                        format!(
                            "{name} at {} ({size} bytes) overlaps {other} of {func:#x}: decomp gives                              no C for a function whose forced locals overlap",
                            signed_hex(offset)
                        ),
                    );
                }
                taken.push((offset, offset + size, name.to_string()));
            }
        }
        f.sources(&at, "local", entry);
    }
}

/// An image structure (ps4-abi ABI-166): a C identifier, a size above 0, and fields as a global
/// structure's, ascending, not overlapping, inside its size.
fn check_structures(f: &mut Faults, doc: &Map<String, Value>) {
    let mut seen = BTreeSet::new();
    for (i, entry) in items(doc, "structures").iter().enumerate() {
        let at = format!("structures[{i}]");
        let Some(entry) = entry.as_object() else {
            f.add(
                &at,
                "bad-entry",
                "a structure is {\"name\": ..., \"size\": ..., \"fields\": [...], \"sources\": [...]}",
            );
            continue;
        };
        f.unknown_keys(&at, entry, STRUCTURE_KEYS, "a structure");
        if let Some(n) = f.name(&at, entry) {
            if !seen.insert(n.clone()) {
                f.add(&at, "duplicate", format!("{n} names two structures"));
            }
        }
        let size = entry.get("size").and_then(Value::as_u64).filter(|s| *s > 0);
        if size.is_none() {
            f.add(
                format!("{at}.size"),
                "bad-size",
                "a structure's size is a count of bytes, above 0",
            );
        }
        check_fields(f, &at, entry, size);
        f.sources(&at, "structure", entry);
    }
}

/// A global structure over an address range of the image's data, its fields by offset. Held here
/// to its own shape, and to the measured accesses to its range (ps4-abi ABI-152) by
/// [`check_global_against`].
fn check_globals(f: &mut Faults, doc: &Map<String, Value>, accesses: Option<&Value>) {
    let mut ranges: Vec<(u64, u64, String)> = Vec::new();
    for (i, entry) in items(doc, "globals").iter().enumerate() {
        let at = format!("globals[{i}]");
        let Some(entry) = entry.as_object() else {
            f.add(
                &at,
                "bad-entry",
                "a global is {\"structure\": ..., \"at\": ..., \"size\": ..., \"fields\": [...]}",
            );
            continue;
        };
        f.unknown_keys(&at, entry, GLOBAL_KEYS, "a global");
        // A structure is keyed by `structure`; a plain scalar by `name`, with an optional `type`
        // and no fields (ps4-abi ABI-136.9).
        let scalar = is_scalar(entry);
        if entry.contains_key("structure") && entry.contains_key("name") {
            f.add(
                &at,
                "bad-entry",
                "a global is a structure (`structure`) or a scalar (`name`), never both",
            );
        }
        if !scalar && entry.contains_key("type") {
            f.add(
                format!("{at}.type"),
                "bad-entry",
                "a structure's type is its name: only a scalar (`name`) has a `type`",
            );
        }
        if scalar && entry.contains_key("fields") {
            f.add(
                format!("{at}.fields"),
                "bad-entry",
                "a scalar is one value and has no fields: lay a structure (`structure`) instead",
            );
        }
        let key = if scalar { "name" } else { "structure" };
        let name = entry.get(key).and_then(Value::as_str);
        if !name.is_some_and(is_c_identifier) {
            f.add(
                &at,
                "bad-name",
                format!(
                    "{} is not a C identifier",
                    entry.get(key).unwrap_or(&Value::Null)
                ),
            );
        }
        if scalar {
            f.ty(&at, entry);
        }
        let start = f.address(&at, entry, "at");
        let size = entry.get("size").and_then(Value::as_u64).filter(|s| *s > 0);
        if size.is_none() {
            f.add(
                format!("{at}.size"),
                "bad-size",
                "a global's size is a count of bytes, above 0",
            );
        }
        if let (Some(s), Some(n)) = (start, size) {
            if let Some((_, _, other)) = ranges.iter().find(|(a, b, _)| s < *b && *a < s + n) {
                f.add(
                    &at,
                    "overlap",
                    format!("[{s:#x}, {:#x}) overlaps {other}", s + n),
                );
            }
            ranges.push((s, s + n, name.unwrap_or("?").to_string()));
        }
        check_fields(f, &at, entry, size);
        f.sources(&at, if scalar { "scalar" } else { "structure" }, entry);
        let held = check_global_against(&at, entry, accesses);
        f.0.extend(held.faults);
        f.1.extend(held.pending);
    }
}

/// A structure's fields, a global's or an image structure's: ascending, not overlapping, inside
/// `size`, each named once and sourced.
fn check_fields(f: &mut Faults, at: &str, entry: &Map<String, Value>, size: Option<u64>) {
    let mut end = 0;
    let mut seen = BTreeSet::new();
    for (j, field) in items(entry, "fields").iter().enumerate() {
        let fat = format!("{at}.fields[{j}]");
        let Some(field) = field.as_object() else {
            f.add(
                &fat,
                "bad-entry",
                "a field is {\"offset\": ..., \"size\": ..., \"name\": ...}",
            );
            continue;
        };
        f.unknown_keys(&fat, field, FIELD_KEYS, "a field");
        let (offset, width) = (
            field.get("offset").and_then(Value::as_u64),
            field.get("size").and_then(Value::as_u64).filter(|s| *s > 0),
        );
        match (offset, width) {
            (Some(o), Some(w)) => {
                if o < end {
                    f.add(
                        &fat,
                        "overlap",
                        format!("offset {o} is inside the field before it"),
                    );
                }
                if size.is_some_and(|n| o + w > n) {
                    f.add(
                        &fat,
                        "outside",
                        format!("[{o}, {}) is past the structure's size", o + w),
                    );
                }
                end = o + w;
            }
            _ => f.add(
                &fat,
                "bad-offset",
                "a field has an offset and a size above 0, in bytes",
            ),
        }
        if let Some(n) = f.name(&fat, field) {
            if !seen.insert(n.clone()) {
                f.add(&fat, "duplicate", format!("{n} names two fields"));
            }
        }
        f.ty(&fat, field);
        f.sources(&fat, "field", field);
    }
}

/// The code of an access that begins inside a scalar global (ps4-abi ABI-136.9).
pub const ACCESS_INSIDE_A_SCALAR: &str = "access-inside-a-scalar";

/// Whether a global entry is a plain scalar: keyed by `name`, with no `structure` (ps4-abi ABI-136.9).
pub fn is_scalar(entry: &Map<String, Value>) -> bool {
    !entry.contains_key("structure") && entry.contains_key("name")
}

/// Every measured access that touches `[start, end)` of the image's data, from `globals` (ps4-abi ABI-152's
/// `globals` of measured/<lib>.json): the address it begins at, and the access as measured.
pub fn accesses_touching(globals: &Value, start: u64, end: u64) -> Vec<(u64, &Value)> {
    let mut out = Vec::new();
    for a in globals["addresses"].as_array().into_iter().flatten() {
        let Some(address) = a["address"].as_str().and_then(parse_address) else {
            continue;
        };
        for access in a["accesses"].as_array().into_iter().flatten() {
            let last = address.saturating_add(access["width"].as_u64().unwrap_or(1).max(1));
            if address < end && start < last {
                out.push((address, access));
            }
        }
    }
    out
}

/// A global structure held to the measured accesses to its range (ps4-abi ABI-152), by the rules a layout
/// of names/ is held to its accesses (ps4-abi decision-21, `names::access_starts`, `names::crosses_field`):
/// every field begins where an access began, no access crosses a field's boundary, no access runs
/// across the range's edge, and a range no access touches is no structure of this image. With no
/// measurement (`globals` `None`), nothing is held.
pub fn check_global_against(
    at: &str,
    global: &Map<String, Value>,
    globals: Option<&Value>,
) -> Report {
    let mut f = Faults::default();
    let start = global
        .get("at")
        .and_then(Value::as_str)
        .and_then(parse_address);
    let size = global
        .get("size")
        .and_then(Value::as_u64)
        .filter(|s| *s > 0);
    let (Some(globals), Some(start), Some(size)) = (globals, start, size) else {
        return Report::default();
    };
    let end = start.saturating_add(size);
    let scalar = is_scalar(global);
    let structure = global
        .get(if scalar { "name" } else { "structure" })
        .and_then(Value::as_str)
        .unwrap_or("this structure");
    // The accesses as a layout's are: offsets from the structure's first byte. One whose width is
    // unknown (an address taken) is of width 0, which begins where it is and crosses nothing.
    let mut inside = Vec::new();
    for (address, access) in accesses_touching(globals, start, end) {
        let Some(access) = model::read::<GlobalAccess>(access) else {
            continue;
        };
        let width = access.width.flatten();
        let last = address.saturating_add(width.unwrap_or(0));
        if address < start || last > end {
            f.add(
                at,
                "access-across-the-range",
                format!(
                    "the {}-byte {} at {address:#x} (instruction {}) runs across an edge of \
                     [{start:#x}, {end:#x}): a structure's range holds each access to it whole",
                    width.unwrap_or(0),
                    access.access,
                    access.at,
                ),
            );
            continue;
        }
        inside.push(Access {
            access: access.access,
            offset: i64::try_from(address - start).unwrap_or(i64::MAX),
            width: width.unwrap_or(0),
            at: Some(access.at),
            ..Access::default()
        });
    }
    if inside.is_empty() && f.0.is_empty() {
        f.add(
            at,
            "no-access-in-range",
            format!(
                "no measured access touches [{start:#x}, {end:#x}) (ABI-152): {structure} would \
                 name bytes this image's code is not seen to use"
            ),
        );
    }
    let starts: BTreeSet<u64> = names::access_starts(&inside)
        .into_iter()
        .map(|(o, _)| o)
        .collect();
    let shown = |a: &Access| a.at.clone().unwrap_or_else(|| "?".into());
    // A scalar is one value: it begins where an access began, and every access to it begins there
    // too; an access inside it makes it a structure (ps4-abi ABI-136.9).
    if scalar && f.0.is_empty() && !inside.is_empty() {
        if !starts.contains(&0) {
            f.add(
                at,
                names::FIELD_NOT_AT_AN_ACCESS_START,
                format!(
                    "{}: the scalar {structure} at {start:#x} begins where no access began",
                    names::not_at_an_access_start(0)
                ),
            );
        }
        for access in &inside {
            let offset = access.offset;
            if offset != 0 {
                f.add(
                    at,
                    ACCESS_INSIDE_A_SCALAR,
                    format!(
                        "the {} at +{offset} (instruction {}) begins inside the scalar \
                         {structure}: a scalar is one value, and a range accessed inside is a \
                         structure",
                        access.access,
                        shown(access),
                    ),
                );
            }
        }
    }
    for (j, field) in items(global, "fields").iter().enumerate() {
        let (Some(offset), Some(width)) = (
            field["offset"].as_u64(),
            field["size"].as_u64().filter(|s| *s > 0),
        ) else {
            continue;
        };
        let name = field["name"].as_str().unwrap_or("?");
        let fat = format!("{at}.fields[{j}] ({name})");
        if !starts.contains(&offset) {
            f.add(
                &fat,
                names::FIELD_NOT_AT_AN_ACCESS_START,
                format!(
                    "{}: {:#x} stays unnamed until an access begins there",
                    names::not_at_an_access_start(offset),
                    start + offset
                ),
            );
        }
        for access in &inside {
            if let Some((o, w)) = names::crosses_field(offset, offset + width, access) {
                f.add(
                    &fat,
                    "access-across-fields",
                    format!(
                        "the {w}-byte {} at +{o} (instruction {}) crosses a boundary of {name}, \
                         [{offset}, {}): a field holds each access to it whole, as a layout's \
                         does",
                        access.access,
                        shown(access),
                        offset + width
                    ),
                );
            }
        }
    }
    Report {
        faults: f.0,
        pending: f.1,
    }
}
