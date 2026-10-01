// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What we know about an image, as the console decompiler's commands (ABI-80, decision-25): the
//! prototypes the generator declares (`names/`, or decision-14's declarations from measurement
//! alone), the structures `names/` defines, laid out at their offsets, `noreturn` where `measured/`
//! says a function never returns, and syscalls as calls to FreeBSD's prototypes at the pinned commit.
//!
//! ⚠ Where we know nothing we say nothing: a function with no declaration gets no prototype, and
//! whatever decomp prints for it is its own guess. [`Facts::functions`] says, per function, which it
//! is, and a comment in the printed C says it too.
//!
//! The type mapping, the structure fillers and the syscall fixup: ps4-abi's docs/provenance.md,
//! "Decompiler facts (ABI-80)". Carried from ps4-abi's abi-core/src/ghidra_facts.rs (ATL-5.8).
//!
//! ⚠ What the generator declares (a names/ or decision-14 declaration) and what libc-report finds
//! of a libc page are atlas-generate's, which this crate may not hold (xtask check-deps): they reach
//! it through [`Declarations`] and [`LibcPages`], which atlas-app implements over atlas-generate.
//! The rules that choose between them, and everything decomp is told, stay here.

use std::collections::{BTreeMap, BTreeSet};

use atlas_choices::constant_sets;
use atlas_choices::names;
use atlas_external::constants::Families;
use atlas_external::freebsd::Syscall;
use atlas_external::freebsd_layout::{Layout, PinnedTypes};
use atlas_external::freebsd_man::split_param;
use atlas_format::measured::{self as model, Floor, Forwarder, Wrapper};
use atlas_image::ghidra_image::{self, BinaryImage};
use atlas_image::image::Image;
use serde_json::{Map, Value};

use crate::listing::Naming;

/// A declaration the generator writes, as decomp's facts need it (ps4-abi's generate::Declaration):
/// its text, and read back into its pieces ([`read_back`]); `None` where it could not be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declared {
    pub text: String,
    pub signature: Option<Signature>,
}

/// What one part of a generated declaration is, as far as reading it back needs: punctuation, a
/// part nothing says (the generator's `Status::Unknown`), or a part with any other status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Punctuation,
    Unknown,
    Said,
}

/// Where a function's declaration comes from: the generator's, from one library's measurement and
/// names (ps4-abi's `generate::function_declaration_as_written`). atlas-app implements it.
pub trait Declarations {
    /// The declaration of `nid` from `library`, `known` the name it is known by, and whether its
    /// list waits for exact arity (ABI-97 option D); or why there is none.
    fn declaration(
        &self,
        library: &Library,
        nid: &str,
        known: Option<&str>,
    ) -> Result<(Declared, bool), String>;
}

/// libc's page's declaration of a function (ps4-abi's `libc_report::LibcDeclaration`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibcDeclaration {
    /// The tree's label, `FreeBSD 11 @ <commit>`.
    pub tree: String,
    /// `<page>:<line>`.
    pub page: String,
    /// The page's return type; `None` where its SYNOPSIS gives none.
    pub returns: Option<String>,
    pub params: Vec<Param>,
    pub variadic: bool,
    /// The prototype as C declares it, under the export's name.
    pub prototype: String,
}

/// What libc-report says of an export linked by libc (ps4-abi's `libc_report::LibcDeclared`): the
/// agreeing page's declaration, or the first page that disagrees, and then nothing is declared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibcDeclared {
    Agrees(LibcDeclaration),
    Disagrees { tree: String, page: String },
}

impl LibcDeclared {
    /// The declaration, where the page agrees.
    pub fn agreed(&self) -> Option<&LibcDeclaration> {
        match self {
            LibcDeclared::Agrees(d) => Some(d),
            LibcDeclared::Disagrees { .. } => None,
        }
    }
}

/// libc's pages as libc-report reads them (decision-17, ABI-159, ABI-162): atlas-generate's, which
/// atlas-app gives.
pub trait LibcPages {
    /// libc-report's verdict on the export `export` measured as `record`
    /// (`libc_report::libc_declaration`); `None` for a function no pinned page makes libc's.
    fn declared(&self, export: &str, record: &Value) -> Option<LibcDeclared>;

    /// The page's declaration of `name`, imported from `library`, where that is libc itself and
    /// nothing measures it, so nothing checks it (`libc_report::libc_unchecked` over
    /// `LIBC_LIBRARIES`); `None` for any other library, or a name no pinned tree makes libc's.
    fn unchecked(&self, library: &str, name: &str) -> Option<LibcDeclaration>;
}

/// A generated declaration's parts read back into its return and parameters: the rule ps4-abi's
/// ghidra_facts `pieces` applied to `generate::Declaration`, for whoever implements [`Declarations`].
/// `None` where the parts are no declaration it can read.
pub fn read_back(parts: &[(String, Part)]) -> Option<Signature> {
    let said = |p: &(String, Part)| p.1 != Part::Punctuation;
    let returns = parts.first().filter(|p| said(p))?.0.clone();
    let open = parts.iter().position(|p| !said(p) && p.0 == "(")?;
    let close = parts.iter().rposition(|p| !said(p) && p.0 == ");")?;
    let mut groups: Vec<Vec<&(String, Part)>> = vec![Vec::new()];
    for p in parts.get(open + 1..close)? {
        if !said(p) && p.0 == ", " {
            groups.push(Vec::new());
        } else if let Some(g) = groups.last_mut() {
            g.push(p);
        }
    }
    let mut params = Vec::new();
    let mut variadic = false;
    for g in &groups {
        let typed: Vec<&&(String, Part)> = g.iter().filter(|p| said(p)).collect();
        match typed.as_slice() {
            [] => return None,
            [only] if only.0.is_empty() && only.1 == Part::Unknown => {
                return (groups.len() == 1).then_some(Signature {
                    returns,
                    params: None,
                    variadic: false,
                });
            }
            [only] if only.0 == "void" && groups.len() == 1 => {}
            [only] if only.0 == "..." => variadic = true,
            [ty, rest @ ..] => {
                let mut spelling = ty.0.clone();
                let mut name = None;
                for p in rest {
                    if p.0.starts_with('[') {
                        spelling.push_str(&p.0);
                    } else if !p.0.is_empty() {
                        name = Some(p.0.clone());
                    }
                }
                params.push((spelling, name));
            }
        }
    }
    Some(Signature {
        returns,
        params: Some(params),
        variadic,
    })
}

/// One library's facts: its measurement and its names document (either may be empty).
#[derive(Debug, Clone, Copy)]
pub struct Library<'a> {
    pub measured: &'a Value,
    pub names: &'a Map<String, Value>,
}

/// Where a function's prototype came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Prototype {
    /// Ours: the declaration the generator writes, and the decomp line it became.
    Ours {
        from: From,
        line: String,
        declaration: Declared,
        /// Each spelling decomp got in another form, as `struct stat * → void *`.
        substituted: Vec<String>,
    },
    /// FreeBSD's: the syscalls.master prototype of syscall `nr`, for a function `measured/` proves a
    /// thin wrapper of it (ABI-5 verdict `true`, ABI-131), under the function's own name.
    Wrapper {
        nr: u64,
        line: String,
        /// The table and line the prototype came from.
        source: String,
        /// The export whose name is the row's and that issues the number (decision-28), as the
        /// wrapper's floor records it; `None` where none does, and Sony may have reused the number.
        corroborated_by: Option<String>,
    },
    /// libc's: the page's prototype of a function linked by libc (decision-17), where libc-report
    /// finds it agrees with every fact measured (ABI-159), each type as the pinned tree's headers
    /// resolve it or else a named opaque type.
    Libc {
        line: String,
        declaration: LibcDeclaration,
        /// The `typedef` commands sent before it, one per type it names.
        types: Vec<String>,
        /// Each spelling decomp got in another form, as `void (*)(void) → code *`.
        substituted: Vec<String>,
    },
    /// FreeBSD's page's prototype of an import from libc itself ([`LIBC_LIBRARIES`]), which nothing
    /// measures, so nothing checks it (ABI-162): named by ps4libdoc where the name hashes to the
    /// import's NID (decision-8), carried as [`Prototype::Libc`]'s is.
    LibcUnchecked {
        line: String,
        declaration: LibcDeclaration,
        /// The library the import names.
        library: String,
        types: Vec<String>,
        substituted: Vec<String>,
    },
    /// None from us: what decomp prints is its own guess, and `why` says why we gave none.
    Guess { why: String },
}

impl Prototype {
    /// The decomp line sent, where one was.
    pub fn line(&self) -> Option<&str> {
        match self {
            Prototype::Ours { line, .. }
            | Prototype::Wrapper { line, .. }
            | Prototype::Libc { line, .. }
            | Prototype::LibcUnchecked { line, .. } => Some(line),
            Prototype::Guess { .. } => None,
        }
    }

    /// What the printed C's comment says of it.
    pub fn said(&self) -> String {
        match self {
            Prototype::Ours { from, .. } => format!("prototype: ours, from {}", from.word()),
            Prototype::Wrapper {
                nr,
                source,
                corroborated_by,
                ..
            } => {
                let number = match corroborated_by {
                    Some(export) => format!("the number corroborated by the export {export}"),
                    None => "no export corroborates the number: Sony may have reused it \
                             (decision-28)"
                        .into(),
                };
                format!(
                    "prototype: FreeBSD's, of syscall {nr} through a proven thin wrapper (ABI-5), \
                     {source}, {number}"
                )
            }
            Prototype::Libc { declaration, .. } => {
                format!("prototype: {}", libc_words(declaration))
            }
            Prototype::LibcUnchecked {
                declaration,
                library,
                ..
            } => format!("prototype: {}", unchecked_words(declaration, library)),
            Prototype::Guess { why } => format!("prototype: Ghidra's guess ({why})"),
        }
    }
}

/// A prototype's return and parameters, as the source it came from spells them (ABI-136.23): the
/// names/ declaration's C, the page's, or decomp's for a wrapper's syscalls.master line.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Signature {
    pub returns: String,
    /// Each parameter's type and name; `None` for an unspecified list, `sceFoo()`.
    pub params: Option<Vec<(String, Option<String>)>>,
    pub variadic: bool,
}

