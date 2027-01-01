// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What each type is, as decomp is told it and as a person reads it (ATL-23, ATL-35): a structure's
//! fields at their offsets, a typedef's type, an enum's values, a named opaque type; with where it
//! came from. One path, below the decompiler and the generator alike: atlas-decomp tells decomp
//! these types ([`Told`], [`Carrier`]) and its type card shows them ([`card`]); atlas-generate's
//! site gives each a page from the same descriptions and the same card. Nothing here reads an image.
//!
//! - [`Told`]: what every library's names/ gives, before any prototype: C's fixed-width typedefs,
//!   each constant set bound as an enum ([`Enums`], ps4-abi decision-41), each names/ structure laid
//!   out over its measurement ([`layout_of`]).
//! - [`Carrier`]: a type a FreeBSD prototype spells, resolved in the pinned tree's headers and laid
//!   out by the pinned clang (ps4-abi decision-20, ABI-159).
//! - [`card`]: one type and, for a typedef, its chain down to its base.
//!
//! Carried from atlas-decomp's ghidra_facts (ATL-35), which re-exports it: the words a type is
//! described in are decomp's (`int8`, `uint1 [4]`), each member's source spelling beside them.

use std::collections::{BTreeMap, BTreeSet};

use atlas_external::constants::Families;
use atlas_external::freebsd_layout::{Layout, PinnedTypes};
use serde_json::{Map, Value};

use crate::{constant_sets, names};

mod carrier;
mod enums;
mod function_pointer;
mod layout;
mod types;
pub use carrier::*;
pub use enums::*;
pub use function_pointer::*;
pub use layout::*;
pub use types::*;

/// One member of a structure decomp is told, laid out as it was sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub name: String,
    pub offset: u64,
    pub size: u64,
    /// Its type in decomp's words, an array's count after it: `int64_t`, `uint1 [4]`.
    pub ty: String,
    /// The type as its source spells it, where that is not `ty`: FreeBSD's `time_t`.
    pub spelled: Option<String>,
}

impl Member {
    /// Its type as its source spells it: `spelled`, else `ty`.
    pub fn spelling(&self) -> &str {
        self.spelled.as_deref().unwrap_or(&self.ty)
    }
}

/// What a type is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shape {
    Union {
        size: u64,
        members: Vec<Member>,
    },
    Structure {
        size: u64,
        members: Vec<Member>,
    },
    /// A typedef of `to`, in decomp's words.
    Typedef {
        to: String,
    },
    /// An enum of `size` bytes and its values, a value's second names after its first.
    Enum {
        size: u64,
        values: Vec<(String, i64)>,
    },
    /// A type through a pointer that claims no size and no field, and why it has no layout.
    Opaque {
        why: String,
    },
    /// One of decomp's own types: its size, where it has one.
    Core {
        size: Option<u64>,
    },
}

/// Where a description comes from, as a page states it (ATL-35); `Described::from` says it in the
/// decompiler's words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// A structure of `names/<library>.yaml`, laid over its measurement.
    Names { library: String },
    /// A structure of an image's annotations/.
    Annotations,
    /// `struct <tag>` as a pinned FreeBSD tree's header declares it at `header:line`, laid out by
    /// the pinned clang (ps4-abi decision-20); `tree` is its label, `FreeBSD 11 @ 5ed7eb0d97ba`.
    FreeBsd {
        tree: String,
        header: String,
        line: usize,
    },
    /// A typedef the pinned tree `tree`'s headers resolve to `canonical`, C's spelling.
    Resolved { tree: String, canonical: String },
    /// A named opaque type carried through a pointer.
    Opaque,
    /// The constant set `set`, bound in names/ (ps4-abi decision-41).
    Set { set: String },
    /// A target typedef preserved by name ([`KEPT`]).
    Kept,
    /// One of decomp's own types.
    Core,
}

/// A type decomp is told, by the name decomp knows it by, and where it comes from in words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Described {
    pub name: String,
    pub shape: Shape,
    pub from: String,
    pub source: Source,
}

