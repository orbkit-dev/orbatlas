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
use crate::stepped::{self, Stepped};

pub const SCHEMA: &str = "orbatlas-annotations/1";
/// The data directory, at the repository's root.
pub const DIR: &str = "annotations";

const TOP_KEYS: &[&str] = &["schema", "library", "image"];
const IMAGE_KEYS: &[&str] = &["path", "sha256"];
const SECTIONS: &[&str] = crate::entries::ANNOTATION_SECTION_KEYS;
/// An image structure (ps4-abi ABI-166): a type of this image, laid out, at no address.
const STRUCTURE_KEYS: &[&str] = &[
    "id",
    "previous_ids",
    "kind",
    "name",
    "size",
    "fields",
    "sources",
    "note",
];
const FUNCTION_KEYS: &[&str] = &[
    "address", "name", "returns", "params", "doc", "sources", "note",
];
/// A parameter of an unexported function's prototype (ATL-39).
const PARAM_KEYS: &[&str] = &["name", "type"];
const LOCAL_KEYS: &[&str] = &[
    "function", "register", "at", "stack", "from", "to", "name", "type", "sources", "note",
];
/// A global: a scalar (`name`, `type`?, `at`, `size`), or an instance of a structure of the file
/// (`name`, `type`, `at`, `count`?, ATL-40). `structure` and `fields` are today's inline form's,
/// which [`read`] migrates ([`migrate`]); an entry left with them is one that could not be.
const GLOBAL_KEYS: &[&str] = &[
    "structure",
    "name",
    "type",
    "at",
    "size",
    "count",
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
///
/// ATL-45: several register locals of one function may share a name, each a definition of the
/// one variable a person split out; and a stack slot's `range` (`from`, `to`: the first and the
/// last instruction of it, inclusive) names the slot between them only, for the display: decomp
/// is never told a range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Local {
    pub function: u64,
    pub storage: Storage,
    pub name: String,
    pub ty: Option<String>,
    pub range: Option<(u64, u64)>,
}

impl Local {
    /// The range of a stack slot an entry names (ATL-45): `from` and `to`, where it gives both.
    pub fn range_of(entry: &Map<String, Value>) -> Option<(u64, u64)> {
        let at = |k: &str| entry.get(k).and_then(Value::as_str).and_then(parse_address);
        Some((at("from")?, at("to")?))
    }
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

/// A global of the image's data a person named (ATL-40): an instance of a structure of the file
/// (or an array of `count` of them) over `[at, at + size)`, or a plain scalar there (ps4-abi
/// ABI-136.9), one value, its type in `ty` where given, no fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Global {
    /// The variable's own name: what the C shows (`trcmem_avail.name`).
    pub name: String,
    /// An instance's structure, the type it is of; a scalar's name.
    pub structure: String,
    pub at: u64,
    /// The whole range: the structure's size times `count`; a scalar's own size.
    pub size: u64,
    /// The structure's fields, offsets from an element's first byte; none for a scalar.
    pub fields: Vec<GlobalField>,
    /// A scalar: an entry with its own `size` and no structure.
    pub scalar: bool,
    /// A scalar's type, as names/ spells types.
    pub ty: Option<String>,
    /// How many structures lie one after the other from `at`: 1 for one instance (and a scalar).
    pub count: u64,
}

impl Global {
    /// A plain scalar global: `name` over `[at, at + size)`, of type `ty` where given.
    pub fn scalar(name: &str, at: u64, size: u64, ty: Option<String>) -> Global {
        Global {
            name: name.to_string(),
            structure: name.to_string(),
            at,
            size,
            fields: Vec::new(),
            scalar: true,
            ty,
            count: 1,
        }
    }

    pub fn contains(&self, address: u64) -> bool {
        self.at <= address && address < self.at.saturating_add(self.size)
    }

    /// One element's size: the structure's (a scalar's own).
    pub fn element(&self) -> u64 {
        (self.size / self.count.max(1)).max(1)
    }

    /// Where `address` lies: the element it is in and its offset in that element.
    pub fn place(&self, address: u64) -> Option<(u64, u64)> {
        let offset = address.checked_sub(self.at).filter(|o| *o < self.size)?;
        Some((offset / self.element(), offset % self.element()))
    }

    /// The field `address` lies in, of whichever element holds it.
    pub fn field_at(&self, address: u64) -> Option<&GlobalField> {
        let (_, offset) = self.place(address)?;
        self.fields
            .iter()
            .find(|f| f.offset <= offset && offset < f.offset.saturating_add(f.size))
    }
}

/// A structure of this image a local may be typed as (ps4-abi ABI-166): its name, its size and its fields,
/// laid out as a global structure's are, at no address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageStructure {
    /// Required persistent identity within this annotations file.
    pub id: String,
    pub union: bool,
    pub name: String,
    /// Its size in bytes: the one given, else as far as its fields reach (0 with none).
    pub size: u64,
    /// Whether its size is given; a structure a global points to may have none yet (owner,
    /// 2026-10-16), its fields saying how far it reaches.
    pub sized: bool,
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
        if crate::described::has_signature(&self.returns) {
            // The function's list stands with its name, inside the type it returns.
            return join_declarator(&self.returns, &format!("{name}({params})"));
        }
        format!("{}({params})", join_declarator(&self.returns, name))
    }
}

