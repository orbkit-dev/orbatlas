// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A function's C (ps4-abi ABI-82, doc-5 §3.3): Ghidra's decompiler reads the user's image, told what
//! `names/` and `measured/` say (ps4-abi ABI-80), and the C is held in memory only. It is a reading aid and
//! never a fact (ps4-abi decision-25): every prototype and type it prints that is not ours is marked as
//! Ghidra's guess, and every call with what its prototype rests on (ps4-abi ABI-131). Each line carries the
//! addresses of the instructions it prints (ATL-5.8), so a line selected in the C is the listing's
//! lines too, and the other way round.
//!
//! Carried from ps4-abi's abi-session/src/code.rs (ATL-5.8): its token model, the marks and the
//! annotations laid over the C. What holds an image open, caches the C per revision and reads the
//! session's files is atlas-app's.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use atlas_choices::annotations::{Annotations, Global, Local, Storage};
use atlas_format::measured as model;
use atlas_image::image::Jump;
use atlas_shared::ioccom;

use crate::decomp::{Annotated, Decompiled, Laid, Rename, TokenKind};
use crate::ghidra_facts::{self, Facts, From as FactFrom, Function, Prototype};
use crate::listing::{self, Line};
use crate::objects::{NameFrom, Object};

mod arguments;
mod named;
use arguments::read_constants;
pub(crate) use arguments::whole_arguments;

/// Whether following `line` leads somewhere: a branch, an export, an import, or a function start.
pub fn followable(line: &Line) -> bool {
    matches!(
        line.jump,
        Some(Jump::Local(_) | Jump::Export { .. } | Jump::Import { .. } | Jump::Function { .. })
    )
}

/// What the measurement says of `line`'s instruction, a phrase per mark: `rdi read`, `return
/// written`.
pub fn mark_words(line: &Line) -> Vec<String> {
    line.marks
        .iter()
        .map(|m| match m {
            listing::Mark::Use { register, how } => format!("{register} {how}"),
            listing::Mark::ReturnWritten => "return written".to_string(),
        })
        .collect()
}

/// `line` as plain text with its marks (ps4-abi doc-5 §5): `●` where the run tied the instruction to an
/// argument, then the line, `⏎` where it can be followed, and what the marks say after `◂`.
pub fn text(line: &Line) -> String {
    let mut out = format!(
        "{} {}",
        if line.marks.is_empty() { ' ' } else { '●' },
        line.text()
    );
    if followable(line) {
        out.push_str("  ⏎");
    }
    let marks = mark_words(line);
    if !marks.is_empty() {
        out.push_str(&format!("  ◂ {}", marks.join(" · ")));
    }
    out
}

// --- the C (ps4-abi ABI-82, decision-25) ------------------------------------------------------------------

/// What a prototype, a type or a called function's name in the C rests on (ps4-abi ABI-82).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Said {
    /// Ours: a `names/` entry.
    Names,
    /// Ours: ps4-abi decision-14's declaration from the measurement alone.
    Measured,
    /// A syscall's prototype from FreeBSD's syscalls.master at the pinned commit, for a number an
    /// export of the image corroborates (ps4-abi decision-28): where from.
    FreeBsd(String),
    /// The same prototype, for a number no export corroborates: Sony may have reused it
    /// (ps4-abi decision-28, ABI-98). Where from.
    Uncorroborated(String),
    /// libc's: the page's prototype of a function linked by libc, where libc-report finds it
    /// agrees with every fact measured (ps4-abi decision-17, ABI-159). The prototype and where from.
    Libc(String),
    /// FreeBSD's page's prototype of an import from libc itself, which nothing measures, so
    /// nothing checks it (ps4-abi ABI-162). The prototype and where from.
    LibcUnchecked(String),
    /// A person's prototype of an unexported function, from the image's annotations/ (ATL-39,
    /// decision-38).
    Annotations,
    /// Ghidra's guess, and why we told it nothing.
    Guess(String),
    /// A data object's name (ATL-16): whether a name was found for its NID (a person's in names/,
    /// or ps4libdoc's), and where from.
    Object { named: bool, words: String },
}

impl Said {
    /// Its mark (ps4-abi doc-5 §5): `●` sourced, `◐` measured, `◌` FreeBSD's for a number nothing
    /// corroborates, `◑` FreeBSD's page not checked against a measurement, `○` Ghidra's guess.
    pub fn mark(&self) -> char {
        match self {
            Said::Names | Said::FreeBsd(_) | Said::Libc(_) => '●',
            Said::Measured => '◐',
            Said::Uncorroborated(_) => '◌',
            Said::Annotations => PERSON_MARK,
            Said::LibcUnchecked(_) => '◑',
            Said::Guess(_) | Said::Object { named: false, .. } => '○',
            Said::Object { named: true, .. } => '●',
        }
    }

    pub fn words(&self) -> String {
        match self {
            Said::Names => "ours, from names/".into(),
            Said::Measured => "ours, from measured/ (decision-14)".into(),
            Said::FreeBsd(from) => format!("ours, FreeBSD's {from}"),
            Said::Uncorroborated(from) => format!(
                "FreeBSD's {from}, for a number no export of this image corroborates: Sony may \
                 have reused it (decision-28)"
            ),
            Said::Libc(words) | Said::LibcUnchecked(words) | Said::Object { words, .. } => {
                words.clone()
            }
            Said::Annotations => {
                "a person's, from annotations/ (decision-38): this image only, no header's".into()
            }
            Said::Guess(why) => format!("Ghidra's guess ({why})"),
        }
    }

    pub fn is_guess(&self) -> bool {
        matches!(self, Said::Guess(_))
    }

    /// Its word for a front end's key: `names`, `measured`, `freebsd`, `uncorroborated`, `guess`.
    pub fn kind(&self) -> &'static str {
        match self {
            Said::Names => "names",
            Said::Measured => "measured",
            Said::FreeBsd(_) => "freebsd",
            Said::Uncorroborated(_) => "uncorroborated",
            Said::Libc(_) => "libc",
            Said::LibcUnchecked(_) => "libc_unchecked",
            Said::Annotations => "annotations",
            Said::Guess(_) => "guess",
            Said::Object { .. } => "object",
        }
    }

    /// What the prototype decomp was told of `f` rests on.
    pub fn of(f: &Function) -> Said {
        match &f.prototype {
            Prototype::Ours {
                from: FactFrom::Names | FactFrom::NamesPending,
                ..
            } => Said::Names,
            Prototype::Ours {
                from: FactFrom::Measured | FactFrom::NamedMeasured { .. },
                ..
            } => Said::Measured,
            Prototype::Ours {
                from: FactFrom::Annotations,
                ..
            } => Said::Annotations,
            // ps4-abi ABI-131: FreeBSD's prototype through a proven thin wrapper, ours as the syscall's
            // is only where an export corroborates the number (ps4-abi decision-28).
            Prototype::Wrapper {
                nr,
                source,
                corroborated_by,
                ..
            } => {
                let from = format!(
                    "prototype of syscall {nr} through a proven thin wrapper (ABI-5), {source}"
                );
                match corroborated_by {
                    Some(export) => Said::FreeBsd(format!(
                        "{from}, the number corroborated by the export {export}"
                    )),
                    None => Said::Uncorroborated(from),
                }
            }
            Prototype::Libc { declaration, .. } => {
                Said::Libc(ghidra_facts::libc_words(declaration))
            }
            Prototype::LibcUnchecked {
                declaration,
                library,
                ..
            } => Said::LibcUnchecked(ghidra_facts::unchecked_words(declaration, library)),
            Prototype::Guess { why } => Said::Guess(why.clone()),
        }
    }
}

