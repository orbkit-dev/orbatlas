// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A manual page for every function the headers declare (ps4-abi decision-33, ABI-133): `man/<tree>/man3/<name>.3`,
//! in mdoc, from the same inputs as the headers. docs/guide/manual-pages.md is the reader's page.
//!
//! ⚠ Prose comes only from names/: a person's `doc`, parameter docs, `returns_doc` and `errors`, and
//! the sections of the FreeBSD page matched to the function a person chose to `carry`, each marked
//! as FreeBSD's with its origin, its notice in the source and in [`LICENCE_FILE`] (ps4-abi decision-40).
//! Otherwise FreeBSD's page is referenced with `.Xr`, never copied: it describes FreeBSD's function.
//! What is measured is said in fixed sentences, and nothing else is said about it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use atlas_external::program::Program;

use atlas_format::measured::{self as model, ErrnoWrapper, Forwarder, Image, OtherImage, Versions};
use serde_json::{Map, Value};

use crate::generate::{Declaration, Refused};
use atlas_choices::names;
use atlas_external::freebsd_carry::{Carried, Match};
use atlas_external::known::List;

/// Where `ps4-abi manuals` writes, relative to the repository root.
pub const DIR: &str = "man";
/// The section of every page: Sony's functions are library functions, as FreeBSD's section 3 is.
use atlas_choices::see_also::SECTION;
/// `.Dd` of every page: the date the page's format was set, so a regeneration changes no byte.
pub const DATE: &str = "September 28, 2026";
/// `.Os` of a PS4 page, and of a page rendered for its paragraphs alone; a page's own is its
/// platform's ([`crate::platform::Target::os`]).
pub const OS: &str = "PS4";

/// DESCRIPTION of a function nobody described.
pub const NOT_DESCRIBED: &str = "Not described.";
/// DESCRIPTION of a declaration with unspecified arguments.
pub const UNSPECIFIED: &str = "The arguments are not known.";
/// RETURN VALUES where nothing about the return is measured or described.
pub const RETURN_NOT_KNOWN: &str = "The return value is not known.";
/// RETURN VALUES of a function a person or a model read to return nothing (atl-107.55).
pub const RETURNS_NOTHING: &str = "The function returns no value.";
/// ERRORS where nobody listed one.
pub const NO_ERRORS: &str = "The errors are not known.";
/// ERRORS of an errno-wrapper that lists any (decision-17): what it returns, in the header that
/// names the values (owner, 2026-10-10: facts, not history).
pub const KERNEL_ERRORS: &str = "On failure it returns one of these ({file}):";

/// The file a page of `target`'s tree is written to under [`DIR`]: `<tree>/man3/<name>.3`
/// (decision-20: `man/orbis/`, `man/prospero/`).
pub fn file(target: crate::platform::Target, name: &str) -> String {
    format!("{}/man{SECTION}/{name}.{SECTION}", target.tree)
}

/// The shared notice file under [`DIR`], for every platform.
pub fn licence_file(_target: crate::platform::Target) -> String {
    LICENCE_FILE.into()
}

// --- mdoc -----------------------------------------------------------------------------------------

/// `s` as one quoted macro argument: never read as a macro, a backslash and a quote escaped, in
/// ASCII ([`crate::ascii::mdoc`]), on the macro's one line: past a line break a `.` begins a request,
/// so a control character is a space (atl-107.75).
fn arg(s: &str) -> String {
    let s = s.replace(char::is_control, " ");
    let s = s.replace('\\', "\\e").replace('"', "\\(dq");
    format!("\"{}\"", crate::ascii::mdoc(&s))
}

/// A page's name as `.Xr` takes it: bare where mdoc reads it as the one word it is (a name of
/// letters, digits and `_ . - +`, starting lowercase, a digit or `_`, so never a macro's name nor
/// a delimiter), as [`arg`] quotes it otherwise. A quoted name is not the page's name to every
/// reader of the mdoc: mandoc's Markdown of `.Lk` keeps the quotes (`man:"unlink".2`).
fn page_name(s: &str) -> String {
    let bare = s
        .bytes()
        .next()
        .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-' | b'+'))
        && !s.ends_with('.');
    if bare {
        s.to_string()
    } else {
        arg(s)
    }
}

/// Where mandoc reads a new sentence in the middle of a text line (mdoc.c, `MANDOCERR_EOS`): a `.`
/// after two alphanumerics (not `nc` or `vs`), one or two spaces, then a capital. The byte offsets at
/// which each following sentence begins.
fn sentence_starts(s: &[u8]) -> Vec<usize> {
    let mut out = Vec::new();
    for (i, &c) in s.iter().enumerate() {
        if c != b'.' || i < 2 || s.len() - i < 3 || s[i + 1] != b' ' {
            continue;
        }
        let (a, b) = (s[i - 2], s[i - 1]);
        if !a.is_ascii_alphanumeric() || !b.is_ascii_alphanumeric() || (a, b) == (b'n', b'c') {
            continue;
        }
        if (a, b) == (b'v', b's') {
            continue;
        }
        let mut j = i + 2;
        if s.get(j) == Some(&b' ') {
            j += 1;
        }
        if s.get(j) == Some(&b' ') {
            j += 1;
        }
        if s.get(j).is_some_and(u8::is_ascii_uppercase) {
            out.push(j);
        }
    }
    out
}

/// The longest text line mandoc's style takes, in bytes.
const WIDTH: usize = 80;

/// One text line of mdoc source as mandoc's style wants it: a leading `.` or `'` behind `\&` so the
/// line is not a request, and a BSD's name split by `\&` so mandoc does not ask for its macro (`.Fx`).
fn escaped(line: &str) -> String {
    let mut line = line.to_string();
    for bsd in ["FreeBSD", "OpenBSD", "NetBSD"] {
        let split = bsd.replace("BSD", "\\&BSD");
        line = line.replace(bsd, &split);
    }
    line = line.replace("DragonFly", "Dragon\\&Fly");
    if line.starts_with(['.', '\'']) {
        format!("\\&{line}")
    } else {
        line
    }
}

/// `text` as mdoc text lines: a backslash as `\e` and every character beyond ASCII as its escape
/// ([`crate::ascii::mdoc`]), then each sentence mandoc sees in that source on a line of its own and
/// each line at most [`WIDTH`] bytes, as mandoc's style asks, broken between words ([`escaped`]).
pub fn text_lines(text: &str) -> Vec<String> {
    let text = crate::ascii::mdoc(&text.replace('\\', "\\e"));
    let mut starts = sentence_starts(text.as_bytes());
    starts.push(text.len());
    let mut out = Vec::new();
    let mut from = 0;
    for to in starts {
        let sentence = &text[from..to];
        from = to;
        let mut line = String::new();
        for word in sentence.split_whitespace() {
            // A function named in prose, `name()`, is the macro mandoc's style asks for, its
            // closing punctuation the macro's delimiter (`.Fn name .`).
            if let Some(fn_line) = function_word(word) {
                if !line.is_empty() {
                    out.push(escaped(&std::mem::take(&mut line)));
                }
                out.push(fn_line);
                continue;
            }
            if !line.is_empty() && escaped(&format!("{line} {word}")).len() > WIDTH {
                out.push(escaped(&std::mem::take(&mut line)));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        if !line.is_empty() {
            out.push(escaped(&line));
        }
    }
    out
}

/// `word` as an `.Fn` line when it names a function the way prose does, a C identifier followed
/// by `()` and then only closing punctuation (`foo().` gives `.Fn foo .`); `None` for any other
/// word, a call with arguments (`foo(x)`) included.
fn function_word(word: &str) -> Option<String> {
    let (name, rest) = word.split_once("()")?;
    let ident = name
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    let closing = rest.chars().all(|c| ".,;:?!)]".contains(c));
    if !ident || !closing {
        return None;
    }
    let mut line = format!(".Fn {name}");
    for c in rest.chars() {
        line.push(' ');
        line.push(c);
    }
    Some(line)
}

/// A declaration as SYNOPSIS gives it: the return type, and each parameter as the header spells it,
/// or `None` for unspecified arguments.
fn synopsis(declared: &Declaration) -> (String, Option<Vec<String>>) {
    let returns = declared.returns();
    if declared.is_unspecified() {
        return (returns, None);
    }
    let mut params = Vec::new();
    let mut current = String::new();
    for p in declared.arguments() {
        if p.status.is_none() && p.text == ", " {
            params.push(std::mem::take(&mut current).trim().to_string());
            continue;
        }
        current.push_str(&p.text);
    }
    params.push(current.trim().to_string());
    (returns, Some(params))
}

// --- one page -------------------------------------------------------------------------------------

/// One library as its pages are written from it.
pub struct Library<'a> {
    pub library: &'a str,
    /// The measurement as laid over, as the header is generated from it.
    pub measured: &'a Value,
    /// The names file resolved to the declared version.
    pub names_doc: &'a Map<String, Value>,
    /// Every export's known name by NID.
    pub names: &'a BTreeMap<String, String>,
    /// The same, with the ps4libdoc dumps that list each.
    pub known: &'a BTreeMap<String, atlas_external::known::Known>,
    /// How the header names its inputs.
    pub names_path: &'a str,
    pub measured_path: &'a str,
    pub docs: Option<&'a atlas_external::freebsd_doc::Docs>,
}

impl Library<'_> {
    /// The platform its pages are of: the platform its image names (decision-20).
    pub fn target(&self) -> crate::platform::Target {
        crate::platform::Target::of(self.measured)
    }

    fn entry(&self, nid: &str) -> Option<&Value> {
        self.names_doc
            .get("functions")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .find(|e| {
                e["function"]
                    .as_str()
                    .is_some_and(|n| atlas_shared::nid(n) == nid)
            })
    }
}

