// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! FreeBSD's manual pages, read for the prototypes in their SYNOPSIS (ps4-abi ABI-44, decision-15): a
//! function's return type, and each parameter's type and name. A source of **proposals** for a
//! person naming parameters, never of measurements.
//!
//! mdoc spells a prototype two ways, both after an optional `.Ft <return type>`:
//!
//! ```text
//! .Fn open "const char *path" "int flags" "..."
//! .Fo pthread_create
//! .Fa "pthread_t *thread"
//! .Fa "void *(*start_routine)(void *)"
//! .Fc
//! ```
//!
//! Only the SYNOPSIS section is read: elsewhere `.Fn open` is a reference, not a prototype.

use std::collections::BTreeMap;
use std::path::Path;

/// One parameter as the page writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Param {
    /// The type with the name taken out: `const char *`, `void *(*)(void *)`.
    pub ty: String,
    /// The name, where the page gives one.
    pub name: Option<String>,
}

/// One prototype from one page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prototype {
    pub name: String,
    pub returns: Option<String>,
    pub params: Vec<Param>,
    /// The page lists `...` after its fixed parameters.
    pub variadic: bool,
    /// The page, relative to the tree it was read from, and the line of the prototype.
    pub page: String,
    pub line: usize,
}

/// mdoc's string escapes a SYNOPSIS spells parentheses with (ps4-abi ABI-147): `\*(lp` and `\*(rp`, which
/// signal(3) needs to write its prototype without the typedef.
fn decode(s: &str) -> String {
    s.replace("\\*(lp", "(").replace("\\*(rp", ")")
}

/// The arguments of a macro line: double-quoted groups, or bare words, each with its escapes
/// decoded.
fn arguments(rest: &str) -> Vec<String> {
    split_arguments(rest)
        .into_iter()
        .map(|s| decode(&s))
        .collect()
}

/// The arguments of a macro line as it spells them.
fn split_arguments(rest: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = rest.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else if c == '"' {
            chars.next();
            let mut s = String::new();
            for c in chars.by_ref() {
                if c == '"' {
                    break;
                }
                s.push(c);
            }
            out.push(s);
        } else {
            let mut s = String::new();
            while let Some(&c) = chars.peek() {
                if c.is_whitespace() {
                    break;
                }
                s.push(c);
                chars.next();
            }
            out.push(s);
        }
    }
    out
}

/// `const char *path` into its type and its name; `void *(*start)(void *)` too; `int fildes[2]`
/// keeps its bound on the type.
pub fn split_param(text: &str) -> Param {
    let text = text.trim();
    let ident = |s: &str| {
        s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    // A function pointer: the name sits inside (*name).
    if let Some(open) = text.find("(*") {
        if let Some(close) = text[open..].find(')') {
            let name = &text[open + 2..open + close];
            if ident(name) {
                let ty = format!("{}(*{}", &text[..open], &text[open + close..]);
                return Param {
                    ty: ty.trim().to_string(),
                    name: Some(name.to_string()),
                };
            }
        }
    }
    let (body, bound) = match text.find('[') {
        Some(i) => (&text[..i], &text[i..]),
        None => (text, ""),
    };
    let body = body.trim_end();
    let cut = body
        .rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .map_or(0, |i| i + 1);
    let (ty, name) = body.split_at(cut);
    let keywords = [
        "int", "char", "void", "long", "short", "unsigned", "signed", "const", "struct", "double",
        "float",
    ];
    if !ident(name) || ty.trim().is_empty() || keywords.contains(&name) {
        return Param {
            ty: text.to_string(),
            name: None,
        };
    }
    Param {
        ty: format!("{}{bound}", ty.trim_end()),
        name: Some(name.to_string()),
    }
}

/// Every prototype in the SYNOPSIS of one page.
pub fn parse_page(text: &str, page: &str) -> Vec<Prototype> {
    let mut out = Vec::new();
    let mut in_synopsis = false;
    let mut returns: Option<String> = None;
    let mut open: Option<Prototype> = None;
    let add = |proto: &mut Prototype, arg: &str| {
        if arg == "..." {
            proto.variadic = true;
        } else if arg != "void" || !proto.params.is_empty() {
            proto.params.push(split_param(arg));
        }
    };
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim_end();
        if let Some(rest) = line.strip_prefix(".Sh ") {
            in_synopsis = rest.trim() == "SYNOPSIS";
            continue;
        }
        if !in_synopsis {
            continue;
        }
        let (mac, rest) = line.split_once(' ').unwrap_or((line, ""));
        match mac {
            // `Ns` after the type is mdoc's no-space macro, not a word of it (signal(3) of FreeBSD 9).
            ".Ft" => {
                let words: Vec<String> =
                    arguments(rest).into_iter().filter(|w| w != "Ns").collect();
                returns = Some(words.join(" "))
            }
            ".Fn" => {
                let args = arguments(rest);
                let Some((name, params)) = args.split_first() else {
                    continue;
                };
                let mut proto = Prototype {
                    name: name.clone(),
                    returns: returns.take(),
                    params: Vec::new(),
                    variadic: false,
                    page: page.to_string(),
                    line: i + 1,
                };
                for p in params {
                    add(&mut proto, p);
                }
                out.push(proto);
            }
            ".Fo" => {
                if let Some(name) = arguments(rest).first() {
                    open = Some(Prototype {
                        name: name.clone(),
                        returns: returns.take(),
                        params: Vec::new(),
                        variadic: false,
                        page: page.to_string(),
                        line: i + 1,
                    });
                }
            }
            ".Fa" => {
                if let Some(proto) = open.as_mut() {
                    for p in arguments(rest) {
                        add(proto, &p);
                    }
                }
            }
            ".Fc" => out.extend(open.take()),
            _ => {}
        }
    }
    out
}