/// One token of the C, and for a function's name or a type, what it rests on.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CToken {
    pub kind: TokenKind,
    pub text: String,
    /// A function name's status always; a type's only where it is Ghidra's guess.
    pub said: Option<Said>,
    /// Where decomp keeps the local this token names, which is what keys a person's name for it
    /// (ps4-abi decision-38): a register from its first write, or a stack slot. `None` for any other token,
    /// and for a value decomp keeps nowhere a name can be keyed by. A display-only
    /// register name retains the named definition's storage instead of the merged local's.
    #[serde(with = "crate::wire::storage_opt")]
    pub local: Option<Storage>,
    /// The named stack range selected by the display resolver, including on its declaration.
    /// Kept separately from storage because several ranges may reuse one slot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_range: Option<(u64, u64)>,
    /// The local this token names is one decomp keeps in its temporary space (`print
    /// map`'s `u`), with no register or stack slot to key a person's name by.
    pub temporary: bool,
    /// The address of the image's data this token names (ps4-abi ABI-153): a global decomp names by its
    /// address (`cRam000000000003c090`), or a person's structure over it, or one of its fields.
    pub global: Option<u64>,
    /// The name is a person's, from annotations/ (ps4-abi decision-38): marked ✎.
    pub person: bool,
    /// Which of [`Pseudo::values`] this token prints, where decomp merged its variable from
    /// several values (ps4-abi ABI-156): what `v` names alone.
    pub value: Option<usize>,
    /// The address of the instruction the token prints an op of (ATL-5.8); `None` for a token of
    /// no op.
    pub address: Option<u64>,
    /// A field's structure, as decomp names the type, and its offset there (ATL-23); `None` for
    /// any other token.
    pub field: Option<(String, u64)>,
    /// The address of the function the token passes, assigns or stores rather than calls (ATL-25):
    /// what decomp's op takes the address of, where the image has a function there (an export, an
    /// import, or an unexported start). Its call is the line's [`Call`] passed by that address.
    pub passed: Option<u64>,
    /// A constant shown by what it reads as (ATL-27): the number decomp printed, which the token
    /// still is, and what the reading rests on; for a comment showing what a global points at
    /// (ATL-28), the global's value. `None` for a token shown as decomp printed it.
    pub reading: Option<Reading>,
    /// ATL-45: a name the display gives the token and decomp was not told, and why: a range of a
    /// stack slot a person named, or a value decomp keeps in no register. `None` for a token as
    /// decomp printed it.
    pub display: Option<String>,
}

/// What a constant of the C is shown as instead of the number decomp printed (ATL-27): display
/// only, the token's value is `number`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Reading {
    /// The number as decomp printed it.
    pub number: String,
    /// Why it reads as it is shown, for a person.
    pub words: String,
}

impl CToken {
    pub(crate) fn plain(kind: TokenKind, text: String, said: Option<Said>) -> CToken {
        CToken {
            kind,
            text,
            said,
            local: None,
            local_range: None,
            temporary: false,
            global: None,
            person: false,
            value: None,
            address: None,
            field: None,
            passed: None,
            reading: None,
            display: None,
        }
    }
}

/// One value of a variable decomp merged from several (ps4-abi ABI-156), as `print high` lists its merge
/// group: a name for it alone is keyed by its register and usepoint.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MergedValue {
    /// The variable, as the C names it.
    pub variable: String,
    /// The register and decomp's usepoint of the value; `None` where no register holds it, which
    /// no name can be keyed by.
    #[serde(with = "crate::wire::storage_opt")]
    pub storage: Option<Storage>,
    /// The instructions whose p-code writes it, `0x…`.
    pub writes: Vec<String>,
    /// The first line of the C that prints it.
    pub line: Option<usize>,
}

/// The address decomp names a global of no symbol by: the 16 hex digits after `Ram` that end its
/// name (`cRam000000000003c090`, `puRam0000000000010030`).
pub fn ram_address(name: &str) -> Option<u64> {
    let cut = name.len().checked_sub(16)?;
    let (head, digits) = (name.get(..cut)?, name.get(cut..)?);
    if !head.ends_with("Ram") || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u64::from_str_radix(digits, 16).ok()
}

/// The mark of a name a person gave in annotations/ (ps4-abi decision-38).
pub const PERSON_MARK: char = '✎';

/// A function the C names on a line: what its prototype rests on, and where following it leads.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Call {
    pub name: String,
    pub said: Said,
    #[serde(with = "crate::wire::jump_opt")]
    pub jump: Option<Jump>,
    /// The address it is passed by, where the line passes, assigns or stores the function rather
    /// than calls it (ATL-25): decomp's op takes its address. `None` for a call.
    pub passed: Option<u64>,
}