impl Prototype {
    /// Its return and parameters; `None` for Ghidra's guess, which we gave decomp nothing of.
    pub fn signature(&self) -> Option<Signature> {
        match self {
            Prototype::Ours { declaration, .. } => declaration.signature.clone(),
            Prototype::Libc { declaration, .. } | Prototype::LibcUnchecked { declaration, .. } => {
                Some(Signature {
                    returns: declaration.returns.clone().unwrap_or_default(),
                    params: Some(declaration.params.clone()),
                    variadic: declaration.variadic,
                })
            }
            Prototype::Wrapper { line, .. } => {
                let text = line
                    .strip_prefix("parse line extern ")?
                    .trim_end_matches(';');
                let open = text.find('(')?;
                let close = text.rfind(')')?;
                let head = split_param(&text[..open]);
                let mut variadic = false;
                let params = text[open + 1..close]
                    .split(',')
                    .map(str::trim)
                    .filter(|p| !p.is_empty() && *p != "void")
                    .filter(|p| {
                        let dots = *p == "...";
                        variadic |= dots;
                        !dots
                    })
                    .map(|p| {
                        let q = split_param(p);
                        (q.ty, q.name)
                    })
                    .collect();
                Some(Signature {
                    returns: head.ty,
                    params: Some(params),
                    variadic,
                })
            }
            Prototype::Guess { .. } => None,
        }
    }
}

/// What libc's prototype rests on, in words: the prototype itself, the page and the verdict.
pub fn libc_words(d: &LibcDeclaration) -> String {
    format!(
        "libc's `{}`, FreeBSD's page {} {}, which libc-report finds agrees with every fact measured \
         (decision-17)",
        d.prototype, d.tree, d.page
    )
}

/// What FreeBSD's page for an import from libc itself rests on, in words (ABI-162): the prototype,
/// the page, and that no measurement checks it.
pub fn unchecked_words(d: &LibcDeclaration, library: &str) -> String {
    format!(
        "FreeBSD's page, not checked against a measurement: `{}`, {} {}, for an import from \
         {library}, which nothing measures (ABI-162)",
        d.prototype, d.tree, d.page
    )
}

/// What libc declares, for the functions linked by libc (decision-17, ABI-159): libc-report over
/// the pinned trees' pages (`None` gives no libc declaration), and what resolves a type a page names
/// in a tree's headers.
pub struct Libc<'a> {
    pub pages: Option<&'a dyn LibcPages>,
    pub types: &'a dyn HeaderTypes,
    /// Where a constant set's FreeBSD family is read (decision-41).
    pub families: &'a dyn Families,
}

/// A type a manual page names, resolved in a pinned tree's headers (decision-20).
pub trait HeaderTypes {
    /// Each of `names` (a typedef's name, `pthread_once_t`) in the tree labelled `tree`: its type
    /// for amd64 with the typedefs at its top resolved (`struct pthread_once`, `unsigned int`), or
    /// why it has none.
    fn canonical(&self, tree: &str, names: &[String]) -> BTreeMap<String, Result<String, String>>;

    /// `struct <tag>` as the tree's headers define it, laid out for amd64 by the pinned clang
    /// (`atlas_external::freebsd_layout::read`, decision-20), or why it is not.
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum From {
    /// A `names/` entry.
    Names,
    /// A `names/` entry whose list waits for exact arity (ABI-97 option D): the header declares it
    /// unspecified, and the decompiler is given the list as the person wrote it.
    NamesPending,
    /// Decision-14: the measurement alone.
    Measured,
}

impl From {
    pub fn word(self) -> &'static str {
        match self {
            From::Names => "names/",
            From::NamesPending => {
                "names/, as written (the header declares it () until its arity is exact)"
            }
            From::Measured => "measured/ (decision-14)",
        }
    }
}

/// What the commands say about one function decomp knows by name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function {
    pub name: String,
    pub prototype: Prototype,
    /// Why it never returns, where `measured/` says so.
    pub noreturn: Option<String>,
}

impl Function {
    pub fn is_guess(&self) -> bool {
        matches!(self.prototype, Prototype::Guess { .. })
    }
}

/// One syscall number the image uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyscallFact {
    pub name: String,
    /// The function decomp calls for it.
    pub address: u64,
    /// The decomp line, from syscalls.master; `None` leaves the prototype to Ghidra's guess.
    pub prototype: Option<String>,
    /// The table and line the prototype came from.
    pub source: Option<String>,
    /// The listing's mark for a number Sony reused or added.
    pub reused: Option<String>,
}

/// The commands, in order, and what each part of them rests on.
#[derive(Debug, Clone, Default)]
pub struct Facts {
    pub commands: Vec<String>,
    /// Every function the XML names, by address.
    pub functions: BTreeMap<u64, Function>,
    pub syscalls: BTreeMap<u64, SyscallFact>,
    /// Each `names/` structure: its decomp line, or why it was not sent.
    pub structures: BTreeMap<String, Result<String, String>>,
    /// Each structure sent: its alignment and its size in decomp.
    pub sized: BTreeMap<String, (u64, u64)>,
    /// The volatile flag the fixup reads the carry flag from, and the base of the syscall table.
    pub syscall_failed: u64,
    pub syscall_base: u64,
    /// Every function with code, known by a name of its own, that we give no prototype: those
    /// whose parameters decomp may recover itself, as Ghidra's guess (ABI-131).
    pub recoverable: BTreeSet<String>,
    /// The names of the types carried for a FreeBSD prototype ([`Carrier`], ABI-159).
    pub types: BTreeSet<String>,
    /// Each constant set bound in names/, as the enum decomp is given (decision-41): its name in
    /// decomp, and what it rests on in words.
    pub enums: BTreeMap<String, String>,
}

// --- types ----------------------------------------------------------------------------------------

/// decomp's core type names (sleigh_arch.cc), which a parameter may not be named.
const CORE: &[&str] = &[
    "void",
    "bool",
    "uint1",
    "uint2",
    "uint4",
    "uint8",
    "int1",
    "int2",
    "int4",
    "int8",
    "float4",
    "float8",
    "float10",
    "float16",
    "xunknown1",
    "xunknown2",
    "xunknown4",
    "xunknown8",
    "code",
    "char",
    "wchar2",
    "wchar4",
];

/// C spellings whose width is fixed on LP64, and decomp's name for each.
const SCALARS: &[(&str, &str)] = &[
    ("void", "void"),
    ("bool", "bool"),
    ("_Bool", "bool"),
    ("char", "char"),
    ("signed char", "int1"),
    ("int8_t", "int1"),
    ("unsigned char", "uint1"),
    ("uint8_t", "uint1"),
    ("u_char", "uint1"),
    ("short", "int2"),
    ("short int", "int2"),
    ("int16_t", "int2"),
    ("unsigned short", "uint2"),
    ("uint16_t", "uint2"),
    ("u_short", "uint2"),
    ("wchar_t", "wchar4"),
    ("int", "int4"),
    ("signed", "int4"),
    ("signed int", "int4"),
    ("int32_t", "int4"),
    ("unsigned", "uint4"),
    ("unsigned int", "uint4"),
    ("uint32_t", "uint4"),
    ("u_int", "uint4"),
    ("long", "int8"),
    ("long int", "int8"),
    ("long long", "int8"),
    ("int64_t", "int8"),
    ("ssize_t", "int8"),
    ("intptr_t", "int8"),
    ("ptrdiff_t", "int8"),
    ("unsigned long", "uint8"),
    ("unsigned long long", "uint8"),
    ("uint64_t", "uint8"),
    ("size_t", "uint8"),
    ("uintptr_t", "uint8"),
    ("u_long", "uint8"),
    ("float", "float4"),
    ("double", "float8"),
];

/// A spelling decomp takes as it is, or with a substitution to list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mapped {
    pub text: String,
    pub substituted: Option<String>,
}