/// The FreeBSD page `nid` is matched to (ps4-abi decision-40): a person's `freebsd_page`, else the one the
/// header's doc block matches (ps4-abi decision-24); none where `freebsd_page` is `none`.
fn freebsd_page(lib: &Library, nid: &str, entry: Option<&Value>) -> Option<Match> {
    atlas_external::freebsd_carry::matched(
        lib.docs?,
        nid,
        lib.measured["functions"].get(nid),
        entry,
        &|n| lib.names.get(n).cloned(),
    )
}

/// What `nid`'s page carries from FreeBSD's (ps4-abi decision-40): the page matched, its text, and the
/// sections carried, in [`atlas_external::freebsd_carry::SECTIONS`]' order; `None` where it carries none.
/// ⚠ A carry from no match, or from a page not transposed, is an error; so is an errno-wrapper's
/// ERRORS where FreeBSD's error numbers are not read (decision-17).
pub fn carried(lib: &Library, nid: &str) -> Result<Option<CarriedFrom>, String> {
    let entry = lib.entry(nid);
    let wanted = atlas_external::freebsd_carry::carry(entry);
    if wanted.is_empty() {
        return Ok(None);
    }
    let docs = lib
        .docs
        .ok_or_else(|| format!("{nid}: carries FreeBSD's sections, and no pinned tree is read"))?;
    let m = freebsd_page(lib, nid, entry).ok_or_else(|| {
        format!("{nid}: carry-unmatched: no FreeBSD page is matched to the function")
    })?;
    let text = docs.carried_text(&m)?;
    let mut sections = Vec::new();
    let mut errors = Vec::new();
    for s in atlas_external::freebsd_carry::SECTIONS {
        let Some(c) = wanted.iter().find(|c| c.section == *s) else {
            continue;
        };
        // decision-17: an errno-wrapper's ERRORS, entry by entry.
        if !c.errors.is_empty() {
            let items = atlas_external::freebsd_carry::error_items(
                text.sections.get(*s).map(Vec::as_slice).unwrap_or_default(),
            );
            for key in &c.errors {
                if !items.iter().any(|i| i.key == *key) {
                    return Err(format!(
                        "{nid}: ERRORS entry {key} of {} is neither transposed nor on the page: \
                         run atlas-cli external-freebsd-man, and atlas-cli check",
                        m.reference()
                    ));
                }
            }
            errors = c.errors.iter().map(|k| k.to_string()).collect();
            sections.push((s.to_string(), Vec::new()));
            continue;
        }
        for id in &c.paragraphs {
            if text.paragraph(s, id).is_none() {
                return Err(format!(
                    "{nid}: {s} paragraph {id} of {} is neither transposed nor on the page: run \
                     atlas-cli external-freebsd-man, and atlas-cli check",
                    m.reference()
                ));
            }
        }
        sections.push((
            s.to_string(),
            c.paragraphs.iter().map(|p| p.to_string()).collect(),
        ));
    }
    // decision-20: a platform with no kernel error map writes FreeBSD's errors as FreeBSD's.
    let kernel = match lib.measured["functions"].get(nid) {
        Some(r)
            if atlas_external::errno::is_wrapper(r)
                && lib.target().kernel_errors
                && sections.iter().any(|(s, _)| s == "ERRORS") =>
        {
            Some(errnos_of(lib, nid)?)
        }
        _ => None,
    };
    Ok(Some(CarriedFrom {
        page: m,
        text,
        sections,
        errors,
        kernel,
        licence: licence_file(lib.target()),
    }))
}

/// FreeBSD's error numbers as `lib`'s docs read them (decision-17), or why `nid`'s page cannot be
/// written without them.
fn errnos_of(
    lib: &Library,
    nid: &str,
) -> Result<std::sync::Arc<atlas_external::errno::Errnos>, String> {
    lib.docs.and_then(|d| d.errnos.clone()).ok_or_else(|| {
        format!(
            "{nid}: an errno-wrapper's errors are FreeBSD's error numbers, and no pinned tree's \
             {} is read (decision-17)",
            atlas_external::errno::FILE
        )
    })
}

/// What one page carries from FreeBSD's ([`carried`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CarriedFrom {
    pub page: Match,
    pub text: Carried,
    /// Each section carried, with the ids of the paragraphs chosen of it (none for ERRORS carried
    /// entry by entry).
    pub sections: Vec<(String, Vec<String>)>,
    /// ERRORS carried entry by entry, the keys of the entries chosen (decision-17); empty where
    /// it is carried by paragraphs, or not at all.
    pub errors: Vec<String>,
    /// FreeBSD's error numbers, where the function is a measured errno-wrapper carrying ERRORS:
    /// each error is then written as the value it returns (decision-17).
    pub kernel: Option<std::sync::Arc<atlas_external::errno::Errnos>>,
    /// Where its notice is under man/: its platform's [`licence_file`] (decision-20).
    pub licence: String,
}

impl CarriedFrom {
    /// Whether section `name` is carried.
    pub fn carries(&self, name: &str) -> bool {
        self.sections.iter().any(|(s, _)| s == name)
    }

    /// Whether ERRORS is carried entry by entry (decision-17).
    fn by_entry(&self, name: &str) -> bool {
        name == "ERRORS" && !self.errors.is_empty()
    }

    /// The paragraphs chosen of section `name`, in the page's order.
    pub fn chosen(&self, name: &str) -> Vec<&atlas_external::freebsd_carry::Paragraph> {
        let Some((_, ids)) = self.sections.iter().find(|(s, _)| s == name) else {
            return Vec::new();
        };
        self.text
            .sections
            .get(name)
            .into_iter()
            .flatten()
            .filter(|p| ids.contains(&p.id))
            .collect()
    }

    /// The entries of ERRORS chosen, in the page's order (decision-17).
    pub fn entries(&self) -> Vec<atlas_external::freebsd_carry::ErrorItem> {
        atlas_external::freebsd_carry::error_items(
            self.text
                .sections
                .get("ERRORS")
                .map(Vec::as_slice)
                .unwrap_or_default(),
        )
        .into_iter()
        .filter(|i| self.errors.contains(&i.key))
        .collect()
    }

    /// How many of section `name`'s paragraphs, or ERRORS' entries, are carried.
    fn count(&self, name: &str) -> usize {
        if self.by_entry(name) {
            self.entries().len()
        } else {
            self.chosen(name).len()
        }
    }

    /// The chosen paragraphs' lines of section `name`, a `.Pp` between each two; ERRORS carried
    /// entry by entry as one list of them. An errno-wrapper's errors each as the value it returns
    /// (decision-17).
    pub fn lines(&self, name: &str) -> Vec<String> {
        let ids = self.sections.iter().find(|(s, _)| s == name);
        let ids: Vec<&str> = ids
            .into_iter()
            .flat_map(|(_, ids)| ids)
            .map(String::as_str)
            .collect();
        let errors: Vec<&str> = self.errors.iter().map(String::as_str).collect();
        let out = self.text.lines(name, &ids, &errors);
        match (&self.kernel, name) {
            (Some(e), "ERRORS") => atlas_external::freebsd_carry::for_kernel(&out, e),
            _ => out,
        }
    }