impl Call {
    /// Its words for the calls line: `passed, not called here` for a function passed by its address.
    pub fn how(&self) -> &'static str {
        if self.passed.is_some() {
            "passed, not called here"
        } else {
            "called"
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct CLine {
    pub tokens: Vec<CToken>,
    /// Every function named on the line but the one shown, once each, in order: called, or passed
    /// by its address (ATL-25).
    pub calls: Vec<Call>,
    /// The addresses of the instructions the line prints ops of, ascending, once each (ATL-5.8):
    /// what ties the line to the listing's. Empty for a line of no op: a declaration, a brace.
    pub addresses: Vec<u64>,
}

impl CLine {
    pub fn text(&self) -> String {
        self.tokens.iter().map(|t| t.text.as_str()).collect()
    }

    /// Whether the line prints an op of the instruction at `address`: the lines of the C a line
    /// of the listing selects.
    pub fn prints(&self, address: u64) -> bool {
        self.addresses.binary_search(&address).is_ok()
    }

    /// The index in [`Self::calls`] of the function token `t` names: the call passed by the
    /// address it passes (ATL-25), else the call of its name; `None` for a token that names no
    /// function.
    pub fn call_of(&self, t: &CToken) -> Option<usize> {
        match t.passed {
            Some(at) => self.calls.iter().position(|c| c.passed == Some(at)),
            None if t.kind == TokenKind::Function => self
                .calls
                .iter()
                .position(|c| c.passed.is_none() && c.name == t.text),
            None => None,
        }
    }

    /// The line with what each name and type rests on (ps4-abi ABI-82, ABI-131): each token followed by its
    /// mark where it has one, `⏎` where a call on it can be followed.
    pub fn marked(&self) -> String {
        let mut out = String::new();
        for t in &self.tokens {
            out.push_str(&t.text);
            if let Some(said) = &t.said {
                out.push(said.mark());
            }
            if t.person {
                out.push(PERSON_MARK);
            }
        }
        if self.calls.iter().any(|c| c.jump.is_some()) {
            out.push_str("  ⏎");
        }
        out
    }
}

/// What the C is and what its marks mean, said above it (ps4-abi decision-25).
pub const C_HEAD: &str = "Ghidra's reading of your own image, computed here, never saved \
     (decision-25) · ● ours, sourced, or libc's where its page agrees · ◐ ours, measured · ◌ FreeBSD's, number uncorroborated · ◑ FreeBSD's page, not checked against a measurement · \
     ○ Ghidra's guess · ✎ a person's name, from annotations/";

impl Pseudo {
    /// `<mark> <name>: prototype <what it rests on>`, and how many warnings decomp gave.
    pub fn prototype_line(&self) -> String {
        let mut out = format!(
            "{} {}: prototype {}",
            self.said.mark(),
            self.name,
            self.said.words()
        );
        if !self.warnings.is_empty() {
            out.push_str(&format!(
                " · {} warning(s) from decomp",
                self.warnings.len()
            ));
        }
        out
    }
}

/// `▶ calls: <mark> <name> <what it rests on> ⏎ · …`: the functions line `line` of the C calls.
pub fn calls_line(calls: &[Call]) -> String {
    let mut out = String::from("▶ calls: ");
    if calls.is_empty() {
        out.push_str("none on this line");
    }
    for (i, c) in calls.iter().enumerate() {
        if i > 0 {
            out.push_str(" · ");
        }
        out.push_str(&format!("{} {} {}", c.said.mark(), c.name, c.said.words()));
        if c.passed.is_some() {
            out.push_str(&format!(", {}", c.how()));
        }
        if c.jump.is_some() {
            out.push_str(" ⏎");
        }
    }
    out
}

/// The C as plain text with its marks: [`C_HEAD`], the prototype's line and the calls of line
/// `cursor`, then every line, `▶` before the cursor's; or why there is none.
pub fn c_text(c: Option<Result<Arc<Pseudo>, String>>, cursor: Option<usize>) -> Vec<String> {
    let mut out = vec![C_HEAD.to_string()];
    let pseudo = match c {
        None => {
            out.push("the C is read when asked for".into());
            return out;
        }
        Some(Err(why)) => {
            out.push("no C:".into());
            out.extend(why.lines().map(str::to_string));
            return out;
        }
        Some(Ok(p)) => p,
    };
    out.push(pseudo.prototype_line());
    out.extend(pseudo.annotations.iter().cloned());
    let at = cursor
        .and_then(|i| pseudo.lines.get(i))
        .map(|l| l.calls.clone())
        .unwrap_or_default();
    out.push(calls_line(&at));
    out.extend(pseudo.lines.iter().enumerate().map(|(i, l)| {
        format!(
            "{}{}",
            if cursor == Some(i) { "▶" } else { " " },
            l.marked()
        )
    }));
    out
}

/// One function's C as Ghidra's decompiler read it from the user's image: a reading aid, drawn and
/// dropped, never saved into a repository (ps4-abi decision-25); a caller's is kept on the person's
/// machine alone, in the app's cache (ATL-84).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Pseudo {
    pub name: String,
    pub address: u64,
    /// What its own prototype rests on.
    pub said: Said,
    pub lines: Vec<CLine>,
    pub warnings: Vec<String>,
    /// What of annotations/ this C rests on (ps4-abi decision-38): the file applied, or why it is refused
    /// and nothing of it applied, and each name of it that did not apply. Empty where the image has
    /// no annotations file.
    pub annotations: Vec<String>,
    /// The values of each variable decomp merged from several (ps4-abi ABI-156), which the tokens printing
    /// them refer to by index.
    pub values: Vec<MergedValue>,
    /// What the compiler inserted that the C shows folded (ATL-24): display only, `lines` keeping
    /// every line.
    pub folds: Vec<crate::compiler::Fold>,
}

/// What of an image's annotations decomp is given and the C marks (ps4-abi decision-38).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Given {
    /// The renames per function, each type told in decomp's own type system, and the structures
    /// laid over the data: what [`crate::decomp::Decompiler::open_annotated`] takes.
    pub decomp: Annotated,
    /// The view's lines: what was applied, or why nothing was, and what of it decomp is not told.
    pub notes: Vec<String>,
    /// The names of its unexported functions.
    pub labels: BTreeSet<String>,
    /// The structures laid over its data.
    pub globals: Vec<Global>,
    /// Each structure of it decomp is told, as a person reads it (ATL-23).
    pub described: Vec<ghidra_facts::Described>,
    /// ATL-45: each range of a stack slot a person named, which the display shows and decomp is
    /// never told.
    pub ranges: Vec<Local>,
    /// ATL-45: per function, each name decomp is told for a definition that shares its person's
    /// name with another (`progname__2`), and that name, which the display shows.
    pub aliases: BTreeMap<u64, BTreeMap<String, String>>,
}

/// What an image's annotations give decomp and the C: `annotations` as
/// `atlas_choices::annotations::for_image` read the file at `path` for the image (`None` where it
/// has none, the error where it is refused), over the image's `facts`.
pub fn given(
    annotations: Option<Result<Annotations, String>>,
    path: Option<&str>,
    facts: &Facts,
) -> Given {
    let path = path.unwrap_or("annotations/").to_string();
    let a = match annotations {
        None => return Given::default(),
        Some(Err(why)) => {
            return Given {
                notes: vec![format!("{} refused: {why}", mark_path(&path))],
                ..Given::default()
            }
        }
        Some(Ok(a)) => a,
    };
    let structs: BTreeSet<String> = facts
        .structures
        .iter()
        .filter(|(_, s)| s.is_ok())
        .map(|(n, _)| n.clone())
        .chain(facts.opaque.iter().map(|n| ghidra_facts::incomplete(n)))
        .collect();
    let mut notes = vec![format!(
        "{}: {} local(s), {} unexported function(s), {} structure(s) and {} global(s) named by a \
         person, marked {PERSON_MARK}",
        mark_path(&path),
        a.locals.len(),
        a.labels.len(),
        a.structures.len(),
        a.globals.len()
    )];
    notes.extend(a.misnamed.iter().map(|m| format!("not applied: {m}")));
    let mut laid = Vec::new();
    let mut described = Vec::new();
    let from = format!("{path} (decision-38)");
    // ps4-abi ABI-166, ATL-40: the image's structures, each a type told once, laid out before any
    // function and before the globals that are instances of it.
    let told = ghidra_facts::told_names(&a);
    let mut structs = structs;
    for s in &a.structures {
        match ghidra_facts::image_structure_command(s, &told, facts) {
            Ok(command) => {
                described.extend(ghidra_facts::image_structure_described(
                    s, &told, facts, &from,
                ));
                structs.insert(told.get(&s.name).unwrap_or(&s.name).clone());
                laid.push(Laid {
                    structure: s.name.clone(),
                    commands: vec![command],
                });
            }
            Err(why) => notes.push(format!("not applied: the structure {}: {why}", s.name)),
        }
    }
    for g in &a.globals {
        let commands = if g.scalar {
            // Its type as decomp is told the image's structures (`struct X *` a pointer to X).
            let mut told_g = g.clone();
            told_g.ty =
                g.ty.as_deref()
                    .map(|t| ghidra_facts::told_spelling(t, &told));
            ghidra_facts::told_scalar(&told_g, facts, &structs)
        } else {
            ghidra_facts::instance_command(g, &told, &structs).map(|c| (vec![c], None))
        };
        match commands {
            Ok((commands, note)) => {
                notes.extend(note);
                laid.push(Laid {
                    structure: g.name.clone(),
                    commands,
                });
            }
            Err(why) => notes.push(format!("not applied: {}: {why}", g.name)),
        }
    }
    let sizes: BTreeMap<String, u64> = a
        .structures
        .iter()
        .flat_map(|s| {
            [
                (s.name.clone(), s.size),
                (
                    format!("{} {}", if s.union { "union" } else { "struct" }, s.name),
                    s.size,
                ),
            ]
        })
        .collect();
    let mut renames: BTreeMap<u64, Vec<Rename>> = BTreeMap::new();
    let mut stack: BTreeMap<u64, Vec<(i64, i64, String)>> = BTreeMap::new();
    let mut ranges = Vec::new();
    let mut aliases: BTreeMap<u64, BTreeMap<String, String>> = BTreeMap::new();
    let mut told_names: BTreeMap<(u64, String), usize> = BTreeMap::new();
    for l in &a.locals {
        // ATL-45: a range of a stack slot is the display's alone.
        if l.range.is_some() {
            ranges.push(l.clone());
            continue;
        }
        // A local's array is kept (ps4-abi ABI-166); a parameter's decays.
        let (ty, array) = match l
            .ty
            .as_deref()
            .map(|t| ghidra_facts::local_type(&ghidra_facts::told_spelling(t, &told), &structs))
        {
            None => (None, None),
            Some(Ok((t, n))) => (Some(t), n),
            Some(Err(why)) => {
                notes.push(format!("not applied: the type of {}: {why}", l.name));
                (None, None)
            }
        };
        // Forced locals that overlap give decomp no C at all: the later one is not sent.
        if let (Storage::Stack { offset }, Some(t)) = (l.storage, &l.ty) {
            if let Some(size) =
                atlas_shared::types::type_size(t, &sizes).and_then(|s| i64::try_from(s).ok())
            {
                let taken = stack.entry(l.function).or_default();
                if let Some((_, _, other)) = taken
                    .iter()
                    .find(|(a, b, _)| offset < *b && *a < offset + size)
                {
                    notes.push(format!(
                        "not applied: {}: it overlaps {other} on the stack of {:#x}, and decomp \
                         gives no C for forced locals that overlap (check: overlap)",
                        l.name, l.function
                    ));
                    continue;
                }
                taken.push((offset, offset + size, l.name.clone()));
            }
        }
        // ATL-45: decomp declares a name once per symbol, so a name several definitions share is
        // told under a name of its own each after the first, and shown as the person's.
        let seen = told_names.entry((l.function, l.name.clone())).or_default();
        *seen += 1;
        let name = if *seen > 1 {
            let alias = format!("{}{ALIAS}{}", l.name, *seen);
            aliases
                .entry(l.function)
                .or_default()
                .insert(alias.clone(), l.name.clone());
            alias
        } else {
            l.name.clone()
        };
        renames.entry(l.function).or_default().push(Rename {
            storage: l.storage,
            name,
            ty,
            array,
        });
    }
    Given {
        decomp: Annotated { renames, laid },
        notes,
        labels: a.labels.into_values().collect(),
        globals: a.globals,
        described,
        ranges,
        aliases,
    }
}