fn words(spelling: &str) -> String {
    spelling
        .replace('*', " * ")
        .split_whitespace()
        .filter(|w| !matches!(*w, "const" | "volatile" | "restrict" | "__restrict"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// C's fixed-width and size typedefs, which decomp is told under their own names, each a typedef
/// of its core type ([`kept_typedefs`], ABI-166): the C reads `size_t len`, not `uint8 len`.
pub const KEPT: &[&str] = &[
    "int8_t",
    "uint8_t",
    "int16_t",
    "uint16_t",
    "int32_t",
    "uint32_t",
    "int64_t",
    "uint64_t",
    "size_t",
    "ssize_t",
    "intptr_t",
    "uintptr_t",
    "ptrdiff_t",
];

/// The commands that give decomp each [`KEPT`] typedef, sent before any type names one.
pub fn kept_typedefs() -> Vec<String> {
    KEPT.iter()
        .filter_map(|n| {
            let core = SCALARS.iter().find(|(c, _)| c == n)?.1;
            Some(format!("parse line typedef {core} {n};"))
        })
        .collect()
}

/// A [`KEPT`] typedef's core type in decomp: its size.
fn kept_core(name: &str) -> Option<&'static str> {
    KEPT.contains(&name)
        .then(|| SCALARS.iter().find(|(c, _)| *c == name).map(|(_, d)| *d))
        .flatten()
}

/// `spelling` in decomp's type system, `structs` being the structures already sent; the error says
/// why it has none (see the module's comment). A [`KEPT`] typedef keeps its name (ABI-166); an array
/// is the pointer it decays to, as a parameter's is ([`local_type`] keeps a local's).
pub fn decomp_type(spelling: &str, structs: &BTreeSet<String>) -> Result<Mapped, String> {
    decomp_type_as(spelling, structs, true)
}

/// As [`decomp_type`], with `keep` false the mapping before ABI-166: every typedef its core type.
pub fn decomp_type_as(
    spelling: &str,
    structs: &BTreeSet<String>,
    keep: bool,
) -> Result<Mapped, String> {
    let original = spelling.trim();
    let substitute = |text: String| Mapped {
        substituted: Some(format!("{original} → {text}")),
        text,
    };
    if original.contains("(*") {
        return Ok(substitute("void *".into()));
    }
    // An array parameter is the pointer it decays to.
    if let Some(open) = original.find('[') {
        let base = decomp_type_as(&format!("{} *", &original[..open]), structs, keep)?;
        return Ok(Mapped {
            substituted: Some(format!("{original} → {}", base.text)),
            ..base
        });
    }
    let text = words(original);
    let stars = text.matches('*').count();
    let base = text.replace('*', " ");
    let base = base.split_whitespace().collect::<Vec<_>>().join(" ");
    let tag = base
        .strip_prefix("struct ")
        .or_else(|| base.strip_prefix("union "))
        .unwrap_or(&base);
    let known = SCALARS
        .iter()
        .find(|(c, _)| *c == base)
        .map(|(c, d)| if keep && KEPT.contains(c) { c } else { d }.to_string())
        .or_else(|| structs.contains(tag).then(|| tag.to_string()));
    let pointer = |b: &str| format!("{b} {}", "*".repeat(stars));
    match (known, stars) {
        (Some(b), 0) => Ok(Mapped {
            text: b,
            substituted: None,
        }),
        (Some(b), _) => Ok(Mapped {
            text: pointer(&b),
            substituted: None,
        }),
        (None, 0) => Err(format!(
            "`{original}` has a width only a header can give, and decomp is told none"
        )),
        (None, _) => Ok(substitute(pointer("void"))),
    }
}

/// A local's type in decomp's words, an array kept as the array it is (ABI-166): its element type
/// and its count, where it is one. A parameter's decays ([`decomp_type`]); a local's does not.
pub fn local_type(
    spelling: &str,
    structs: &BTreeSet<String>,
) -> Result<(String, Option<u64>), String> {
    match atlas_shared::types::array(&words(spelling)) {
        Some((base, count)) => Ok((decomp_type(base, structs)?.text, Some(count))),
        None => Ok((decomp_type(spelling, structs)?.text, None)),
    }
}

/// `ty name` as C writes it.
fn declare(ty: &str, name: Option<&str>) -> String {
    match name {
        Some(n) if ty.ends_with('*') => format!("{ty}{n}"),
        Some(n) => format!("{ty} {n}"),
        None => ty.to_string(),
    }
}

fn usable_name(name: &str, structs: &BTreeSet<String>) -> bool {
    names::is_c_identifier(name)
        && !CORE.contains(&name)
        && !structs.contains(name)
        && !SCALARS.iter().any(|(c, _)| *c == name)
        && !matches!(
            name,
            "struct" | "union" | "enum" | "const" | "extern" | "static" | "typedef" | "syscall"
        )
}

// --- declarations -----------------------------------------------------------------------------------

/// The decomp line for `d` under the name decomp knows the function by, and what was substituted.
fn prototype_line(
    d: &Declared,
    name: &str,
    structs: &BTreeSet<String>,
    enums: &Enums,
) -> Result<(String, Vec<String>), String> {
    prototype_line_as(d, name, structs, enums, true)
}

/// A names/ declaration's decomp line, with no constant set bound, by the type mapping of today
/// (`keep`) or of before ABI-166: what a test holds the two to, so that no function loses a
/// prototype it had (ABI-166's "never worse").
pub fn names_prototype(
    d: &Declared,
    name: &str,
    structs: &BTreeSet<String>,
    keep: bool,
) -> Result<(String, Vec<String>), String> {
    let enums = Enums {
        bindings: Vec::new(),
        names: Vec::new(),
        commands: BTreeMap::new(),
    };
    prototype_line_as(d, name, structs, &enums, keep)
}

fn prototype_line_as(
    d: &Declared,
    name: &str,
    structs: &BTreeSet<String>,
    enums: &Enums,
    keep: bool,
) -> Result<(String, Vec<String>), String> {
    if !names::is_c_identifier(name) {
        return Err(format!(
            "decomp knows it as {name}, which its C parser cannot read"
        ));
    }
    let p = d
        .signature
        .clone()
        .ok_or_else(|| format!("`{}` could not be read back", d.text))?;
    let Some(params) = p.params else {
        return Err(format!(
            "`{}` leaves its arguments unspecified, and so says nothing decomp can use",
            d.text
        ));
    };
    let mut substituted = Vec::new();
    let mut map = |spelling: &str| -> Result<String, String> {
        let m = decomp_type_as(spelling, structs, keep)?;
        substituted.extend(m.substituted);
        Ok(m.text)
    };
    // ABI-165: a set bound to the return, where it is 4 bytes, as decomp's enums are.
    let returns = map(&p.returns)?;
    let returns = match enums.returns(name) {
        Some(e) if matches!(returns.as_str(), "int4" | "uint4" | "int32_t" | "uint32_t") => {
            e.to_string()
        }
        _ => returns,
    };
    let mut list = Vec::new();
    for (spelling, pname) in &enums.params(name, &params) {
        let ty = map(spelling)?;
        let pname = pname.as_deref().filter(|n| usable_name(n, structs));
        list.push(declare(&ty, pname));
    }
    if p.variadic {
        list.push("...".into());
    }
    if list.is_empty() {
        list.push("void".into());
    }
    Ok((
        format!("parse line extern {};", {
            let head = declare(&returns, Some(name));
            format!("{head}({})", list.join(", "))
        }),
        substituted,
    ))
}

// --- constant sets, as enums (decision-41) -------------------------------------------------------

/// The constant sets names/ binds, as decomp's enums (ABI-161): each bound set once per name it is
/// given, a type's binding under the type's own name (`clockid_t`) unless that is a spelling decomp
/// knows already (`int32_t`), a parameter's or a field's under the set's. A value decomp's 4-byte
/// enum cannot hold is left out, and stays a number, as any value the set does not name does.
pub struct Enums {
    bindings: Vec<constant_sets::Binding>,
    /// Binding index → the enum's name.
    names: Vec<String>,
    /// Enum name → its command and what it rests on.
    pub commands: BTreeMap<String, (String, String)>,
}

impl Enums {
    pub fn of(libraries: &[Library], families: &dyn atlas_external::constants::Families) -> Enums {
        let mut out = Enums {
            bindings: Vec::new(),
            names: Vec::new(),
            commands: BTreeMap::new(),
        };
        for lib in libraries {
            let sets = constant_sets::sets(lib.names, families);
            for b in constant_sets::bindings(lib.names) {
                let Some((set, _)) = sets.iter().find(|(s, _)| s.name == b.set) else {
                    continue;
                };
                let name = match &b.target {
                    constant_sets::Target::Type(t) if usable_name(t, &BTreeSet::new()) => t.clone(),
                    _ => set.name.clone(),
                };
                let members: Vec<String> = set
                    .members
                    .iter()
                    .filter_map(|m| {
                        let v = u32::try_from(m.value)
                            .ok()
                            .or_else(|| i32::try_from(m.value).ok().map(|v| v as u32))?;
                        Some(format!("{} = {v}", m.name))
                    })
                    .collect();
                if members.is_empty() || !usable_name(&name, &BTreeSet::new()) {
                    continue;
                }
                out.commands.entry(name.clone()).or_insert_with(|| {
                    (
                        format!("parse line enum {name} {{ {} }};", members.join(", ")),
                        format!(
                            "the set {} ({}, {}), bound to {} (decision-41)",
                            set.name,
                            set.kind,
                            set.source_words(),
                            b.target.words()
                        ),
                    )
                });
                out.bindings.push(b);
                out.names.push(name);
            }
        }
        out
    }

    /// The enum argument `position` of `function`, spelled `ty`, is given: its own binding's, else
    /// its type's.
    pub fn param(&self, function: &str, position: usize, ty: &str) -> Option<&str> {
        let b = constant_sets::bound_to_param(&self.bindings, function, position, Some(ty))?;
        let i = self.bindings.iter().position(|x| x == b)?;
        Some(self.names[i].as_str())
    }

    /// The enum the field at `offset` of `structure`, spelled `ty`, is given.
    pub fn field(&self, structure: &str, offset: u64, ty: &str) -> Option<&str> {
        let b = constant_sets::bound_to_field(&self.bindings, structure, offset, Some(ty))?;
        let i = self.bindings.iter().position(|x| x == b)?;
        Some(self.names[i].as_str())
    }

    /// The enum what `function` returns is given (ABI-165).
    pub fn returns(&self, function: &str) -> Option<&str> {
        let b = constant_sets::bound_to_returns(&self.bindings, function)?;
        let i = self.bindings.iter().position(|x| x == b)?;
        Some(self.names[i].as_str())
    }

    /// The enum the parameter named `param` of the libc function `function` is given (ABI-165).
    fn libc_param(&self, function: &str, param: &str) -> Option<&str> {
        let b = constant_sets::bound_to_libc_param(&self.bindings, function, param)?;
        let i = self.bindings.iter().position(|x| x == b)?;
        Some(self.names[i].as_str())
    }

    /// `params` with each bound one's type the enum's: by its position, by a libc page's name for
    /// it, or by its type.
    fn params(&self, function: &str, params: &[Param]) -> Vec<Param> {
        params
            .iter()
            .enumerate()
            .map(|(i, (ty, n))| {
                let named = n.as_deref().and_then(|n| self.libc_param(function, n));
                let ty = named
                    .or_else(|| self.param(function, i, ty))
                    .map_or_else(|| ty.clone(), str::to_string);
                (ty, n.clone())
            })
            .collect()
    }

    /// A names/ structure entry with each bound field's type the enum's.
    fn structure(&self, entry: &Value) -> Value {
        let mut e = entry.clone();
        let name = entry["structure"].as_str().unwrap_or("").to_string();
        if let Some(fields) = e["fields"].as_array_mut() {
            for f in fields {
                let (Some(offset), Some(ty)) = (f["offset"].as_u64(), f["type"].as_str()) else {
                    continue;
                };
                if let Some(n) = self.field(&name, offset, ty) {
                    f["type"] = Value::String(n.to_string());
                }
            }
        }
        e
    }
}

// --- libc's prototypes (ABI-159) -------------------------------------------------------------------

/// The name a page's type spelling is built on, and how many pointers deep it is used: `pthread_once_t`
/// and 1 for `const pthread_once_t *`, `timespec` for `struct timespec *`; an array parameter is
/// the pointer it decays to. `None` for a function pointer.
fn type_base(spelling: &str) -> Option<(String, usize, bool)> {
    if spelling.contains("(*") {
        return None;
    }
    let (body, array) = match spelling.find('[') {
        Some(i) => (&spelling[..i], true),
        None => (spelling, false),
    };
    let text = words(body);
    let stars = text.matches('*').count() + usize::from(array);
    let base = text.replace('*', " ");
    let base = base.split_whitespace().collect::<Vec<_>>().join(" ");
    let tagged = base.starts_with("struct ") || base.starts_with("union ");
    let name = base
        .strip_prefix("struct ")
        .or_else(|| base.strip_prefix("union "))
        .unwrap_or(&base)
        .to_string();
    Some((name, stars, tagged))
}

/// A type a FreeBSD prototype spells, carried into decomp, or why it is not: its name in decomp and
/// the commands that declare it, and what it was carried as.
type Carried = Result<(String, Vec<String>, Option<String>), String>;

/// A parameter as FreeBSD spells it: its type and its name, where it has one.
type Param = (String, Option<String>);

/// The types a FreeBSD prototype spells, carried into decomp (ABI-159): the one path libc's
/// agreeing pages and a proven thin wrapper's syscalls.master row take. Each type decomp knows as
/// it is; a function pointer as `code *`; a typedef the pinned tree's headers resolve to a scalar
/// or a pointer as that typedef; a structure (a tag, or a typedef of one) laid out from the headers
/// by the pinned clang (decision-20), its members at their offsets; any other type through a
/// pointer as a named opaque type (`typedef xunknown1 <name>`), which claims no size and no field.
/// A type is carried once per image, under its own name unless decomp knows a function by it.
pub struct Carrier<'a> {
    types: &'a dyn HeaderTypes,
    /// The constant sets bound in names/, as enums (decision-41): known to decomp as types.
    pub enums: Enums,
    structs: BTreeSet<String>,
    aligns: BTreeMap<String, u64>,
    sizes: BTreeMap<String, u64>,
    /// The names decomp knows a function by, which no type may take.
    taken: BTreeSet<String>,
    resolved: BTreeMap<(String, String), Result<String, String>>,
    carried: BTreeMap<(String, String, bool), Carried>,
    /// The names sent as opaque types.
    opaque: BTreeSet<String>,
}

impl<'a> Carrier<'a> {
    /// A carrier over `types`, the names/ structures already sent (`structs`, `aligns`, `sizes`),
    /// and `taken`, the names decomp knows functions by.
    pub fn new(
        types: &'a dyn HeaderTypes,
        (structs, aligns, sizes): Sized,
        taken: BTreeSet<String>,
    ) -> Carrier<'a> {
        Carrier {
            types,
            enums: Enums {
                bindings: Vec::new(),
                names: Vec::new(),
                commands: BTreeMap::new(),
            },
            structs,
            aligns,
            sizes,
            taken,
            resolved: BTreeMap::new(),
            carried: BTreeMap::new(),
            opaque: BTreeSet::new(),
        }
    }

    /// The name of every type carried so far, opaque ones included.
    pub fn names(&self) -> BTreeSet<String> {
        self.carried
            .values()
            .filter_map(|c| c.as_ref().ok())
            .map(|(n, _, _)| n.clone())
            .chain(self.opaque.iter().cloned())
            .collect()
    }

    /// Whether decomp takes `spelling` as it is.
    fn known(&self, spelling: &str) -> bool {
        spelling.contains("(*")
            || decomp_type(spelling, &self.structs).is_ok_and(|m| m.substituted.is_none())
    }

    /// Resolves every typedef name `spellings` use in the tree labelled `tree`, in one reading of
    /// its headers.
    pub fn prefetch<'s>(&mut self, tree: &str, spellings: impl IntoIterator<Item = &'s str>) {
        let names: BTreeSet<String> = spellings
            .into_iter()
            .filter(|t| !self.known(t))
            .filter_map(type_base)
            .filter(|(n, _, tagged)| {
                !tagged && !self.resolved.contains_key(&(tree.to_string(), n.clone()))
            })
            .map(|(n, _, _)| n)
            .collect();
        if names.is_empty() {
            return;
        }
        let names: Vec<String> = names.into_iter().collect();
        for (n, r) in self.types.canonical(tree, &names) {
            self.resolved.insert((tree.to_string(), n), r);
        }
    }

    /// `spelling` in decomp's words, the commands declaring what it names pushed onto `commands`
    /// and each substitution onto `substituted`.
    pub fn map(
        &mut self,
        tree: &str,
        spelling: &str,
        commands: &mut Vec<String>,
        substituted: &mut Vec<String>,
    ) -> Result<String, String> {
        let original = spelling.trim();
        if original.contains("(*") {
            substituted.push(format!("{original} → code *"));
            return Ok("code *".into());
        }
        if let Ok(m) = decomp_type(original, &self.structs) {
            if m.substituted.is_none() {
                return Ok(m.text);
            }
        }
        let (base, stars, tagged) = type_base(original).ok_or("no type")?;
        let (name, lines, how) = self.carry(tree, &base, tagged, stars > 0)?;
        for l in lines {
            if !commands.contains(&l) {
                commands.push(l);
            }
        }
        if let Some(how) = how {
            substituted.push(format!("{original} → {name}, {how}"));
        }
        Ok(match stars {
            0 => name,
            n => format!("{name} {}", "*".repeat(n)),
        })
    }

    fn carry(&mut self, tree: &str, base: &str, tagged: bool, pointer: bool) -> Carried {
        let key = (tree.to_string(), base.to_string(), tagged);
        if let Some(done) = self.carried.get(&key).cloned() {
            return match done {
                Err(why) if pointer => self.opaque(base, &why),
                other => other,
            };
        }
        let name = if self.taken.contains(base) || !usable_name(base, &self.structs) {
            format!("struct_{base}")
        } else {
            base.to_string()
        };
        if !usable_name(&name, &self.structs) || self.taken.contains(&name) {
            return Err(format!("{base} is no name decomp can give a type"));
        }
        let canonical = if tagged {
            Ok(format!("struct {base}"))
        } else {
            let k = (tree.to_string(), base.to_string());
            if !self.resolved.contains_key(&k) {
                let r = self
                    .types
                    .canonical(tree, &[base.to_string()])
                    .remove(base)
                    .unwrap_or_else(|| Err(format!("{base} was not resolved")));
                self.resolved.insert(k.clone(), r);
            }
            self.resolved[&k].clone()
        };
        let done = canonical.and_then(|c| self.carried_as(tree, &name, &c));
        self.carried.insert(key, done.clone());
        match done {
            Err(why) if pointer => self.opaque(base, &why),
            other => other,
        }
    }

    /// `name`, whose type the headers resolve to `canonical`, as decomp's commands.
    fn carried_as(&mut self, tree: &str, name: &str, canonical: &str) -> Carried {
        let c = words(canonical);
        let tag = c
            .strip_prefix("struct ")
            .filter(|t| !t.contains('*') && !t.contains('['));
        if let Some(tag) = tag {
            let layout = self.types.layout(tree, tag)?;
            let fields: Vec<Value> = layout
                .members
                .iter()
                .map(
                    |m| serde_json::json!({"offset": m.offset, "name": m.name, "type": m.spelling}),
                )
                .collect();
            let refs: Vec<&Value> = fields.iter().collect();
            let (line, align, size) = layout_line(
                name,
                &refs,
                Some(layout.size),
                &self.structs,
                &self.aligns,
                &self.sizes,
            )?;
            self.aligns.insert(name.to_string(), align);
            self.sizes.insert(name.to_string(), size);
            return Ok((
                name.to_string(),
                vec![line],
                Some(format!(
                    "struct {tag} laid out from {} {}",
                    layout.tree,
                    layout.at(layout.line)
                )),
            ));
        }
        let text = match decomp_type(&c, &self.structs) {
            Ok(m) if m.substituted.is_none() => m.text,
            _ if c.ends_with('*') => "void *".to_string(),
            _ => return Err(format!("`{canonical}` has no carried form")),
        };
        Ok((
            name.to_string(),
            vec![format!(
                "parse line typedef {};",
                declare(&text, Some(name))
            )],
            None,
        ))
    }

    /// `base` through a pointer, as a named opaque type.
    fn opaque(&mut self, base: &str, why: &str) -> Carried {
        let name = if self.taken.contains(base) {
            format!("struct_{base}")
        } else {
            base.to_string()
        };
        if !usable_name(&name, &self.structs) {
            return Err(format!("{base} is no name decomp can give a type"));
        }
        self.opaque.insert(name.clone());
        Ok((
            name.clone(),
            vec![format!("parse line typedef xunknown1 {name};")],
            Some(format!("a named opaque type ({why})")),
        ))
    }

    /// The decomp line `extern <returns> <name>(<params>);`, the commands it needs first, and what
    /// was substituted. `by_register` gives a parameter no carried form `xunknown8`, as FreeBSD
    /// reads a syscall's argument from a register; otherwise such a parameter refuses the line.
    #[allow(clippy::too_many_arguments)]
    pub fn line(
        &mut self,
        tree: &str,
        name: &str,
        returns: &str,
        params: &[(String, Option<String>)],
        variadic: bool,
        by_register: bool,
    ) -> Result<(String, Vec<String>, Vec<String>), String> {
        if !names::is_c_identifier(name) {
            return Err(format!(
                "decomp knows it as {name}, which its C parser cannot read"
            ));
        }
        self.prefetch(
            tree,
            std::iter::once(returns).chain(params.iter().map(|(t, _)| t.as_str())),
        );
        let mut commands = Vec::new();
        let mut substituted = Vec::new();
        let map = |c: &mut Self, t: &str, cmds: &mut Vec<String>, subs: &mut Vec<String>| match c
            .map(tree, t, cmds, subs)
        {
            Err(_) if by_register => Ok("xunknown8".to_string()),
            other => other,
        };
        let returns = map(self, returns, &mut commands, &mut substituted)?;
        let mut typed = Vec::new();
        for (ty, pname) in params {
            typed.push((map(self, ty, &mut commands, &mut substituted)?, pname));
        }
        // A parameter may not be named as a type is: `struct rusage *rusage` is `rusage *`.
        let types = self.names();
        let mut list = Vec::new();
        for (ty, pname) in &typed {
            let pname = pname.as_deref().filter(|n| {
                usable_name(n, &self.structs) && !self.taken.contains(*n) && !types.contains(*n)
            });
            list.push(declare(ty, pname));
        }
        if variadic {
            list.push("...".into());
        }
        if list.is_empty() {
            list.push("void".into());
        }
        Ok((
            format!(
                "parse line extern {}({});",
                declare(&returns, Some(name)),
                list.join(", ")
            ),
            commands,
            substituted,
        ))
    }
}