/// Where each [`KEPT`] typedef comes from.
pub const KEPT_FROM: &str =
    "C's fixed-width typedef, told decomp under its own name as its core type (ABI-166)";

const POSIX_KEPT_FROM: &str = "the target's POSIX typedef, from pinned FreeBSD sys/sys/_types.h, \
    told decomp under its own name as its core type";

/// Where decomp's own types come from.
pub const CORE_FROM: &str = "decomp's own type: nothing we told it, and nothing more is known";

/// decomp's own type `name`, as it prints one: its size where the name gives one (`int4`,
/// `xunknown8`, `undefined8`, `uint`, …); `None` for a name that is none of decomp's.
pub fn core(name: &str) -> Option<Described> {
    let digits = |prefix: &str| {
        name.strip_prefix(prefix)
            .and_then(|n| n.parse::<u64>().ok())
            .filter(|n| *n > 0)
    };
    let size = match name {
        "void" => None,
        "bool" | "char" | "byte" | "uchar" | "sbyte" => Some(1),
        "short" | "ushort" | "word" | "wchar2" => Some(2),
        "int" | "uint" | "float" | "dword" | "wchar4" | "wchar_t" => Some(4),
        "long" | "ulong" | "double" | "qword" | "longlong" | "ulonglong" => Some(8),
        "code" => None,
        _ => {
            let sized = ["xunknown", "undefined", "unkbyte", "uint", "int", "float"]
                .iter()
                .find_map(|p| digits(p));
            sized?;
            sized
        }
    };
    Some(Described {
        name: name.to_string(),
        shape: Shape::Core { size },
        from: CORE_FROM.into(),
        source: Source::Core,
    })
}

/// decomp's own type `name` in C's words, as a page shows it: `int8` is an 8-byte signed integer,
/// `xunknown4` 4 bytes of no known type; `None` for a name that is none of these.
pub fn core_words(name: &str) -> Option<String> {
    let sized = |prefix: &str| {
        name.strip_prefix(prefix)
            .and_then(|n| n.parse::<u64>().ok())
            .filter(|n| *n > 0)
    };
    if let Some(n) = sized("uint") {
        return Some(format!("an unsigned integer of {n} bytes"));
    }
    if let Some(n) = sized("int") {
        return Some(format!("a signed integer of {n} bytes"));
    }
    if let Some(n) = sized("float") {
        return Some(format!("a floating-point number of {n} bytes"));
    }
    if let Some(n) = sized("xunknown") {
        return Some(format!("{n} bytes of no known type"));
    }
    Some(
        match name {
            "code" => "code: a function",
            "void" => "void",
            "bool" => "bool",
            "char" => "char",
            "wchar2" => "a wide character of 2 bytes",
            "wchar4" => "a wide character of 4 bytes",
            _ => return None,
        }
        .to_string(),
    )
}

/// Each [`KEPT`] typedef as decomp is told it ([`kept_typedefs`]).
pub fn kept_described() -> Vec<Described> {
    KEPT.iter()
        .filter_map(|n| {
            Some(Described {
                name: n.to_string(),
                shape: Shape::Typedef {
                    to: kept_core(n)?.to_string(),
                },
                from: if matches!(*n, "pid_t" | "off_t" | "mode_t") {
                    POSIX_KEPT_FROM
                } else {
                    KEPT_FROM
                }
                .into(),
                source: Source::Kept,
            })
        })
        .collect()
}

/// One library's facts: its measurement and its names document (either may be empty).
#[derive(Debug, Clone, Copy)]
pub struct Library<'a> {
    pub measured: &'a Value,
    pub names: &'a Map<String, Value>,
}

/// A type a manual page names, resolved in a pinned tree's headers (ps4-abi decision-20).
pub trait HeaderTypes {
    /// Each of `names` (a typedef's name, `pthread_once_t`) in the tree labelled `tree`: its type
    /// for amd64 with the typedefs at its top resolved (`struct pthread_once`, `unsigned int`), or
    /// why it has none.
    fn canonical(&self, tree: &str, names: &[String]) -> BTreeMap<String, Result<String, String>>;

