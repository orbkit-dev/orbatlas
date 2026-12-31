// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What a text of names/ may not say because no generated file may publish it (atl-107.97).
//!
//! Two sets of rules, each with one implementation: [`shapes`], what is never published whatever
//! file it is in (ps4-abi decision-34), and [`learned`], how a fact was learned, which a manual
//! page does not say (ps4-abi ABI-141). atlas-generate holds the files it writes to them, and
//! [`faults`] holds each text to them where it is written, so `check`, an edit, a submission and a
//! save refuse what the generator would refuse later.
//!
//! A text is held to what the file it goes into is held to ([`Place`]): prose of a manual page's
//! section to both sets, and the evidence (a note, a source) to the shapes alone, since it says how
//! a fact was learned on purpose; a name and a type only to the decompiler's names, the one shape a
//! name can have. What nothing publishes (the `note` of a function, a structure, a set or a
//! constant, a model's `insn`, all of annotations/) is held to none.
//!
//! FreeBSD's words are the rule that reads more than the text: [`copied`], over the pages that the
//! library's own functions refer to ([`pages`], which the generator asks too).
//!
//! ⚠ What only the whole site shows stays with the generator: words that come together from two
//! texts, a path of the host that runs it outside the roots any host may have, and the words of a
//! FreeBSD page that only another library's functions refer to.

use std::collections::HashSet;

use atlas_external::errno;
use atlas_external::freebsd_carry::for_kernel;
use atlas_external::freebsd_doc::{description_parts, Docs};
use serde_json::{Map, Value};

use crate::names::{describe_published_source, Fault};

pub mod learned;
pub mod pages;
pub mod shapes;

/// The fault of a text that no generated file may publish.
pub const NOT_PUBLISHABLE: &str = "not-publishable";

/// Where a text is published.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place<'a> {
    /// A manual page's section, after the word `before`; the header's block and the site have the
    /// same text.
    Section { name: &'static str, before: &'a str },
    /// The evidence of a function or a type, or the header's line of a constant, an object or an
    /// error.
    Evidence,
    /// A name or a type of a declaration: `the name`, `the type`.
    Declaration,
}

/// One text that is published: where it is in the file, whose it is, and what it says.
struct Text<'a> {
    at: String,
    /// The text in words: `the doc of sceFoo`.
    of: String,
    text: std::borrow::Cow<'a, str>,
    place: Place<'a>,
    page: learned::Page<'a>,
}

fn items<'v>(entry: &'v Value, key: &str) -> impl Iterator<Item = (usize, &'v Value)> {
    entry[key].as_array().into_iter().flatten().enumerate()
}

/// The keys of a parameter, a field and an object that its declaration writes.
const DECLARED: [(&str, &str); 2] = [("name", "the name"), ("type", "the type")];