/// The decomp line for libc's declaration `d` under `name` ([`Carrier::line`]), the commands it
/// needs first, and what was substituted.
fn libc_line(
    d: &LibcDeclaration,
    name: &str,
    carrier: &mut Carrier,
) -> Result<(String, Vec<String>, Vec<String>), String> {
    let returns = d
        .returns
        .as_deref()
        .ok_or("the page gives no return type")?;
    let params = carrier.enums.params(name, &d.params);
    // ABI-165: a set bound to what it returns, where that is a 4-byte int, as decomp's enums are.
    let returns = match carrier.enums.returns(name) {
        Some(e) if matches!(returns, "int" | "int32_t" | "unsigned int" | "uint32_t") => {
            e.to_string()
        }
        _ => returns.to_string(),
    };
    carrier.line(&d.tree, name, &returns, &params, d.variadic, false)
}

/// libc's declaration of the first of `nids` any library measures, as libc-report's verdict gives it
/// ([`LibcPages::declared`]); `None` for a function no pinned page makes libc's.
fn libc_of(
    libraries: &[Library],
    nids: &[String],
    naming: &Naming,
    name: &str,
    pages: &dyn LibcPages,
) -> Option<LibcDeclared> {
    nids.iter().find_map(|nid| {
        let record = libraries
            .iter()
            .find_map(|lib| lib.measured["functions"].get(nid))?;
        let export = naming.name(nid).unwrap_or_else(|| name.to_string());
        pages.declared(&export, record)
    })
}

