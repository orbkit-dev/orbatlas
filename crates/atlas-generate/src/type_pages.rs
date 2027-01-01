// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A page for every type the site's declarations use (ATL-35): each type a prototype, a manual
//! page or a structure's field spells, and every structure names/ defines, at
//! [`type_url`]. ⚠ Each is described by the one path the decompiler's type card takes
//! ([`atlas_choices::described`]): names/' structures, constant sets and C's fixed-width typedefs as
//! [`Told`] tells them, a FreeBSD type as [`atlas_choices::described::Carrier`] carries it from the
//! pinned FreeBSD 11 headers, laid out by the pinned clang, and the card ([`card`]) over both.
//! Nothing here lays a type out, and a type nothing describes is said to be, with no layout.
//!
//! Plain data that serializes, as the rest of [`crate::reader`]: [`crate::site`] renders it.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde_json::Value;

use atlas_choices::described::{
    card, core, core_words, named, type_base, Described, FunctionPointer, Library, Shape, Source,
    Told, KEPT, SCALARS,
};

/// Where the type pages are.
pub const DIR: &str = "types";
/// The index of every type page.
pub const INDEX: &str = "types/index.html";
/// The pinned tree a FreeBSD type is carried from: FreeBSD 11, whose syscalls.master and pages
/// names/ cites and whose libc orbsdk builds.
pub const TREE: &str = "11";

/// A type's page, `types/<name>.html`: its name alone, so a link to it stays good.
pub fn type_url(name: &str) -> String {
    format!("{DIR}/{name}.html")
}

/// A type's evidence on `target` on the site, `abi.orbkit.dev/types/<name>.html#evidence` (PS4's;
/// `#evidence-ps5` PS5's, decision-20), as its header's definition links it (ATL-34, ATL-35).
pub fn evidence_url(target: crate::platform::Target, name: &str) -> String {
    format!(
        "{}/{}#{}",
        crate::reader::SITE,
        type_url(name),
        target.evidence_id()
    )
}

/// A link to a type's page.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct TypeLink {
    pub name: String,
    pub url: String,
}

/// A page that uses a type: a function's prototype or manual page, or a structure's field.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Use {
    /// `sceKernelFstat`, `struct stat.st_atim`.
    pub what: String,
    pub url: String,
}

/// One field of a structure's page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FieldView {
    pub name: String,
    pub offset: u64,
    pub size: u64,
    /// Its type as its source spells it.
    pub ty: String,
    pub link: Option<TypeLink>,
}

/// One step of a typedef's chain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StepView {
    pub name: String,
    /// What it is a typedef of, in C's words where its source gives them.
    pub to: String,
    pub link: Option<TypeLink>,
}

/// A type's page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TypePage {
    /// The name the decompiler knows it by, and the page's.
    pub name: String,
    pub url: String,
    /// As C spells it: `struct stat`, `clockid_t`.
    pub title: String,
    /// `structure`, `typedef`, `enum`, `base type`, `opaque`, or `not described`.
    pub kind: String,
    /// Whether anything describes it; a page of a type nothing describes has no layout.
    pub described: bool,
    /// Whether its layout is measured on the console (a names/ structure) rather than FreeBSD's.
    pub measured: bool,
    /// Whether its size is a length somebody read in the code (atl-107.95), and no measurement.
    pub size_read: bool,
    /// Where its description comes from, in one sentence.
    pub source: String,
    /// The same in a word, as the index lists it.
    pub source_word: String,
    pub size: Option<u64>,
    pub fields: Vec<FieldView>,
    pub chain: Vec<StepView>,
    pub values: Vec<(String, i64)>,
    /// Why it has no layout, where it is opaque, not laid out, or described by nothing.
    pub why: Option<String>,
    /// A names/ structure's `_Static_assert`s, as its header carries them.
    pub asserts: Vec<String>,
    /// A names/ structure's evidence, a sentence each (ATL-34).
    pub evidence: Vec<String>,
    /// Every page that uses it.
    pub used_by: Vec<Use>,
}

/// What a library's names give the type pages: its names document, and of its measurement its
/// name and the layouts (a measurement's `library` and `structures` alone).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Named {
    pub names: serde_json::Map<String, Value>,
    pub measured: Value,
}

impl Named {
    /// `names`, and of `measured` what the type pages read.
    pub fn of(names: serde_json::Map<String, Value>, measured: Option<&Value>) -> Named {
        let measured = match measured {
            Some(m) => serde_json::json!({
                "library": m["library"].clone(),
                "structures": m["structures"].clone(),
            }),
            None => Value::Null,
        };
        Named { names, measured }
    }
}