    /// `struct <tag>` as the tree's headers define it, laid out for amd64 by the pinned clang
    /// (`atlas_external::freebsd_layout::read`, ps4-abi decision-20), or why it is not.
    fn layout(&self, tree: &str, tag: &str) -> Result<Layout, String>;
}

/// The pinned trees' headers, as atlas-external reads them.
impl HeaderTypes for PinnedTypes {
    fn canonical(&self, tree: &str, names: &[String]) -> BTreeMap<String, Result<String, String>> {
        PinnedTypes::canonical(self, tree, names)
    }

    fn layout(&self, tree: &str, tag: &str) -> Result<Layout, String> {
        PinnedTypes::layout(self, tree, tag)
    }
}

/// No headers: every name unresolved, so each type a page names is sent as a named opaque type.
pub struct NoHeaders;

impl HeaderTypes for NoHeaders {
    fn canonical(&self, _: &str, names: &[String]) -> BTreeMap<String, Result<String, String>> {
        names
            .iter()
            .map(|n| (n.clone(), Err("no pinned headers were given".to_string())))
            .collect()
    }

    fn layout(&self, _: &str, _: &str) -> Result<Layout, String> {
        Err("no pinned headers were given".into())
    }
}

/// What every library's names/ gives decomp before any prototype, in the order it is sent: C's
/// fixed-width typedefs ([`kept_typedefs`], ps4-abi ABI-166), every constant set bound, as an enum
/// (ps4-abi decision-41), and every names/ structure, each after those it holds. Each one sent is
/// described.
pub struct Told {
    pub commands: Vec<String>,
    /// Every type told, by the name decomp knows it by.
    pub described: BTreeMap<String, Described>,
    pub enums: Enums,
    /// Each names/ structure: its decomp line, or why it was not sent.
    pub structures: BTreeMap<String, Result<String, String>>,
    /// Each structure sent: its alignment and its size.
    pub sized: BTreeMap<String, (u64, u64)>,
    /// The structures declared opaque, each sent as an incomplete type: a typedef of `void`, C's own
    /// incomplete type, so that the C prints a pointer to it by its name and lays nothing out.
    pub opaque: BTreeSet<String>,
    /// The structures and enums sent: their names (an incomplete one's as [`incomplete`] writes it),
    /// alignments and sizes.
    pub structs: BTreeSet<String>,
    pub aligns: BTreeMap<String, u64>,
    pub sizes: BTreeMap<String, u64>,
}

impl Told {
    /// What `libraries`' names/ give, each constant set's family read from `families`.
    pub fn of(libraries: &[Library], families: &dyn Families) -> Told {
        Told::of_image(libraries, families, &BTreeSet::new())
    }

    /// As [`Told::of`], for an image whose annotations/ lay out the structures `own` names: one of
    /// them that names/ declares opaque has its fields there, and is not told as incomplete.
    pub fn of_image(libraries: &[Library], families: &dyn Families, own: &BTreeSet<&str>) -> Told {
        let mut out = Told {
            commands: kept_typedefs(),
            described: BTreeMap::new(),
            enums: Enums::of(libraries, families),
            structures: BTreeMap::new(),
            sized: BTreeMap::new(),
            opaque: BTreeSet::new(),
            structs: BTreeSet::new(),
            aligns: BTreeMap::new(),
            sizes: BTreeMap::new(),
        };
        for d in kept_described() {
            out.described.insert(d.name.clone(), d);
        }
        for (name, (command, words)) in &out.enums.commands {
            out.commands.push(command.clone());
            let set = out
                .enums
                .set_of(name)
                .map_or_else(|| name.clone(), str::to_string);
            // ATL-90: the size of its base (decision-24).
            let size = out.enums.sizes.get(name).copied().unwrap_or(4);
            out.described.insert(
                name.clone(),
                Described {
                    name: name.clone(),
                    shape: Shape::Enum {
                        size,
                        values: out.enums.listed.get(name).cloned().unwrap_or_default(),
                    },
                    from: words.clone(),
                    source: Source::Set { set },
                },
            );
            out.structs.insert(name.clone());
            out.aligns.insert(name.clone(), size);
            out.sizes.insert(name.clone(), size);
        }
        // decision-24: a set of a base that is no enum (none of its values could be told) is a
        // typedef of its base, so a parameter or a return spelling its name still reads, as a
        // number.
        for lib in libraries {
            for (name, base) in crate::constant_sets::bases(lib.names) {
                let size = crate::constant_sets::base_bits(&base).map(|b| b / 8);
                let (Some(size), Some(core)) = (size, kept_core(&base)) else {
                    continue;
                };
                if out.structs.contains(&name) || !usable_name(&name, &out.structs) {
                    continue;
                }
                out.commands
                    .push(format!("parse line typedef {base} {name};"));
                out.described.insert(
                    name.clone(),
                    Described {
                        name: name.clone(),
                        shape: Shape::Typedef { to: core.into() },
                        from: format!(
                            "the set {name}, a typedef of its base {base} (decision-24): no value \
                             of it is told as an enum"
                        ),
                        source: Source::Set { set: name.clone() },
                    },
                );
                out.structs.insert(name.clone());
                out.aligns.insert(name.clone(), size);
                out.sizes.insert(name, size);
            }
        }
        out.opaque_lines(libraries, own);
        out.structure_lines(libraries);
        out
    }