    /// Section `name` as Sony's page carries it: FreeBSD's lines with the page's function name
    /// replaced by `sony`, then the origin below them, naming as many paragraphs as are carried
    /// (`after`: Sony's own text precedes them, and is not among them). ERRORS carried entry by
    /// entry says first that they are FreeBSD's list (decision-17). `None` where it is not carried.
    fn block(&self, name: &str, sony: &str, after: bool) -> Option<Vec<String>> {
        if !self.carries(name) {
            return None;
        }
        let lines = self.lines(name);
        let mut out = Vec::new();
        // An errno-wrapper's entries follow the sentence that says what they are.
        if after && !self.wrapper_errors(name) {
            out.push(".Pp".to_string());
        }
        out.extend(atlas_external::freebsd_carry::for_sony(
            &lines,
            &self.page.name,
            sony,
        ));
        out.push(".Pp".into());
        out.extend(self.origin(name));
        Some(out)
    }

    /// The origin below section `name`'s carried paragraphs, as the page's lines: whose they are,
    /// counting them ([`Match::origin`]). An errno-wrapper's ERRORS says it shorter (owner,
    /// 2026-10-10): whose the entries are, the page and its commit, where its notice is (what
    /// FreeBSD's licence needs, decision-40), and that which of them the console returns is not
    /// measured.
    pub fn origin(&self, name: &str) -> Vec<String> {
        let noun = if self.by_entry(name) {
            ("entry", "entries")
        } else {
            ("paragraph", "paragraphs")
        };
        if self.wrapper_errors(name) {
            return text_lines(
                &self
                    .page
                    .errors_origin(&self.licence, self.count(name), noun),
            );
        }
        text_lines(&self.page.origin_of(&self.licence, self.count(name), noun))
    }

    /// Whether section `name` is an errno-wrapper's ERRORS (decision-17), carried entry by entry
    /// or by paragraph: the values it returns, under the sentence that names their header.
    fn wrapper_errors(&self, name: &str) -> bool {
        name == "ERRORS" && self.kernel.is_some()
    }
}

/// The shared file of notices for every FreeBSD page whose sections the manuals carry.
pub const LICENCE_FILE: &str = "LICENSE-FreeBSD";

/// Every page `nid`'s page names in SEE ALSO, as (section, name), in mandoc's order: the FreeBSD
/// match, then the person's `see_also`, without the page itself.
pub fn see_also(lib: &Library, nid: &str) -> Vec<(String, String)> {
    with_function(lib, nid, |f| f.see_also(lib.docs))
        .into_iter()
        .collect()
}

/// `read` over the function `nid` of `lib`, as its FreeBSD pages follow from it.
fn with_function<R>(
    lib: &Library,
    nid: &str,
    read: impl FnOnce(&atlas_choices::published::pages::Function) -> R,
) -> R {
    let entry = lib.entry(nid);
    read(&atlas_choices::published::pages::Function {
        nid,
        name: entry
            .and_then(|e| e["function"].as_str())
            .or_else(|| lib.names.get(nid).map(String::as_str))
            .unwrap_or(""),
        record: lib.measured["functions"].get(nid),
        entry,
        known: &|n| lib.names.get(n).cloned(),
    })
}

/// The header that declares function `name`, NID `nid`, of `library`, measured in `measured`, as
/// `#include` names it: `orbis/<lib>.h`, `orbis/<lib>.unprefixed.h` for a name without the sce
/// prefix (ps4-abi decision-19), or the system image's own header for a function only it exports (ps4-abi ABI-154).
pub fn header_of(measured: &Value, library: &str, nid: &str, name: &str) -> String {
    let target = crate::platform::Target::of(measured);
    if names::is_sony_api(name) {
        crate::generate::HeaderOf::of(measured, nid).header(target, library)
    } else {
        target.header(&format!("{library}.{}.h", crate::generate::UNPREFIXED))
    }
}

/// What the page's RETURN VALUES says from the measurement of `record` alone, before a person's
/// `returns_doc`: the errno conversion and the measured width, each a line nobody edits.
/// Where the return type stands on a reading over a written rax ([`names::return_by_reading`],
/// `sizes` the library's), a `void` returns nothing, and of a type wider than the write no width is
/// said: the measured one is not the return's, and the read one is no measurement.
pub fn return_facts(
    entry: Option<&Value>,
    record: Option<&Value>,
    sizes: &(impl atlas_shared::types::TypeSizes + ?Sized),
) -> Vec<String> {
    let mut facts: Vec<String> = Vec::new();
    if record.is_some_and(atlas_external::freebsd_man::converts_errno) {
        facts.push(atlas_external::freebsd_doc::ERRNO.to_string());
    }
    let read = entry
        .zip(record)
        .and_then(|(e, r)| names::return_by_reading(e, r, sizes));
    match read.map(|r| r.claim) {
        Some(names::ReadReturn::Void) => facts.push(RETURNS_NOTHING.to_string()),
        Some(names::ReadReturn::Wider { .. }) => {}
        None => facts.extend(
            record
                .and_then(atlas_choices::measured::measured_return)
                .map(|(w, _)| crate::generate::return_fact(&w)),
        ),
    }
    facts
}

