// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What we know about an image, as the console decompiler's commands (ps4-abi ABI-80, decision-25): the
//! prototypes the generator declares (`names/`, or ps4-abi decision-14's declarations from measurement
//! alone), the structures `names/` defines, laid out at their offsets, `noreturn` where `measured/`
//! says a function never returns, and syscalls as calls to FreeBSD's prototypes at the pinned commit.
//!
//! ⚠ Where we know nothing we say nothing: a function with no declaration gets no prototype, and
//! whatever decomp prints for it is its own guess. [`Facts::functions`] says, per function, which it
//! is, and a comment in the printed C says it too.
//!
//! The type mapping, the structure fillers and the syscall fixup: ps4-abi's docs/provenance.md,
//! "Decompiler facts (ps4-abi ABI-80)". Carried from ps4-abi's abi-core/src/ghidra_facts.rs (ATL-5.8).
//!
//! ⚠ What the generator declares (a names/ or ps4-abi decision-14 declaration) and what libc-report finds
//! of a libc page are atlas-generate's, which this crate may not hold (xtask check-deps): they reach
//! it through [`Declarations`] and [`LibcPages`], which atlas-app implements over atlas-generate.
//! The rules that choose between them, and everything decomp is told, stay here.

use std::collections::{BTreeMap, BTreeSet};

use atlas_choices::constant_sets;
use atlas_choices::names;
use atlas_external::constants::Families;
use atlas_external::freebsd::Syscall;
use atlas_external::freebsd_man::split_param;
use atlas_format::measured::{self as model, Floor, Forwarder, Wrapper};
use atlas_image::ghidra_image::{self, BinaryImage};
use atlas_image::image::Image;
use serde_json::Value;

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
    /// list waits for exact arity (ps4-abi ABI-97 option D); or why there is none.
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

/// libc's pages as libc-report reads them (ps4-abi decision-17, ABI-159, ABI-162): atlas-generate's, which
/// atlas-app gives.
pub trait LibcPages {
    /// libc-report's verdict on the export `export` measured as `record`
    /// (`libc_report::libc_declaration`); `None` for a function no pinned page makes libc's.
    fn declared(&self, export: &str, record: &Value) -> Option<LibcDeclared>;

    /// The page's declaration of `name`, imported from `library`, where that is libc itself and
    /// nothing measures it, so nothing checks it (`libc_report::libc_unchecked` over
    /// `LIBC_LIBRARIES`); `None` for any other library, or a name no pinned tree makes libc's.
    fn unchecked(&self, library: &str, name: &str) -> Option<LibcDeclaration>;

    /// The page's declaration of a function of the name `name`, whatever library holds it and
    /// whatever its measurement says (ATL-27): what a constant passed to it reads as, display only,
    /// and never a prototype. `None` by default, and for a name no pinned tree makes libc's.
    fn page(&self, _name: &str) -> Option<LibcDeclaration> {
        None
    }
}