/// Every prototype in the section 2 and 3 pages under `root` (`lib/` and `share/man/`), by function
/// name. A name some pages give more than once keeps each.
pub fn scan(root: &Path) -> Result<BTreeMap<String, Vec<Prototype>>, String> {
    fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|e| e == "2" || e == "3") {
                out.push(path);
            }
        }
    }
    let mut pages = Vec::new();
    for sub in ["lib", "share/man"] {
        walk(&root.join(sub), &mut pages);
    }
    if pages.is_empty() {
        return Err(format!("{}: no section 2 or 3 manual page", root.display()));
    }
    pages.sort();
    let mut out: BTreeMap<String, Vec<Prototype>> = BTreeMap::new();
    for path in pages {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let page = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .into_owned();
        for proto in parse_page(&text, &page) {
            out.entry(proto.name.clone()).or_default().push(proto);
        }
    }
    // The page named for the function first: memory.3 lists mmap too, but mmap.2 is its page.
    for (name, protos) in out.iter_mut() {
        protos.sort_by_key(|p| {
            let stem = Path::new(&p.page)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned());
            (stem.as_deref() != Some(name.as_str()), p.page.clone())
        });
    }
    Ok(out)
}

/// How the rest of a Sony export name after a rule's prefix becomes FreeBSD's name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spelling {
    /// `MutexDestroy` → `mutex_destroy`: a word starts at each capital, joined by `_`, lowercased.
    Snake,
    /// `Munmap` → `munmap`: lowercased whole.
    Lower,
}

/// One rule by which Sony's export name says which FreeBSD function it wraps (ps4-abi ABI-75).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExportRule {
    /// Sony's prefix, followed in a matching name by a capital.
    pub prefix: &'static str,
    /// What replaces the prefix.
    pub into: &'static str,
    pub spelling: Spelling,
    /// The rule as a person reads it, written into the source of what it proposes.
    pub reads: &'static str,
}

/// Every rule by which Sony's export name says which FreeBSD function it wraps (ps4-abi ABI-75). The
/// export name is a clean source, since its hash is the NID (ps4-abi decision-8); what it maps to is only a
/// candidate, held to the measurement like any other page (ps4-abi decision-15). A rule is added here or
/// nowhere, and `docs/names-schema.md` lists each.
pub const EXPORT_RULES: &[ExportRule] = &[
    ExportRule {
        prefix: "scePthread",
        into: "pthread_",
        spelling: Spelling::Snake,
        reads: "scePthreadXxxYyy → pthread_xxx_yyy",
    },
    ExportRule {
        prefix: "sceKernel",
        into: "",
        spelling: Spelling::Lower,
        reads: "sceKernelXxx → xxx",
    },
];