// --- structures -----------------------------------------------------------------------------------

fn align_of(text: &str, aligns: &BTreeMap<String, u64>) -> Option<(u64, u64)> {
    if text.ends_with('*') {
        return Some((8, 8));
    }
    let text = kept_core(text).unwrap_or(text);
    let size = match text {
        "bool" | "char" | "int1" | "uint1" | "xunknown1" => 1,
        "int2" | "uint2" | "wchar2" | "xunknown2" => 2,
        "int4" | "uint4" | "float4" | "wchar4" | "xunknown4" => 4,
        "int8" | "uint8" | "float8" | "xunknown8" => 8,
        _ => return aligns.get(text).map(|a| (0, *a)),
    };
    Some((size, size))
}

/// `struct <name> { … };` for a `names/` entry over its measurement, with every byte range between
/// its fields an `unnamed<offset>` member, or why it is not sent. Returns the line, the
/// structure's alignment and its size.
fn structure_line(
    entry: &Value,
    measured: &Value,
    structs: &BTreeSet<String>,
    aligns: &BTreeMap<String, u64>,
    sizes: &BTreeMap<String, u64>,
) -> Result<(String, u64, u64), String> {
    let name = entry["structure"].as_str().unwrap_or("");
    if entry["opaque"] == true {
        return Err("opaque: its layout is not declared".into());
    }
    let size = names::structure_size(entry, measured);
    let fields: Vec<&Value> = entry["fields"].as_array().into_iter().flatten().collect();
    layout_line(name, &fields, size, structs, aligns, sizes)
}

/// The decomp type of a field of `name`: its type as names/ spells it, told in decomp's words, or,
/// where the field has no type (a global structure's may not, decision-38), the `xunknownN` of its
/// size, decomp's word for bytes of no known type; with the count of an array.
fn member_type(
    name: &str,
    f: &Value,
    structs: &BTreeSet<String>,
) -> Result<(String, Option<u64>), String> {
    let Some(spelling) = f["type"].as_str() else {
        let size = f["size"]
            .as_u64()
            .ok_or_else(|| format!("{name}: a field with no type and no size"))?;
        return Ok(match size {
            1 | 2 | 4 | 8 => (format!("xunknown{size}"), None),
            n => ("uint1".into(), Some(n)),
        });
    };
    // A pointer to a type decomp is not told is `void *`: the same 8 bytes.
    Ok(match atlas_shared::types::array(&words(spelling)) {
        Some((base, count)) => (decomp_type(base, structs)?.text, Some(count)),
        None => (decomp_type(spelling, structs)?.text, None),
    })
}

/// `struct <name> { … };` over `fields` (each an offset, a name, and a type or a size), every
/// byte range between them an `unnamed<offset>` member, padded to `size` where one is known.
fn layout_line(
    name: &str,
    fields: &[&Value],
    size: Option<u64>,
    structs: &BTreeSet<String>,
    aligns: &BTreeMap<String, u64>,
    sizes: &BTreeMap<String, u64>,
) -> Result<(String, u64, u64), String> {
    let mut fields = fields.to_vec();
    fields.sort_by_key(|f| f["offset"].as_u64().unwrap_or(0));
    let mut members = Vec::new();
    let mut cursor = 0u64;
    let mut align = 1u64;
    for f in fields {
        let offset = f["offset"]
            .as_u64()
            .ok_or_else(|| format!("{name}: a field with no offset"))?;
        let field = f["name"].as_str().unwrap_or("");
        if !usable_name(field, structs) {
            return Err(format!(
                "{name}: field {field:?} is no name decomp can read"
            ));
        }
        let (text, count) = member_type(name, f, structs)?;
        let (unit, a) = align_of(&text, aligns)
            .ok_or_else(|| format!("{name}.{field}: decomp has no size for {text}"))?;
        let unit = if unit == 0 {
            *sizes
                .get(&text)
                .ok_or_else(|| format!("{name}.{field}: no size"))?
        } else {
            unit
        };
        if offset < cursor {
            return Err(format!(
                "{name}.{field} at {offset} overlaps the field before it"
            ));
        }
        if !offset.is_multiple_of(a) {
            return Err(format!(
                "{name}.{field} at {offset}: decomp aligns {text} to {a} and would move it"
            ));
        }
        if offset > cursor {
            members.push(format!("uint1 unnamed{cursor}[{}];", offset - cursor));
        }
        members.push(match count {
            Some(n) => format!("{text} {field}[{n}];"),
            None => format!("{};", declare(&text, Some(field))),
        });
        cursor = offset + unit * count.unwrap_or(1);
        align = align.max(a);
    }
    if let Some(size) = size {
        if size < cursor {
            return Err(format!(
                "{name}: fields run to {cursor}, past its {size} bytes"
            ));
        }
        if size > cursor {
            members.push(format!("uint1 unnamed{cursor}[{}];", size - cursor));
            cursor = size;
        }
    }
    if cursor == 0 {
        return Err(format!("{name}: no field and no measured size"));
    }
    if !cursor.is_multiple_of(align) {
        return Err(format!(
            "{name}: {cursor} bytes, which decomp would round up to its alignment of {align}"
        ));
    }
    Ok((
        format!("parse line struct {name} {{ {} }};", members.join(" ")),
        align,
        cursor,
    ))
}

/// The commands that lay a person's structure over its range of the image's data (decision-38,
/// ABI-153): the structure, as [`layout_line`] writes a names/ one, under a type name of its own
/// (`<structure>_<at>`), then `map addr` of a symbol named the structure at its first byte, so
/// that decomp prints an access to it as `<structure>.<field>`. Or why decomp is not told it.
pub fn global_commands(
    global: &atlas_choices::annotations::Global,
    facts: &Facts,
) -> Result<Vec<String>, String> {
    let (structs, aligns, sizes) = sized(facts);
    if !usable_name(&global.structure, &structs) {
        return Err(format!(
            "{} is no name decomp can give a symbol",
            global.structure
        ));
    }
    if global.scalar {
        return scalar_commands(global, &structs, &aligns);
    }
    structure_commands(global, global_fields(global), (structs, aligns, sizes))
}

/// The command that gives decomp an image structure of annotations/ (ABI-166): a type of the
/// image, laid out as a global structure is ([`layout_line`]), at no address. Or why it is not sent.
pub fn image_structure_command(
    s: &atlas_choices::annotations::ImageStructure,
    facts: &Facts,
) -> Result<String, String> {
    let (structs, aligns, sizes) = sized(facts);
    if !usable_name(&s.name, &structs) {
        return Err(format!("{} is no name decomp can give a type", s.name));
    }
    let fields: Vec<Value> = s
        .fields
        .iter()
        .map(|f| {
            let mut v = serde_json::json!({"offset": f.offset, "size": f.size, "name": f.name});
            if let Some(t) = &f.ty {
                v["type"] = Value::from(t.as_str());
            }
            v
        })
        .collect();
    let refs: Vec<&Value> = fields.iter().collect();
    layout_line(&s.name, &refs, Some(s.size), &structs, &aligns, &sizes).map(|(line, _, _)| line)
}

/// A global structure's fields as a names/ structure's are, for [`layout_line`].
fn global_fields(global: &atlas_choices::annotations::Global) -> Vec<Value> {
    global
        .fields
        .iter()
        .map(|f| {
            let mut v = serde_json::json!({"offset": f.offset, "size": f.size, "name": f.name});
            if let Some(t) = &f.ty {
                v["type"] = Value::from(t.as_str());
            }
            v
        })
        .collect()
}

/// A scalar global (ABI-136.9): `map addr` of a symbol of its type, or of `xunknownN` of its size,
/// named as the person named it. A type whose size decomp gives must be the scalar's size.
fn scalar_commands(
    global: &atlas_choices::annotations::Global,
    structs: &BTreeSet<String>,
    aligns: &BTreeMap<String, u64>,
) -> Result<Vec<String>, String> {
    let name = &global.structure;
    let ty = match &global.ty {
        Some(t) => decomp_type(t, structs)?.text,
        None => match global.size {
            1 | 2 | 4 | 8 => format!("xunknown{}", global.size),
            n => {
                return Err(format!(
                    "{name}: a scalar of {n} bytes with no type: decomp has a word only for 1, 2, \
                     4 or 8 bytes of no known type"
                ))
            }
        },
    };
    if let Some((unit, _)) = align_of(&ty, aligns).filter(|(u, _)| *u > 0) {
        if unit != global.size {
            return Err(format!(
                "{name}: {ty} is {unit} bytes in decomp, and the scalar {} (decision-38)",
                global.size
            ));
        }
    }
    Ok(vec![format!(
        "map addr r{:#x} {}",
        global.at,
        declare(&ty, Some(name))
    )])
}

/// The structures decomp was sent: their names, alignments and sizes.
type Sized = (
    BTreeSet<String>,
    BTreeMap<String, u64>,
    BTreeMap<String, u64>,
);