/// Every text of `names` that is published, in the order of its functions, structures, constants
/// and objects: those of the entries `wanted` says, by their section and their place in it. `nids`
/// holds each function's NID, by its place in the file.
fn texts<'a>(
    names: &'a Map<String, Value>,
    nids: &'a [String],
    wanted: &dyn Fn(&str, usize) -> bool,
) -> Vec<Text<'a>> {
    let library = names.get("library").and_then(Value::as_str).unwrap_or("");
    let mut out = Vec::new();
    let mut add = |at: &str, key: &str, of: String, text: &'a Value, place, nid| {
        if let Some(text) = text.as_str() {
            out.push(Text {
                at: format!("{at}.{key}"),
                of,
                text: text.into(),
                place,
                page: learned::Page { nid, library },
            });
        }
    };
    let list = |key: &'static str| {
        names
            .get(key)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .enumerate()
            .filter(|(i, _)| wanted(key, *i))
    };
    let section = |name| Place::Section { name, before: "" };
    let mut sourced: Vec<(String, String, &'a Value)> = Vec::new();
    for (i, e) in list("functions") {
        let nid = nids.get(i).map_or("", String::as_str);
        let name = e["function"].as_str().unwrap_or("?");
        let at = format!("functions.{name}");
        add(
            &at,
            "doc",
            format!("the doc of {name}"),
            &e["doc"],
            section("DESCRIPTION"),
            nid,
        );
        add(
            &at,
            "returns_doc",
            format!("the returns_doc of {name}"),
            &e["returns_doc"],
            section("RETURN VALUES"),
            nid,
        );
        add(
            &at,
            "returns",
            format!("the type that {name} returns"),
            &e["returns"],
            Place::Declaration,
            "",
        );
        sourced.push((at.clone(), name.to_string(), e));
        sourced.push((
            format!("{at}.arity"),
            format!("the arity of {name}"),
            &e["arity"],
        ));
        for (i, p) in items(e, "params") {
            let at = format!("{at}.params[{i}]");
            let named = p["name"].as_str().unwrap_or("");
            let of = match named {
                "" => format!("parameter {i} of {name}"),
                _ => format!("parameter {named} of {name}"),
            };
            for (key, what) in DECLARED {
                let of = format!("{what} of parameter {i} of {name}");
                add(&at, key, of, &p[key], Place::Declaration, "");
            }
            // DESCRIPTION lists a parameter's doc right after the parameter's name.
            let place = Place::Section {
                name: "DESCRIPTION",
                before: named,
            };
            add(
                &at,
                "doc",
                format!("the doc of {of}"),
                &p["doc"],
                place,
                nid,
            );
            add(
                &at,
                "note",
                format!("the note of {of}"),
                &p["note"],
                Place::Evidence,
                nid,
            );
            sourced.push((at, of, p));
        }
        for (i, x) in items(e, "errors") {
            let at = format!("{at}.errors[{i}]");
            let of = format!("the error {} of {name}", x["code"].as_str().unwrap_or("?"));
            add(
                &at,
                "text",
                format!("the text of {of}"),
                &x["text"],
                section("ERRORS"),
                nid,
            );
            sourced.push((at, of, x));
        }
    }
    for (i, e) in list("structures") {
        let name = e["structure"].as_str().unwrap_or("?");
        let at = format!("structures.{name}");
        let of = "the name of a structure".to_string();
        let listed = format!("structures[{i}]");
        let key = "structure";
        add(&listed, key, of, &e[key], Place::Declaration, "");
        sourced.push((at.clone(), name.to_string(), e));
        for (i, field) in items(e, "fields") {
            let at = format!("{at}.fields[{i}]");
            for (key, what) in DECLARED {
                let of = format!("{what} of field {i} of {name}");
                add(&at, key, of, &field[key], Place::Declaration, "");
            }
            let of = format!("{name}.{}", field["name"].as_str().unwrap_or("?"));
            add(
                &at,
                "note",
                format!("the note of {of}"),
                &field["note"],
                Place::Evidence,
                "",
            );
            sourced.push((at, of, field));
        }
    }
    for (i, e) in list("constants") {
        let at = format!("constants[{i}]");
        let of = "the name of a constant set".to_string();
        add(&at, "set", of, &e["set"], Place::Declaration, "");
        for (j, v) in items(e, "values") {
            let of = match e["set"].as_str() {
                Some(set) => format!("the name of constant {j} of {set}"),
                None => "the name of a constant".to_string(),
            };
            let at = format!("{at}.values[{j}]");
            add(&at, "name", of, &v["name"], Place::Declaration, "");
            let of = v["name"].as_str().or(e["set"].as_str()).unwrap_or("?");
            sourced.push((at, of.to_string(), v));
        }
    }
    for (i, e) in list("objects") {
        let at = format!("objects[{i}]");
        for (key, what) in DECLARED {
            let of = format!("{what} of object {i}");
            add(&at, key, of, &e[key], Place::Declaration, "");
        }
        let of = e["name"].as_str().or(e["nid"].as_str()).unwrap_or("?");
        sourced.push((at, of.to_string(), e));
    }
    // A source is published as the headers, the manual pages and the site write it.
    for (at, of, entry) in sourced {
        for (i, s) in items(entry, "sources") {
            out.push(Text {
                at: format!("{at}.sources[{i}]"),
                of: format!("a source of {of}"),
                text: describe_published_source(s).into(),
                place: Place::Evidence,
                page: learned::Page { nid: "", library },
            });
        }
    }
    out
}