/// What a name several definitions share is told to decomp with between the person's name and its
/// count (ATL-45): `progname__2`.
pub const ALIAS: &str = "__";

fn mark_path(path: &str) -> String {
    format!("{PERSON_MARK} {path}")
}

/// Each token of `p` that is a person's name marked so, each local told where decomp keeps it, and
/// each global the address of the data it names: a person's structure where decomp printed its
/// name (what stands is read from the C, never assumed from what decomp was told), and a field of
/// it after its `.`.
fn mark_persons(
    p: &mut Pseudo,
    d: &Decompiled,
    labels: &BTreeSet<String>,
    globals: &[Global],
    objects: &[Object],
) {
    for line in &mut p.lines {
        // The person's global just named, and the element of it an index picks (ATL-40).
        let mut after: Option<(&Global, u64)> = None;
        let mut indexing = false;
        for t in &mut line.tokens {
            let text = t.text.trim();
            match t.kind {
                TokenKind::Global => {
                    let laid = globals.iter().find(|g| g.name == t.text);
                    // ATL-16: an object exported or imported, named for decomp by its NID.
                    let object = objects.iter().find(|o| o.name == t.text);
                    t.global = laid
                        .map(|g| g.at)
                        .or_else(|| object.map(|o| o.address))
                        .or_else(|| ram_address(&t.text));
                    t.person = laid.is_some()
                        || object.is_some_and(|o| matches!(o.from, NameFrom::Names(_)));
                    if laid.is_none() {
                        if let Some(o) = object {
                            t.said = Some(o.said());
                        }
                    }
                    after = laid.map(|g| (g, 0));
                    indexing = false;
                }
                _ if after.is_some() && text == "[" => indexing = true,
                _ if after.is_some() && text == "]" => indexing = false,
                TokenKind::Constant if indexing => {
                    if let (Some((g, k)), Some(v)) = (after.as_mut(), constant_value(&t.text)) {
                        *k = v.min(g.count);
                    }
                }
                TokenKind::Operator if text == "." => {}
                TokenKind::Variable if after.is_some() && !indexing => {
                    let field = after.and_then(|(g, k)| {
                        (k < g.count)
                            .then(|| g.fields.iter().find(|f| f.name == t.text))
                            .flatten()
                            .map(|f| g.at + k * g.element() + f.offset)
                    });
                    // A field is no local: the pass below leaves a token with an address alone.
                    t.global = field;
                    t.person = field.is_some();
                    after = None;
                }
                TokenKind::Syntax if text.is_empty() => {}
                _ if indexing => {}
                _ => after = None,
            }
        }
    }
    mark_locals(p, d, labels);
}

/// What [`inside_structures`] writes before a person's instance it shows an address inside.
pub const ADDRESS_OF: &str = "(char *)&";

/// Each address inside a person's instance where no field begins, which decomp prints as a run of
/// bytes no field names and an offset into it (`var.field_0x8 + 4`, the bytes before a field is
/// named, [`atlas_choices::described::filler_name`]), shown as what it is (ATL-42):
/// `(char *)&var + 0xc`, the offset a token whose global is that address and whose reading says
/// what decomp printed. Indexing into the bytes (`var.field_0x8[2]`) or a piece of them
/// (`var.field_0x0._8_8_`) is left as decomp printed it.
fn inside_structures(p: &mut Pseudo, globals: &[Global]) {
    use atlas_choices::described::filler_offset;
    let blank = |t: &CToken| t.text.trim().is_empty() && t.kind == TokenKind::Syntax;
    for line in &mut p.lines {
        let mut i = 0;
        while i < line.tokens.len() {
            let t = &line.tokens[i];
            let laid = (t.kind == TokenKind::Global)
                .then(|| globals.iter().find(|g| g.name == t.text && !g.scalar))
                .flatten();
            let Some(g) = laid else {
                i += 1;
                continue;
            };
            // The element an index picks: `var[1].field_0x8`.
            let mut j = i + 1;
            let mut element = 0;
            if line.tokens.get(j).is_some_and(|t| t.text.trim() == "[") {
                let Some(k) = line.tokens.get(j + 1).and_then(|t| constant_value(&t.text)) else {
                    i += 1;
                    continue;
                };
                if line.tokens.get(j + 2).map(|t| t.text.trim()) != Some("]") {
                    i += 1;
                    continue;
                }
                element = k;
                j += 3;
            }
            let dot = line.tokens.get(j).is_some_and(|t| t.text.trim() == ".");
            let field = line.tokens.get(j + 1);
            let start = field
                .filter(|f| dot && f.kind == TokenKind::Variable)
                .filter(|f| !g.fields.iter().any(|x| x.name == f.text))
                .and_then(|f| filler_offset(&f.text));
            let Some(start) = start.filter(|_| element < g.count) else {
                i += 1;
                continue;
            };
            // What follows: `+ K`, nothing, or an index into the bytes (left as it is).
            let mut k = j + 2;
            while line.tokens.get(k).is_some_and(blank) {
                k += 1;
            }
            let next = line.tokens.get(k).map(|t| t.text.trim().to_string());
            let (extra, end) = match next.as_deref() {
                // An index into the bytes, or a piece of them (`var.field_0x0._8_8_`, the 8 bytes
                // at 8): the value there, not its address.
                Some("[") | Some(".") => {
                    i += 1;
                    continue;
                }
                Some("+") => {
                    let mut c = k + 1;
                    while line.tokens.get(c).is_some_and(blank) {
                        c += 1;
                    }
                    match line
                        .tokens
                        .get(c)
                        .filter(|t| t.kind == TokenKind::Constant)
                        .and_then(|t| constant_value(&t.text))
                    {
                        Some(v) => (v, c + 1),
                        None => (0, j + 2),
                    }
                }
                _ => (0, j + 2),
            };
            let offset = element * g.element() + start + extra;
            let printed: String = line.tokens[i..end]
                .iter()
                .map(|t| t.text.as_str())
                .collect();
            let name = g.name.clone();
            let mut head = CToken::plain(TokenKind::Syntax, ADDRESS_OF.into(), None);
            head.address = line.tokens[i].address;
            let mut var = line.tokens[i].clone();
            var.text = name.clone();
            let mut plus = CToken::plain(TokenKind::Operator, " + ".into(), None);
            plus.address = var.address;
            let mut off = CToken::plain(TokenKind::Constant, format!("{offset:#x}"), None);
            off.address = var.address;
            off.global = Some(g.at + offset);
            off.person = true;
            off.reading = Some(Reading {
                number: printed.clone(),
                words: format!(
                    "+{offset:#x} into {name}, an instance of {}: no field of it begins there                      (decomp printed `{printed}`)",
                    g.structure
                ),
            });
            line.tokens.splice(i..end, [head, var, plus, off]);
            i += 4;
        }
    }
}