/// A names/ structure's asserts and evidence, from the header's code (ATL-34).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Measured {
    pub asserts: Vec<String>,
    pub evidence: Vec<String>,
}

/// Whether `base` is C's own type, which no page describes: a keyword's spelling (`int`,
/// `unsigned long`, `void`), or one decomp knows as its own; C's fixed-width typedefs ([`KEPT`])
/// are not.
fn c_own(base: &str) -> bool {
    !KEPT.contains(&base)
        && (base.contains(' ') || SCALARS.iter().any(|(c, _)| *c == base) || core(base).is_some())
}

/// The arguments of an mdoc macro line after the macro, each quoted one whole.
fn mdoc_args(rest: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = rest.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            ' ' | '\t' => {}
            '"' => {
                let mut arg = String::new();
                for d in chars.by_ref() {
                    if d == '"' {
                        break;
                    }
                    arg.push(d);
                }
                out.push(arg);
            }
            c => {
                let mut arg = c.to_string();
                while let Some(d) = chars.peek() {
                    if *d == ' ' || *d == '\t' {
                        break;
                    }
                    arg.push(*d);
                    chars.next();
                }
                out.push(arg);
            }
        }
    }
    out
}

/// Every type spelling a manual page uses: each `.Ft` and `.Vt`, and each parameter of an `.Fn`
/// with its list and of an `.Fo` block's `.Fa`s, in the page's order; for a function pointer, each
/// type its signature names.
pub fn manual_types(mdoc: &str) -> Vec<String> {
    let param = |p: &str| match FunctionPointer::declared(p) {
        Ok((f, _)) => f.spelling(),
        Err(_) => atlas_external::freebsd_man::split_param(p).ty,
    };
    let mut out = Vec::new();
    let mut in_fo = false;
    for line in mdoc.lines() {
        let Some((mac, rest)) = line
            .strip_prefix('.')
            .map(|l| l.split_once(' ').unwrap_or((l, "")))
        else {
            continue;
        };
        // A delimiter (`.`, `,`, `)`) is punctuation after the type, not a part of it.
        let args: Vec<String> = mdoc_args(rest)
            .into_iter()
            .filter(|a| {
                !matches!(
                    a.as_str(),
                    "." | "," | ";" | ":" | "(" | ")" | "[" | "]" | "?" | "!"
                )
            })
            .collect();
        match mac {
            "Ft" | "Vt" if !args.is_empty() => {
                let text = args.join(" ");
                match returned_pointer(&text) {
                    Some((returned, params)) => {
                        out.push(returned);
                        out.extend(params.iter().map(|a| param(a)));
                    }
                    None => out.push(text),
                }
            }
            "Fn" => out.extend(args.iter().skip(1).map(|a| param(a))),
            "Fo" => in_fo = true,
            "Fc" => in_fo = false,
            "Fa" if in_fo => out.extend(args.iter().map(|a| param(a))),
            _ => {}
        }
    }
    // A function pointer is the types its signature names.
    out.iter()
        .flat_map(|t| atlas_choices::described::types_named(t).unwrap_or_default())
        .collect()
}