/// A generated declaration's parts read back into its return and parameters: the rule ps4-abi's
/// ghidra_facts `pieces` applied to `generate::Declaration`, for whoever implements [`Declarations`].
/// `None` where the parts are no declaration it can read.
pub fn read_back(parts: &[(String, Part)]) -> Option<Signature> {
    let said = |p: &(String, Part)| p.1 != Part::Punctuation;
    let returns = parts.first().filter(|p| said(p))?.0.clone();
    let open = parts.iter().position(|p| !said(p) && p.0 == "(")?;
    let close = parts
        .iter()
        .rposition(|p| !said(p) && matches!(p.0.as_str(), ");" | ")"))?;
    // What a returned function pointer's own list is, written after the function's.
    let after: String = parts[close + 1..]
        .iter()
        .filter(|p| said(p))
        .map(|p| p.0.as_str())
        .collect();
    let returns = format!("{returns}{after}");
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
                    // An array's count and a function pointer's list stand after the name.
                    if p.0.starts_with(['[', ')']) {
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
    /// thin wrapper of it (ps4-abi ABI-5 verdict `true`, ABI-131), under the function's own name.
    Wrapper {
        nr: u64,
        line: String,
        /// The table and line the prototype came from.
        source: String,
        /// The export whose name is the row's and that issues the number (ps4-abi decision-28), as the
        /// wrapper's floor records it; `None` where none does, and Sony may have reused the number.
        corroborated_by: Option<String>,
    },
    /// libc's: the page's prototype of a function linked by libc (ps4-abi decision-17), where libc-report
    /// finds it agrees with every fact measured (ps4-abi ABI-159), each type as the pinned tree's headers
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
    /// measures, so nothing checks it (ps4-abi ABI-162): named by ps4libdoc where the name hashes to the
    /// import's NID (ps4-abi decision-8), carried as [`Prototype::Libc`]'s is.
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
            Prototype::Ours {
                from: From::Annotations,
                ..
            } => format!("prototype: a person's, from {}", From::Annotations.word()),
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

/// A prototype's return and parameters, as the source it came from spells them (ps4-abi ABI-136.23): the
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

/// What FreeBSD's page for an import from libc itself rests on, in words (ps4-abi ABI-162): the prototype,
/// the page, and that no measurement checks it.
pub fn unchecked_words(d: &LibcDeclaration, library: &str) -> String {
    format!(
        "FreeBSD's page, not checked against a measurement: `{}`, {} {}, for an import from \
         {library}, which nothing measures (ABI-162)",
        d.prototype, d.tree, d.page
    )
}

/// What libc declares, for the functions linked by libc (ps4-abi decision-17, ABI-159): libc-report over
/// the pinned trees' pages (`None` gives no libc declaration), and what resolves a type a page names
/// in a tree's headers.
pub struct Libc<'a> {
    pub pages: Option<&'a dyn LibcPages>,
    pub types: &'a dyn HeaderTypes,
    /// Where a constant set's FreeBSD family is read (ps4-abi decision-41).
    pub families: &'a dyn Families,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum From {
    /// A `names/` entry.
    Names,
    /// A `names/` entry whose list waits for exact arity (ps4-abi ABI-97 option D): the header declares it
    /// unspecified, and the decompiler is given the list as the person wrote it.
    NamesPending,
    /// Decision-14: the measurement alone.
    Measured,
    /// A `names/` entry that leaves the arguments unspecified: its name, and its return where
    /// `returns`, from it, the rest from the measurement alone (decision-14), as before it was
    /// named.
    NamedMeasured { returns: bool },
    /// A person's prototype of an unexported function, in the image's annotations/ (ATL-39,
    /// decision-38): this image only, and no header's.
    Annotations,
}

impl From {
    pub fn word(self) -> &'static str {
        match self {
            From::Names => "names/",
            From::NamesPending => {
                "names/, as written (the header declares it () until its arity is exact)"
            }
            From::Measured => "measured/ (decision-14)",
            From::NamedMeasured { returns: false } => {
                "names/ for its name, measured/ (decision-14) for the rest: names/ leaves the \
                 arguments unspecified"
            }
            From::NamedMeasured { returns: true } => {
                "names/ for its name and return, measured/ (decision-14) for the parameters: \
                 names/ leaves the arguments unspecified"
            }
            From::Annotations => "annotations/ (decision-38), this image only",
        }
    }
}

/// What the commands say about one function decomp knows by name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function {
    pub name: String,
    pub prototype: Prototype,
    /// The chosen declaration's mapping, even when unspecified arity prevents sending a line.
    pub chosen: Option<ChosenPrototype>,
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

/// A chosen prototype's resolved types, after image names, header resolution and enum bindings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrototypeTypes {
    pub returns: atlas_choices::described::Mapped,
    /// Arrays are represented by their decayed pointer, retaining any unresolved element fallback.
    pub params: Vec<atlas_choices::described::Mapped>,
}

/// A choice and its exact mapping through the prototype generator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChosenPrototype {
    pub signature: Signature,
    pub types: PrototypeTypes,
}

/// The commands, in order, and what each part of them rests on.
#[derive(Debug, Clone, Default)]
pub struct Facts {
    pub commands: Vec<String>,
    /// Every function the XML names, by address.
    pub functions: BTreeMap<u64, Function>,
    /// What of the prototype a person chose for each function, in names/ or annotations/, decomp was
    /// not given: the whole of it or a type, and why (atl-107.56).
    pub unsent: BTreeMap<u64, Vec<String>>,
    pub syscalls: BTreeMap<u64, SyscallFact>,
    /// Each `names/` structure: its decomp line, or why it was not sent.
    pub structures: BTreeMap<String, Result<String, String>>,
    /// Each structure sent: its alignment and its size in decomp.
    pub sized: BTreeMap<String, (u64, u64)>,
    /// Each structure sent as an incomplete type, for names/ declares it opaque.
    pub opaque: BTreeSet<String>,
    /// The volatile flag the fixup reads the carry flag from, and the base of the syscall table.
    pub syscall_failed: u64,
    pub syscall_base: u64,
    /// Every function with code, known by a name of its own, that we give no prototype: those
    /// whose parameters decomp may recover itself, as Ghidra's guess (ps4-abi ABI-131).
    pub recoverable: BTreeSet<String>,
    /// The names of the types carried for a FreeBSD prototype ([`Carrier`], ps4-abi ABI-159).
    pub types: BTreeSet<String>,
    /// Each constant set bound in names/, as the enum decomp is given (ps4-abi decision-41): its name in
    /// decomp, and what it rests on in words.
    pub enums: BTreeMap<String, String>,
    /// Each member of an enum of a set that is not of flags, by its name: its enum and value
    /// (ATL-90). decomp spells a value no member names as an OR of members where their bits make
    /// it; the C shows such a value as its number.
    pub unflagged: BTreeMap<String, (String, i64)>,
    /// Sony's error codes of the person's store, by value (ATL-90, [`atlas_choices::error_codes`]): a
    /// constant of the C that is one is shown by its name. Display only, nothing of it told to
    /// decomp; `None` where the caller has no store.
    pub errors: Option<std::sync::Arc<atlas_choices::error_codes::ErrorCodes>>,
    /// The data objects the image exports and imports, each as the C prints it (ATL-16): the
    /// caller's, from [`crate::objects`]; their commands are in `commands`.
    pub objects: Vec<crate::objects::Object>,
    /// What of them decomp is not told, and why.
    pub object_notes: Vec<String>,
    /// Every type decomp is told, by the name it knows it by: what it is and where it comes from
    /// (ATL-23).
    pub described: BTreeMap<String, Described>,
    /// How a constant passed to a parameter reads (ATL-27), per function name decomp prints and
    /// parameter position: display only, nothing of it told to decomp.
    pub readings: Readings,
    /// Each word of the image a relocation fills with an address of the image, and that address
    /// (ATL-28, [`crate::cells::relocated`]).
    pub relocated: BTreeMap<u64, u64>,
}