fn nids(names: &Map<String, Value>) -> Vec<String> {
    names
        .get("functions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|e| atlas_shared::nid(e["function"].as_str().unwrap_or("")))
        .collect()
}

/// What `kind` is and what to write instead, as the refusal of `words` says them.
fn advice(kind: &str, words: &[String]) -> (&'static str, &'static str) {
    match kind {
        learned::TASK => (
            "the name of a task, which says how the fact was learned",
            "Leave it out: the text says what holds, whoever found it",
        ),
        learned::DECISION => (
            "the name of a decision, which says how the fact was learned",
            "Leave it out, and say what holds",
        ),
        learned::METHOD => (
            "a word for how the fact was learned",
            "Say what the function does, not how it was read; where the word means something else, \
             use another, such as `way` or `mode`, or say which method it is (`compression method`, \
             `sort method`, `virtual method`, `input method` and the like are allowed, and so is \
             the method of a request in an HTTP library)",
        ),
        learned::ADDRESS => (
            "an address in the image, which says how the fact was learned",
            "Leave the address of code or data out, its source holds it; write a place in a \
             structure as `offset 0x98`, and a value as `the value 0x98`",
        ),
        learned::NID => (
            "the function's NID, which the page gives in LIBRARY",
            "Write the function's name, or `the function`",
        ),
        learned::RUN => (
            "the name of a console run, which says how the fact was learned",
            "Leave it out: a console-run source holds it",
        ),
        learned::FIRMWARE => (
            "a firmware, which the page gives in HISTORY",
            "Leave the firmware out; where the behaviour follows the SDK a program was built with, \
             write `SDK 11.00`, and where it holds on some firmwares alone, give the entry a `when`",
        ),
        shapes::DISASSEMBLY => (
            "a line of a listing, which is Sony's code",
            "Say in words what the code does; the source's address leads to the instruction",
        ),
        shapes::GHIDRA_C => (
            "a name the decompiler made up",
            "Name the thing: the parameter by its name, or `the first argument`, `a local buffer`",
        ),
        shapes::INSTRUCTION_BYTES if words.iter().all(|w| w.starts_with("\\x")) => (
            "four or more bytes in a row written with `\\x`, which read as the bytes of code",
            "Write a number instead, such as `0x464c457f`, or say what the bytes are",
        ),
        shapes::INSTRUCTION_BYTES => (
            "eight or more two-digit numbers in a row, which read as the bytes of code",
            "Keep fewer than eight in a row: join them with words and ranges, such as `0x39, and \
             0x80 to 0x87`, or name the values in a constant set",
        ),
        shapes::HOST_PATH => (
            "a path of the host the work was done on",
            "Leave it out, or write the file's name alone",
        ),
        shapes::RAW_KLOG => (
            "a line of a console's raw log",
            "Say what the line tells, without its time and its priority",
        ),
        shapes::FREEBSD_TEXT => (
            "FreeBSD's own words: eight or more in a row are in the manual page the function \
             names",
            "Say it in words of your own, or carry the page's section with `carry`, under its \
             notice",
        ),
        _ => ("not published", "Leave it out"),
    }
}

/// How many characters of each excerpt the refusal quotes.
const QUOTED: usize = 120;

/// The fault of `t` for `kind`, quoting each of `words`, all in one message.
fn fault(t: &Text, kind: &str, words: &[String]) -> Fault {
    let (is, instead) = match (t.place, kind) {
        (Place::Declaration, _) if !t.at.ends_with("name") && t.of.contains("type") => (
            "a name the decompiler made up",
            "Write the type as the header declares it, such as `uint64_t`",
        ),
        (Place::Declaration, _) => (
            "a name made up for want of one",
            "Name it by what it is, such as `mode` or `path`",
        ),
        _ => advice(kind, words),
    };
    let mut quoted: Vec<String> = Vec::new();
    for w in words {
        let mut one: String = w.chars().take(QUOTED).collect();
        if one.len() < w.len() {
            one.push('…');
        }
        let one = format!("`{one}`");
        if !quoted.contains(&one) {
            quoted.push(one);
        }
    }
    let refuses = match t.place {
        Place::Section { name, .. } => format!("no manual page says it in {name}"),
        _ => "no header, manual page or site may publish it".to_string(),
    };
    Fault {
        arguments: None,
        at: t.at.clone(),
        code: NOT_PUBLISHABLE,
        message: format!(
            "{} says {}: {is}, and {refuses}. {instead}",
            t.of,
            quoted.join(", ")
        ),
    }
}

/// A manual page's one line of a doc, its first sentence: what NAME gives after the name. mandoc
/// takes no punctuation at its end, so the full stop is left out.
pub fn one_line(doc: &str) -> &str {
    description_parts(doc).0.trim_end_matches('.')
}

/// What mandoc's lint calls a trailing delimiter of the one line, beside the full stop.
const DELIMITERS: &[char] = &[',', ':', ';', '?', '!', ']', '|', '…'];

/// The fault of a function's doc whose one line ends in a delimiter, which mandoc's lint refuses.
fn trailing(t: &Text) -> Option<Fault> {
    let line = one_line(&t.text);
    let end = line
        .chars()
        .next_back()
        .filter(|c| DELIMITERS.contains(c))?;
    let words: Vec<&str> = line.split_whitespace().collect();
    let last = words[words.len().saturating_sub(4)..].join(" ");
    Some(Fault {
        arguments: None,
        at: t.at.clone(),
        code: NOT_PUBLISHABLE,
        message: format!(
            "the first sentence of {} ends in `{end}`: `{last}`. It is the one line of the manual \
             page, which ends in no punctuation but the full stop. End the sentence with a full \
             stop",
            t.of
        ),
    })
}

/// The faults of one text by the rules that read the text alone.
fn faults_of(t: &Text) -> Vec<Fault> {
    let known = shapes::Known {
        host: &[],
        masked: &str::to_string,
        freebsd: None,
    };
    let found = match t.place {
        Place::Declaration => {
            let ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
            let words = t.text.split(|c| !ident(c));
            let mut names = shapes::ghidra_names(&t.text);
            names.extend(
                words
                    .filter(|w| shapes::address_name(w))
                    .map(str::to_string),
            );
            names
                .into_iter()
                .map(|name| (shapes::GHIDRA_C, name))
                .collect()
        }
        Place::Evidence => shapes::found(&t.text, &known),
        Place::Section { name, before } => {
            let mut found = shapes::found(&t.text, &known);
            found.extend(learned::how_learned(name, &t.text, before, &t.page));
            found
        }
    };
    let mut kinds: Vec<(&str, Vec<String>)> = Vec::new();
    for (kind, words) in found {
        match kinds.iter_mut().find(|(k, _)| *k == kind) {
            Some((_, all)) => all.push(words),
            None => kinds.push((kind, vec![words])),
        }
    }
    let mut out: Vec<Fault> = kinds
        .iter()
        .map(|(kind, words)| fault(t, kind, words))
        .collect();
    if t.at.starts_with("functions.") && t.at.ends_with(".doc") && !t.at.contains(".params[") {
        out.extend(trailing(t));
    }
    out
}

/// Every published text of `names` that a generated file may not hold, by the rules that read the
/// text alone: one fault for each kind a text shows, with the words that show it.
pub fn faults(names: &Map<String, Value>) -> Vec<Fault> {
    texts(names, &nids(names), &|_, _| true)
        .iter()
        .flat_map(faults_of)
        .collect()
}

/// [`faults`] of `before` and of `after`, over the entries that differ alone: what an edit is held
/// to, which reads no text twice that it did not touch.
pub fn faults_changed(
    before: &Map<String, Value>,
    after: &Map<String, Value>,
) -> (Vec<Fault>, Vec<Fault>) {
    let same = before.get("library") == after.get("library");
    let differs = |key: &str, i: usize| {
        !same || before.get(key).and_then(|l| l.get(i)) != after.get(key).and_then(|l| l.get(i))
    };
    let read = |names: &Map<String, Value>| {
        texts(names, &nids(names), &differs)
            .iter()
            .flat_map(faults_of)
            .collect()
    };
    (read(before), read(after))
}

/// What a names file's texts are held to beside the file, for [`copied`].
#[derive(Clone, Copy)]
pub struct Beside<'a> {
    /// The library's measurement, and a NID's export name.
    pub measured: &'a Value,
    pub known: &'a dyn Fn(&str) -> Option<String>,
    /// The functions the headers declare from the measurement alone, as (name, NID): each has a
    /// manual page, and no entry.
    pub alone: &'a [(String, String)],
    /// Whether some header of the platform declares a function, whose page is ours.
    pub declared: &'a dyn Fn(&str) -> bool,
    /// Whether an errno-wrapper's errors are written as the values it returns.
    pub kernel_errors: bool,
    pub docs: &'a Docs,
}