/// A type and a name as C writes them: `char *p`, `int x`.
fn join_declarator(ty: &str, name: &str) -> String {
    let ty = ty.trim();
    if crate::described::has_signature(ty) {
        return crate::described::declare(ty, Some(name));
    }
    if let Some(open) = ty
        .find('[')
        .filter(|_| atlas_shared::types::array(ty).is_some())
    {
        format!("{} {name}{}", ty[..open].trim_end(), &ty[open..])
    } else if ty.ends_with('*') {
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
    /// Each entry left out of the others for its name, which is no C identifier (atl-107.75): what
    /// it names, and the name with every control character escaped.
    pub misnamed: Vec<String>,
}

impl Annotations {
    /// The structure laid over `address`.
    pub fn global_at(&self, address: u64) -> Option<&Global> {
        self.globals.iter().find(|g| g.contains(address))
    }

    pub fn of(doc: &Map<String, Value>) -> Annotations {
        // Today's inline form, where a document did not come through `read`: read as it migrates.
        if needs_migration(doc) {
            let mut d = doc.clone();
            migrate(&mut d);
            if d != *doc {
                return Annotations::of(&d);
            }
        }
        let mut misnamed = Vec::new();
        let mut named = |what: String, name: &str| {
            let ok = is_c_identifier(name);
            if !ok {
                misnamed.push(format!("{what}: {name:?} is not a C identifier"));
            }
            ok
        };
        let labels = items(doc, "functions")
            .iter()
            .filter_map(|l| {
                let address = parse_address(l.get("address")?.as_str()?)?;
                Some((address, l.get("name")?.as_str()?.to_string()))
            })
            .filter(|(at, name)| named(format!("the name of the function at {at:#x}"), name))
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
                    range: Local::range_of(o),
                })
            })
            .filter(|l| {
                let what = format!("the local at {} of {:#x}", l.storage, l.function);
                named(what, &l.name)
            })
            .collect();
        let structures: Vec<ImageStructure> = items(doc, "structures")
            .iter()
            .filter_map(|e| {
                let o = e.as_object()?;
                let fields = fields_of(o);
                let given = match o.get("size") {
                    Some(s) => Some(s.as_u64().filter(|s| *s > 0)?),
                    None => None,
                };
                let reach = fields.iter().map(|f| f.offset + f.size).max().unwrap_or(0);
                Some(ImageStructure {
                    id: o.get("id")?.as_str()?.to_string(),
                    union: o.get("kind").and_then(Value::as_str) == Some("union"),
                    name: o.get("name")?.as_str()?.to_string(),
                    size: if o.get("kind").and_then(Value::as_str) == Some("union") {
                        reach
                    } else {
                        given.unwrap_or(reach)
                    },
                    sized: given.is_some()
                        || (reach > 0 && o.get("kind").and_then(Value::as_str) == Some("union")),
                    fields,
                })
            })
            .filter(|s| named("the name of a structure".into(), &s.name))
            .collect();
        let globals = items(doc, "globals")
            .iter()
            .filter_map(|g| resolve(g.as_object()?, &structures))
            .filter(|g| named(format!("the global at {:#x}", g.at), &g.name))
            .collect();
        Annotations {
            labels,
            prototypes,
            locals,
            globals,
            structures,
            misnamed,
        }
    }

    /// The image structure named `name`: `rng_req`, or `struct rng_req`.
    pub fn structure(&self, name: &str) -> Option<&ImageStructure> {
        let name = type_name(name);
        self.structures.iter().find(|s| s.name == name)
    }

    /// The variables typed a pointer to the image structure `name` (`struct X *`, `X *`), in the
    /// file's order: what a structure with no instance is reached through (owner, 2026-10-16).
    pub fn pointing_to(&self, name: &str) -> Vec<&Global> {
        self.globals
            .iter()
            .filter(|g| g.scalar && g.ty.as_deref().and_then(pointed) == Some(name))
            .collect()
    }

    /// The locals of the function at `function`.
    pub fn locals_of(&self, function: u64) -> impl Iterator<Item = &Local> {
        self.locals.iter().filter(move |l| l.function == function)
    }
}

/// The structure a type is one pointer to, by its name: `X` of `struct X *` and of `X *`; `None`
/// for any other type (no pointer, a pointer to a pointer, an array).
pub fn pointed(ty: &str) -> Option<&str> {
    let t = ty.trim().strip_suffix('*')?.trim();
    let t = t
        .strip_prefix("struct ")
        .or_else(|| t.strip_prefix("union "))
        .map_or(t, str::trim);
    let named = !t.is_empty()
        && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !t.starts_with(|c: char| c.is_ascii_digit());
    named.then_some(t)
}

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

/// The structure a global's `type` names: `SysctlMibCache`, or `struct SysctlMibCache`.
pub fn type_name(ty: &str) -> &str {
    let t = ty.trim();
    t.strip_prefix("struct ")
        .or_else(|| t.strip_prefix("union "))
        .map_or(t, str::trim)
}

/// Whether a global entry is an instance of a structure of the file (ATL-40): it has no `size`
/// of its own, which its structure gives, and a `type` that names the structure.
pub fn is_instance(entry: &Map<String, Value>) -> bool {
    !entry.contains_key("size") && !entry.contains_key("structure") && entry.contains_key("type")
}

/// A global entry as the decompiler reads it, its instance's structure looked up in `structures`;
/// `None` where it is not well formed, or its structure is not in the file.
fn resolve(o: &Map<String, Value>, structures: &[ImageStructure]) -> Option<Global> {
    let name = o.get("name")?.as_str()?.to_string();
    let at = parse_address(o.get("at")?.as_str()?)?;
    if is_instance(o) {
        let ty = type_name(o.get("type")?.as_str()?);
        let s = structures.iter().find(|s| s.name == ty)?;
        let count = match o.get("count") {
            None => 1,
            Some(c) => c.as_u64().filter(|c| *c > 0)?,
        };
        return Some(Global {
            name,
            structure: s.name.clone(),
            at,
            size: s.size.checked_mul(count)?,
            fields: s.fields.clone(),
            scalar: false,
            ty: None,
            count,
        });
    }
    if o.contains_key("structure") {
        return None;
    }
    Some(Global::scalar(
        &name,
        at,
        o.get("size")?.as_u64().filter(|s| *s > 0)?,
        o.get("type").and_then(Value::as_str).map(str::to_string),
    ))
}

// --- today's inline form, migrated (ATL-40) --------------------------------------------------------

/// Whether `doc` holds a global in today's inline form: a structure laid at its address with its
/// own fields, keyed by `structure`, its type's name doubling as the variable's.
pub fn needs_migration(doc: &Map<String, Value>) -> bool {
    items(doc, "globals")
        .iter()
        .any(|g| g.get("structure").is_some() && g.get("name").is_none())
}

/// The fields of a structure entry as a layout compares them: offset, size, name and type.
fn layout_key(entry: &Value) -> Vec<(Value, Value, Value, Value)> {
    items(entry.as_object().unwrap_or(&Map::new()), "fields")
        .iter()
        .map(|f| {
            (
                f["offset"].clone(),
                f["size"].clone(),
                f["name"].clone(),
                f["type"].clone(),
            )
        })
        .collect()
}