/// The page for the function `nid` of `lib`, as `ps4-abi manuals` writes it, or why the header
/// declares no such function. `header` is the header that declares it, `orbis/<lib>.h`.
pub fn page(lib: &Library, nid: &str) -> Result<String, String> {
    let entry = lib.entry(nid);
    let record = lib.measured["functions"].get(nid);
    let name = entry
        .and_then(|e| e["function"].as_str())
        .or_else(|| lib.names.get(nid).map(String::as_str))
        .ok_or_else(|| format!("{nid}: not declared: no names entry, and no known name"))?
        .to_string();
    let declared = crate::generate::function_declaration(
        lib.measured,
        lib.names_doc,
        nid,
        lib.names.get(nid).map(String::as_str),
    )?;
    let target = lib.target();
    let header = header_of(lib.measured, lib.library, nid, &name);
    let system = crate::roots::system_image(lib.measured, nid);
    let mut out: Vec<String> = vec![
        format!(
            ".\\\" {DIR}/{} - GENERATED by atlas-cli manuals from {} and {}. Do not edit;",
            file(target, &name),
            lib.measured_path,
            lib.names_path
        ),
        ".\\\" regenerate with atlas-cli manuals (decision-33).".into(),
    ];
    // ps4-abi decision-40: the sections carried from FreeBSD's page, and that page's notice in the source.
    let carried = carried(lib, nid)?;
    if let Some(c) = &carried {
        out.push(format!(
            ".\\\" The sections marked FreeBSD's are from {} of {} ({}), under its notice:",
            c.page.page, c.page.label, c.page.commit
        ));
        out.extend(c.text.notice.iter().cloned());
    }
    out.extend([
        format!(".Dd {DATE}"),
        format!(".Dt {} {SECTION}", name.to_uppercase()),
        format!(".Os {}", target.os),
    ]);
    let carry = |section: &str, after: bool| {
        carried
            .as_ref()
            .and_then(|c| c.block(section, &name, after))
    };

    // NAME: the declaration's name, and a person's doc as the one line.
    let doc = entry.and_then(|e| e["doc"].as_str());
    let nd = doc.map_or("not described", atlas_choices::published::one_line);
    out.push(".Sh NAME".into());
    out.push(format!(".Nm {name}"));
    out.push(format!(".Nd {}", arg(nd)));

    // LIBRARY: the library, its module, the NID.
    let image = model::read::<Image>(&lib.measured["image"]).unwrap_or_default();
    // ps4-abi ABI-154: a function only a system image exports is that image's.
    let module = match system {
        Some(other) => {
            model::read::<OtherImage>(&lib.measured["other_images"][other])
                .unwrap_or_default()
                .image
        }
        None => image.clone(),
    };
    library_section(&mut out, lib, nid, system, &module);

    // decision-17: an errno-wrapper's errors, listed or carried, are the values it returns.
    // decision-25: an error named by Sony's image may stand without a text of its own.
    let errors: Vec<(&str, Option<&str>, Option<&str>)> = entry
        .and_then(|e| e["errors"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let (name, text) = (e["name"].as_str(), e["text"].as_str());
            Some((e["code"].as_str()?, name, text)).filter(|_| name.is_some() || text.is_some())
        })
        .collect();
    // decision-20: a platform with no kernel error map says so where PS4's page names the values.
    let wrapper_errors = record.is_some_and(atlas_external::errno::is_wrapper)
        && (!errors.is_empty() || carried.as_ref().is_some_and(|c| c.carries("ERRORS")));
    let kernel = match wrapper_errors && target.kernel_errors {
        true => Some(errnos_of(lib, nid)?),
        false => None,
    };

    // SYNOPSIS: the header's declaration, and the errors' header where they are named by it.
    let (returns, params) = synopsis(&declared);
    out.push(".Sh SYNOPSIS".into());
    out.push(format!(".In {header}"));
    if kernel.is_some() {
        out.push(format!(".In {}", target.header(crate::kernel_error::FILE)));
    }
    if atlas_choices::described::has_signature(&returns) {
        // A returned function pointer stands around the name and its list, `void (*f(int a))(int)`,
        // where `.Fn` has no place for it and mandoc refuses a bracket in its name.
        let whole = declared.text();
        out.push(format!(".Vt {} ;", arg(whole.trim_end_matches(';'))));
    } else {
        out.push(format!(".Ft {}", arg(&returns)));
        let args: Vec<String> = params.iter().flatten().map(|p| arg(p)).collect();
        if args.is_empty() {
            out.push(format!(".Fn {name}"));
        } else {
            out.push(format!(".Fn {name} {}", args.join(" ")));
        }
    }

    // DESCRIPTION: a person's text, then FreeBSD's where it is carried (ps4-abi decision-40).
    out.push(".Sh DESCRIPTION".into());
    let carries = |s: &str| carried.as_ref().is_some_and(|c| c.carries(s));
    match doc {
        Some(d) => out.extend(text_lines(d)),
        None if carries("DESCRIPTION") => {}
        None => out.extend(text_lines(NOT_DESCRIBED)),
    }
    if params.is_none() {
        out.push(".Pp".into());
        out.extend(text_lines(UNSPECIFIED));
    }
    let param_docs: Vec<(&str, &str)> = entry
        .and_then(|e| e["params"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|p| Some((p["name"].as_str()?, p["doc"].as_str()?)))
        .collect();
    if !param_docs.is_empty() {
        out.push(".Bl -tag -width Ds".into());
        for (p, d) in param_docs {
            out.push(format!(".It Fa {}", arg(p)));
            out.extend(text_lines(d));
        }
        out.push(".El".into());
    }
    let after = |out: &[String], sh: &str| out.last().is_some_and(|l| l != sh);
    out.extend(carry("DESCRIPTION", after(&out, ".Sh DESCRIPTION")).unwrap_or_default());

    // RETURN VALUES: what is measured, then a person's text; never how it was learned. Then
    // FreeBSD's where it is carried (ps4-abi decision-40).
    out.push(".Sh RETURN VALUES".into());
    let mut facts = return_facts(
        entry,
        record,
        &names::structure_sizes(lib.names_doc, lib.measured),
    );
    facts.extend(
        entry
            .and_then(|e| e["returns_doc"].as_str())
            .map(String::from),
    );
    if facts.is_empty() && !carries("RETURN VALUES") {
        facts.push(RETURN_NOT_KNOWN.to_string());
    }
    for fact in &facts {
        out.extend(text_lines(fact));
    }
    out.extend(carry("RETURN VALUES", after(&out, ".Sh RETURN VALUES")).unwrap_or_default());

    // ERRORS: a person's list, then FreeBSD's where it is carried (ps4-abi decision-40); an
    // errno-wrapper's each as the value it returns (decision-17).
    out.push(".Sh ERRORS".into());
    if kernel.is_some() {
        out.extend(text_lines(
            &KERNEL_ERRORS.replace("{file}", &target.header(crate::kernel_error::FILE)),
        ));
    } else if wrapper_errors {
        out.extend(text_lines(crate::platform::NO_KERNEL_ERRORS));
    }
    if errors.is_empty() {
        if !carries("ERRORS") {
            out.extend(text_lines(NO_ERRORS));
        }
    } else {
        out.push(".Bl -tag -width Er".into());
        for (code, named, text) in errors {
            match (
                named.zip(names::error_value(code)),
                kernel.as_ref().and_then(|e| kernel_error(e, code)),
            ) {
                // decision-25: Sony's name of the code and its value, as the header defines it.
                (Some((name, value)), _) => out.push(format!(".It Er {name} Pq 0x{value:08x}")),
                (None, Some((name, value))) => {
                    out.push(atlas_external::freebsd_carry::kernel_item(&name, value))
                }
                (None, None) => out.push(format!(".It Bq Er {}", arg(code))),
            }
            if let Some(text) = text {
                out.extend(text_lines(text));
            }
        }
        out.push(".El".into());
    }
    out.extend(carry("ERRORS", after(&out, ".Sh ERRORS")).unwrap_or_default());

    // SEE ALSO: FreeBSD's page by reference, and a person's.
    see_also_section(&mut out, lib, nid, entry, carried.is_some());

    // HISTORY: the firmware the export is known in.
    history_section(&mut out, lib, nid, record, entry, &image);

    // EVIDENCE: how each fact above was learned, a sentence each, last (ATL-34): what the header's
    // comment carried before it kept only a link here. The sections above state the facts.
    out.push(".Sh EVIDENCE".into());
    out.extend(text_lines(&format!(
        "How each fact above was learned: the image, the firmware, the method and the task. The \
         same list is on the function's page of the site, {}, which {header} links.",
        crate::reader::evidence_url(target, lib.library, &name)
    )));
    out.push(".Bl -bullet".into());
    for sentence in evidence(lib, nid)? {
        out.push(".It".into());
        out.extend(text_lines(&sentence));
    }
    out.push(".El".into());
    Ok(out.join("\n") + "\n")
}

/// One way a page says how a fact was learned: in which section, what it is, and the words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Learned {
    pub section: String,
    pub what: &'static str,
    pub words: String,
}

/// Each way a section of `page` says how a fact was learned, which only EVIDENCE does (ps4-abi
/// ABI-141): the rule `check` holds a text of names/ to before it is on a page
/// ([`atlas_choices::published::learned`]), over the page, where words of two texts can meet too.
/// An error where LIBRARY names no NID, since the rule could not tell it elsewhere.
pub fn how_learned(page: &str) -> Result<Vec<Learned>, String> {
    use atlas_choices::published::learned;
    let sections = || {
        page.split("\n.Sh ")
            .skip(1)
            .map(|part| part.split_once('\n').unwrap_or((part, "")))
    };
    let library = sections()
        .find(|(name, _)| *name == "LIBRARY")
        .map_or("", |(_, body)| body);
    let nid = library
        .lines()
        .last()
        .and_then(|l| l.strip_prefix(".Sy \""))
        .and_then(|l| l.split('"').next())
        .filter(|nid| !nid.is_empty())
        .ok_or_else(|| format!("no NID in LIBRARY:\n{page}"))?;
    let of = learned::Page { nid, library };
    Ok(sections()
        .flat_map(|(section, body)| {
            learned::how_learned(section, body, "", &of)
                .into_iter()
                .map(|(what, words)| Learned {
                    section: section.to_string(),
                    what,
                    words,
                })
        })
        .collect())
}

/// The error `code` (a name, EINVAL, or a value, 0x80020016) of an errno-wrapper as its name and the
/// value it returns, where FreeBSD's errno.h defines it (decision-17).
fn kernel_error(errnos: &atlas_external::errno::Errnos, code: &str) -> Option<(String, u32)> {
    let e = match code.strip_prefix("0x") {
        Some(hex) => errnos.by_value(u32::from_str_radix(hex, 16).ok()?)?,
        None => errnos.get(code)?,
    };
    Some((e.name.clone(), e.value()))
}

/// `text` as a sentence: its first letter upper-cased, and a full stop.
fn sentence(text: &str) -> String {
    let mut chars = text.chars();
    let first = chars.next().map(|c| c.to_uppercase().to_string());
    format!("{}{}.", first.unwrap_or_default(), chars.as_str())
}

/// LIBRARY: the library, its `module`, the NID, and whose a function only a `system` image
/// exports is.
fn library_section(
    out: &mut Vec<String>,
    lib: &Library,
    nid: &str,
    system: Option<&str>,
    module: &Image,
) {
    out.push(".Sh LIBRARY".into());
    out.push("Library".into());
    out.push(format!(".Sy {} ,", arg(lib.library)));
    out.push("module".into());
    out.push(format!(
        ".Pa {} ,",
        arg(module.source_path.as_deref().unwrap_or("?"))
    ));
    out.push("NID".into());
    out.push(format!(".Sy {} .", arg(nid)));
    if let Some(other) = system {
        let text = crate::roots::system_only_text(other);
        out.push(".Pp".into());
        out.extend(text_lines(&sentence(&text)));
    }
}