/// Whether some published text of `names` is long enough to copy FreeBSD's words: only then are
/// the pinned trees read for them.
pub fn may_copy(names: &Map<String, Value>) -> bool {
    texts(names, &[], &|_, _| true)
        .iter()
        .any(|t| t.place != Place::Declaration && shapes::has_run(&t.text))
}

/// Every published text of `names` that copies FreeBSD's prose, [`shapes::SHINGLE`] words in a
/// row, from a page that a manual page of the library refers to ([`pages::Function::pages`]), in
/// any pinned tree. What the library's pages carry is allowed.
/// ⚠ A page only another library refers to is the generator's to find.
pub fn copied(names: &Map<String, Value>, beside: &Beside) -> Result<Vec<Fault>, String> {
    let Beside { docs, known, .. } = *beside;
    let nids = nids(names);
    let texts: Vec<(Text, HashSet<u64>)> = texts(names, &nids, &|_, _| true)
        .into_iter()
        .filter(|t| t.place != Place::Declaration)
        .map(|t| {
            let digests = pages::digests(&t.text);
            (t, digests)
        })
        .filter(|(_, digests)| !digests.is_empty())
        .collect();
    let said: HashSet<u64> = texts.iter().flat_map(|(_, d)| d).copied().collect();
    if said.is_empty() {
        return Ok(Vec::new());
    }
    let entries = names.get("functions").and_then(Value::as_array);
    let functions: Vec<pages::Function> = entries
        .into_iter()
        .flatten()
        .zip(&nids)
        .map(|(e, nid)| (e["function"].as_str().unwrap_or(""), nid, Some(e)))
        .chain(beside.alone.iter().map(|(n, nid)| (n.as_str(), nid, None)))
        .map(|(name, nid, entry)| pages::Function {
            nid,
            name,
            record: beside.measured["functions"].get(nid),
            entry,
            known,
        })
        .collect();
    let mut referred = pages::Pages::new();
    for f in &functions {
        referred.extend(f.pages(docs)?);
    }
    // The pages that share words with a text, before what is ours is asked: that reads every
    // library, and most files copy nothing.
    let mut shared = std::collections::BTreeSet::new();
    for path in pages::files(docs, &referred, &|_| false) {
        let page = pages::page_digests(docs, &path)?;
        if page.iter().any(|d| said.contains(d)) {
            shared.insert(path);
        }
    }
    if shared.is_empty() {
        return Ok(Vec::new());
    }
    let mut forbidden = HashSet::new();
    for path in pages::files(docs, &referred, beside.declared) {
        if shared.contains(&path) {
            forbidden.extend(shapes::runs(&shapes::page_text(&path)?));
        }
    }
    for f in &functions {
        let wrapper = beside.kernel_errors && f.record.is_some_and(errno::is_wrapper);
        for (section, mut lines) in f.carried(docs)? {
            if let (true, "ERRORS", Some(errnos)) = (wrapper, section.as_str(), &docs.errnos) {
                lines = for_kernel(&lines, errnos);
            }
            let page = format!(".Sh {section}\n{}\n", lines.join("\n"));
            for run in shapes::runs(&atlas_external::mdoc::render(&page).text(80).join("\n")) {
                forbidden.remove(&run);
            }
        }
    }
    Ok(texts
        .iter()
        .filter_map(|(t, _)| {
            let words = shapes::freebsd_texts(&t.text, &forbidden);
            (!words.is_empty()).then(|| fault(t, shapes::FREEBSD_TEXT, &words))
        })
        .collect())
}