fn sized(facts: &Facts) -> Sized {
    (
        facts.sized.keys().cloned().collect(),
        facts
            .sized
            .iter()
            .map(|(n, (a, _))| (n.clone(), *a))
            .collect(),
        facts
            .sized
            .iter()
            .map(|(n, (_, s))| (n.clone(), *s))
            .collect(),
    )
}

/// The alignment decomp gives a person's structure over global state: the largest alignment of its
/// fields' types, as [`layout_line`] lays them (a field with no type is `xunknownN` of its size), 1
/// with no field. A size that is no multiple of it is rounded up by decomp and so not laid; the
/// module-state steps warn of it before the structure is named (ABI-136.9).
pub fn global_alignment(
    global: &atlas_choices::annotations::Global,
    facts: &Facts,
) -> Result<u64, String> {
    let (structs, aligns, _) = sized(facts);
    let mut align = 1;
    for f in global_fields(global) {
        let (text, _) = member_type(&global.structure, &f, &structs)?;
        let (_, a) = align_of(&text, &aligns)
            .ok_or_else(|| format!("{}: decomp has no size for {text}", global.structure))?;
        align = align.max(a);
    }
    Ok(align)
}

/// Continues [`global_commands`] for a structure.
fn structure_commands(
    global: &atlas_choices::annotations::Global,
    fields: Vec<Value>,
    (structs, aligns, sizes): Sized,
) -> Result<Vec<String>, String> {
    let refs: Vec<&Value> = fields.iter().collect();
    let tag = format!("{}_{:x}", global.structure, global.at);
    let (line, _, size) = layout_line(&tag, &refs, Some(global.size), &structs, &aligns, &sizes)?;
    if size != global.size {
        return Err(format!(
            "{tag}: its fields run to {size} bytes, past its {} (decision-38)",
            global.size
        ));
    }
    Ok(vec![
        line,
        format!("map addr r{:#x} {tag} {}", global.at, global.structure),
    ])
}

// --- the facts ------------------------------------------------------------------------------------

fn hex(v: &Value) -> Option<u64> {
    v.as_str().and_then(address)
}

/// An address as measured/ writes it, `0x<hex>`.
fn address(s: &str) -> Option<u64> {
    s.strip_prefix("0x")
        .and_then(|h| u64::from_str_radix(h, 16).ok())
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The first declaration any library gives one of `nids`, or why none does.
fn declaration(
    libraries: &[Library],
    nids: &[String],
    naming: &Naming,
    declarations: &dyn Declarations,
) -> Result<(Declared, From), String> {
    let mut why = Vec::new();
    for nid in nids {
        for lib in libraries {
            let named = lib
                .names
                .get("functions")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .any(|e| {
                    e["function"]
                        .as_str()
                        .is_some_and(|n| atlas_shared::nid(n) == *nid)
                });
            if !named && lib.measured["functions"].get(nid).is_none() {
                continue;
            }
            let known = naming.name(nid);
            match declarations.declaration(lib, nid, known.as_deref()) {
                Ok((d, pending)) => {
                    let from = match (named, pending) {
                        (true, true) => From::NamesPending,
                        (true, false) => From::Names,
                        _ => From::Measured,
                    };
                    return Ok((d, from));
                }
                Err(e) => why.push(e),
            }
        }
    }
    Err(match why.first() {
        Some(w) => one_line(w),
        None => "no names entry and no measurement".into(),
    })
}

/// FreeBSD's row for syscall `nr` and where it is (`<label>: sys/kern/syscalls.master:<line>`), from
/// the first pinned table that has it, unless the number is one Sony reused or added.
fn freebsd_row<'a>(naming: &'a Naming, nr: u64) -> Option<(&'a Syscall, String, &'a str)> {
    let (_, reused) = naming.syscall(nr);
    if reused.is_some() {
        return None;
    }
    naming.syscalls.iter().find_map(|(label, t)| {
        t.get(&nr).map(|s| {
            (
                s,
                format!("{label}: sys/kern/syscalls.master:{}", s.line),
                label.as_str(),
            )
        })
    })
}

/// A syscalls.master prototype read into its return type and its parameters, as FreeBSD spells
/// them.
fn row_pieces(prototype: &str) -> Option<(String, Vec<Param>)> {
    let open = prototype.find('(')?;
    let close = prototype.rfind(')')?;
    let head = split_param(&prototype[..open]);
    head.name.as_ref()?;
    let inner = prototype[open + 1..close].trim();
    let mut params = Vec::new();
    if inner != "void" && !inner.is_empty() {
        for p in inner.split(',') {
            let p = split_param(p);
            params.push((p.ty, p.name));
        }
    }
    Some((head.ty, params))
}

/// FreeBSD's prototype for the first of `nids` whose measurement is a thin wrapper (ABI-5 verdict
/// `true`), under `name`, the name decomp knows it by; `None` where none is, and the error where one
/// is but the prototype cannot be sent.
fn wrapper(
    libraries: &[Library],
    nids: &[String],
    naming: &Naming,
    name: &str,
    carrier: &mut Carrier,
) -> Option<Result<(Prototype, Vec<String>), String>> {
    let (nid, record, verdict) = nids.iter().find_map(|nid| {
        libraries.iter().find_map(|lib| {
            let record = lib.measured["functions"].get(nid)?;
            let verdict = model::read::<Wrapper>(&record["wrapper"])?;
            (verdict.value == Some(true)).then_some((nid, record, verdict))
        })
    })?;
    let Some(nr) = verdict.syscall.flatten() else {
        return Some(Err(format!(
            "{nid} is a thin wrapper whose verdict names no syscall"
        )));
    };
    let Some((row, source, tree)) = freebsd_row(naming, nr) else {
        return Some(Err(format!(
            "a thin wrapper of syscall {nr}, which no pinned table prototypes as FreeBSD's"
        )));
    };
    if !names::is_c_identifier(name) {
        return Some(Err(format!(
            "a thin wrapper of syscall {nr}, but decomp knows it as {name}, which its C parser \
             cannot read"
        )));
    }
    let Some((returns, params)) = row_pieces(&row.prototype) else {
        return Some(Err(format!("`{}` could not be read", row.prototype)));
    };
    // ABI-159: its types carried as libc's are, one path; a type with none is a register's.
    let params = carrier.enums.params(name, &params);
    let (line, types, _) = match carrier.line(tree, name, &returns, &params, false, true) {
        Ok(done) => done,
        Err(why) => return Some(Err(why)),
    };
    let floor = model::read::<Floor>(&record["arity"]["floor"]);
    let corroborated_by = floor
        .iter()
        .flat_map(|f| &f.kernel_table)
        .flat_map(|t| &t.syscalls)
        .find(|s| s.nr == nr)
        .and_then(|s| s.corroborated_by.clone().flatten())
        .map(|by| naming.function(&by));
    Some(Ok((
        Prototype::Wrapper {
            nr,
            line,
            source,
            corroborated_by,
        },
        types,
    )))
}

/// The commands that tell decomp what we know about `image`, written as `written` by
/// [`atlas_image::ghidra_image::binary_image`] under `naming`, from `libraries`: the image's own
/// first, then those it imports from, each declaration as `declarations` gives it, each constant
/// set's family read from `families`. No libc declaration is given: [`facts_with`] gives them.
pub fn facts(
    image: &Image,
    naming: &Naming,
    libraries: &[Library],
    written: &BinaryImage,
    declarations: &dyn Declarations,
    families: &dyn Families,
) -> Facts {
    facts_with(
        image,
        naming,
        libraries,
        written,
        declarations,
        &Libc {
            pages: None,
            types: &NoHeaders,
            families,
        },
    )
}