/// SEE ALSO: FreeBSD's page by reference, and a person's; whether sections are `carried` from it.
fn see_also_section(
    out: &mut Vec<String>,
    lib: &Library,
    nid: &str,
    entry: Option<&Value>,
    carried: bool,
) {
    out.push(".Sh SEE ALSO".into());
    let refs = see_also(lib, nid);
    if refs.is_empty() {
        out.push("No page is referenced.".into());
    }
    for (i, (section, target)) in refs.iter().enumerate() {
        let comma = if i + 1 < refs.len() { " ," } else { "" };
        out.push(format!(".Xr {} {section}{comma}", page_name(target)));
    }
    if let Some(m) = freebsd_page(lib, nid, entry) {
        out.push(".Pp".into());
        out.push(format!(".Xr {} {}", page_name(&m.name), m.section));
        out.extend(text_lines(if carried {
            "is FreeBSD's page for the function. It describes FreeBSD's function, not Sony's; only \
             the sections marked as its are carried from it."
        } else {
            "is FreeBSD's page for the function. It describes FreeBSD's function, not Sony's, and \
             nothing of it is copied here."
        }));
    }
}

/// HISTORY: the firmware the export is known in, the library's other images, ps4libdoc's dumps,
/// and the firmware of the `image` measured.
///
/// ⚠ ps4libdoc's dumps are PS4's (decision-20): another platform's page names them only where its
/// `entry` is taken from PS4 (`from: "ps4"`), and says so; else it dates nothing by them.
fn history_section(
    out: &mut Vec<String>,
    lib: &Library,
    nid: &str,
    record: Option<&Value>,
    entry: Option<&Value>,
    image: &Image,
) {
    out.push(".Sh HISTORY".into());
    let versions = record.and_then(|r| model::read::<Versions>(&r["versions"]));
    if let Some(since) = versions.and_then(|v| v.since) {
        out.extend(text_lines(&format!(
            "The export is measured in firmware {since} and every newer root measured."
        )));
    }
    // ps4-abi ABI-149: the library's other images, each as the header says it.
    for line in record.map(crate::roots::image_lines).unwrap_or_default() {
        out.extend(text_lines(&sentence(&line)));
    }
    let history = match lib.known.get(nid) {
        Some(atlas_external::known::Known {
            firmware: Some(ranges),
            ..
        }) => {
            let first = ranges.split([',', '-']).next().unwrap_or(ranges);
            format!(
                "ps4libdoc's firmware dumps first list the export in {first} ({ranges}). The dumps \
                 have gaps, so that bounds from above when it appeared; it does not date it."
            )
        }
        Some(known) if known.list == List::Ps4libdoc => {
            "ps4libdoc names the export, and none of its firmware dumps lists it for this \
                    module."
                .to_string()
        }
        _ => "ps4libdoc's firmware dumps do not list the export.".to_string(),
    };
    let target = lib.target();
    let taken = entry.and_then(|e| e["from"].as_str());
    if target.is_reference() {
        out.extend(text_lines(&history));
    } else if let Some(from) = taken
        .and_then(crate::platform::Target::of_platform)
        .filter(|t| t.is_reference())
    {
        out.extend(text_lines(&format!(
            "The entry is taken from {}'s. On {}, {history}",
            from.os, from.os
        )));
    }
    out.extend(text_lines(&format!(
        "This page describes firmware {}, the image measured.",
        image.firmware.as_deref().unwrap_or("?")
    )));
}

/// The evidence behind `nid`'s page, a sentence each: its declaration's provenance (its first line,
/// the versions, every sentence: what the header's comment carried before ATL-34) and how the
/// measurement shows SCE's error conversion. The page's EVIDENCE and the site's function page list
/// it; the sections above EVIDENCE state only the facts (ps4-abi ABI-141).
pub fn evidence(lib: &Library, nid: &str) -> Result<Vec<String>, String> {
    let provenance = crate::generate::function_provenance_of(
        lib.measured,
        lib.names_doc,
        nid,
        lib.names,
        lib.names_path,
        lib.measured_path,
    )?;
    let record = lib.measured["functions"].get(nid);
    let mut out = vec![provenance.head.trim_start_matches("/*").trim().to_string()];
    out.extend(
        record
            .map(crate::roots::version_lines)
            .unwrap_or_default()
            .into_iter()
            .map(|l| {
                l.trim_start_matches("/*")
                    .trim_end_matches("*/")
                    .trim()
                    .to_string()
            }),
    );
    out.extend(provenance.sentences);
    if let Some(entry) = lib.entry(nid) {
        out.extend(crate::generate::constant_evidence(lib.names_doc, entry));
    }
    out.extend(record.and_then(errno_evidence));
    Ok(out)
}

/// How the measurement shows the conversion `freebsd_man::converts_errno` finds: the evidence for
/// the fact [`atlas_external::freebsd_doc::ERRNO`] states, which only the evidence lists.
fn errno_evidence(record: &Value) -> Option<String> {
    if !atlas_external::freebsd_man::converts_errno(record) {
        return None;
    }
    let how = if model::read::<ErrnoWrapper>(&record["errno_wrapper"]).is_some() {
        "its errno-wrapper template, ABI-43"
    } else if model::read::<Forwarder>(&record["forwarder"])
        .is_some_and(|f| f.shape.as_deref() == Some("errno-return"))
    {
        "its errno-return forwarder, ABI-71"
    } else {
        "the conversion read in its code, ABI-130"
    };
    Some(format!(
        "0x80020000 | errno on failure, SCE's conversion of a FreeBSD error number: {how}."
    ))
}

// --- every page -----------------------------------------------------------------------------------

/// A declared function: the library whose header declares it, and its NID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declared {
    pub library: String,
    pub nid: String,
}

/// One library's inputs, read once: its measurement as laid over (no names in it), its names, and
/// ps4libdoc's names of its exports. The measurement and ps4libdoc's names are shared, not copied,
/// by each read of the names over them (ATL-56.1).
pub struct Read {
    pub m: std::sync::Arc<crate::generate::Measured>,
    pub n: crate::generate::Named,
    pub known: Known,
}

/// ps4libdoc's names of one library's exports, by NID, shared.
pub type Known = crate::generate::Exports;

impl Read {
    /// `m` and `known`, read once, with `library`'s names read again from `names` (ATL-17: what a
    /// names edit changes, the measurement not read again). `known` is what ps4libdoc's dumps say
    /// of `m`'s exports, as [`measurement_of`] reads it: no dump is read again (ATL-56.1).
    pub fn renamed<'n>(
        m: std::sync::Arc<crate::generate::Measured>,
        known: Known,
        names: impl Into<crate::generate::NamesDir<'n>>,
    ) -> Result<Read, Refused> {
        let n = crate::generate::named_with(names, &m.library, &m.measured, &m.older, |_| {
            Ok(known.clone())
        })?;
        Ok(Read { m, n, known })
    }
}

/// `library`'s inputs over `roots`, as [`manual_set`] reads every library's.
pub fn read_library<'n>(
    names: impl Into<crate::generate::NamesDir<'n>>,
    roots: &[crate::roots::Root],
    external: &Path,
    library: &str,
) -> Result<Read, Refused> {
    let (m, known) = measurement_of(roots, external, library)?;
    Read::renamed(m, known, names)
}

/// What of `library`'s inputs no names file changes, as [`read_library`] reads it: its
/// measurement over `roots`, laid over, and ps4libdoc's names of its exports. Read once, it is
/// read again with each change of names by [`Read::renamed`] (ATL-17, ATL-56.1).
pub fn measurement_of(
    roots: &[crate::roots::Root],
    external: &Path,
    library: &str,
) -> Result<Measurement, Refused> {
    let mut measured =
        crate::generate::measured_roots(roots, Some(external), &[library.to_string()])?;
    let m = measured
        .pop()
        .ok_or_else(|| Refused(format!("{library}: not measured")))?;
    let known = atlas_external::known::known_names_of(&m.library, &m.measured, external)
        .map_err(Refused)?;
    Ok((std::sync::Arc::new(m), std::sync::Arc::new(known)))
}

/// One library's measurement and ps4libdoc's names of its exports ([`measurement_of`]), shared.
pub type Measurement = (std::sync::Arc<crate::generate::Measured>, Known);

fn read<'n>(
    names: impl Into<crate::generate::NamesDir<'n>>,
    roots: &[crate::roots::Root],
    external: &Path,
    libraries: &[String],
) -> Result<Vec<Read>, Refused> {
    let names = names.into();
    let mut out = Vec::new();
    for m in crate::generate::measured_roots(roots, Some(external), libraries)? {
        let known = atlas_external::known::known_names_of(&m.library, &m.measured, external)
            .map_err(Refused)?;
        out.push(Read::renamed(
            std::sync::Arc::new(m),
            std::sync::Arc::new(known),
            names,
        )?);
    }
    Ok(out)
}