/// Each local and unexported function of `p` a person named marked so, each local told where
/// decomp keeps it.
fn mark_locals(p: &mut Pseudo, d: &Decompiled, labels: &BTreeSet<String>) {
    let kept: BTreeMap<&str, Storage> = d
        .locals
        .iter()
        .filter_map(|e| Some((e.name.as_str(), e.storage?)))
        .collect();
    let temporaries: BTreeSet<&str> = d
        .locals
        .iter()
        .filter(|e| e.temporary)
        .map(|e| e.name.as_str())
        .collect();
    for line in &mut p.lines {
        // A declaration of a local whose type a person gave: its type tokens are the person's.
        let declares = line
            .tokens
            .iter()
            .filter(|t| t.kind == TokenKind::Variable)
            .map(|t| t.text.as_str())
            .collect::<Vec<_>>();
        let declaration = matches!(declares[..], [one] if d.retyped.contains(one))
            && line.tokens.iter().all(|t| match t.kind {
                TokenKind::Type | TokenKind::Variable => true,
                TokenKind::Syntax => t.text.trim().is_empty() || t.text.trim() == ";",
                TokenKind::Operator => t.text.trim() == "*",
                _ => false,
            });
        for t in &mut line.tokens {
            if declaration && t.kind == TokenKind::Type {
                t.said = None;
                t.person = true;
            }
            match t.kind {
                TokenKind::Variable if t.global.is_none() => {
                    t.local = kept.get(t.text.as_str()).copied();
                    t.temporary = t.local.is_none() && temporaries.contains(t.text.as_str());
                    t.person = d.renamed.contains(&t.text);
                }
                TokenKind::Function => t.person = labels.contains(&t.text),
                _ => {}
            }
        }
    }
}
/// What an ioctl call's command is, decoded by FreeBSD's `sys/sys/ioccom.h` (ps4-abi ABI-165): a comment on
/// the line, display only.
pub fn ioctl_comment(ioctl: &ioccom::Ioctl) -> String {
    format!(
        "  /* {}: {}, by FreeBSD's {} (display only, ABI-165) */",
        ioctl.text(),
        ioctl.words(),
        ioccom::HEADER
    )
}

/// The command of each call of `ioctl` in `p`, its second argument where the C prints it as a
/// constant, decoded as a comment on its line ([`ioctl_comment`]). No other call's constant is.
fn annotate_ioctls(p: &mut Pseudo) {
    for line in &mut p.lines {
        let mut found = Vec::new();
        let mut at = None;
        for t in &line.tokens {
            if t.kind == TokenKind::Function && t.passed.is_none() {
                at = (t.text == "ioctl").then_some((0usize, 0usize));
                continue;
            }
            let Some((depth, commas)) = at.as_mut() else {
                continue;
            };
            for c in t.text.chars() {
                match c {
                    '(' => *depth += 1,
                    ')' => *depth = depth.saturating_sub(1),
                    ',' if *depth == 1 => *commas += 1,
                    _ => {}
                }
            }
            if *depth == 0 && t.text.contains(')') {
                at = None;
                continue;
            }
            if t.kind == TokenKind::Constant && *depth == 1 && *commas == 1 {
                if let Some(ioctl) = constant_value(&t.text).and_then(ioccom::decode) {
                    found.push(ioctl);
                }
                at = None;
            }
        }
        for ioctl in found {
            line.tokens.push(CToken::plain(
                TokenKind::Comment,
                ioctl_comment(&ioctl),
                None,
            ));
        }
    }
}

/// A constant as decomp prints it: `0x40445302`, `12`, `-0x16`; read as its 64-bit pattern.
pub(crate) fn constant_value(text: &str) -> Option<u64> {
    let t = text.trim();
    let (negative, t) = match t.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, t),
    };
    let v = match t.strip_prefix("0x") {
        Some(hex) => u64::from_str_radix(hex, 16).ok()?,
        None => t.parse().ok()?,
    };
    Some(if negative { v.wrapping_neg() } else { v })
}

/// The SDK gates in the function the C is of (ps4-abi ABI-112): a comment line above the C for each, and a
/// comment on the first line that shows its constant, as its constant or its threshold. The C is
/// Ghidra's and the comment ours: it says what `measured/` read, not what the C means.
fn annotate_gates(p: &mut Pseudo, measured: &serde_json::Value) {
    let mut notes = Vec::new();
    for g in listing::gates(measured) {
        {
            let at = g
                .within
                .strip_prefix("0x")
                .and_then(|h| u64::from_str_radix(h, 16).ok());
            if at != Some(p.address) {
                continue;
            }
            let Some(words) = listing::gate_words(&g) else {
                continue;
            };
            let raw = |k: Option<&str>| {
                k.and_then(|s| s.strip_prefix("0x"))
                    .and_then(|h| u32::from_str_radix(h, 16).ok())
            };
            let shown: Vec<String> = [raw(g.constant.as_deref()), raw(Some(&g.threshold))]
                .into_iter()
                .flatten()
                .flat_map(|v| [format!("{v:#x}"), v.to_string()])
                .collect();
            let note = format!("{words}, at {}", g.at);
            notes.push((shown, note));
        }
    }
    if notes.is_empty() {
        return;
    }
    let comment = |text: String| CToken::plain(TokenKind::Comment, text, None);
    for (shown, note) in &notes {
        if let Some(line) = p.lines.iter_mut().find(|l| {
            l.tokens
                .iter()
                .any(|t| t.kind == TokenKind::Constant && shown.contains(&t.text))
        }) {
            line.tokens.push(comment(format!("  /* {note} */")));
        }
    }
    let header: Vec<CLine> = notes
        .into_iter()
        .map(|(_, note)| CLine {
            tokens: vec![comment(format!("/* {note} */"))],
            ..CLine::default()
        })
        .collect();
    p.lines.splice(0..0, header);
}