/// As [`facts`], with libc's declaration of each function linked by libc whose page libc-report
/// finds agrees (ABI-159), after names/ and a proven thin wrapper's.
pub fn facts_with(
    image: &Image,
    naming: &Naming,
    libraries: &[Library],
    written: &BinaryImage,
    declarations: &dyn Declarations,
    libc: &Libc,
) -> Facts {
    let symbols = ghidra_image::symbols(image, naming);
    let mut out = Facts::default();
    // ABI-166: C's fixed-width and size typedefs first, so every type names one by its name.
    out.commands.extend(kept_typedefs());

    // decision-41: every constant set names/ binds, an enum decomp knows before anything names it.
    let enums = Enums::of(libraries, libc.families);
    let mut structs = BTreeSet::new();
    let mut aligns = BTreeMap::new();
    let mut sizes = BTreeMap::new();
    for (name, (command, words)) in &enums.commands {
        out.commands.push(command.clone());
        out.enums.insert(name.clone(), words.clone());
        structs.insert(name.clone());
        aligns.insert(name.clone(), 4);
        sizes.insert(name.clone(), 4);
    }

    // Structures, in names/ order, each after those it holds.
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
        .map(|(e, m)| (enums.structure(&e), m))
        .collect();
    loop {
        let before = pending.len();
        let mut later = Vec::new();
        for (entry, measured) in pending {
            let name = entry["structure"].as_str().unwrap_or("").to_string();
            match structure_line(&entry, measured, &structs, &aligns, &sizes) {
                Ok((line, align, size)) => {
                    out.commands.push(line.clone());
                    structs.insert(name.clone());
                    aligns.insert(name.clone(), align);
                    sizes.insert(name.clone(), size);
                    out.sized.insert(name.clone(), (align, size));
                    out.structures.insert(name, Ok(line));
                }
                Err(why) => {
                    out.structures.insert(name, Err(why));
                    later.push((entry, measured));
                }
            }
        }
        pending = later;
        if pending.is_empty() || pending.len() == before {
            break;
        }
    }

    // Prototypes, for every function the XML names.
    let mut nids_at: BTreeMap<u64, Vec<String>> = image.exports().clone();
    for (entry, (nid, _)) in image.plt() {
        nids_at.entry(*entry).or_default().push(nid.clone());
    }
    for (i, import) in image.imports().iter().enumerate() {
        nids_at
            .entry(written.extern_base + 8 * i as u64)
            .or_default()
            .push(import.nid.clone());
    }
    // decomp attaches a prototype, a noreturn and a comment by name. A name at several addresses of
    // code reaches one of them at most, and a driver loads each by address, which drops it.
    let code: BTreeSet<u64> = image
        .exports()
        .keys()
        .copied()
        .chain(image.unexported_starts())
        .collect();
    let mut at_code: BTreeMap<&str, usize> = BTreeMap::new();
    for (at, name) in &symbols {
        if code.contains(at) {
            *at_code.entry(name.as_str()).or_default() += 1;
        }
    }
    let ambiguous: BTreeSet<String> = at_code
        .into_iter()
        .filter(|(_, n)| *n > 1)
        .map(|(name, _)| name.to_string())
        .collect();
    let mut sent = BTreeSet::new();
    // libc's declarations, and every type they name resolved in one reading of each tree's headers.
    let nids_of = |at: &u64| -> Vec<String> {
        nids_at
            .get(at)
            .into_iter()
            .flatten()
            .flat_map(|n| {
                // tiny.c's imports keep their plain names; a console image's are NIDs.
                let hashed = atlas_shared::nid(n);
                [n.clone(), hashed]
            })
            .collect()
    };
    let mut libc_decls: BTreeMap<u64, LibcDeclared> = BTreeMap::new();
    if let Some(pages) = libc.pages {
        for (at, name) in &symbols {
            if let Some(d) = libc_of(libraries, &nids_of(at), naming, name, pages) {
                libc_decls.insert(*at, d);
            }
        }
    }
    // ABI-162: an import from libc itself, which nothing measures: its page's declaration, unchecked,
    // where ps4libdoc's name hashes to the import's NID (decision-8).
    let mut unchecked: BTreeMap<u64, (LibcDeclaration, String)> = BTreeMap::new();
    if let Some(pages) = libc.pages {
        let mut imported: Vec<(u64, &String, &Option<String>)> = image
            .plt()
            .iter()
            .map(|(at, (nid, library))| (*at, nid, library))
            .collect();
        for (i, import) in image.imports().iter().enumerate() {
            imported.push((
                written.extern_base + 8 * i as u64,
                &import.nid,
                &import.library,
            ));
        }
        for (at, nid, library) in imported {
            let Some(library) = library.as_deref() else {
                continue;
            };
            if libc_decls.contains_key(&at) {
                continue;
            }
            let Some(name) = naming.name(nid).filter(|n| atlas_shared::nid(n) == *nid) else {
                continue;
            };
            if let Some(d) = pages.unchecked(library, &name) {
                unchecked.insert(at, (d, library.to_string()));
            }
        }
    }
    let mut carrier = Carrier::new(
        libc.types,
        (structs.clone(), aligns.clone(), sizes.clone()),
        symbols.values().cloned().collect(),
    );
    carrier.enums = enums;
    let checked = libc_decls.values().filter_map(LibcDeclared::agreed);
    for d in checked.chain(unchecked.values().map(|(d, _)| d)) {
        let spellings: Vec<&str> = d
            .returns
            .iter()
            .map(String::as_str)
            .chain(d.params.iter().map(|(ty, _)| ty.as_str()))
            .collect();
        carrier.prefetch(&d.tree, spellings);
    }
    for (at, name) in &symbols {
        if ambiguous.contains(name) {
            out.functions.insert(
                *at,
                Function {
                    name: name.clone(),
                    prototype: Prototype::Guess {
                        why: format!(
                            "{name} names several addresses, and decomp attaches a prototype by \
                             name, to one of them at most"
                        ),
                    },
                    noreturn: None,
                },
            );
            continue;
        }
        let nids = nids_of(at);
        // A names/ declaration first, then FreeBSD's through a proven wrapper, then libc's where
        // libc-report finds its page agrees (ABI-159), then decision-14's.
        let declared = declaration(libraries, &nids, naming, declarations);
        let wrapped = match &declared {
            Ok((_, From::Names | From::NamesPending)) => None,
            _ => wrapper(libraries, &nids, naming, name, &mut carrier),
        };
        let mut libc_or = |otherwise: String| -> Prototype {
            match libc_decls.get(at) {
                Some(LibcDeclared::Agrees(d)) => match libc_line(d, name, &mut carrier) {
                    Ok((line, types, substituted)) => {
                        for t in &types {
                            if sent.insert(t.clone()) {
                                out.commands.push(t.clone());
                            }
                        }
                        if sent.insert(line.clone()) {
                            out.commands.push(line.clone());
                        }
                        Prototype::Libc {
                            line,
                            declaration: d.clone(),
                            types,
                            substituted,
                        }
                    }
                    Err(why) => Prototype::Guess {
                        why: format!("libc's declaration is not sent: {why}"),
                    },
                },
                Some(LibcDeclared::Disagrees { tree, page, .. }) => Prototype::Guess {
                    why: format!(
                        "linked by libc, and libc-report finds {tree} {page} disagrees with the \
                         measurement: nothing is declared (decision-17)"
                    ),
                },
                None => match unchecked.get(at) {
                    Some((d, library)) => match libc_line(d, name, &mut carrier) {
                        Ok((line, types, substituted)) => {
                            for t in &types {
                                if sent.insert(t.clone()) {
                                    out.commands.push(t.clone());
                                }
                            }
                            if sent.insert(line.clone()) {
                                out.commands.push(line.clone());
                            }
                            Prototype::LibcUnchecked {
                                line,
                                declaration: d.clone(),
                                library: library.clone(),
                                types,
                                substituted,
                            }
                        }
                        Err(why) => Prototype::Guess {
                            why: format!("FreeBSD's page's declaration is not sent: {why}"),
                        },
                    },
                    None => Prototype::Guess { why: otherwise },
                },
            }
        };
        let prototype = match (wrapped, declared) {
            (Some(Ok((p, types))), _) => {
                for t in types {
                    if sent.insert(t.clone()) {
                        out.commands.push(t);
                    }
                }
                if let Prototype::Wrapper { line, .. } = &p {
                    if sent.insert(line.clone()) {
                        out.commands.push(line.clone());
                    }
                }
                p
            }
            (Some(Err(why)), Err(_)) => libc_or(why),
            (_, declared) => match declared {
                Ok((declaration, from)) => {
                    match prototype_line(&declaration, name, &structs, &carrier.enums) {
                        Ok((line, substituted)) => {
                            if sent.insert(line.clone()) {
                                out.commands.push(line.clone());
                            }
                            Prototype::Ours {
                                from,
                                line,
                                declaration,
                                substituted,
                            }
                        }
                        Err(why) => Prototype::Guess {
                            why: format!("{}'s declaration is not sent: {why}", from.word()),
                        },
                    }
                }
                Err(why) => libc_or(why),
            },
        };
        out.functions.insert(
            *at,
            Function {
                name: name.clone(),
                prototype,
                noreturn: None,
            },
        );
    }

    out.types = carrier.names();
    syscalls(image, naming, libraries, written, &mut out);
    noreturn(image, libraries, &nids_at, &ambiguous, &mut out);

    // Say in the printed C which prototypes are ours, for every function with code whose name is
    // its own. They are written without the `warning` type: decomp deletes a function's warning
    // comments whenever its analysis restarts, as it does in unlink's (ABI-131), and a comment
    // command gives a comment every type then printed in the body.
    let mut comments = vec!["option commentinstruction warning off".to_string()];
    for (at, f) in &out.functions {
        if !code.contains(at) || ambiguous.contains(&f.name) {
            continue;
        }
        comments.push(format!("lo fu {}", f.name));
        comments.push(format!(
            "comment instruction r{at:#x} {}",
            f.prototype.said()
        ));
        // decision-41: each enum its prototype names, with the set it is and its source.
        for (enum_name, words) in &out.enums {
            let named = f.prototype.line().is_some_and(|l| {
                l.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .any(|w| w == enum_name)
            });
            if named {
                comments.push(format!(
                    "comment instruction r{at:#x} values: {enum_name} is {words}"
                ));
            }
        }
        if let Some(why) = &f.noreturn {
            comments.push(format!("comment instruction r{at:#x} noreturn: {why}"));
        }
        if f.is_guess() {
            out.recoverable.insert(f.name.clone());
        }
    }
    comments.push("option commentinstruction warning on".into());
    out.commands.extend(comments);
    out
}

fn syscalls(
    image: &Image,
    naming: &Naming,
    libraries: &[Library],
    written: &BinaryImage,
    out: &mut Facts,
) {
    let mut numbers = crate::listing::syscall_numbers(image);
    for lib in libraries {
        for (nid, record) in lib.measured["functions"].as_object().into_iter().flatten() {
            let here = hex(&record["address"])
                .and_then(|a| image.exports().get(&a))
                .is_some_and(|nids| nids.contains(nid));
            if !here {
                continue;
            }
            let issued = model::read::<Vec<model::Syscall>>(&record["syscalls"]);
            numbers.extend(issued.into_iter().flatten().map(|s| s.nr));
        }
    }
    let end = written.extern_base + 8 * image.imports().len() as u64;
    out.syscall_failed = ((end + 0xfff) & !0xfff) + 0x1000;
    out.syscall_base = out.syscall_failed + 0x1000;
    out.commands.push(format!(
        "fixup callother void syscall() {{ tgt:8 = {:#x} + RAX * 8; call [tgt]; CF = *:1 {:#x}:8; }}",
        out.syscall_base, out.syscall_failed
    ));
    out.commands.push(format!(
        "map addr r{:#x} bool syscall_failed",
        out.syscall_failed
    ));
    out.commands
        .push(format!("volatile r{:#x} 1", out.syscall_failed));
    // No parameter may be named as a type carried for a prototype is (ABI-159).
    let structs = out.types.clone();
    for nr in numbers {
        let address = out.syscall_base + 8 * nr;
        let (_, reused) = naming.syscall(nr);
        let mut fact = SyscallFact {
            name: format!("sys_{nr}"),
            address,
            prototype: None,
            source: None,
            reused,
        };
        if let Some((s, source, _)) = freebsd_row(naming, nr) {
            if let Some((name, line)) = syscall_prototype(&s.prototype, &structs) {
                fact.name = name;
                fact.prototype = Some(line);
                fact.source = Some(source);
            }
        }
        out.commands
            .push(format!("map fun r{address:#x} {} nocode", fact.name));
        if let Some(line) = &fact.prototype {
            out.commands.push(line.clone());
        }
        out.syscalls.insert(nr, fact);
    }
}

/// A syscalls.master prototype read into decomp's types: its name, return and parameters. A
/// spelling with no width decomp is told is `xunknown8`: FreeBSD reads each argument as a register.
struct SyscallParts {
    name: String,
    returns: String,
    params: Vec<String>,
}