/// The type and the parameters of a function that returns a function pointer, as `crate::manuals`
/// declares it whole: `void (*)(int)` and `int a` of `void (*f(int a))(int)`. `None` for a type.
fn returned_pointer(declared: &str) -> Option<(String, Vec<String>)> {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    // The name is the first word inside the brackets with a list of its own.
    let inside = declared.find('(')? + 1;
    let (name, open) = declared[inside..].match_indices('(').find_map(|(n, _)| {
        let open = inside + n;
        let before = declared[inside..open].trim_end_matches(word);
        (before.len() < n).then_some((inside + before.len(), open))
    })?;
    if !declared[inside..name].trim_start().starts_with(['*', '(']) {
        return None;
    }
    let mut params = vec![String::new()];
    let mut depth = 0u32;
    for (n, c) in declared[open + 1..].char_indices() {
        match c {
            ')' if depth == 0 => {
                let after = &declared[open + 1 + n + 1..];
                params.retain(|p| !p.trim().is_empty());
                let returned = format!("{}{after}", declared[..name].trim_end());
                return Some((returned, params));
            }
            ',' if depth == 0 => {
                params.push(String::new());
                continue;
            }
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if let Some(p) = params.last_mut() {
            p.push(c);
        }
    }
    None
}

/// The type pages: of every structure `libraries`' names/ define and of every type `uses` spell
/// (each spelling with the page that uses it), and of every type a page's field or typedef leads
/// to, described as the decompiler is told them, a FreeBSD type carried from the pinned tree
/// [`TREE`]. `measured` is each names/ structure's asserts and evidence, by name.
pub fn pages(
    libraries: &[Library],
    uses: &[(String, Use)],
    measured: &BTreeMap<String, Measured>,
    pinned: &crate::Pinned,
) -> Vec<TypePage> {
    let families = pinned.families();
    let told = Told::of(libraries, &families);
    let tree = pinned.tree(TREE).map(atlas_external::Tree::label);
    let mut carrier = told.carrier(pinned.types(), BTreeSet::new());

    // Every spelling to describe, with the page that uses it; each names/ structure's library.
    let mut queue: Vec<(String, Option<Use>)> = Vec::new();
    let mut defined: BTreeMap<String, String> = BTreeMap::new();
    let mut size_read: BTreeSet<String> = BTreeSet::new();
    for l in libraries {
        let sets = atlas_choices::names::constant_set_sizes(l.names);
        let library = l
            .names
            .get("library")
            .and_then(Value::as_str)
            .unwrap_or("?");
        for e in l
            .names
            .get("structures")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(name) = e["structure"].as_str() else {
                continue;
            };
            defined.insert(name.to_string(), library.to_string());
            if atlas_choices::reach::is_sized_by_citation(e, l.measured, &sets) {
                size_read.insert(name.to_string());
            }
            queue.push((name.to_string(), None));
            for f in e["fields"].as_array().into_iter().flatten() {
                if let (Some(ty), Some(field)) = (f["type"].as_str(), f["name"].as_str()) {
                    queue.push((
                        ty.to_string(),
                        Some(Use {
                            what: format!("{name}.{field}"),
                            url: type_url(name),
                        }),
                    ));
                }
            }
        }
    }
    queue.extend(uses.iter().map(|(s, u)| (s.clone(), Some(u.clone()))));
    queue.reverse();
    if let Some(tree) = &tree {
        carrier.prefetch(tree, queue.iter().map(|(s, _)| s.as_str()));
    }

    // Each type by its name: whether it was spelled `struct <tag>`, the name the decompiler knows
    // it by where that is another, why nothing describes it, and what uses it.
    struct Seen {
        tagged: bool,
        known_as: Option<String>,
        why: Option<String>,
        used_by: BTreeSet<Use>,
    }
    let mut seen: BTreeMap<String, Seen> = BTreeMap::new();
    let lookup = |carrier: &atlas_choices::described::Carrier, n: &str| -> Option<Described> {
        told.described
            .get(n)
            .or_else(|| carrier.described.get(n))
            .cloned()
            .or_else(|| core(n))
    };
    while let Some((spelling, used)) = queue.pop() {
        let Some((base, _, tagged)) = type_base(&spelling) else {
            continue;
        };
        if base.is_empty() || c_own(&base) {
            continue;
        }
        if let Some(s) = seen.get_mut(&base) {
            s.used_by.extend(used);
            continue;
        }
        let mut s = Seen {
            tagged,
            known_as: None,
            why: None,
            used_by: used.into_iter().collect(),
        };
        if lookup(&carrier, &base).is_none() {
            match &tree {
                Some(tree) => {
                    let whole = if tagged {
                        format!("struct {base}")
                    } else {
                        base.clone()
                    };
                    match carrier.map(tree, &whole, &mut Vec::new(), &mut Vec::new()) {
                        Ok(text) => s.known_as = named(&text).filter(|n| *n != base),
                        Err(why) => s.why = Some(why),
                    }
                }
                None => s.why = Some(format!("no pinned FreeBSD {TREE} tree was given")),
            }
        }
        let known = s.known_as.clone().unwrap_or_else(|| base.clone());
        match lookup(&carrier, &known).map(|d| d.shape) {
            Some(Shape::Structure { members, .. } | Shape::Union { members, .. }) => {
                let title = if tagged {
                    format!("struct {base}")
                } else {
                    base.clone()
                };
                for m in members {
                    queue.push((
                        m.spelling().to_string(),
                        Some(Use {
                            what: format!("{title}.{}", m.name),
                            url: type_url(&base),
                        }),
                    ));
                }
            }
            Some(Shape::Typedef { to }) => {
                if let Some(n) = named(&to).filter(|n| lookup(&carrier, n).is_some()) {
                    queue.push((n, None));
                }
            }
            _ => {}
        }
        seen.insert(base, s);
    }

    let has_page = |n: &str| seen.contains_key(n);
    let link = |spelling: &str| {
        named(spelling)
            .and_then(|n| type_base(&n).map(|(b, _, _)| b))
            .filter(|b| has_page(b))
            .map(|b| TypeLink {
                url: type_url(&b),
                name: b,
            })
    };
    let lookup = |n: &str| Ok(lookup(&carrier, n));
    seen.iter()
        .map(|(name, s)| {
            let known = s.known_as.as_deref().unwrap_or(name);
            let c = card(known, lookup).unwrap_or_else(|_| atlas_choices::described::Card {
                name: known.to_string(),
                described: None,
                size: None,
                chain: Vec::new(),
                base: None,
            });
            let names = defined.get(name).map(|library| {
                let why = match told.structures.get(name) {
                    Some(Err(why)) => Some(why.clone()),
                    _ => None,
                };
                (library.clone(), why)
            });
            let why = names
                .as_ref()
                .and_then(|(_, w)| w.clone())
                .or_else(|| s.why.clone());
            let mut p = page(name, s.tagged, why, &s.used_by, c, (measured, names), &link);
            if p.measured && size_read.contains(name) {
                p.size_read = true;
                p.source = p.source.replace(
                    "Every size and offset below is a measurement of the image, asserted by the \
                     header;",
                    "Its size is no measurement: it is the length the library hands on with the \
                     pointer, by the reading its evidence names. Every offset below is a measurement \
                     of the image. The header asserts them all;",
                );
                p.source_word = "measured, its size read in the code".into();
            }
            p
        })
        .collect()
}