/// Every global of `doc` in today's inline form (`{"structure", "at", "size", "fields"}`) made a
/// type plus an instance with the same name (ATL-40): the structure under `structures` (its
/// fields, its size, the sources of its name), and the global `{"name", "type", "at"}`, its
/// sources backing the name and the type. A structure of that name already in the file with the
/// same layout is the one the instance takes; one with another layout leaves the type named
/// `<structure>_<at>`. An entry that is not well formed is left as it is, for the check to refuse.
/// [`read`] applies it, so the file changes only when it is next saved.
pub fn migrate(doc: &mut Map<String, Value>) {
    if !needs_migration(doc) {
        return;
    }
    let mut structures: Vec<Value> = items(doc, "structures").to_vec();
    let mut globals = Vec::new();
    for g in items(doc, "globals") {
        let Some(o) = g.as_object().filter(|o| {
            o.contains_key("structure") && !o.contains_key("name") && !o.contains_key("type")
        }) else {
            globals.push(g.clone());
            continue;
        };
        let (Some(name), Some(at), Some(size)) = (
            o.get("structure")
                .and_then(Value::as_str)
                .filter(|n| is_c_identifier(n)),
            o.get("at").and_then(Value::as_str).and_then(parse_address),
            o.get("size").and_then(Value::as_u64).filter(|s| *s > 0),
        ) else {
            globals.push(g.clone());
            continue;
        };
        let mut ty = Map::new();
        ty.insert("size".into(), Value::from(size));
        if let Some(f) = o.get("fields") {
            ty.insert("fields".into(), f.clone());
        }
        let sources = o.get("sources").and_then(Value::as_array);
        if let Some(sources) = sources {
            ty.insert("sources".into(), Value::Array(sources.clone()));
        }
        let ty = Value::Object(ty);
        let same = |s: &Value, n: &str| {
            s["name"].as_str() == Some(n)
                && s["size"].as_u64() == Some(size)
                && layout_key(s) == layout_key(&ty)
        };
        let taken = |n: &str| structures.iter().any(|s| s["name"].as_str() == Some(n));
        let tagged = format!("{name}_{at:x}");
        let type_name = if structures.iter().any(|s| same(s, name)) {
            name.to_string()
        } else if !taken(name) {
            let mut t = ty.clone();
            t["name"] = Value::from(name);
            crate::structure_id::assign(&structures, &mut t);
            structures.push(t);
            name.to_string()
        } else if structures.iter().any(|s| same(s, &tagged)) {
            tagged
        } else if !taken(&tagged) {
            let mut t = ty.clone();
            t["name"] = Value::from(tagged.as_str());
            crate::structure_id::assign(&structures, &mut t);
            structures.push(t);
            tagged
        } else {
            globals.push(g.clone());
            continue;
        };
        let mut instance = Map::new();
        instance.insert("name".into(), Value::from(name));
        instance.insert("type".into(), Value::from(type_name));
        instance.insert("at".into(), o["at"].clone());
        if let Some(sources) = sources {
            let backed: Vec<Value> = sources
                .iter()
                .map(|s| {
                    let mut s = s.clone();
                    if let Some(parts) = s.get_mut("for").and_then(Value::as_array_mut) {
                        let mut now = Vec::new();
                        for p in parts.iter() {
                            if p.as_str() == Some("structure") {
                                now.extend([Value::from("name"), Value::from("type")]);
                            } else {
                                now.push(p.clone());
                            }
                        }
                        *parts = now;
                    }
                    s
                })
                .collect();
            instance.insert("sources".into(), Value::Array(backed));
        }
        if let Some(n) = o.get("note") {
            instance.insert("note".into(), n.clone());
        }
        globals.push(Value::Object(instance));
    }
    doc.insert("globals".into(), Value::Array(globals));
    if !structures.is_empty() {
        doc.insert("structures".into(), Value::Array(structures));
    }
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

/// Refresh only the generated author line. Other comments belong to the file's author.
fn sourced_preamble(doc: &Map<String, Value>, preamble: &str) -> String {
    let mut person = false;
    let mut models = BTreeSet::new();
    for section in SECTIONS {
        for entry in items(doc, section) {
            // Fields carry sources of their own, including in the legacy inline global form.
            for choice in
                std::iter::once(entry).chain(entry["fields"].as_array().into_iter().flatten())
            {
                for source in choice["sources"].as_array().into_iter().flatten() {
                    match source["kind"].as_str() {
                        Some("model-reading") => {
                            if let Some(model) = source["model"].as_str() {
                                models.insert(model);
                            }
                        }
                        Some(_) => person = true,
                        None => {}
                    }
                }
            }
        }
    }
    let subject_of = |line: &str| {
        [
            "# A person's names for ",
            "# Models' names for ",
            "# A person's and models' names for ",
        ]
        .iter()
        .find_map(|prefix| line.strip_prefix(prefix))
        .and_then(|line| line.split_once("'s code, read in the decompiler. WRITTEN BY "))
        .map(|(subject, _)| subject.to_string())
    };
    let mut preamble = preamble.to_string();
    if !models.is_empty() && !preamble.lines().any(|line| subject_of(line).is_some()) {
        let subject = doc
            .get("library")
            .and_then(Value::as_str)
            .or_else(|| doc.get("image")?.get("path")?.as_str())
            .unwrap_or("");
        // Files without a generated preamble still acquire the model attribution on save.
        preamble.insert_str(0, &default_preamble(subject));
    }
    let authors = if models.is_empty() {
        ("A person's", "A PERSON".to_string())
    } else {
        // JSON quoting keeps even a model id containing a newline on this comment's one line.
        let models = models
            .into_iter()
            .map(|model| Value::from(model).to_string())
            .collect::<Vec<_>>()
            .join(", ");
        if person {
            (
                "A person's and models'",
                format!("A PERSON AND MODELS: {models}"),
            )
        } else {
            ("Models'", format!("MODELS: {models}"))
        }
    };
    let mut out = String::new();
    for line in preamble.split_inclusive('\n') {
        if let Some(subject) = subject_of(line) {
            out.push_str(&format!(
                "# {} names for {subject}'s code, read in the decompiler. WRITTEN BY {}.{}",
                authors.0,
                authors.1,
                if line.ends_with('\n') { "\n" } else { "" }
            ));
        } else {
            out.push_str(line);
        }
    }
    out
}

/// A file: `key: <JSON>` at the top, and under `functions:`, `locals:` and `globals:` one JSON
/// object per line, `- {...}`. Comments and blank lines are kept only above the first key (the
/// preamble): a comment anywhere else is refused, since a save would not keep it — a `note` does.
pub fn read(text: &str) -> Result<Map<String, Value>, FormatError> {
    let doc = read_for_structure_id_migration(text)?;
    crate::structure_id::require_ids(&doc)?;
    Ok(doc)
}

/// Parse legacy input exclusively for the explicit structure-ID migration command.
pub fn read_for_structure_id_migration(text: &str) -> Result<Map<String, Value>, FormatError> {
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
    // ATL-40: today's inline globals read as a type and an instance; written so on the next save.
    migrate(&mut doc);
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
        "reading_open" => (
            at("function"),
            None,
            v["item"].as_str().unwrap_or("").to_string(),
        ),
        "structures" => (0, None, v["name"].as_str().unwrap_or("").to_string()),
        // ATL-45: a slot's ranges in the order of their first instruction.
        "locals" => (
            at("function"),
            v.as_object().and_then(|o| Storage::of(o).ok()),
            format!(
                "{:016x}{}",
                at("from").min(u64::MAX - 1),
                v["name"].as_str().unwrap_or("")
            ),
        ),
        _ => (at("at"), None, String::new()),
    }
}