/// Per syscall number the C's facts prototype from FreeBSD, the export of this image that
/// corroborates it (ps4-abi decision-28): one whose NID hashes a form of the row's name and whose run and
/// stub calls issue that number and no other, named by its name where known, else its NID.
fn corroborations(facts: &Facts, measured: &serde_json::Value) -> BTreeMap<u64, String> {
    let functions = measured["functions"].as_object();
    let issued = |record: &serde_json::Value| -> BTreeSet<u64> {
        let run = model::read::<Vec<model::Syscall>>(&record["syscalls"]).unwrap_or_default();
        let read = model::read::<model::StubCalls>(&record["stub_calls"]).unwrap_or_default();
        run.iter()
            .map(|s| s.nr)
            .chain(read.calls.iter().filter_map(|c| c.nr))
            .collect()
    };
    let mut out = BTreeMap::new();
    for (nr, s) in &facts.syscalls {
        if s.prototype.is_none() {
            continue;
        }
        let by = atlas_shared::syscall_export_names(&s.name)
            .into_iter()
            .find(|name| {
                functions
                    .and_then(|f| f.get(&atlas_shared::nid(name)))
                    .is_some_and(|r| issued(r) == BTreeSet::from([*nr]))
            });
        if let Some(name) = by {
            out.insert(*nr, name);
        }
    }
    out
}

/// The one place several addresses of a name lead to, with the address whose facts to read (the
/// first one that has any): `None` where they lead to different places, or one leads nowhere.
fn one_place(addresses: &[u64], destination: &impl Fn(u64) -> Option<Jump>) -> Option<(u64, Jump)> {
    let mut jumps = addresses.iter().map(|&a| destination(a).map(|j| (a, j)));
    let (first, jump) = jumps.next()??;
    for next in jumps {
        if next?.1 != jump {
            return None;
        }
    }
    Some((first, jump))
}

/// What the function `name` the C calls rests on, and where following it leads.
fn call(
    name: &str,
    facts: &Facts,
    corroborated: &BTreeMap<u64, String>,
    by_name: &BTreeMap<&str, Vec<u64>>,
    destination: &impl Fn(u64) -> Option<Jump>,
) -> Call {
    let at = |said: Said, jump: Option<Jump>| Call {
        name: name.to_string(),
        said,
        jump,
        passed: None,
    };
    if let Some((nr, s)) = facts.syscalls.iter().find(|(_, s)| s.name == name) {
        let from = s.source.clone().unwrap_or_else(|| "syscalls.master".into());
        // ps4-abi ABI-98, decision-28: FreeBSD's prototype is ours only for a number an export of this
        // image corroborates; for any other, Sony may have reused the number.
        let said = match (&s.prototype, corroborated.get(nr)) {
            (Some(_), Some(export)) => Said::FreeBsd(format!(
                "{from}, the number corroborated by the export {export}"
            )),
            (Some(_), None) => Said::Uncorroborated(from),
            (None, _) => Said::Guess(match &s.reused {
                Some(mark) => format!("a syscall number Sony reused or added: {mark}"),
                None => "a syscall no pinned table prototypes".into(),
            }),
        };
        return at(said, None);
    }
    match by_name.get(name).map(Vec::as_slice) {
        Some([address]) => at(
            facts
                .functions
                .get(address)
                .map_or_else(|| Said::Guess("nothing is known of it".into()), Said::of),
            destination(*address),
        ),
        // An import is named at its PLT entry and at its slot: both lead to the same import.
        Some(addresses) => match one_place(addresses, destination) {
            Some((address, jump)) => at(
                facts
                    .functions
                    .get(&address)
                    .map_or_else(|| Said::Guess("nothing is known of it".into()), Said::of),
                Some(jump),
            ),
            None => at(Said::Guess(format!("{name} names several addresses")), None),
        },
        None => at(
            Said::Guess("no symbol of the image names it".into()),
            name.strip_prefix("func_0x")
                .and_then(|h| u64::from_str_radix(h, 16).ok())
                .and_then(destination),
        ),
    }
}

/// `d`'s tokens as lines, each function name and each type told what it rests on.
fn pseudo(
    d: &Decompiled,
    facts: &Facts,
    corroborated: &BTreeMap<u64, String>,
    destination: impl Fn(u64) -> Option<Jump>,
) -> Pseudo {
    let mut by_name: BTreeMap<&str, Vec<u64>> = BTreeMap::new();
    for (at, f) in &facts.functions {
        by_name.entry(f.name.as_str()).or_default().push(*at);
    }
    let own = facts.functions.get(&d.address).map_or_else(
        || Said::Guess("the image names no function here".into()),
        Said::of,
    );
    let structures: BTreeSet<&str> = facts
        .structures
        .iter()
        .filter(|(_, s)| s.is_ok())
        .map(|(n, _)| n.as_str())
        .collect();
    let mut lines = vec![CLine::default()];
    let mut in_signature = true;
    for t in &d.tokens {
        if t.kind == TokenKind::Break {
            let indent = t.text.trim_start_matches('\n');
            let mut next = CLine::default();
            if !indent.is_empty() {
                next.tokens
                    .push(CToken::plain(TokenKind::Syntax, indent.to_string(), None));
            }
            lines.push(next);
            continue;
        }
        if t.kind == TokenKind::Syntax && t.text == "{" {
            in_signature = false;
        }
        let Some(line) = lines.last_mut() else {
            continue;
        };
        // ATL-25: a name decomp's op takes the address of, where the image has a function there,
        // is that function passed, decided by the address and never by the name.
        let passed = t.taken.and_then(|address| {
            let jump = destination(address).filter(|j| {
                matches!(
                    j,
                    Jump::Function { .. } | Jump::Export { .. } | Jump::Import { .. }
                )
            })?;
            Some((address, jump))
        });
        if let Some((address, jump)) = passed {
            let said = facts
                .functions
                .get(&address)
                .map_or_else(|| Said::Guess("nothing is known of it".into()), Said::of);
            if !line.calls.iter().any(|c| c.passed == Some(address)) {
                line.calls.push(Call {
                    name: t.text.clone(),
                    said: said.clone(),
                    jump: Some(jump),
                    passed: Some(address),
                });
            }
            let mut token = CToken::plain(TokenKind::Function, t.text.clone(), Some(said));
            token.address = t.address;
            token.passed = Some(address);
            line.tokens.push(token);
            continue;
        }
        let said = match t.kind {
            TokenKind::Function if in_signature && t.text == d.name => Some(own.clone()),
            TokenKind::Function => {
                let c = call(&t.text, facts, corroborated, &by_name, &destination);
                let said = c.said.clone();
                if !line
                    .calls
                    .iter()
                    .any(|x| x.passed.is_none() && x.name == c.name)
                {
                    line.calls.push(c);
                }
                Some(said)
            }
            TokenKind::Type if in_signature => own
                .is_guess()
                .then(|| Said::Guess("the prototype is Ghidra's guess".into())),
            TokenKind::Type => {
                let name = t.text.trim().trim_end_matches('*').trim();
                (!structures.contains(name))
                    .then(|| Said::Guess("a local's or a cast's type: decomp's reading".into()))
            }
            _ => None,
        };
        let mut token = CToken::plain(t.kind, t.text.clone(), said);
        token.address = t.address;
        token.field = t.field.clone();
        token.value = t
            .varref
            .filter(|_| t.kind == TokenKind::Variable)
            .and_then(|r| d.values.iter().position(|v| v.varrefs.contains(&r)));
        line.tokens.push(token);
    }
    for line in &mut lines {
        let at: BTreeSet<u64> = line.tokens.iter().filter_map(|t| t.address).collect();
        line.addresses = at.into_iter().collect();
    }
    align_comments(&mut lines);
    let values = d
        .values
        .iter()
        .enumerate()
        .map(|(i, v)| MergedValue {
            variable: v.variable.clone(),
            storage: v.storage,
            writes: v.writes.iter().map(|w| format!("{w:#x}")).collect(),
            line: lines
                .iter()
                .position(|l| l.tokens.iter().any(|t| t.value == Some(i))),
        })
        .collect();
    Pseudo {
        name: d.name.clone(),
        address: d.address,
        said: own,
        lines,
        warnings: d.warnings.clone(),
        annotations: Vec::new(),
        values,
        folds: Vec::new(),
    }
}
/// The C of `d`, as a person reads it: each function name and type told what it rests on
/// ([`Said`]), each line with the addresses it prints, the SDK gates `measured` records and each
/// ioctl command decoded, a person's names from `given` marked, and what of them did not apply.
/// `destination` is where a call of an address leads
/// ([`atlas_image::ghidra_image::destination`] over the image and its extern base).
pub fn c_of(
    d: &Decompiled,
    facts: &Facts,
    measured: &serde_json::Value,
    given: &Given,
    destination: impl Fn(u64) -> Option<Jump>,
) -> Pseudo {
    let corroborated = corroborations(facts, measured);
    let mut p = pseudo(d, facts, &corroborated, destination);
    annotate_gates(&mut p, measured);
    annotate_ioctls(&mut p);
    read_constants(&mut p, &facts.readings);
    // ATL-90: an enum's value no member names as its number, and Sony's error codes by name.
    named::unflag(&mut p, &facts.unflagged);
    named::read_error_codes(&mut p, facts.errors.as_deref());
    mark_persons(&mut p, d, &given.labels, &given.globals, &facts.objects);
    inside_structures(&mut p, &given.globals);
    p.annotations = given.notes.clone();
    let unsent = facts.unsent.get(&d.address).into_iter().flatten();
    p.annotations
        .extend(unsent.map(|u| format!("not applied: {u}")));
    p.annotations
        .extend(d.unapplied.iter().map(|u| format!("not applied: {u}")));
    p
}