/// FreeBSD's name for a Sony export under [`EXPORT_RULES`], with the rule that gave it:
/// `scePthreadMutexDestroy` is `pthread_mutex_destroy`. `None` when no rule's prefix is followed by
/// a capital and letters or digits alone. Whether a page exists is not asked here.
pub fn name_for_sony_export(export: &str) -> Option<(String, &'static ExportRule)> {
    EXPORT_RULES.iter().find_map(|rule| {
        let rest = export.strip_prefix(rule.prefix)?;
        if !rest.starts_with(|c: char| c.is_ascii_uppercase())
            || !rest.chars().all(|c| c.is_ascii_alphanumeric())
        {
            return None;
        }
        let tail = match rule.spelling {
            Spelling::Lower => rest.to_ascii_lowercase(),
            Spelling::Snake => {
                let mut s = String::new();
                for c in rest.chars() {
                    if c.is_ascii_uppercase() && !s.is_empty() {
                        s.push('_');
                    }
                    s.push(c.to_ascii_lowercase());
                }
                s
            }
        };
        Some((format!("{}{tail}", rule.into), rule))
    })
}

/// The FreeBSD function a measured function is, and how that is known (the TUI's proposals and the
/// generator's descriptions both ask here, ps4-abi decision-24): its own name — `written` in names/, then
/// its export name from `known` — or the function its errno-wrapper template (ps4-abi ABI-43) or a
/// forwarder (ps4-abi ABI-71) passes every argument to, or, last, the name a rule of [`EXPORT_RULES`] reads
/// in its export name (ps4-abi ABI-75). A leading underscore of an export (`_fstat`) is FreeBSD's own alias.
/// `record` is the function's record in `measured/`, `known` a NID's export name, and `has_page`
/// whether some pinned tree has a page for a name. Whether that page agrees with the measurement is
/// not asked here.
pub fn freebsd_name(
    nid: &str,
    record: &serde_json::Value,
    written: Option<&str>,
    known: &dyn Fn(&str) -> Option<String>,
    has_page: &dyn Fn(&str) -> bool,
) -> Option<(String, String)> {
    let plain = |n: &str| n.trim_start_matches('_').to_string();
    // A name written in names/ hashes to the NID as surely as ps4libdoc's does.
    if let Some(n) = written.filter(|n| has_page(&plain(n))) {
        return Some((plain(n), "its name".into()));
    }
    let own = known(nid);
    if let Some(n) = own.as_deref().filter(|n| has_page(&plain(n))) {
        return Some((plain(n), "its export name".into()));
    }
    let callee = record["errno_wrapper"]["callee_nid"]
        .as_str()
        .and_then(known);
    if let Some(k) = callee.filter(|k| has_page(&plain(k))) {
        return Some((
            plain(&k),
            format!("the errno-wrapper template: every argument goes to {k} (ABI-43)"),
        ));
    }
    let forwarded = record["forwarder"]["callee_nid"].as_str().and_then(known);
    if let Some(k) = forwarded.filter(|k| has_page(&plain(k))) {
        return Some((
            plain(&k),
            format!("a forwarder: every argument goes to {k} (ABI-71)"),
        ));
    }
    // Last, the export name read by a rule of EXPORT_RULES (ps4-abi ABI-75).
    let export = own.or_else(|| written.map(str::to_string))?;
    let (name, rule) = name_for_sony_export(&export)?;
    has_page(&name).then(|| {
        let how = format!(
            "Sony's export name {export} → {name} (the rule {}, ABI-75)",
            rule.reads
        );
        (name, how)
    })
}

/// Whether the measurement shows SCE's error conversion: an errno wrapper (ps4-abi ABI-43), or a forwarder
/// of shape `errno-return` (ps4-abi ABI-71), or the conversion found wherever it is (ps4-abi ABI-130). Each returns a
/// failure as `0x80020000 | errno`.
pub fn converts_errno(record: &serde_json::Value) -> bool {
    !record["errno_wrapper"].is_null()
        || record["forwarder"]["shape"] == "errno-return"
        || !record["errno_conversion"].is_null()
}