    /// Every structure of `libraries`' names/ declared opaque, before the structures whose fields
    /// point to it. One that an entry or the image (`own`) gives fields too is laid out by that, and
    /// is not incomplete.
    fn opaque_lines(&mut self, libraries: &[Library], own: &BTreeSet<&str>) {
        let entries = |opaque: bool| {
            libraries.iter().flat_map(move |l| {
                let list = l.names.get("structures").and_then(Value::as_array);
                list.into_iter()
                    .flatten()
                    .filter(move |e| (e["opaque"] == true) == opaque)
                    .filter_map(move |e| Some((e["structure"].as_str()?, l.measured)))
            })
        };
        let laid: BTreeSet<&str> = entries(false).map(|(name, _)| name).collect();
        for (name, measured) in entries(true) {
            if laid.contains(name) || own.contains(name) || !usable_name(name, &self.structs) {
                continue;
            }
            let library = measured["library"].as_str().unwrap_or("?");
            self.commands
                .push(format!("parse line typedef void {name};"));
            self.described.insert(
                name.to_string(),
                Described {
                    name: name.to_string(),
                    shape: Shape::Opaque {
                        why: OPAQUE.to_string(),
                    },
                    from: format!("names/{library}.yaml"),
                    source: Source::Names {
                        library: library.to_string(),
                    },
                },
            );
            self.structs.insert(incomplete(name));
            self.opaque.insert(name.to_string());
        }
    }

    /// Every structure of `libraries`' names/, each after those it holds.
    fn structure_lines(&mut self, libraries: &[Library]) {
        let mut pending: Vec<(Value, &Value)> = libraries
            .iter()
            .flat_map(|l| {
                l.names
                    .get("structures")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .map(move |e| (e.clone(), l.measured))
            })
            .map(|(e, m)| (self.enums.structure(&e), m))
            .collect();
        loop {
            let before = pending.len();
            let mut later = Vec::new();
            for (entry, measured) in pending {
                let name = entry["structure"].as_str().unwrap_or("").to_string();
                match structure_line(&entry, measured, &self.structs, &self.aligns, &self.sizes) {
                    Ok((line, align, size, members)) => {
                        let library = measured["library"].as_str().unwrap_or("?");
                        self.described.insert(
                            name.clone(),
                            Described {
                                name: name.clone(),
                                shape: Shape::Structure { size, members },
                                from: format!("names/{library}.yaml"),
                                source: Source::Names {
                                    library: library.to_string(),
                                },
                            },
                        );
                        self.commands.push(line.clone());
                        self.structs.insert(name.clone());
                        self.aligns.insert(name.clone(), align);
                        self.sizes.insert(name.clone(), size);
                        self.sized.insert(name.clone(), (align, size));
                        self.structures.insert(name, Ok(line));
                    }
                    Err(why) => {
                        self.structures.insert(name, Err(why));
                        later.push((entry, measured));
                    }
                }
            }
            pending = later;
            if pending.is_empty() || pending.len() == before {
                break;
            }
        }
    }