// --- the parts, a module each --------------------------------------------------------------------

mod declarations;
mod described;
mod distinct;
mod facts;
mod libc;
mod prototypes;
mod readings;
mod structures;
mod syscalls;
pub use atlas_choices::annotations::Prototype as Annotated;
pub use atlas_choices::described::*;
pub use declarations::*;
pub use distinct::distinct_names;
use distinct::*;
pub use facts::*;
use libc::*;
use prototypes::*;
pub use readings::*;
pub use structures::*;
use syscalls::*;

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_external::freebsd_layout::Layout;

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

    #[test]
    fn chosen_types_require_headers_with_opaque_and_scalar_controls() {
        for spelling in [
            "pthread_once_t *",
            "struct pthread_once *",
            "pthread_once *",
        ] {
            let good = Fake { lays: true };
            let mut carrier = Carrier::new(&good, Default::default(), BTreeSet::new());
            let (ty, commands, _) = carrier.resolve("t", spelling).unwrap();
            assert!(ty.ends_with(" *"));
            assert!(commands.iter().any(|c| c.contains("struct ")));
            let missing = Fake { lays: false };
            let mut carrier = Carrier::new(&missing, Default::default(), BTreeSet::new());
            assert!(carrier.resolve("t", spelling).is_err());
            // Existing libc behavior can still carry a named opaque pointee;
            // chosen prototype types must actually resolve from the catalog.
            assert!(carrier
                .map("t", spelling, &mut Vec::new(), &mut Vec::new())
                .is_ok());
        }
        let missing = Fake { lays: false };
        let mut carrier = Carrier::new(&missing, Default::default(), BTreeSet::new());
        let (ty, commands, _) = carrier.resolve("t", "clockid_t").unwrap();
        assert_eq!(ty, "clockid_t");
        assert_eq!(commands, vec!["parse line typedef int4 clockid_t;"]);
        let good = Fake { lays: true };
        let taken = BTreeSet::from(["pthread_once".to_string()]);
        let mut carrier = Carrier::new(&good, Default::default(), taken.clone());
        assert_eq!(
            carrier.resolve("t", "struct pthread_once *").unwrap().0,
            "struct_pthread_once *"
        );
        assert_eq!(
            carrier.aliases(),
            BTreeMap::from([("pthread_once".into(), "struct_pthread_once".into())])
        );
        let mut carrier = Carrier::new(&missing, Default::default(), taken);
        assert!(carrier.resolve("t", "struct pthread_once *").is_err());
        assert!(carrier
            .map(
                "t",
                "struct pthread_once *",
                &mut Vec::new(),
                &mut Vec::new()
            )
            .is_ok());
        assert!(
            carrier.aliases().is_empty(),
            "an opaque fallback is no proof of an alias"
        );
    }

    /// ps4-abi ABI-159: a type is carried from the headers where it can be (a scalar typedef, a laid-out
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
                "parse line struct pthread_once_t { int32_t state; uint1 field_0x4[4]; void *mutex; };",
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

    /// ATL-23: each type carried is described as decomp is told it: a laid-out structure's members
    /// at their offsets with the header's line, a scalar typedef's type. The control: with no
    /// layout, the same structure is described as the opaque type it is sent as.
    #[test]
    fn a_carried_type_is_described_as_it_is_sent() {
        let described = |lays: bool| {
            let fake = Fake { lays };
            let mut c = Carrier::new(&fake, Default::default(), BTreeSet::from(["f".into()]));
            let params = vec![
                ("pthread_once_t *".to_string(), Some("o".to_string())),
                ("clockid_t".to_string(), Some("id".to_string())),
            ];
            c.line("t", "f", "int", &params, false, false)
                .expect("carried");
            c.described
        };
        let d = described(true);
        let once = &d["pthread_once_t"];
        assert!(
            once.from
                .contains("struct pthread_once laid out from t include/pthread.h:1"),
            "{}",
            once.from
        );
        match &once.shape {
            Shape::Structure { size, members } => {
                assert_eq!(16, *size);
                let m: Vec<(&str, u64, u64, &str)> = members
                    .iter()
                    .map(|m| (m.name.as_str(), m.offset, m.size, m.ty.as_str()))
                    .collect();
                assert_eq!(
                    vec![("state", 0, 4, "int32_t"), ("mutex", 8, 8, "void *")],
                    m
                );
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(Shape::Typedef { to: "int4".into() }, d["clockid_t"].shape);
        let bare = described(false);
        assert!(matches!(bare["pthread_once_t"].shape, Shape::Opaque { .. }));
    }

    fn mapped(spelling: &str) -> Result<(String, bool), String> {
        let structs = BTreeSet::from(["WithGap".to_string()]);
        decomp_type(spelling, &structs).map(|m| (m.text, m.substituted.is_some()))
    }

    /// Each rule of the mapping, each beside the spelling that takes another.
    #[test]
    fn spellings_map_to_decomps_types_and_a_width_nobody_gave_is_refused() {
        // ps4-abi ABI-166: a fixed-width or size typedef keeps its name; the control, the mapping before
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
        assert_eq!(Ok(("void *".into(), true)), mapped("struct missing *"));
        assert_eq!(Ok(("int4 *".into(), true)), mapped("int[2]"));
        assert_eq!(Ok(("off_t".into(), false)), mapped("off_t"));
        assert_eq!(Ok(("pid_t".into(), false)), mapped("pid_t"));
        assert_eq!(Ok(("mode_t".into(), false)), mapped("mode_t"));
        assert!(mapped("synthetic_missing_t").is_err());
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
            Some("parse line extern void syscall *sys_foo(off_t pos);".into()),
            line("void *foo(off_t pos);")
        );
        assert_eq!(
            Some("parse line extern void syscall sys_exit(int4 rval);".into()),
            line("void sys_exit(int rval);")
        );
        assert_eq!(
            Some("parse line extern pid_t syscall sys_getpid(void);".into()),
            line("pid_t getpid(void);")
        );
        // atl-107.75: the reader of a page's prototype gives a name that is a C identifier or none.
        // The control is each above.
        for bad in ["int 2map(void *addr);", "int map\n;(void);", "map(void);"] {
            assert_eq!(None, line(bad), "{bad:?}");
        }
    }

    /// atl-107.75: a type with a line break is answered before any header is asked for it: what is
    /// asked goes into a source clang reads. The control: the same types with a space are asked.
    #[test]
    fn no_header_is_asked_for_a_type_with_a_line_break() {
        struct Asked(std::cell::RefCell<Vec<String>>);
        impl HeaderTypes for Asked {
            fn canonical(
                &self,
                _: &str,
                names: &[String],
            ) -> BTreeMap<String, Result<String, String>> {
                self.0.borrow_mut().extend(names.iter().cloned());
                let none = |n: &String| (n.clone(), Err(format!("no {n}")));
                names.iter().map(none).collect()
            }

            fn layout(&self, _: &str, tag: &str) -> Result<Layout, String> {
                self.0.borrow_mut().push(tag.into());
                Err(format!("no {tag}"))
            }
        }
        let syscalls = [("t".to_string(), Default::default())];
        let naming = Naming {
            syscalls: &syscalls,
            ..Default::default()
        };
        let resolve = |returns: &str, param: &str| {
            let headers = Asked(Default::default());
            let mut carrier = Carrier::new(&headers, Default::default(), BTreeSet::new());
            let declared = Declared {
                text: String::new(),
                signature: Some(Signature {
                    returns: returns.into(),
                    params: Some(vec![(param.into(), None)]),
                    variadic: false,
                }),
            };
            let none = BTreeSet::new();
            let read = resolve_prototype(&declared, "f", &none, &mut carrier, &naming);
            (read.map(|_| ()), headers.0.take())
        };
        for (returns, param) in [("one_t\n*", "two_t *"), ("one_t *", "two_t\n*")] {
            let (read, asked) = resolve(returns, param);
            assert!(read.unwrap_err().contains("write a space"));
            assert_eq!(Vec::<String>::new(), asked);
        }
        let (_, asked) = resolve("one_t *", "two_t *");
        for name in ["one_t", "two_t"] {
            assert!(asked.iter().any(|a| a.contains(name)), "{asked:?}");
        }
    }
}