/// Every function one library's headers declare, by name, as [`crate::generate::generate_library`]
/// writes them: its names entries with the sce prefix and those declared from measurement alone in
/// `<lib>.h`, and its entries without the prefix in `<lib>.unprefixed.h` (ps4-abi decision-19).
pub fn declared_in(r: &Read) -> Vec<(String, String)> {
    let alone = crate::generate::measured_alone(&r.m.measured, &r.n.names_doc, &r.n.known);
    let entries: Vec<(String, String)> =
        r.n.names_doc
            .get("functions")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|e| e["function"].as_str())
            .map(|n| (n.to_string(), atlas_shared::nid(n)))
            .collect();
    let header = r.n.has_names || !alone.is_empty();
    entries
        .into_iter()
        .filter(|(n, _)| header || !names::is_sony_api(n))
        .chain(alone)
        .collect()
}

/// The name `nid` is declared under by `r`'s headers, as [`declared_in`] lists it, or `None`
/// where they declare no such function, without the whole list made where one function's names
/// entry or measurement decides it ([`declared_entry`]; ATL-56.1: what one function's page asks
/// after every edit and every edit tried).
pub fn declared_as(r: &Read, nid: &str) -> Option<String> {
    declared_entry(r, nid).unwrap_or_else(|| {
        declared_in(r)
            .into_iter()
            .find(|(_, n)| n == nid)
            .map(|(name, _)| name)
    })
}

/// [`declared_as`] where `nid` alone decides it: a names entry of a library with a names file is
/// declared by its name (an entry is never declared from measurement alone, and with a names file
/// its header is written whatever its prefix); a function with no entry is declared exactly where
/// the measurement alone declares it ([`crate::generate::measured_alone_as`]). `None` where the
/// whole list decides: an entry of a library with no names file, whose header is written only
/// where something else is declared from measurement alone.
pub fn declared_entry(r: &Read, nid: &str) -> Option<Option<String>> {
    let entry =
        r.n.names_doc
            .get("functions")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|e| e["function"].as_str())
            .find(|n| atlas_shared::nid(n) == nid);
    match entry {
        Some(name) if r.n.has_names => Some(Some(name.to_string())),
        Some(_) => None,
        None => Some(crate::generate::measured_alone_as(
            &r.m.measured,
            &r.n.names_doc,
            &r.n.known,
            nid,
        )),
    }
}

/// Every library a page may be written for: each with a names file in `names`, and each the
/// newest root, `newest`, measured.
pub fn libraries<'n>(
    names: impl Into<crate::generate::NamesDir<'n>>,
    newest: &Path,
) -> Vec<String> {
    let mut all: BTreeSet<String> = crate::generate::libraries(names).into_iter().collect();
    all.extend(crate::generate::measured_libraries(newest));
    all.into_iter().collect()
}

/// Every function the headers of `libraries` declare, by name. ⚠ A name two libraries declare is
/// refused: a page is one per name.
pub fn declared<'n>(
    names: impl Into<crate::generate::NamesDir<'n>>,
    roots: &[crate::roots::Root],
    external: &Path,
    libraries: &[String],
) -> Result<BTreeMap<String, Declared>, Refused> {
    declared_of(&read(names, roots, external, libraries)?)
}

/// [`declared`] over libraries read: each library's [`declared_in`], a name declared twice refused.
pub fn declared_of<'r>(
    read: impl IntoIterator<Item = &'r Read>,
) -> Result<BTreeMap<String, Declared>, Refused> {
    declared_from(
        read.into_iter()
            .map(|r| (r.m.library.clone(), declared_in(r))),
    )
}

/// [`declared_of`] from each library's [`declared_in`], as kept (ATL-17).
pub fn declared_from(
    each: impl IntoIterator<Item = (String, Vec<(String, String)>)>,
) -> Result<BTreeMap<String, Declared>, Refused> {
    let mut out: BTreeMap<String, Declared> = BTreeMap::new();
    for (library, names) in each {
        for (name, nid) in names {
            let d = Declared {
                library: library.clone(),
                nid,
            };
            if let Some(other) = out.insert(name.clone(), d) {
                return Err(Refused(format!(
                    "{name} is declared by both {} and {library}: a manual page is one per name",
                    other.library
                )));
            }
        }
    }
    Ok(out)
}

use atlas_choices::see_also::see_also_faults;

/// Every function the headers declare, by name, over every library of `names_dir` and of the newest
/// root of the platform whose reference root is `measured_dir`, but `except`: what a `see_also` may
/// name in section 3 (ps4-abi decision-33). `check` reads it with no exception; abi-session leaves out the
/// library it holds, whose names it has as edited.
pub fn declared_beside<'n>(
    names_dir: impl Into<crate::generate::NamesDir<'n>>,
    measured_dir: &Path,
    external: &Path,
    except: Option<&str>,
) -> Result<BTreeSet<String>, String> {
    let names = names_dir.into();
    let roots = crate::roots::of_root(measured_dir)?;
    let newest = roots
        .last()
        .map_or_else(|| measured_dir.to_path_buf(), |r| r.dir.clone());
    let mut all: BTreeSet<String> = crate::generate::libraries(names).into_iter().collect();
    all.extend(crate::generate::measured_libraries(&newest));
    if let Some(except) = except {
        all.remove(except);
    }
    let all: Vec<String> = all.into_iter().collect();
    Ok(declared(names, &roots, external, &all)
        .map_err(|e| e.0)?
        .into_keys()
        .collect())
}

/// Every page for the libraries `wanted`, as its path under [`DIR`] → text. `all` is every library,
/// the declared functions a `see_also` may name. Refused where the headers would be, or where a
/// `see_also` names nothing declared or pinned. Nothing is written.
pub fn manuals<'n>(
    names_dir: impl Into<crate::generate::NamesDir<'n>>,
    roots: &[crate::roots::Root],
    external: &Path,
    docs: &atlas_external::freebsd_doc::Docs,
    headers: &dyn names::HeaderMembers,
    all: &[String],
    wanted: &[String],
) -> Result<BTreeMap<String, String>, Refused> {
    let set = manual_set(names_dir, roots, external, docs, headers, all, wanted)?;
    // decision-20: the tree of the platform the roots are of.
    let target = roots.last().map_or(crate::platform::ORBIS, |r| {
        crate::platform::Target::of_dir(&r.dir)
    });
    // ps4-abi decision-40: the notices of what every page carries, only where every page is written.
    let notices = all
        .iter()
        .all(|l| wanted.contains(l))
        .then(|| notices(docs, &set).map(|n| n.render()))
        .transpose()
        .map_err(Refused)?;
    let mut out: BTreeMap<String, String> = set
        .into_iter()
        .map(|m| (file(target, &m.name), m.text))
        .collect();
    if let Some(text) = notices {
        out.insert(licence_file(target), text);
    }
    Ok(out)
}

/// Every FreeBSD page the names of `libraries` in `names_dir` carry from (ps4-abi decision-40), by its
/// transposed file ([`Match::file`]), with the match and the paragraphs chosen of each section; and
/// every page a person matched: what `ps4-abi external-freebsd-man` transposes. Only a library
/// whose names match or carry something is read.
pub fn carried_pages<'n>(
    names_dir: impl Into<crate::generate::NamesDir<'n>>,
    roots: &[crate::roots::Root],
    external: &Path,
    docs: &atlas_external::freebsd_doc::Docs,
    libraries: &[String],
) -> Result<atlas_external::freebsd_carry::Wanted, Refused> {
    let names = names_dir.into();
    let carrying: Vec<String> = libraries
        .iter()
        .filter(|l| {
            crate::progress::names_of(names, l)
                .ok()
                .is_some_and(|n| atlas_choices::carry::has_carry(&n))
        })
        .cloned()
        .collect();
    let mut out = atlas_external::freebsd_carry::Wanted::default();
    if carrying.is_empty() {
        return Ok(out);
    }
    for r in read(names, roots, external, &carrying)? {
        let lib = r.library(Some(docs));
        for entry in r.n.names_doc["functions"].as_array().into_iter().flatten() {
            // An entry that neither matches a page nor carries adds nothing: its match is not
            // looked for (ATL-53).
            if entry.get("freebsd_page").is_none() && entry.get("carry").is_none() {
                continue;
            }
            let Some(nid) = entry["function"].as_str().map(atlas_shared::nid) else {
                continue;
            };
            let Some(m) = freebsd_page(&lib, &nid, Some(entry)) else {
                continue; // check refuses a carry from nothing: carry-unmatched.
            };
            if m.by_person {
                out.persons
                    .insert((m.commit.clone(), m.page.clone()), m.clone());
            }
            let wanted = atlas_external::freebsd_carry::carry(Some(entry));
            if wanted.is_empty() {
                continue;
            }
            // decision-17: an errno-wrapper's ERRORS entries are kept by the paragraphs they are
            // in, read from the page itself.
            let entries = match wanted.iter().any(|c| !c.errors.is_empty()) {
                true => atlas_external::freebsd_carry::error_items(
                    atlas_external::freebsd_carry::of_page(&docs.page_text(&m).map_err(Refused)?)
                        .sections
                        .get("ERRORS")
                        .map(Vec::as_slice)
                        .unwrap_or_default(),
                ),
                false => Vec::new(),
            };
            let sections = &mut out
                .sections
                .entry(m.file())
                .or_insert_with(|| (m, BTreeMap::new()))
                .1;
            for c in wanted
                .iter()
                .filter(|c| atlas_external::freebsd_carry::SECTIONS.contains(&c.section))
            {
                let ids = sections.entry(c.section.to_string()).or_default();
                ids.extend(c.paragraphs.iter().map(|p| p.to_string()));
                ids.extend(
                    entries
                        .iter()
                        .filter(|i| c.errors.contains(&i.key.as_str()))
                        .map(|i| i.paragraph.clone()),
                );
            }
        }
    }
    Ok(out)
}