/// `doc` as its file, after `preamble` with its generated authors refreshed from the sources:
/// the top keys, then each non-empty section in order, each entry one line, entries sorted.
/// What [`read`] reads back unchanged.
pub fn write(doc: &Map<String, Value>, preamble: &str) -> String {
    let mut out = sourced_preamble(doc, preamble);
    let one = |v: &Value| serde_json::to_string(v).unwrap_or_default();
    for key in ["schema", "library", "image"] {
        if let Some(v) = doc.get(key) {
            out.push_str(&format!("{key}: {}\n", one(v)));
        }
    }
    for (key, v) in doc {
        if !TOP_KEYS.contains(&key.as_str())
            && crate::entries::SourceEntryKind::section(key, true).is_none()
        {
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
            if let Some(why) = t.as_str().map_or(Some(String::new()), type_fault) {
                self.add(
                    format!("{at}.type"),
                    "bad-type",
                    format!(
                        "{t} is not a type as names/ spells one: `int32_t`, `char *`, a \
                         structure{why}"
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
pub(crate) fn is_type_spelling(t: &str) -> bool {
    let t = t.trim();
    // ps4-abi ABI-166: a local's array, as names/ spells a field's: `uint8_t [64]`.
    let mut t = t;
    while let Some((base, _)) = atlas_shared::types::array(t) {
        t = base;
    }
    t.chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && t.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | ' ' | '*'))
}

/// Why `t` is no type as names/ spells one ([`is_type_spelling`]): what is known of it beyond that,
/// as a sentence, or nothing; `None` where it is one.
fn type_fault(t: &str) -> Option<String> {
    match crate::described::spacing_fault(t) {
        Some(why) => Some(format!(". {why}")),
        None => (!is_type_spelling(t)).then(String::new),
    }
}

/// Why `t` is no type of a prototype, which is a type as names/ spells one ([`is_type_spelling`])
/// or a function pointer (atl-107.71), what is known of it after a colon; `None` where it is one.
fn prototype_type_fault(t: &str) -> Option<String> {
    if !crate::described::has_signature(t) {
        return type_fault(t);
    }
    match crate::described::FunctionPointer::read(t) {
        Ok(_) => None,
        Err(why) => Some(format!(". Read as a function pointer, {why}")),
    }
}

/// Every contradiction in an annotations file, and what waits. `measured` is the measurement of
/// the image it names, where there is one: then its library and its image are held to it, and no
/// unexported function's address may be an export's. An array of a structure is held to the
/// accesses at a known address alone: the image's indexed ones are [`check_with`]'s.
pub fn check(doc: &Map<String, Value>, measured: Option<&Value>) -> Report {
    check_with(doc, measured, &Stepped::Read(&|_| Vec::new()))
}

/// [`check`], an array of a structure held to the image's indexed accesses too (atl-107.48).
pub fn check_with(
    doc: &Map<String, Value>,
    measured: Option<&Value>,
    stepped: &Stepped<'_>,
) -> Report {
    // ATL-40: today's inline form is checked as `read` migrates it.
    if needs_migration(doc) {
        let mut d = doc.clone();
        migrate(&mut d);
        if d != *doc {
            return check_with(&d, measured, stepped);
        }
    }
    let mut f = Faults::default();
    for key in doc.keys().filter(|k| {
        !TOP_KEYS.contains(&k.as_str())
            && crate::entries::SourceEntryKind::section(k, true).is_none()
    }) {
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
    // Base files retain their library. Image-owned documents omit it and are shared
    // by every library measured in the exact path and digest below.
    if doc.contains_key("library") && library.is_none_or(str::is_empty) {
        f.add(
            "library",
            "bad-entry",
            "a library, when present, is nonempty text",
        );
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
    check_reading_open(&mut f, doc);
    check_functions(&mut f, doc, &exports);
    check_structures(&mut f, doc);
    check_locals(&mut f, doc);
    check_globals(&mut f, doc, measured.map(|m| &m["globals"]), stepped);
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
        if let Some(name) = (entry.contains_key("name")
            || !entry.contains_key("doc")
            || entry.contains_key("returns")
            || entry.contains_key("params"))
        .then(|| f.name(&at, entry))
        .flatten()
        {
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
        names::check_doc(f, &at, entry);
        f.sources(&at, "label", entry);
    }
}

/// An unexported function's prototype (ATL-39): a return type and parameters, each a type as
/// names/ spells one and a C identifier, no name twice; parameters come with a return type.
fn check_prototype(f: &mut Faults, at: &str, entry: &Map<String, Value>) {
    let returns = entry.get("returns");
    if let Some(r) = returns {
        if let Some(why) = r.as_str().map_or(Some(String::new()), prototype_type_fault) {
            f.add(
                format!("{at}.returns"),
                "bad-type",
                format!("{r} is not a type as names/ spells one: `void`, `int32_t`, `char *`{why}"),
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
        let fault = match ty.filter(|t| t.trim() != "void") {
            Some(t) => prototype_type_fault(t),
            None => Some(String::new()),
        };
        if let Some(why) = fault {
            f.add(
                format!("{here}.type"),
                "bad-type",
                format!(
                    "{} is not a parameter's type as names/ spells one: `int32_t`, `char *`{why}",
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
    // ATL-45: per function and name, what kind of entry holds it, and its type: a name shared by
    // several register values, or by several ranges of one stack slot, with one type, is one
    // variable a person split out; any other repeat is two locals of one name.
    let mut names_in: BTreeMap<(u64, String), (NameKind, Option<String>)> = BTreeMap::new();
    let structures: BTreeMap<String, u64> = Annotations::of(doc)
        .structures
        .into_iter()
        .map(|s| (s.name, s.size))
        .collect();
    // Per function, the stack range each typed local covers (ps4-abi ABI-166).
    let mut stack: BTreeMap<u64, Vec<(i64, i64, String)>> = BTreeMap::new();
    // ATL-45: per function and slot, the instructions each range of it spans.
    let mut spans: BTreeMap<(u64, i64), Vec<Span>> = BTreeMap::new();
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
        let range = check_range(f, &at, entry, storage);
        if let (Some(func), Some(s)) = (function, storage) {
            if !storages.insert((func, s, range.map(|r| r.0))) {
                f.add(
                    &at,
                    "duplicate",
                    format!("the local at {s} of {func:#x} is named twice"),
                );
            }
        }
        let ty = entry.get("type").and_then(Value::as_str);
        if let (Some(func), Some(name)) = (function, f.name(&at, entry)) {
            let kind = match (storage, range) {
                (Some(Storage::Register { .. }), _) => NameKind::Register,
                (Some(Storage::Stack { offset }), Some(_)) => NameKind::Range(offset),
                _ => NameKind::Other,
            };
            let typed = ty.map(|t| t.trim().to_string());
            match names_in.get(&(func, name.clone())) {
                None => {
                    names_in.insert((func, name), (kind, typed));
                }
                Some((k, t)) if *k == kind && kind != NameKind::Other && *t == typed => {}
                Some((k, t)) if *k == kind && kind != NameKind::Other => f.add(
                    &at,
                    "duplicate",
                    format!(
                        "{name} names two definitions of one variable of {func:#x} with two \
                         types, {} and {}: one variable has one type",
                        t.as_deref().unwrap_or("none"),
                        typed.as_deref().unwrap_or("none")
                    ),
                ),
                Some(_) => f.add(
                    &at,
                    "duplicate",
                    format!("{name} names two locals of {func:#x}"),
                ),
            }
        }
        f.ty(&at, entry);
        if let Some(t) = ty {
            let text = t.trim();
            let base = atlas_shared::types::array(text)
                .map_or(text, |(b, _)| b)
                .trim_end_matches(['*', ' ']);
            if let Some(tag) = base
                .strip_prefix("struct ")
                .or_else(|| base.strip_prefix("union "))
            {
                if !structures.contains_key(tag.trim()) {
                    f.add(
                        format!("{at}.type"),
                        "unknown-structure",
                        format!("no structure of this file is named {}", tag.trim()),
                    );
                }
            }
        }
        let name = entry.get("name").and_then(Value::as_str).unwrap_or("?");
        // ATL-45: a slot's ranges are the display's, never decomp's: they overlap each other not.
        if let (Some(func), Some(Storage::Stack { offset }), Some((from, to))) =
            (function, storage, range)
        {
            let taken = spans.entry((func, offset)).or_default();
            if let Some((_, _, other)) = taken.iter().find(|(a, b, _)| from <= *b && *a <= to) {
                f.add(
                    &at,
                    "overlap",
                    format!(
                        "{name} ({from:#x} to {to:#x}) overlaps {other} on the slot at {} of \
                         {func:#x}: an instruction of a slot belongs to one range",
                        signed_hex(offset)
                    ),
                );
            }
            taken.push((from, to, name.to_string()));
        }
        // ps4-abi ABI-166: two stack locals of one function that overlap give decomp no C at all.
        if let (Some(func), Some(Storage::Stack { offset }), Some(t), None) =
            (function, storage, ty, range)
        {
            let tagless: BTreeMap<String, u64> = structures
                .iter()
                .flat_map(|(n, s)| {
                    [
                        (n.clone(), *s),
                        (format!("struct {n}"), *s),
                        (format!("union {n}"), *s),
                    ]
                })
                .collect();
            if let Some(size) = names::type_size(t, &tagless).and_then(|s| i64::try_from(s).ok()) {
                let taken = stack.entry(func).or_default();
                if let Some((_, _, other)) = taken
                    .iter()
                    .find(|(a, b, _)| offset < *b && *a < offset + size)
                {
                    f.add(
                        &at,
                        "overlap",
                        format!(
                            "{name} at {} ({size} bytes) overlaps {other} of {func:#x}: decomp gives \
                             no C for a function whose forced locals overlap",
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

/// A range of a slot already named (ATL-45): its first and last instruction, and its name.
type Span = (u64, u64, String);

/// What holds a local's name (ATL-45): a register's value, a range of the stack slot at an offset,
/// or a whole stack slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NameKind {
    Register,
    Range(i64),
    Other,
}

/// A local entry's range (ATL-45): `from` and `to`, both instructions, `from` not after `to`, on a
/// stack slot only. `None` where it names none, or a bad one (said).
fn check_range(
    f: &mut Faults,
    at: &str,
    entry: &Map<String, Value>,
    storage: Option<Storage>,
) -> Option<(u64, u64)> {
    let (has_from, has_to) = (entry.contains_key("from"), entry.contains_key("to"));
    if !has_from && !has_to {
        return None;
    }
    if !matches!(storage, Some(Storage::Stack { .. })) {
        f.add(
            at,
            "bad-range",
            "`from` and `to` name a range of a stack slot: a register's value is keyed by `at`",
        );
        return None;
    }
    match Local::range_of(entry) {
        Some((from, to)) if from <= to => Some((from, to)),
        Some((from, to)) => {
            f.add(
                at,
                "bad-range",
                format!("the range starts at {from:#x}, after its end {to:#x}"),
            );
            None
        }
        None => {
            f.add(
                at,
                "bad-range",
                "a range names `from` and `to`, each the address of an instruction (\"0x…\")",
            );
            None
        }
    }
}

/// The named types a field of an image's structure may be, with their sizes (ATL-42): the file's
/// own structures, by their name and as `struct <name>`; one with no size given has none here.
pub fn structure_sizes(doc: &Map<String, Value>) -> BTreeMap<String, u64> {
    Annotations::of(doc)
        .structures
        .into_iter()
        .filter(|s| s.sized || s.union)
        .flat_map(|s| {
            [
                (
                    format!("{} {}", if s.union { "union" } else { "struct" }, s.name),
                    s.size,
                ),
                (s.name, s.size),
            ]
        })
        .collect()
}

/// The bytes a field of `spelling` holds in a structure of the image `doc` annotates (ATL-44): the
/// one size the check holds a field's type to, atlas-shared's sizes of C's spellings (a pointer 8,
/// `int [11]` 44) with the file's structures named by theirs. `None` where this tool cannot say:
/// the size is then a person's.
pub fn field_type_size(doc: &Map<String, Value>, spelling: &str) -> Option<u64> {
    names::type_size(spelling, &structure_sizes(doc))
}

/// An image structure (ps4-abi ABI-166): a C identifier, a size above 0, and fields as a global
/// structure's, ascending, not overlapping, inside its size.
fn check_structures(f: &mut Faults, doc: &Map<String, Value>) {
    for fault in crate::structure_id::check(doc) {
        f.add(fault.at, fault.code, fault.message);
    }
    let mut seen = BTreeSet::new();
    // ATL-42: a field's type is held to its size, a structure of the file sized by its own.
    let sizes = structure_sizes(doc);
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
        // Owner, 2026-10-16: a structure a global points to may have no size yet; its fields say
        // how far it reaches until one is given.
        let size = entry.get("size").and_then(Value::as_u64).filter(|s| *s > 0);
        if size.is_none() && entry.contains_key("size") {
            f.add(
                format!("{at}.size"),
                "bad-size",
                "a structure's size is a count of bytes, above 0, or not given while its fields \
                 say how far it reaches",
            );
        }
        if let Some(kind) = entry.get("kind") {
            if kind != "union" && kind != "structure" {
                f.add(
                    format!("{at}.kind"),
                    "bad-kind",
                    "kind is structure or union",
                );
            }
        }
        if entry.get("kind").is_some_and(|k| k == "union") {
            let largest = items(entry, "fields")
                .iter()
                .filter_map(|m| m["size"].as_u64())
                .max()
                .unwrap_or(0);
            if size.is_some_and(|n| n != largest) {
                f.add(
                    format!("{at}.size"),
                    "bad-size",
                    "a union's size is its largest member",
                );
            }
        }
        check_fields(f, &at, entry, size, &sizes);
        f.sources(&at, "structure", entry);
    }
}

/// A global over an address range of the image's data: a scalar, or an instance (an array of
/// instances) of a structure of the file (ATL-40). Held here to its own shape, and to the measured
/// accesses to its range (ps4-abi ABI-152): a scalar by [`check_global_against`], an instance by
/// [`check_instance_against`], each field of a structure beginning where an access to one of its
/// instances began.
fn check_globals(
    f: &mut Faults,
    doc: &Map<String, Value>,
    accesses: Option<&Value>,
    stepped: &Stepped<'_>,
) {
    let mut ranges: Vec<(u64, u64, String)> = Vec::new();
    let read = Annotations::of(doc);
    // Per structure, the offsets an access began at in any element of any instance of it.
    let mut starts: BTreeMap<String, BTreeSet<u64>> = BTreeMap::new();
    // What the instances' accesses refuse, said after a field no access begins, as a layout's is.
    let mut held_faults = Vec::new();
    // Structures an array is of whose indexed accesses the image was not read for.
    let mut unread = BTreeSet::new();
    for (i, entry) in items(doc, "globals").iter().enumerate() {
        let at = format!("globals[{i}]");
        let Some(entry) = entry.as_object() else {
            f.add(
                &at,
                "bad-entry",
                "a global is {\"name\": ..., \"type\": ..., \"at\": ...}, an instance of a structure, \
                 or {\"name\": ..., \"at\": ..., \"size\": ...}, a scalar",
            );
            continue;
        };
        f.unknown_keys(&at, entry, GLOBAL_KEYS, "a global");
        if entry.contains_key("structure") {
            f.add(
                &at,
                "bad-entry",
                "today's inline form (`structure`, `size`, `fields`) reads as a structure and an \
                 instance of it only when it names its structure, its address and its size, and \
                 no structure of the file takes its name: write the structure under `structures` \
                 and the global as {\"name\", \"type\", \"at\"}",
            );
            continue;
        }
        if entry.contains_key("fields") {
            f.add(
                format!("{at}.fields"),
                "bad-entry",
                "a global has no fields: its structure's, under `structures`, are its fields",
            );
        }
        let instance = is_instance(entry);
        let name = f.name(&at, entry);
        let start = f.address(&at, entry, "at");
        let size = if instance {
            if entry
                .get("count")
                .is_some_and(|c| c.as_u64().is_none_or(|c| c == 0))
            {
                f.add(
                    format!("{at}.count"),
                    "bad-size",
                    "an array's count is a number of structures, above 0",
                );
            }
            let ty = entry.get("type").and_then(Value::as_str).unwrap_or("");
            if crate::described::spacing_fault(ty).is_some() {
                f.ty(&at, entry);
            }
            match read.structure(ty) {
                None => {
                    f.add(
                        format!("{at}.type"),
                        "unknown-structure",
                        format!(
                            "no structure of this file is named {:?}: an instance's type is a \
                             structure under `structures`",
                            type_name(ty)
                        ),
                    );
                    None
                }
                Some(s) if !s.sized => {
                    f.add(
                        format!("{at}.type"),
                        "bad-size",
                        format!(
                            "{} has no size yet: an instance of a structure covers its size, so \
                             give it one first",
                            s.name
                        ),
                    );
                    None
                }
                Some(s) => entry
                    .get("count")
                    .map_or(Some(1), Value::as_u64)
                    .filter(|c| *c > 0)
                    .and_then(|c| s.size.checked_mul(c)),
            }
        } else {
            if entry.contains_key("count") {
                f.add(
                    format!("{at}.count"),
                    "bad-entry",
                    "a scalar is one value: only an instance of a structure has a `count`",
                );
            }
            f.ty(&at, entry);
            let size = entry.get("size").and_then(Value::as_u64).filter(|s| *s > 0);
            if size.is_none() {
                f.add(
                    format!("{at}.size"),
                    "bad-size",
                    "a scalar's size is a count of bytes, above 0; a global with no size is an \
                     instance of the structure its `type` names",
                );
            }
            // A scalar covers the bytes its type's size gives, as a field's type fills the field
            // (ATL-42): `uint8_t` is one byte, whatever range was offered around it.
            if let (Some(t), Some(s)) = (entry.get("type").and_then(Value::as_str), size) {
                if let Some(n) = field_type_size(doc, t).filter(|n| *n > 0 && *n != s) {
                    f.add(
                        format!("{at}.type"),
                        "bad-size",
                        format!(
                            "{t} is {n} byte{} and the scalar {s}: a scalar covers the bytes \
                             its type gives",
                            if n == 1 { "" } else { "s" }
                        ),
                    );
                }
            }
            size
        };
        if let (Some(s), Some(n)) = (start, size) {
            if let Some((_, _, other)) = ranges.iter().find(|(a, b, _)| s < *b && *a < s + n) {
                f.add(
                    &at,
                    "overlap",
                    format!("[{s:#x}, {:#x}) overlaps {other}", s + n),
                );
            }
            ranges.push((s, s + n, name.clone().unwrap_or_else(|| "?".into())));
        }
        f.sources(&at, "global", entry);
        if instance {
            let g = resolve(entry, &read.structures);
            if let Some(mut g) = g {
                if read.structure(&g.structure).is_some_and(|s| s.union) {
                    // Overlapping alternatives do not impose each other's boundaries.
                    let element = g.element();
                    g.fields.retain(|f| f.size == element);
                }
                let indexed = match stepped {
                    Stepped::Read(read) if accesses.is_some() && g.count > 1 => {
                        read(g.at..g.at.saturating_add(g.size))
                    }
                    Stepped::Unread(_) if g.count > 1 => {
                        unread.insert(g.structure.clone());
                        Vec::new()
                    }
                    _ => Vec::new(),
                };
                let (held, began) = check_instance_against(&at, &g, accesses, &indexed);
                held_faults.extend(held.faults);
                f.1.extend(held.pending);
                starts.entry(g.structure.clone()).or_default().extend(began);
            }
        } else {
            let held = check_global_against(&at, entry, accesses, &read.structures);
            f.0.extend(held.faults);
            f.1.extend(held.pending);
        }
    }
    // A field of a structure begins where an access to one of its instances began (decision-21);
    // filler (`uint8_t [N]`) may begin anywhere, as decision-21 has it for names/ (ATL-59.21: the
    // padding Module state proposes for bytes no access touches).
    if accesses.is_none() {
        f.0.extend(held_faults);
        return;
    }
    for (i, s) in items(doc, "structures").iter().enumerate() {
        let Some(began) = s["name"].as_str().and_then(|n| starts.get(n)) else {
            continue;
        };
        for (j, field) in items(s.as_object().unwrap_or(&Map::new()), "fields")
            .iter()
            .enumerate()
        {
            let Some(offset) = field["offset"].as_u64() else {
                continue;
            };
            if !began.contains(&offset) && !field["type"].as_str().is_some_and(names::is_filler) {
                let name = field["name"].as_str().unwrap_or("?");
                let structure = s["name"].as_str().unwrap_or("?");
                let place = format!("structures[{i}].fields[{j}] ({name})");
                let message = format!(
                    "{}: no access to an instance of {structure} begins at +{offset}",
                    names::not_at_an_access_start(offset),
                );
                // An access the image alone shows could begin there: nothing is contradicted yet.
                match stepped {
                    Stepped::Unread(why) if unread.contains(structure) => f.wait(
                        place,
                        names::FIELD_NOT_AT_AN_ACCESS_START,
                        format!("{message} in measured/, and the code's index is not read: {why}"),
                    ),
                    _ => f.add(place, names::FIELD_NOT_AT_AN_ACCESS_START, message),
                }
            }
        }
    }
    f.0.extend(held_faults);
}

/// A structure's fields, a global's or an image structure's: ascending, not overlapping, inside
/// `size`, each named once and sourced, and a type whose size this tool knows (`sizes` the file's
/// structures) as many bytes as the field (ATL-42: `int [11]` is 44).
fn check_fields(
    f: &mut Faults,
    at: &str,
    entry: &Map<String, Value>,
    size: Option<u64>,
    sizes: &BTreeMap<String, u64>,
) {
    let union = entry.get("kind").is_some_and(|k| k == "union");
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
                if union && o != 0 {
                    f.add(&fat, "bad-offset", "a union member begins at offset 0");
                }
                if !union && o < end {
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
        if let (Some(t), Some(w)) = (field.get("type").and_then(Value::as_str), width) {
            if let Some(n) = names::type_size(t, sizes).filter(|n| *n != w) {
                f.add(
                    format!("{fat}.type"),
                    "bad-size",
                    format!(
                        "{t} is {n} bytes and the field {w}: a field's type fills it, an array's \
                         count included"
                    ),
                );
            }
        }
        f.sources(&fat, "field", field);
    }
}

/// An access inside a scalar global, or one incompatible with a typed array's elements.
pub const ACCESS_INSIDE_A_SCALAR: &str = "access-inside-a-scalar";

/// Whether a global entry uses the variable shape (including typed arrays): keyed by `name`,
/// with no inline `structure` (ps4-abi ABI-136.9).
pub fn is_scalar(entry: &Map<String, Value>) -> bool {
    !entry.contains_key("structure") && entry.contains_key("name")
}

/// Every measured access that touches `[start, end)` of the image's data, from `globals` (ps4-abi ABI-152's
/// `globals` of a measurement): the address it begins at, and the access as measured.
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

/// The code of an array whose elements are not of the size of the code's step.
pub const STEP_NOT_THE_ELEMENT: &str = "step-not-the-element-size";

/// An instance of a structure (an array of them) held to the accesses of the image to its range
/// (ATL-40), whichever functions make them, element by element, by the rules a layout of names/ is
/// held to its accesses: no access crosses a field's boundary, none runs across an element's edge,
/// and a range no access touches is no instance of this image's code. `indexed` are the accesses
/// at `base + index * step` (atl-107.48): one that goes by the element is held as one to the first
/// element is, and one of another step supports no array ([`stepped::conflict`]). Whether each
/// field begins where an access began is held over every instance of its structure together, by the
/// caller: the offsets accesses began at in each element are returned. With no measurement
/// (`globals` `None`), nothing is held.
pub fn check_instance_against(
    at: &str,
    g: &Global,
    globals: Option<&Value>,
    indexed: &[stepped::Access],
) -> (Report, BTreeSet<u64>) {
    let mut f = Faults::default();
    let mut began = BTreeSet::new();
    let Some(globals) = globals else {
        return (Report::default(), began);
    };
    let end = g.at.saturating_add(g.size);
    let mut any = false;
    // An access of a known width at a known address says there are bytes of the global there.
    let mut known = false;
    for (address, access) in accesses_touching(globals, g.at, end) {
        let Some(access) = model::read::<GlobalAccess>(access) else {
            continue;
        };
        any = true;
        let width = access.width.flatten();
        known |= width.is_some();
        hold_to_element(
            &mut f,
            (at, g),
            (address, width),
            (&access.access, access.at, false),
            &mut began,
        );
    }
    if g.count > 1 {
        for access in stepped::supporting(g, indexed) {
            any = true;
            hold_to_element(
                &mut f,
                (at, g),
                (access.address, access.width),
                (access.access, format!("{:#x}", access.at), access.zero),
                &mut began,
            );
        }
        if let Some(why) = stepped::conflict(g, indexed, known) {
            f.add(at, STEP_NOT_THE_ELEMENT, why);
        }
    }
    if !any {
        f.add(
            at,
            "no-access-in-range",
            format!(
                "no measured access touches [{:#x}, {end:#x}) (ABI-152): {} would name bytes this \
                 image's code is not seen to use",
                g.at, g.name
            ),
        );
    }
    (
        Report {
            faults: f.0,
            pending: f.1,
        },
        began,
    )
}

/// The spans of `fields`, which say what is a clear among them ([`names::is_clear`]).
fn field_spans(fields: &[GlobalField]) -> Vec<(u64, u64)> {
    fields
        .iter()
        .map(|f| (f.offset, f.offset.saturating_add(f.size)))
        .collect()
}

/// One access, at `address` of `width` bytes, held to the element of `g` it begins in and to its
/// fields; where it begins in the element is added to `began`. `zero` where it is known to store it.
fn hold_to_element(
    f: &mut Faults,
    (at, g): (&str, &Global),
    (address, width): (u64, Option<u64>),
    (kind, instruction, zero): (&str, String, bool),
    began: &mut BTreeSet<u64>,
) {
    let element = g.element();
    let last = address.saturating_add(width.unwrap_or(0));
    let k = (address.max(g.at) - g.at) / element;
    let (lo, hi) = (g.at + k * element, g.at + (k + 1) * element);
    if address < lo || last > hi {
        f.add(
            at,
            "access-across-the-range",
            format!(
                "the {}-byte {kind} at {address:#x} (instruction {instruction}) runs across an \
                 edge of [{lo:#x}, {hi:#x}), {} of {}: an instance holds each access to it whole",
                width.unwrap_or(0),
                if g.count > 1 {
                    format!("element {k} of {}", g.name)
                } else {
                    g.name.clone()
                },
                g.structure,
            ),
        );
        return;
    }
    let spans = field_spans(&g.fields);
    let a = Access {
        access: kind.to_string(),
        offset: i64::try_from(address - lo).unwrap_or(i64::MAX),
        width: width.unwrap_or(0),
        at: Some(instruction),
        zero: zero.then_some(Some(true)),
        ..Access::default()
    };
    began.extend(
        names::access_starts(std::slice::from_ref(&a), &spans)
            .into_iter()
            .map(|(o, _)| o),
    );
    for (j, field) in g.fields.iter().enumerate() {
        if let Some((o, w)) =
            names::crosses_field((field.offset, field.offset + field.size), &a, &spans)
        {
            f.add(
                format!("{at}.fields[{j}] ({})", field.name),
                "access-across-fields",
                format!(
                    "the {w}-byte {} at +{o} of {} (instruction {}) crosses a boundary of \
                     {}.{}, [{}, {}): a field holds each access to it whole, as a layout's \
                     does",
                    a.access,
                    g.name,
                    a.at.clone().unwrap_or_else(|| "?".into()),
                    g.structure,
                    field.name,
                    field.offset,
                    field.offset + field.size
                ),
            );
        }
    }
}

/// A scalar or typed array global held to the measured accesses to its range (ps4-abi ABI-152).
/// Arrays hold accesses in their innermost elements, with known structure fields where declared.
/// Scalars retain the single-start rule. Structures are held by the rules a layout
/// of names/ is held to its accesses (ps4-abi decision-21, `names::access_starts`, `names::crosses_field`):
/// every field begins where an access began, no access crosses a field's boundary, no access runs
/// across the range's edge, and a range no access touches is no structure of this image. With no
/// measurement (`globals` `None`), nothing is held.
pub fn check_global_against(
    at: &str,
    global: &Map<String, Value>,
    globals: Option<&Value>,
    structures: &[ImageStructure],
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
    if scalar {
        if let Some(ty) = global.get("type").and_then(Value::as_str) {
            if let Some((mut element, mut count)) = atlas_shared::types::array(ty.trim()) {
                while let Some((base, n)) = atlas_shared::types::array(element) {
                    element = base;
                    count = count.checked_mul(n).unwrap_or(0);
                }
                return check_array_against(at, start..end, element, count, globals, structures);
            }
        }
    }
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
            let whole = if scalar {
                format!(
                    "the scalar {structure} is {size} byte{}, and a value holds each access to \
                     it whole",
                    if size == 1 { "" } else { "s" }
                )
            } else {
                "a structure's range holds each access to it whole".to_string()
            };
            f.add(
                at,
                "access-across-the-range",
                format!(
                    "the {}-byte {} at {address:#x} (instruction {}) runs across an edge of \
                     [{start:#x}, {end:#x}): {whole}",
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
    let spans: Vec<(u64, u64)> = items(global, "fields")
        .iter()
        .filter_map(|f| Some((f["offset"].as_u64()?, f["size"].as_u64()?)))
        .map(|(offset, size)| (offset, offset.saturating_add(size)))
        .collect();
    let starts: BTreeSet<u64> = names::access_starts(&inside, &spans)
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
            if let Some((o, w)) = names::crosses_field((offset, offset + width), access, &spans) {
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

/// Arrays hold accesses in individual elements, rather than imposing a scalar's single start.
/// Nested arrays use their innermost elements. Structure elements need an explicit size and a
/// field containing a known-width access. An unknown-width access fits only at the
/// element start, following the scalar rule; an unknown layout proves no fit.
fn check_array_against(
    at: &str,
    range: std::ops::Range<u64>,
    element: &str,
    count: u64,
    globals: &Value,
    structures: &[ImageStructure],
) -> Report {
    let mut f = Faults::default();
    let text = atlas_shared::types::collapse(&atlas_shared::types::without_qualifiers(element));
    let structure = structures.iter().find(|s| s.name == type_name(&text));
    let size = match structure {
        Some(s) => s.sized.then_some(s.size),
        None => names::type_size(&text, &BTreeMap::<String, u64>::new()),
    }
    .filter(|n| *n > 0);
    let mut any = false;
    for (address, value) in accesses_touching(globals, range.start, range.end) {
        let Some(access) = model::read::<GlobalAccess>(value) else {
            continue;
        };
        any = true;
        let width = access.width.flatten();
        let offset = address.checked_sub(range.start);
        let fits = count > 0
            && size.zip(offset).is_some_and(|(size, offset)| {
                let within = offset % size;
                // Taking an address follows the scalar's single-start rule for
                // both scalar and structure elements; it proves no field width.
                match width {
                    None => within == 0,
                    Some(width) => {
                        width > 0
                            && address
                                .checked_add(width)
                                .is_some_and(|end| end <= range.end)
                            && width <= size - within
                            && match structure {
                                Some(s) => {
                                    s.sized
                                        && s.fields.iter().any(|field| {
                                            within >= field.offset
                                                && within
                                                    .checked_add(width)
                                                    .zip(field.offset.checked_add(field.size))
                                                    .is_some_and(|(end, field_end)| {
                                                        end <= field_end
                                                    })
                                        })
                                }
                                None => within == 0 && width == size,
                            }
                    }
                }
            });
        if !fits {
            let offset = if address < range.start {
                format!("-{:#x}", range.start - address)
            } else {
                format!("+{:#x}", address - range.start)
            };
            let width = width.map_or_else(|| "unknown-width".into(), |w| format!("{w}-byte"));
            f.add(
                at,
                ACCESS_INSIDE_A_SCALAR,
                format!(
                    "the {width} {} at offset {offset} ({address:#x}, instruction {}) does \
                     not fit an element of type {element}: an access must fit one known \
                     structure field or be aligned to and as wide as one scalar element; \
                     an unknown-width access must begin at an element start; \
                     use a structure to type such a buffer",
                    access.access, access.at,
                ),
            );
        }
    }
    if !any {
        f.add(
            at,
            "no-access-in-range",
            format!(
                "no measured access touches [{:#x}, {:#x}) (ABI-152): an array of {element} \
                 would name bytes this image's code is not seen to use",
                range.start, range.end,
            ),
        );
    }
    Report {
        faults: f.0,
        pending: f.1,
    }
}

/// The additive reading_open section of orbatlas-annotations/1 (schemas/reading-open.schema.json).
fn check_reading_open(f: &mut Faults, doc: &Map<String, Value>) {
    let mut seen = BTreeSet::new();
    for (i, entry) in items(doc, "reading_open").iter().enumerate() {
        let at = format!("reading_open[{i}]");
        let Some(e) = entry.as_object() else {
            f.add(&at, "bad-entry", "a reading reason is an object");
            continue;
        };
        f.unknown_keys(
            &at,
            e,
            &["function", "item", "reason", "sources", "fingerprint"],
            "a reading reason",
        );
        let function = f.address(&at, e, "function");
        let item = e
            .get("item")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty());
        if item.is_none() {
            f.add(&at, "bad-entry", "a reading reason names its item");
        }
        if e.get("reason")
            .and_then(Value::as_str)
            .is_none_or(|s| s.trim().is_empty() || s.contains(['\n', '\r']))
        {
            f.add(
                &at,
                "bad-entry",
                "a reading reason is a nonempty line of text",
            );
        }
        if let Some(value) = e.get("fingerprint") {
            let fp_at = format!("{at}.fingerprint");
            if let Some(fp) = value.as_object() {
                f.unknown_keys(&fp_at, fp, &["type", "first_use"], "a variable fingerprint");
                // Either part is absent where the C did not give it.
                if fp.get("type").is_some_and(|ty| {
                    ty.as_str()
                        .is_none_or(|s| s.trim().is_empty() || s.contains(['\n', '\r']))
                }) {
                    f.add(
                        &fp_at,
                        "bad-entry",
                        "a variable fingerprint's type is a nonempty line of C",
                    );
                }
                if fp.contains_key("first_use") {
                    f.address(&fp_at, fp, "first_use");
                }
            } else {
                f.add(&fp_at, "bad-entry", "a variable fingerprint is an object");
            }
            if item.is_none_or(|s| !s.starts_with("variable:")) {
                f.add(&fp_at, "bad-entry", "only a variable key has a fingerprint");
            }
        }
        if let (Some(a), Some(k)) = (function, item) {
            if !seen.insert((a, k)) {
                f.add(&at, "duplicate", "a reading item has two reasons");
            }
        }
        f.sources(&at, "reading-open", e);
    }
}