fn syscall_parts(prototype: &str, structs: &BTreeSet<String>) -> Option<SyscallParts> {
    let open = prototype.find('(')?;
    let close = prototype.rfind(')')?;
    let head = split_param(&prototype[..open]);
    let name = head.name?;
    let ty = |s: &str| {
        decomp_type(s, structs)
            .map(|m| m.text)
            .unwrap_or_else(|_| "xunknown8".into())
    };
    let returns = ty(&head.ty);
    let inner = prototype[open + 1..close].trim();
    let mut params = Vec::new();
    if inner != "void" && !inner.is_empty() {
        for p in inner.split(',') {
            let p = split_param(p);
            let pname = p.name.filter(|n| usable_name(n, structs));
            params.push(declare(&ty(&p.ty), pname.as_deref()));
        }
    }
    if params.is_empty() {
        params.push("void".into());
    }
    Some(SyscallParts {
        name,
        returns,
        params,
    })
}

/// `int munmap(void *addr, size_t len);` as `sys_munmap` under the cspec's `syscall` model.
fn syscall_prototype(prototype: &str, structs: &BTreeSet<String>) -> Option<(String, String)> {
    let SyscallParts {
        name,
        returns,
        params,
    } = syscall_parts(prototype, structs)?;
    let name = if name.starts_with("sys_") {
        name
    } else {
        format!("sys_{name}")
    };
    // The model is a specifier, before a returned pointer's stars.
    let base = returns.trim_end_matches(['*', ' ']);
    let stars = &returns[base.len()..].replace(' ', "");
    let line = format!(
        "parse line extern {base} syscall {stars}{name}({});",
        params.join(", ")
    );
    Some((name, line))
}

/// `option noreturn` for a forwarder of shape `call-ud2` (ABI-71) and for its callee: the only
/// measured evidence that a function never returns.
fn noreturn(
    image: &Image,
    libraries: &[Library],
    nids_at: &BTreeMap<u64, Vec<String>>,
    ambiguous: &BTreeSet<String>,
    out: &mut Facts,
) {
    let mut marks: BTreeMap<u64, String> = BTreeMap::new();
    for lib in libraries {
        for (nid, record) in lib.measured["functions"].as_object().into_iter().flatten() {
            let Some(f) = model::read::<Forwarder>(&record["forwarder"])
                .filter(|f| f.shape.as_deref() == Some("call-ud2"))
            else {
                continue;
            };
            let at = hex(&record["address"]);
            let here = at
                .and_then(|a| image.exports().get(&a))
                .is_some_and(|nids| nids.contains(nid));
            let why = format!(
                "measured: {nid} is a forwarder of shape call-ud2 (ABI-71), `call` then `ud2`"
            );
            if here {
                if let Some(a) = at {
                    marks.entry(a).or_insert_with(|| why.clone());
                }
                if let Some(callee) = f.callee.as_deref().and_then(address) {
                    marks.entry(callee).or_insert_with(|| {
                        format!(
                            "measured: the callee of {nid}, a forwarder of shape call-ud2 (ABI-71)"
                        )
                    });
                }
            }
            // The same function imported by this image, at its PLT entry and its synthetic address.
            for (a, nids) in nids_at {
                if !image.exports().contains_key(a) && nids.iter().any(|n| n == nid) {
                    marks.entry(*a).or_insert_with(|| why.clone());
                }
            }
        }
    }
    let mut done = BTreeSet::new();
    for (at, why) in marks {
        let Some(f) = out
            .functions
            .get_mut(&at)
            .filter(|f| !ambiguous.contains(&f.name))
        else {
            continue;
        };
        f.noreturn = Some(why);
        if done.insert(f.name.clone()) {
            out.commands.push(format!("option noreturn {}", f.name));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Headers that resolve `pthread_once_t` to `struct pthread_once` and `clockid_t` to `int`,
    /// and lay out `struct pthread_once` only when `lays` is set.
    struct Fake {
        lays: bool,
    }

    impl HeaderTypes for Fake {
        fn canonical(&self, _: &str, names: &[String]) -> BTreeMap<String, Result<String, String>> {
            names
                .iter()
                .map(|n| {
                    let c = match n.as_str() {
                        "pthread_once_t" => Ok("struct pthread_once".to_string()),
                        "clockid_t" => Ok("int".to_string()),
                        _ => Err(format!("no {n}")),
                    };
                    (n.clone(), c)
                })
                .collect()
        }

        fn layout(&self, _: &str, tag: &str) -> Result<Layout, String> {
            if !self.lays {
                return Err(format!("struct {tag} has an anonymous member"));
            }
            let member =
                |name: &str, offset, size, spelling: &str| atlas_external::freebsd_layout::Member {
                    name: name.into(),
                    offset,
                    size,
                    freebsd: spelling.into(),
                    canonical: spelling.into(),
                    spelling: spelling.into(),
                    line: 1,
                };
            Ok(Layout {
                tag: tag.into(),
                header: "include/pthread.h".into(),
                line: 1,
                size: 16,
                members: vec![
                    member("state", 0, 4, "int32_t"),
                    member("mutex", 8, 8, "void *"),
                ],
                commit: "0".into(),
                tree: "t".into(),
            })
        }
    }

    /// ABI-159: a type is carried from the headers where it can be (a scalar typedef, a laid-out
    /// structure), else, through a pointer, as a named opaque type; by value it refuses the line
    /// unless a register reads it. The control on each: the same spelling where the headers give
    /// less.
    #[test]
    fn a_type_is_carried_from_the_headers_else_named_opaque() {
        let line = |lays: bool, params: &[(&str, &str)], by_register: bool| {
            let fake = Fake { lays };
            let mut c = Carrier::new(&fake, Default::default(), BTreeSet::from(["f".into()]));
            let params: Vec<(String, Option<String>)> = params
                .iter()
                .map(|(t, n)| (t.to_string(), Some(n.to_string())))
                .collect();
            c.line("t", "f", "int", &params, false, by_register)
                .map(|(l, cmds, _)| (l, cmds))
        };
        let (l, cmds) = line(
            true,
            &[("pthread_once_t *", "o"), ("clockid_t", "id")],
            false,
        )
        .expect("carried");
        assert_eq!(
            "parse line extern int4 f(pthread_once_t *o, clockid_t id);",
            l
        );
        assert_eq!(
            vec![
                "parse line struct pthread_once_t { int32_t state; uint1 unnamed4[4]; void *mutex; };",
                "parse line typedef int4 clockid_t;",
            ],
            cmds
        );
        // The control: no layout, so a named opaque type.
        let (_, cmds) = line(false, &[("pthread_once_t *", "o")], false).expect("opaque");
        assert_eq!(vec!["parse line typedef xunknown1 pthread_once_t;"], cmds);
        // By value with no carried form: refused, or a register's.
        assert!(line(false, &[("pthread_once_t", "o")], false).is_err());
        let (l, _) = line(false, &[("pthread_once_t", "o")], true).expect("a register");
        assert_eq!("parse line extern int4 f(xunknown8 o);", l);
        // A tag decomp knows a function by is renamed, and no parameter takes a type's name.
        let (l, _) = line(false, &[("struct f *", "f2"), ("struct g *", "g")], false).expect("x");
        assert_eq!("parse line extern int4 f(struct_f *f2, g *);", l);
    }

    fn mapped(spelling: &str) -> Result<(String, bool), String> {
        let structs = BTreeSet::from(["WithGap".to_string()]);
        decomp_type(spelling, &structs).map(|m| (m.text, m.substituted.is_some()))
    }

    /// Each rule of the mapping, each beside the spelling that takes another.
    #[test]
    fn spellings_map_to_decomps_types_and_a_width_nobody_gave_is_refused() {
        // ABI-166: a fixed-width or size typedef keeps its name; the control, the mapping before
        // it, gives decomp's core type.
        assert_eq!(Ok(("int32_t".into(), false)), mapped("int32_t"));
        assert_eq!(Ok(("size_t".into(), false)), mapped("size_t"));
        let none = BTreeSet::new();
        let old = |t: &str| decomp_type_as(t, &none, false).map(|m| m.text);
        assert_eq!(Ok("uint8".to_string()), old("size_t"));
        assert_eq!(Ok("int4".to_string()), old("int32_t"));
        assert_eq!(Ok(("int4".into(), false)), mapped("int"));
        assert!(kept_typedefs().contains(&"parse line typedef uint8 size_t;".to_string()));
        // A local's array is kept; a parameter's decays.
        assert_eq!(
            Ok(("uint8_t".into(), Some(64))),
            local_type("uint8_t [64]", &none)
        );
        assert_eq!(Ok(("uint8_t *".into(), true)), mapped("uint8_t [64]"));
        assert_eq!(Ok(("char *".into(), false)), mapped("const char *"));
        assert_eq!(Ok(("WithGap *".into(), false)), mapped("struct WithGap *"));
        assert_eq!(Ok(("void *".into(), true)), mapped("struct stat *"));
        assert_eq!(Ok(("void **".into(), true)), mapped("struct stat **"));
        assert_eq!(Ok(("void *".into(), true)), mapped("void *(*)(void *)"));
        assert_eq!(Ok(("int4 *".into(), true)), mapped("int[2]"));
        assert!(mapped("off_t").is_err());
        assert!(mapped("struct stat").is_err());
        assert!(mapped("enum mode").is_err());
    }

    /// A syscall's prototype under the `syscall` model: a returned pointer's stars after the model,
    /// a spelling with no width `xunknown8`, a name FreeBSD already prefixes kept.
    #[test]
    fn a_syscall_prototype_reads_as_decomp_takes_it() {
        let none = BTreeSet::new();
        let line = |p: &str| syscall_prototype(p, &none).map(|(_, l)| l);
        assert_eq!(
            Some("parse line extern int4 syscall sys_munmap(void *addr, size_t len);".into()),
            line("int munmap(void *addr, size_t len);")
        );
        assert_eq!(
            Some("parse line extern void syscall *sys_foo(xunknown8 pos);".into()),
            line("void *foo(off_t pos);")
        );
        assert_eq!(
            Some("parse line extern void syscall sys_exit(int4 rval);".into()),
            line("void sys_exit(int rval);")
        );
        assert_eq!(
            Some("parse line extern xunknown8 syscall sys_getpid(void);".into()),
            line("pid_t getpid(void);")
        );
    }
}