impl Read {
    /// The library as its pages are written from it.
    pub fn library<'a>(
        &'a self,
        docs: Option<&'a atlas_external::freebsd_doc::Docs>,
    ) -> Library<'a> {
        Library {
            library: &self.m.library,
            measured: &self.m.measured,
            names_doc: &self.n.names_doc,
            names: &self.n.known,
            known: &self.known,
            names_path: &self.n.shown,
            measured_path: &self.m.shown,
            docs,
        }
    }
}

/// One page as [`manual_set`] writes it, with what a reader of it needs beside the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manual {
    pub library: String,
    /// The platform it is of (decision-20): where it is written, and the tree its header is in.
    pub target: crate::platform::Target,
    pub nid: String,
    /// The declared name: the page is `<tree>/man3/<name>.3`.
    pub name: String,
    /// The header that declares it ([`header_of`]).
    pub header: String,
    /// Every page it refers to, as (section, name): those of SEE ALSO, and those the sections it
    /// carries name ([`atlas_choices::published::pages`], ps4-abi decision-40).
    pub pages: atlas_choices::published::pages::Pages,
    pub text: String,
    /// The evidence behind its facts ([`evidence`]), which the page's EVIDENCE lists.
    pub evidence: Vec<String>,
    /// What it carries from FreeBSD's page ([`carried`], ps4-abi decision-40).
    pub carried: Option<CarriedFrom>,
}

/// Every page [`manuals`] writes, each with its library, NID, header and SEE ALSO, in name order
/// within each library.
pub fn manual_set<'n>(
    names_dir: impl Into<crate::generate::NamesDir<'n>>,
    roots: &[crate::roots::Root],
    external: &Path,
    docs: &atlas_external::freebsd_doc::Docs,
    headers: &dyn names::HeaderMembers,
    all: &[String],
    wanted: &[String],
) -> Result<Vec<Manual>, Refused> {
    let names = names_dir.into();
    let read = read(names, roots, external, all)?;
    let declared = declared_of(&read)?;
    let mut out = Vec::new();
    let pages = Pages {
        names,
        external,
        docs,
        headers,
        declared: &declared,
    };
    for r in read.iter().filter(|r| wanted.contains(&r.m.library)) {
        out.extend(library_manuals(&pages, r)?);
    }
    Ok(out)
}

/// What one library's pages are written with beside its own inputs: names/ (the headers' refusals
/// read it), ps4libdoc, the docs, the pinned headers and every function declared. ⚠ The library's
/// [`Read`] is read from the same names/ and ps4libdoc.
pub struct Pages<'a> {
    pub names: crate::generate::NamesDir<'a>,
    pub external: &'a Path,
    pub docs: &'a atlas_external::freebsd_doc::Docs,
    pub headers: &'a dyn names::HeaderMembers,
    pub declared: &'a BTreeMap<String, Declared>,
}

/// One library's pages as [`manual_set`] writes them (ATL-17: one library written again alone):
/// its [`library_refusal`], then [`library_pages`].
pub fn library_manuals(p: &Pages, r: &Read) -> Result<Vec<Manual>, Refused> {
    library_refusal(p, r)?;
    library_pages(r, p.docs)
}

/// Every page of one library, its [`library_refusal`] held: each function it declares
/// ([`declared_in`]) written by [`function_manual`], in that order.
pub fn library_pages(
    r: &Read,
    docs: &atlas_external::freebsd_doc::Docs,
) -> Result<Vec<Manual>, Refused> {
    declared_in(r)
        .into_iter()
        .map(|(name, nid)| function_manual(r, docs, name, nid))
        .collect()
}

/// Why no page of one library is written, as [`library_manuals`] refuses it: the headers'
/// refusals (its names against its measurement among them), a `see_also` naming nothing declared
/// or pinned, and what check refuses of a carry. One answer for the whole library, so it is asked
/// once for it, however many of its pages are written (ATL-56.1).
pub fn library_refusal(p: &Pages, r: &Read) -> Result<(), Refused> {
    headers_refusal(p, r)?;
    pages_refusal(p, r)
}

/// Why `atlas-cli generate` writes no header of the library, as it refuses it (its names against
/// its measurement among them): the first part of [`library_refusal`], and what a function's
/// result says of its header block (ATL-56.1).
pub fn headers_refusal(p: &Pages, r: &Read) -> Result<(), Refused> {
    headers_refusal_over(p, r, None)
}

/// As [`headers_refusal`], over `read`, what the check reads of `r`'s measurement, read once
/// ([`crate::generate::contradictions_over`]).
pub fn headers_refusal_over(
    p: &Pages,
    r: &Read,
    read: Option<&atlas_choices::scopes::Versions>,
) -> Result<(), Refused> {
    let Pages {
        names,
        external,
        docs,
        headers,
        ..
    } = *p;
    // The same refusals as the headers', from the names `r` read (ATL-56.1: not read again).
    // Only the refusals are wanted: no stamp is read for headers nobody keeps.
    let tree = crate::generate::Tree {
        names,
        external: Some(external),
        docs: Some(docs),
        headers,
        stamp: &crate::generate::NO_STAMP,
    };
    crate::generate::generate_named_over(
        &mut BTreeMap::new(),
        &tree,
        &r.m.library,
        &r.m.measured,
        &r.m.shown,
        &r.n,
        read,
    )
}

/// What the pages refuse beyond the headers' refusals: a `see_also` naming nothing declared or
/// pinned, and what check refuses of a carry. The second part of [`library_refusal`].
pub fn pages_refusal(p: &Pages, r: &Read) -> Result<(), Refused> {
    let Pages { docs, declared, .. } = *p;
    let mut faults = see_also_faults(&r.n.names_doc, &|n| declared.contains_key(n), docs);
    // ps4-abi decision-40: what check refuses of a carry, the manual pages refuse too.
    if atlas_choices::carry::has_carry(&r.n.names_doc) {
        faults.extend(atlas_choices::carry::faults(
            &r.n.names_doc,
            &r.m.measured,
            &|n| r.n.known.get(n).cloned(),
            docs,
        ));
    }
    if !faults.is_empty() {
        let detail: Vec<String> = faults
            .iter()
            .map(|f| format!("  {}: {}: {}", f.at, f.code, f.message))
            .collect();
        return Err(Refused(format!("{}:\n{}", r.n.shown, detail.join("\n"))));
    }
    Ok(())
}

/// The page of `name`, NID `nid`, one of the functions `r` declares ([`declared_in`]), as
/// [`library_manuals`] writes it, and nothing else of its library: what a view showing one page
/// asks (ATL-56.1). ⚠ Holding its library's [`library_refusal`] first is the caller's: no page of a
/// library that refuses is written.
pub fn function_manual(
    r: &Read,
    docs: &atlas_external::freebsd_doc::Docs,
    name: String,
    nid: String,
) -> Result<Manual, Refused> {
    let lib = r.library(Some(docs));
    Ok(Manual {
        library: r.m.library.clone(),
        target: lib.target(),
        header: header_of(&r.m.measured, &r.m.library, &nid, &name),
        pages: with_function(&lib, &nid, |f| f.pages(docs)).map_err(Refused)?,
        text: page(&lib, &nid).map_err(Refused)?,
        evidence: evidence(&lib, &nid).map_err(Refused)?,
        carried: carried(&lib, &nid).map_err(Refused)?,
        nid,
        name,
    })
}

// --- mandoc ---------------------------------------------------------------------------------------

/// `page` rendered by the pinned `mandoc` for a terminal `width` columns wide, as lines of plain
/// text: `-T utf8`, with its overstrikes (bold, underline) taken out. ⚠ A missing mandoc is an error.
pub fn render(mandoc: &Path, page: &str, width: usize) -> Result<Vec<String>, String> {
    let options = format!("width={}", width.max(20));
    let text = run(mandoc, &["-T", "utf8", "-O", &options], page)?;
    Ok(text.lines().map(plain).collect())
}