/// The leading spacing of `line`, where its first token is spacing.
fn spacing(line: &CLine) -> Option<usize> {
    let first = line.tokens.first()?;
    (first.kind == TokenKind::Syntax && first.text.chars().all(|c| c == ' '))
        .then_some(first.text.len())
}

/// Whether `line` holds a comment and nothing but spacing beside it.
fn comment_only(line: &CLine) -> bool {
    line.tokens.iter().any(|t| t.kind == TokenKind::Comment)
        && line.tokens.iter().all(|t| {
            t.kind == TokenKind::Comment
                || (t.kind == TokenKind::Syntax && t.text.chars().all(|c| c == ' '))
        })
}

/// decomp sets a comment of its own line at its comment column (20), however deep the code it
/// stands above is: each run of such lines is moved left to the indentation of the code line
/// after it, its continuation lines keeping their place relative to its first. A run with no code
/// after it, or already as deep as that code, stays.
fn align_comments(lines: &mut [CLine]) {
    let mut i = 0;
    while i < lines.len() {
        if !comment_only(&lines[i]) {
            i += 1;
            continue;
        }
        let start = i;
        while i < lines.len() && comment_only(&lines[i]) {
            i += 1;
        }
        let Some(code) = lines[i..]
            .iter()
            .find(|l| !l.tokens.is_empty() && !comment_only(l))
        else {
            continue;
        };
        let to = spacing(code).unwrap_or(0);
        let from = spacing(&lines[start]).unwrap_or(0);
        if from <= to {
            continue;
        }
        let by = from - to;
        for line in &mut lines[start..i] {
            if let Some(first) = line.tokens.first_mut() {
                if first.kind == TokenKind::Syntax && first.text.chars().all(|c| c == ' ') {
                    let keep = first.text.len().saturating_sub(by);
                    first.text = " ".repeat(keep);
                }
            }
            line.tokens
                .retain(|t| !(t.kind == TokenKind::Syntax && t.text.is_empty()));
        }
    }
}

#[cfg(test)]
mod align {
    use super::*;

    fn line(indent: usize, kind: TokenKind, text: &str) -> CLine {
        let mut l = CLine::default();
        if indent > 0 {
            l.tokens
                .push(CToken::plain(TokenKind::Syntax, " ".repeat(indent), None));
        }
        l.tokens.push(CToken::plain(kind, text.into(), None));
        l
    }

    fn indents(lines: &[CLine]) -> Vec<usize> {
        lines.iter().map(|l| spacing(l).unwrap_or(0)).collect()
    }

    #[test]
    fn a_comment_at_decomps_column_moves_to_the_code_it_stands_above() {
        let mut lines = vec![
            line(2, TokenKind::Type, "int8 iVar1;"),
            line(
                20,
                TokenKind::Comment,
                "/* prototype: the decompiler's guess",
            ),
            line(23, TokenKind::Comment, "and so on */"),
            line(2, TokenKind::Variable, "iVar1 = rdtsc();"),
        ];
        align_comments(&mut lines);
        assert_eq!(indents(&lines), [2, 2, 5, 2]);
    }