    /// A [`Carrier`] over `types` that knows what was told, the enums with it; `taken` the names
    /// decomp knows functions by.
    pub fn carrier<'a>(&self, types: &'a dyn HeaderTypes, taken: BTreeSet<String>) -> Carrier<'a> {
        let mut carrier = Carrier::new(
            types,
            (
                self.structs.clone(),
                self.aligns.clone(),
                self.sizes.clone(),
            ),
            taken,
        );
        carrier.enums = self.enums.clone();
        carrier
    }
}

/// What nothing describes is said to be.
pub fn undescribed(name: &str) -> String {
    format!(
        "nothing the decompiler was told describes `{name}`: it is its own reading, and no \
         layout or size is known"
    )
}

/// The type `ty` names: without qualifiers, pointers, a tag's keyword and an array's count; `None`
/// for `void`, for nothing and for a spelling with a signature, which names no one type
/// ([`types_named`]). The type a card's typedef leads to, as atlas-api's `type_link` is
/// the type a click opens (atlas-app holds the two to each other).
pub fn named(ty: &str) -> Option<String> {
    if has_signature(ty) {
        return None;
    }
    let base = ty.split('[').next().unwrap_or("").replace('*', " ");
    let base = base
        .split_whitespace()
        .filter(|w| !matches!(*w, "const" | "volatile" | "struct" | "union" | "enum"))
        .collect::<Vec<_>>()
        .join(" ");
    (!base.is_empty() && base != "void").then_some(base)
}

/// One step of a typedef's chain: `name` is a typedef of `to`, as `from` says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub name: String,
    pub to: String,
    pub from: String,
    pub source: Source,
}

/// A type as its card shows it (ATL-23), wherever it is shown: what describes it, its size, and a
/// typedef's chain down to its base.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub name: String,
    /// What describes it; `None` where nothing does, and then nothing else is said.
    pub described: Option<Described>,
    /// Its size in bytes, where it is known; a typedef's, its base type's.
    pub size: Option<u64>,
    /// A typedef's chain, this one first, down to `base`.
    pub chain: Vec<Step>,
    /// A typedef's base type.
    pub base: Option<String>,
}