/// Where [`html`] points a cross reference: `href="xr:<name>:<section>"`, for the caller to resolve.
pub const XR_HREF: &str = "xr:%N:%S";

/// `page` rendered by the pinned `mandoc` as an HTML fragment (`-T html -O fragment`): no document
/// around it and no style. Each `.Xr` links to `xr:<name>:<section>` ([`XR_HREF`]), each `.In` to
/// `includes` with `%I` the header, as mandoc's `-O man` and `-O includes` take them. ⚠ A missing
/// mandoc is an error.
pub fn html(mandoc: &Path, page: &str, includes: &str) -> Result<String, String> {
    let options = format!("fragment,man={XR_HREF},includes={includes}");
    run(mandoc, &["-T", "html", "-O", &options], page)
}

/// `page` without its EVIDENCE, its last section: what the site renders above the evidence it
/// lists itself (ATL-34).
pub fn without_evidence(page: &str) -> &str {
    page.find("\n.Sh EVIDENCE\n")
        .map_or(page, |at| &page[..at + 1])
}

/// The pinned `mandoc` run with `args` over `page` on its input: its output, or why it gave none.
fn run(mandoc: &Path, args: &[&str], page: &str) -> Result<String, String> {
    use std::io::Write;
    if !mandoc.is_file() {
        return Err(format!(
            "no {}: run `cargo xtask bootstrap`",
            mandoc.display()
        ));
    }
    let mut child = std::process::Command::new(mandoc)
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .started()
        .map_err(|e| format!("{}: {e}", mandoc.display()))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(page.as_bytes())
            .map_err(|e| format!("{}: {e}", mandoc.display()))?;
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("{}: {e}", mandoc.display()))?;
    if !out.status.success() && out.stdout.is_empty() {
        return Err(format!(
            "{}: {}",
            mandoc.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// A line of mandoc's terminal output without its overstrikes: `x\bx` is a bold x, `_\bx` an
/// underlined one; each is the x.
fn plain(line: &str) -> String {
    let mut out: Vec<char> = Vec::new();
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{8}' {
            out.pop();
            if let Some(next) = chars.next() {
                out.push(next);
            }
        } else {
            out.push(c);
        }
    }
    out.into_iter().collect()
}

/// Every message the pinned `mandoc` gives on `pages` (path under [`DIR`] → text) at `-T lint -W
/// style`, each naming the page as `man/<path>`; empty when every page passes. A cross reference
/// mandoc cannot find is left out where `known` knows it (name, section): mandoc looks it up in a
/// manual path of the host's, which is not pinned, so it is given an empty one and the reference is
/// held to the pinned trees and the declared functions instead. ⚠ A missing mandoc is an error.
pub fn lint(
    mandoc: &Path,
    pages: &BTreeMap<String, String>,
    known: &dyn Fn(&str, &str) -> bool,
) -> Result<Vec<String>, String> {
    if !mandoc.is_file() {
        return Err(format!(
            "no {}: run `cargo xtask bootstrap`",
            mandoc.display()
        ));
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let scratch =
        std::env::temp_dir().join(format!("ps4-abi-manuals-{}-{stamp}", std::process::id()));
    let result = lint_in(&scratch, mandoc, pages, known);
    std::fs::remove_dir_all(&scratch).ok();
    result
}

fn lint_in(
    scratch: &Path,
    mandoc: &Path,
    pages: &BTreeMap<String, String>,
    known: &dyn Fn(&str, &str) -> bool,
) -> Result<Vec<String>, String> {
    let empty = scratch.join("empty");
    std::fs::create_dir_all(&empty).map_err(|e| format!("{}: {e}", empty.display()))?;
    let mut files: Vec<PathBuf> = Vec::new();
    // Only the pages: LICENCE_FILE beside them is text.
    for (path, text) in pages
        .iter()
        .filter(|(p, _)| p.ends_with(&format!(".{SECTION}")))
    {
        let file = scratch.join("pages").join(path);
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        std::fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))?;
        files.push(file);
    }
    let prefix = format!("{}/", scratch.join("pages").display());
    let mut out = Vec::new();
    for chunk in files.chunks(200) {
        let run = std::process::Command::new(mandoc)
            .args(["-T", "lint", "-W", "style", "-M"])
            .arg(&empty)
            .args(chunk)
            .answered()
            .map_err(|e| format!("{}: {e}", mandoc.display()))?;
        if run.status.code().is_none() {
            return Err(format!("{}: killed by a signal", mandoc.display()));
        }
        let text = String::from_utf8_lossy(&run.stdout).into_owned()
            + &String::from_utf8_lossy(&run.stderr);
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            let xr = line
                .split_once("referenced manual not found: Xr ")
                .map(|(_, rest)| rest.split_whitespace().take(2).collect::<Vec<_>>());
            if let Some([name, section]) = xr.as_deref() {
                if known(name, section) {
                    continue;
                }
            }
            out.push(line.replace(&prefix, &format!("{DIR}/")));
        }
    }
    Ok(out)
}

/// Notices of every source whose sections reach these manual pages.
pub fn notices(
    docs: &atlas_external::freebsd_doc::Docs,
    pages: &[Manual],
) -> Result<atlas_external::freebsd_notice::Notices, String> {
    let mut notices = atlas_external::freebsd_notice::Notices::default();
    for c in pages.iter().filter_map(|m| m.carried.as_ref()) {
        docs.read_notice(&mut notices, &c.page.commit, &c.page.page)?;
    }
    Ok(notices)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sentence_starts_a_line_where_mandoc_would_see_one() {
        assert_eq!(
            vec!["It sleeps.", "Then it wakes."],
            text_lines("It sleeps. Then it wakes.")
        );
        // Not after one letter, not before a lowercase word, not after `vs`.
        assert_eq!(vec!["see e.g. It"], text_lines("see e.g. It"));
        assert_eq!(vec!["one. two"], text_lines("one. two"));
        assert_eq!(vec!["a vs. B"], text_lines("a vs. B"));
        // A line that would be a macro or a control line, and a backslash.
        assert_eq!(vec!["\\&.Sh here. 'x \\e"], text_lines(".Sh here. 'x \\"));
        assert_eq!(vec!["\\&'xy.", "Yes."], text_lines("'xy.  Yes."));
    }

    /// mandoc's style refuses a function named in prose without markup ("function name without
    /// markup"): `name()` is an `.Fn` line, its closing punctuation the macro's delimiters. The
    /// control: a call with arguments, a word that is no identifier, and text after `()` stay text.
    #[test]
    fn a_function_named_in_prose_is_marked_up() {
        assert_eq!(
            vec![
                "The frequency reported by",
                ".Fn sceKernelGetProcessTimeCounterFrequency .",
                "Then it ends."
            ],
            text_lines(
                "The frequency reported by sceKernelGetProcessTimeCounterFrequency(). Then it ends."
            )
        );
        assert_eq!(
            vec!["Call", ".Fn f ,", "then g."],
            text_lines("Call f(), then g.")
        );
        assert_eq!(
            vec!["Call f(x) or 1() or a()b."],
            text_lines("Call f(x) or 1() or a()b.")
        );
    }

    #[test]
    fn an_overstrike_is_its_character() {
        assert_eq!("NAME x", plain("N\u{8}NA\u{8}AM\u{8}ME\u{8}E _\u{8}x"));
    }

    #[test]
    fn an_argument_is_quoted_and_escaped() {
        assert_eq!("\"char *path\"", arg("char *path"));
        assert_eq!("\"a\\(dqb\\ec\"", arg("a\"b\\c"));
        assert_eq!("\"int .Sh X\"", arg("int\n.Sh X"));
    }

    /// `.Xr` names a page bare, as mdoc writes it (`.Xr unlink 2`): a quoted name reached
    /// mandoc's Markdown with its quotes, `[unlink (2)](man:"unlink".2)`. The control: a name mdoc
    /// would read as a macro, or as more than one word, is quoted.
    #[test]
    fn a_page_s_name_is_bare_where_mdoc_needs_no_quotes() {
        assert_eq!("unlink", page_name("unlink"));
        assert_eq!("sceKernelUnlink", page_name("sceKernelUnlink"));
        assert_eq!("_exit", page_name("_exit"));
        assert_eq!("\"Xr\"", page_name("Xr"));
        assert_eq!("\"a b\"", page_name("a b"));
        assert_eq!("\"\"", page_name(""));
        assert_eq!("\",\"", page_name(","));
    }
}