    #[test]
    fn control_a_comment_no_deeper_than_its_code_or_with_no_code_after_stays() {
        let mut lines = vec![
            line(4, TokenKind::Comment, "/* here */"),
            line(4, TokenKind::Variable, "x = 1;"),
            line(20, TokenKind::Comment, "/* last */"),
        ];
        align_comments(&mut lines);
        assert_eq!(indents(&lines), [4, 4, 20]);
        // A code line with a comment after it is not a comment's own line.
        let mut code = vec![
            line(2, TokenKind::Variable, "x = 1;"),
            line(2, TokenKind::Variable, "y = 2;"),
        ];
        code[0]
            .tokens
            .push(CToken::plain(TokenKind::Comment, "/* c */".into(), None));
        align_comments(&mut code);
        assert_eq!(indents(&code), [2, 2]);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Facts for two syscall numbers FreeBSD's table prototypes: 136 (mkdir) and 532 (wait6).
    fn facts() -> Facts {
        let mut facts = Facts::default();
        for (nr, name) in [(136, "sys_mkdir"), (532, "sys_wait6")] {
            facts.syscalls.insert(
                nr,
                ghidra_facts::SyscallFact {
                    name: name.into(),
                    address: 0x1000 + nr,
                    prototype: Some(format!("int {name}(void)")),
                    source: Some(format!("FreeBSD 11: sys/kern/syscalls.master:{nr}")),
                    reused: None,
                },
            );
        }
        facts
    }

    fn said(name: &str, measured: &serde_json::Value) -> Said {
        let facts = facts();
        let corroborated = corroborations(&facts, measured);
        call(name, &facts, &corroborated, &BTreeMap::new(), &|_| None).said
    }

    fn c_of(address: u64, constant: &str) -> Pseudo {
        let token = |kind, text: &str| CToken::plain(kind, text.into(), None);
        Pseudo {
            name: "f".into(),
            address,
            said: Said::Guess("test".into()),
            lines: vec![
                CLine {
                    tokens: vec![token(TokenKind::Function, "f")],
                    ..CLine::default()
                },
                CLine {
                    tokens: vec![
                        token(TokenKind::Keyword, "if"),
                        token(TokenKind::Variable, "local_2c"),
                        token(TokenKind::Operator, " < "),
                        token(TokenKind::Constant, constant),
                    ],
                    ..CLine::default()
                },
            ],
            warnings: Vec::new(),
            annotations: Vec::new(),
            values: Vec::new(),
            folds: Vec::new(),
        }
    }

    /// ps4-abi ABI-112: the C of a function holding a gate says so above it and on the line showing its
    /// constant; the controls, another function's C and a line with another constant, say nothing.
    #[test]
    fn a_gate_is_annotated_in_the_c() {
        let measured = json!({"functions": {"IuxnUuXk6Bg": {"sdk_gates": {"gates": [{
            "in": "0x2c7b0", "at": "0x2c7f3", "condition": "jb",
            "constant": "0x05000000", "threshold": "0x05000000"}]}}}});
        let mut p = c_of(0x2c7b0, "0x5000000");
        annotate_gates(&mut p, &measured);
        assert_eq!(3, p.lines.len());
        assert!(
            p.lines[0].text().contains("sdk < 0x05000000 (SDK 5.00"),
            "{}",
            p.lines[0].text()
        );
        assert!(
            p.lines[2].text().contains("SDK gate"),
            "{}",
            p.lines[2].text()
        );
        let mut other = c_of(0x14aa0, "0x5000000");
        annotate_gates(&mut other, &measured);
        assert_eq!(2, other.lines.len());
        let mut no_constant = c_of(0x2c7b0, "0x10");
        annotate_gates(&mut no_constant, &measured);
        assert!(!no_constant.lines[2].text().contains("SDK gate"));
    }

    /// ps4-abi ABI-165: the command of an ioctl call, printed as a constant in its second argument, is
    /// decoded as a comment on its line. The controls: the same constant passed to another function,
    /// and a first argument, are not.
    #[test]
    fn an_ioctl_command_is_decoded_on_its_line() {
        let token = |kind, text: &str| CToken::plain(kind, text.into(), None);
        let call = |f: &str, first: &str, second: &str| CLine {
            tokens: vec![
                token(TokenKind::Function, f),
                token(TokenKind::Syntax, "("),
                token(TokenKind::Constant, first),
                token(TokenKind::Syntax, ","),
                token(TokenKind::Constant, second),
                token(TokenKind::Syntax, ")"),
            ],
            ..CLine::default()
        };
        let mut p = c_of(0x10, "0");
        p.lines = vec![
            call("ioctl", "3", "0x40445302"),
            call("sceTinyOther", "3", "0x40445302"),
            call("ioctl", "0x40445302", "7"),
        ];
        annotate_ioctls(&mut p);
        assert!(
            p.lines[0].text().contains("_IOR('S', 2, 68)")
                && p.lines[0].text().contains("sys/sys/ioccom.h"),
            "{}",
            p.lines[0].text()
        );
        assert!(!p.lines[1].text().contains("_IO"), "{}", p.lines[1].text());
        assert!(!p.lines[2].text().contains("_IO"), "{}", p.lines[2].text());
    }

    /// ps4-abi ABI-98, decision-28: FreeBSD's prototype is marked ours only for a number an export of the
    /// image named for the syscall issues, and no other. The controls: the same number with no such
    /// export, and with an export that issues a second number too, are marked uncorroborated.
    #[test]
    fn an_uncorroborated_syscall_prototype_is_not_marked_ours() {
        let mkdir = atlas_shared::nid("mkdir");
        let only = json!({"functions": {mkdir.clone(): {"syscalls": [{"nr": 136}]}}});
        let s = said("sys_mkdir", &only);
        assert_eq!('●', s.mark(), "{}", s.words());
        assert!(
            s.words().contains("corroborated by the export mkdir"),
            "{}",
            s.words()
        );
        let s = said("sys_wait6", &only);
        assert_eq!('◌', s.mark(), "no wait6 export: {}", s.words());
        assert!(
            s.words().contains("Sony may have reused it"),
            "{}",
            s.words()
        );

        let none = json!({"functions": {}});
        assert_eq!('◌', said("sys_mkdir", &none).mark(), "control: no export");
        let two = json!({"functions": {mkdir: {"syscalls": [{"nr": 136}],
                                                "stub_calls": {"calls": [{"nr": 137}]}}}});
        assert_eq!(
            '◌',
            said("sys_mkdir", &two).mark(),
            "control: issues another"
        );
    }
}

#[cfg(test)]
mod given_tests {
    use super::*;

    fn local(offset: i64, name: &str, ty: &str) -> Local {
        Local {
            function: 0x10,
            storage: Storage::Stack { offset },
            name: name.into(),
            ty: Some(ty.into()),
            range: None,
        }
    }

    /// What an image's annotations give decomp: each local's type in decomp's words, an array kept.
    /// The controls: a forced local that overlaps one before it is not sent, and said so; a file
    /// refused gives nothing and says why; an image with no file gives nothing and says nothing.
    #[test]
    fn a_persons_locals_are_given_to_decomp_and_an_overlapping_one_is_not() {
        let a = Annotations {
            locals: vec![
                local(-0x40, "buf", "uint8_t [16]"),
                local(-0x38, "inside", "uint64_t"),
                local(-0x20, "len", "size_t"),
            ],
            ..Annotations::default()
        };
        let g = given(
            Some(Ok(a)),
            Some("annotations/ps4/1.00/libSceTiny.yaml"),
            &Facts::default(),
        );
        let sent: Vec<(&str, Option<&str>, Option<u64>)> = g.decomp.renames[&0x10]
            .iter()
            .map(|r| (r.name.as_str(), r.ty.as_deref(), r.array))
            .collect();
        assert_eq!(
            vec![
                ("buf", Some("uint8_t"), Some(16)),
                ("len", Some("size_t"), None)
            ],
            sent
        );
        assert!(
            g.notes
                .iter()
                .any(|n| n.contains("inside: it overlaps buf")),
            "{:?}",
            g.notes
        );
        assert!(g.notes[0].starts_with("✎ annotations/ps4/1.00/libSceTiny.yaml: 3 local(s)"));

        let refused = given(
            Some(Err("its sha256 is not the image's".into())),
            None,
            &Facts::default(),
        );
        assert!(refused.decomp.renames.is_empty());
        assert_eq!(
            vec!["✎ annotations/ refused: its sha256 is not the image's".to_string()],
            refused.notes
        );
        assert_eq!(Given::default(), given(None, None, &Facts::default()));
    }
}

#[cfg(test)]
mod one_place_tests {
    use super::*;

    fn import(nid: &str) -> Jump {
        Jump::Import {
            nid: nid.into(),
            library: Some("libkernel".into()),
        }
    }

    /// An import named at its PLT entry and its slot leads to the import; the controls: two
    /// different imports, and an address that leads nowhere, lead to no place.
    #[test]
    fn a_name_at_a_plt_entry_and_a_slot_is_one_import() {
        let same = |a: u64| match a {
            0x10 | 0x20 => Some(import("WB66evu8bsU")),
            0x30 => Some(import("MhC53TKmjVA")),
            _ => None,
        };
        assert_eq!(
            Some((0x10, import("WB66evu8bsU"))),
            one_place(&[0x10, 0x20], &same)
        );
        assert_eq!(None, one_place(&[0x10, 0x30], &same));
        assert_eq!(None, one_place(&[0x10, 0x40], &same));
    }
}