/// The card of the type known as `name`, each type it names described by `lookup`; a typedef
/// followed down to its base, one that loops or names nothing described ending there.
pub fn card(
    name: &str,
    lookup: impl Fn(&str) -> Result<Option<Described>, String>,
) -> Result<Card, String> {
    let mut card = Card {
        name: name.to_string(),
        described: None,
        size: None,
        chain: Vec::new(),
        base: None,
    };
    let Some(d) = lookup(name)? else {
        return Ok(card);
    };
    match &d.shape {
        Shape::Structure { size, .. } | Shape::Union { size, .. } | Shape::Enum { size, .. } => {
            card.size = Some(*size)
        }
        Shape::Core { size } => card.size = *size,
        Shape::Opaque { .. } => {}
        Shape::Typedef { to } => {
            let mut step = (
                name.to_string(),
                to.clone(),
                d.from.clone(),
                d.source.clone(),
            );
            loop {
                let (n, to, from, source) = step;
                card.chain.push(Step {
                    name: n,
                    to: to.clone(),
                    from,
                    source,
                });
                let link = named(&to);
                let next = match &link {
                    Some(l) if to.trim() == l => lookup(l)?,
                    // A pointer, or an array: as big as it is, whatever it points to.
                    _ => None,
                };
                let looped = card.chain.iter().any(|s| s.name == to.trim());
                match next {
                    Some(Described {
                        shape: Shape::Typedef { to: further },
                        from,
                        source,
                        ..
                    }) if !looped && card.chain.len() < 16 => {
                        step = (to.trim().to_string(), further, from, source)
                    }
                    other => {
                        card.size = match other.map(|d| d.shape) {
                            Some(Shape::Structure { size, .. })
                            | Some(Shape::Union { size, .. })
                            | Some(Shape::Enum { size, .. }) => Some(size),
                            Some(Shape::Core { size }) => size,
                            _ if to.trim().ends_with('*') => Some(8),
                            _ => None,
                        };
                        card.base = Some(to.trim().to_string());
                        break;
                    }
                }
            }
        }
    }
    card.described = Some(d);
    Ok(card)
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_external::constants::Family;

    /// decomp's own types are its own, sized where their name says; any other name is none of
    /// them (the control), so nothing describes it.
    #[test]
    fn decomps_own_types_are_said_to_be_its_own() {
        let size = |n: &str| match core(n).map(|d| d.shape) {
            Some(Shape::Core { size }) => Some(size),
            _ => None,
        };
        assert_eq!(Some(Some(4)), size("int4"));
        assert_eq!(Some(Some(8)), size("xunknown8"));
        assert_eq!(Some(Some(8)), size("undefined8"));
        assert_eq!(Some(None), size("void"));
        assert_eq!(None, size("timespec"));
        assert_eq!(None, size("int0"));
        let kept = kept_described();
        assert!(kept
            .iter()
            .any(|d| d.name == "int64_t" && d.shape == Shape::Typedef { to: "int8".into() }));
        assert_eq!(
            Some("a signed integer of 8 bytes".into()),
            core_words("int8")
        );
        assert_eq!(None, core_words("timespec"));
    }

    struct NoFamily;

    impl Families for NoFamily {
        fn family(&self, tree: &str, _: &str, _: &str) -> Result<Family, String> {
            Err(format!("no tree {tree}"))
        }
    }

    /// atl-107.89: a structure declared opaque, in one library's names/ or in two, is told once, as
    /// an incomplete type before the structure that points to it, whose field keeps its type. The
    /// controls: one that holds it by value is not laid out, and an entry with fields in another
    /// library lays the type out, so nothing tells it incomplete.
    #[test]
    fn an_opaque_structure_is_told_once_unless_an_entry_lays_it_out() {
        let holder = |ty: &str| {
            serde_json::json!({"structure": "SceTinyHolder",
                "fields": [{"offset": 0, "name": "device", "type": ty}]})
        };
        let opaque = serde_json::json!({"structure": "SceTinyDevice", "opaque": true});
        let laid = serde_json::json!({"structure": "SceTinyDevice",
            "fields": [{"offset": 0, "name": "state", "type": "uint32_t"}]});
        let told = |ty: &str, second: &Value| {
            let measured = [
                serde_json::json!({"library": "libSceTiny"}),
                serde_json::json!({"library": "libSceTinyOther"}),
            ];
            let names = [
                serde_json::json!({"structures": [holder(ty), opaque]}),
                serde_json::json!({"structures": [second]}),
            ]
            .map(|v| v.as_object().unwrap().clone());
            let library = |i: usize| Library {
                measured: &measured[i],
                names: &names[i],
            };
            Told::of(&[library(0), library(1)], &NoFamily)
        };
        let line = "parse line typedef void SceTinyDevice;";
        let at = |t: &Told, c: &str| t.commands.iter().position(|x| x.contains(c));

        let t = told("SceTinyDevice *", &opaque);
        assert_eq!(1, t.commands.iter().filter(|c| *c == line).count());
        assert!(
            at(&t, line) < at(&t, "SceTinyDevice *device;"),
            "{:?}",
            t.commands
        );
        assert!(t.opaque.contains("SceTinyDevice"));
        assert!(!t.structs.contains("SceTinyDevice") && !t.sizes.contains_key("SceTinyDevice"));
        assert_eq!(Err(OPAQUE.to_string()), t.structures["SceTinyDevice"]);

        let t = told("SceTinyDevice", &opaque);
        assert!(t.structures["SceTinyHolder"].is_err(), "{:?}", t.commands);

        let t = told("SceTinyDevice *", &laid);
        assert_eq!(None, at(&t, line));
        assert!(t.opaque.is_empty() && t.structs.contains("SceTinyDevice"));
    }
}