/// A names/ structure's library, and why it is not laid out, where it is not.
type Defined = (String, Option<String>);

/// `ty`, decomp's words, in C's where it is one of decomp's own types.
fn c_words(ty: &str) -> String {
    core_words(ty.trim()).unwrap_or_else(|| ty.trim().to_string())
}

/// The page of the type `name` from its card.
fn page(
    name: &str,
    tagged: bool,
    why: Option<String>,
    used_by: &BTreeSet<Use>,
    c: atlas_choices::described::Card,
    (measured, names): (&BTreeMap<String, Measured>, Option<Defined>),
    link: &dyn Fn(&str) -> Option<TypeLink>,
) -> TypePage {
    let mut p = TypePage {
        name: name.to_string(),
        url: type_url(name),
        title: if tagged {
            format!("struct {name}")
        } else {
            name.to_string()
        },
        kind: "not described".into(),
        described: false,
        measured: false,
        size_read: false,
        source: format!(
            "Nothing describes {}: no structure of names/, no constant set, and no type the pinned \
             FreeBSD {TREE} headers define and its clang lays out. No layout and no size is given.",
            if tagged {
                format!("struct {name}")
            } else {
                name.to_string()
            }
        ),
        source_word: "not described".into(),
        size: c.size,
        fields: Vec::new(),
        chain: c
            .chain
            .iter()
            .map(|s| StepView {
                name: s.name.clone(),
                to: match &s.source {
                    Source::Resolved { canonical, .. } => canonical.clone(),
                    _ => c_words(&s.to),
                },
                link: link(&s.to),
            })
            .collect(),
        values: Vec::new(),
        why,
        asserts: Vec::new(),
        evidence: Vec::new(),
        used_by: used_by.iter().cloned().collect(),
    };
    let tree_name = |label: &str| label.split(" @ ").next().unwrap_or(label).to_string();
    // An opaque structure of names/ is one that is not laid out.
    let laid = |d: &Described| {
        !matches!(
            (&d.shape, &d.source),
            (Shape::Opaque { .. }, Source::Names { .. })
        )
    };
    let Some(d) = c.described.filter(laid) else {
        if let Some((library, _)) = names {
            // A names/ structure not laid out (an opaque one, or one decomp cannot be told): its
            // header's asserts and evidence stand, and no layout is shown.
            p.kind = "structure".into();
            p.source = format!(
                "names/{library}.yaml defines it, and it is not laid out here: the header declares                  what its evidence says, and no field is shown."
            );
            p.source_word = "names/, not laid out".into();
            if let Some(m) = measured.get(name) {
                p.asserts = m.asserts.clone();
                p.evidence = m.evidence.clone();
            }
        }
        return p;
    };
    p.described = true;
    match &d.source {
        Source::Names { library } => {
            p.measured = true;
            p.source = format!(
                "Measured: names/{library}.yaml's structure, laid over the layouts its measurement {library}/structures.json \
                 records. Every size and offset below is a measurement of the image, asserted by the \
                 header; every name and type is a person's choice, with its evidence."
            );
            p.source_word = "measured".into();
            if let Some(m) = measured.get(name) {
                p.asserts = m.asserts.clone();
                p.evidence = m.evidence.clone();
            }
        }
        Source::FreeBsd { tree, header, line } => {
            p.source = format!(
                "{} {header}:{line}, laid out by the pinned clang; not measured on the console.",
                tree_name(tree)
            );
            p.source_word = format!("{}, not measured", tree_name(tree));
        }
        Source::Resolved { tree, canonical } => {
            p.source = format!(
                "{}'s headers resolve it to {canonical}; not measured on the console.",
                tree_name(tree)
            );
            p.source_word = format!("{}, not measured", tree_name(tree));
        }
        Source::Set { .. } => {
            p.source = format!("A constant set of names/: {}.", d.from);
            p.source_word = "constant set".into();
        }
        Source::Kept => {
            p.source =
                "C's fixed-width typedef: its width is C's, the same on every platform.".into();
            p.source_word = "C".into();
        }
        Source::Annotations | Source::Opaque | Source::Core => {
            p.source = d.from.clone();
            p.source_word = "other".into();
        }
    }
    let union = matches!(d.shape, Shape::Union { .. });
    match d.shape {
        Shape::Structure { members, .. } | Shape::Union { members, .. } => {
            p.kind = if union { "union" } else { "structure" }.into();
            p.fields = members
                .iter()
                .map(|m| FieldView {
                    name: m.name.clone(),
                    offset: m.offset,
                    size: m.size,
                    ty: match &m.spelled {
                        Some(s) => s.clone(),
                        None => c_words(&m.ty),
                    },
                    link: link(m.spelling()),
                })
                .collect();
        }
        Shape::Typedef { .. } => p.kind = "typedef".into(),
        Shape::Enum { values, .. } => {
            p.kind = "enum".into();
            p.values = values;
        }
        Shape::Opaque { why } => {
            p.kind = "opaque".into();
            p.why = Some(why);
        }
        Shape::Core { .. } => p.kind = "base type".into(),
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_manual_pages_types_are_its_return_its_parameters_and_its_variables() {
        let page = ".Sh SYNOPSIS\n.Ft \"int\"\n.Fn sceKernelFstat \"int fd\" \"struct stat *sb\"\n.Fo f\n.Fa \"clockid_t id\"\n.Fc\n.Sh DESCRIPTION\n.Fa sb\nholds a\n.Vt struct timespec .\n";
        assert_eq!(
            vec![
                "int",
                "int",
                "struct stat *",
                "clockid_t",
                "struct timespec"
            ],
            manual_types(page)
        );
    }

    /// atl-107.71: each type a signature names is a type of the page wherever its name stands. The
    /// control: a signature cut short names none.
    #[test]
    fn a_function_pointers_types_are_found_around_any_name() {
        let types = |arg: &str| manual_types(&format!(".Fn f \"{arg}\"\n"));
        for (arg, named) in [
            (
                "void (*start)(struct stat *)",
                vec!["struct stat *", "void"],
            ),
            (
                "void (* const start)(struct stat *)",
                vec!["struct stat *", "void"],
            ),
            (
                "void (**start)(struct stat *)",
                vec!["struct stat *", "void"],
            ),
            (
                "void (*(*start)(clockid_t))(struct stat *)",
                vec!["clockid_t", "struct stat *", "void"],
            ),
            ("void (*)(struct stat *)", vec!["struct stat *", "void"]),
            ("void (**start)(struct stat *", vec![]),
        ] {
            assert_eq!(named, types(arg), "{arg}");
        }
    }

    /// C's own types get no page; C's fixed-width typedefs and any other name do.
    #[test]
    fn cs_own_types_have_no_page() {
        for own in ["int", "char", "void", "unsigned long", "u_int", "bool"] {
            assert!(c_own(own), "{own}");
        }
        for not in ["int64_t", "size_t", "stat", "clockid_t", "SceKernelStat"] {
            assert!(!c_own(not), "{not}");
        }
    }
}
