// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! One declaration, part by part (ps4-abi doc-5 §3.2, ABI-63): a names entry's over its measurement, and
//! its provenance comment.

use super::*;
use atlas_choices::described::{has_signature, FunctionPointer};

/// A prototype that claims nothing about its arguments, in both languages. ⚠ `f()` means
/// UNSPECIFIED arguments in C and exactly `f(void)` in C++; `extern "C"` changes the linkage, not
/// that rule. C++ says what C's `f()` says with an ellipsis-only list.
/// Why, said once in the section that holds such declarations (ATL-34), not beside each.
pub(super) fn unspecified(returns: &str, name: &str, declared: &Declaration) -> Vec<String> {
    vec![
        "#ifdef __cplusplus".into(),
        unspecified_cxx(returns, name),
        "#else".into(),
        declared.text(),
        "#endif".into(),
    ]
}

/// C++'s spelling of unspecified arguments, `f(...)`, as [`unspecified`] writes it.
fn unspecified_cxx(returns: &str, name: &str) -> String {
    let function = format!("{name}(...)");
    if has_signature(returns) {
        return format!(
            "{};",
            atlas_choices::described::declare(returns, Some(&function))
        );
    }
    format!("{returns} {function};")
}

// --- one declaration, part by part (ps4-abi doc-5 §3.2, ABI-63) -------------------------------------------

/// How one part of a declaration is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// A fact of measured/ fixes it: a declaration from measurement alone (ps4-abi decision-14), `(void)`
    /// from a measured ceiling of 0, the ellipsis, a name that hashes to a measured NID.
    Measured,
    /// A names/ value a ps4-abi decision-18 source backs.
    Sourced,
    /// A names/ value no source backs: a contradiction `ps4-abi check` reports.
    Unsourced,
    /// Nothing says: unspecified arguments, an unnamed parameter.
    Unknown,
}

impl Status {
    /// The mark drawn before a part, so the status reads without colour.
    pub fn mark(self) -> char {
        match self {
            Status::Measured => '◐',
            Status::Sourced => '●',
            Status::Unsourced => '✗',
            Status::Unknown => '○',
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Status::Measured => "measured",
            Status::Sourced => "sourced",
            Status::Unsourced => "unsourced",
            Status::Unknown => "unknown",
        }
    }
}

/// A status is written as its word and its mark, so a front end shows the marks a screen does.
impl serde::Serialize for Status {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut out = s.serialize_struct("Status", 2)?;
        out.serialize_field("word", self.word())?;
        out.serialize_field("mark", &self.mark())?;
        out.end()
    }
}

/// One piece of a declaration.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Part {
    /// As the header spells it; empty for what the header leaves out.
    pub text: String,
    /// ⚠ What a screen shows instead, and nothing ever writes: `arg0` for an unnamed parameter.
    pub shown: Option<String>,
    /// `None` for punctuation.
    pub status: Option<Status>,
}

/// A function's declaration as the generator writes it, part by part.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Declaration {
    pub parts: Vec<Part>,
}

impl Declaration {
    /// The declaration exactly as the header carries it.
    pub fn text(&self) -> String {
        self.parts.iter().map(|p| p.text.as_str()).collect()
    }

    /// As a screen shows it: an unnamed parameter as `argN`.
    pub fn shown(&self) -> String {
        self.parts
            .iter()
            .map(|p| p.shown.as_deref().unwrap_or(&p.text))
            .collect()
    }

    /// As [`Self::shown`], each part with a status after its [`Status::mark`].
    pub fn marked(&self) -> String {
        self.parts.iter().map(Part::marked).collect()
    }

    /// Whether the argument list is unspecified, `sceFoo()`: a declaration that claims nothing
    /// about its arguments, as opposed to a fixed list, `(void)` or a variadic one.
    pub fn is_unspecified(&self) -> bool {
        self.parts
            .iter()
            .skip_while(|p| p.text != "(")
            .nth(1)
            .is_some_and(|p| p.text.is_empty() && p.shown.is_none())
    }

    /// Each parameter as the declaration writes it (`const char *from`), in order, the ellipsis
    /// of a variadic list last; none for `(void)`, and `None` for an unspecified list
    /// ([`Self::is_unspecified`]).
    pub fn params(&self) -> Option<Vec<String>> {
        if self.is_unspecified() {
            return None;
        }
        let inside = self.arguments();
        let mut out: Vec<String> = Vec::new();
        let mut one = String::new();
        for p in inside {
            if p.status.is_none() && p.text == ", " {
                out.push(std::mem::take(&mut one));
            } else {
                one.push_str(&p.text);
            }
        }
        out.push(one);
        if out.len() == 1 && (out[0].is_empty() || out[0] == "void") {
            out.clear();
        }
        Some(out)
    }

    /// As the header declares it in C++ where that differs from C: unspecified arguments, which
    /// C++ spells `f(...)` ([`unspecified`]). `None` for a declaration both spell alike.
    pub fn cxx(&self) -> Option<String> {
        if !self.is_unspecified() {
            return None;
        }
        let name = self.parts.get(2).map_or("", |p| p.text.as_str());
        Some(unspecified_cxx(&self.returns(), name))
    }

    /// Where the parts of its argument list are, its brackets left out.
    fn list(&self) -> std::ops::Range<usize> {
        let bracket =
            |p: &Part, texts: &[&str]| p.status.is_none() && texts.contains(&p.text.as_str());
        let open = self.parts.iter().position(|p| bracket(p, &["("]));
        let from = open.map_or(self.parts.len(), |at| at + 1);
        let rest = &self.parts[from..];
        let close = rest.iter().position(|p| bracket(p, &[");", ")"]));
        from..from + close.unwrap_or(rest.len())
    }

    /// The parts of its argument list, the commas between them with it.
    pub fn arguments(&self) -> &[Part] {
        &self.parts[self.list()]
    }

    /// The type it returns, whole: a returned function pointer stands around the function's name and
    /// list, `void (*f(int a))(int)`.
    pub fn returns(&self) -> String {
        let before = self.parts.first().map_or("", |p| p.text.trim());
        let after = self.parts.get(self.list().end + 1..).unwrap_or_default();
        after
            .iter()
            .filter(|p| p.status.is_some())
            .fold(before.to_string(), |all, p| all + &p.text)
    }
}

impl Part {
    /// As a screen shows it, after its status's [`Status::mark`] if it has one.
    pub fn marked(&self) -> String {
        let shown = self.shown.as_deref().unwrap_or(&self.text);
        let rest = shown.trim_start();
        let gap = &shown[..shown.len() - rest.len()];
        match self.status {
            Some(s) => format!("{gap}{}{rest}", s.mark()),
            None => shown.to_string(),
        }
    }
}

pub(super) fn syntax(text: &str) -> Part {
    Part {
        text: text.into(),
        shown: None,
        status: None,
    }
}

pub(super) fn part(text: &str, status: Status) -> Part {
    Part {
        text: text.into(),
        shown: None,
        status: Some(status),
    }
}

/// A part the header leaves out and a screen shows as `shown`.
pub(super) fn on_screen(shown: String, status: Status) -> Part {
    Part {
        text: String::new(),
        shown: Some(shown),
        status: Some(status),
    }
}

/// What stands around the name in `spelling`, a function pointer: the text before it, a space where a
/// qualifier needs one, and the text after it. `None` for any other type, which `check` refuses
/// where it has a parenthesis.
fn around(spelling: &str) -> Option<(String, &'static str, String)> {
    if !has_signature(spelling) {
        return None;
    }
    let f = FunctionPointer::read(spelling).ok()?;
    let (before, after) = f.around();
    Some((before.to_string(), f.gap(), after.to_string()))
}

/// The parts of a declaration up to its argument list, and those that close it.
fn head(returns: &str, status: Status, name: Part) -> (Vec<Part>, Vec<Part>) {
    match around(returns) {
        Some((before, gap, after)) => (
            vec![part(&before, status), syntax(gap), name, syntax("(")],
            vec![syntax(")"), part(&after, status), syntax(";")],
        ),
        None => (
            vec![part(returns, status), syntax(" "), name, syntax("(")],
            vec![syntax(");")],
        ),
    }
}

/// `spelling name`, as C spells it: an array's count and a function pointer's list after the name, a
/// pointer's stars against the type. An unnamed parameter `i` is `argN` on screen and nothing in the text.
pub(super) fn declarator(
    spelling: &str,
    name: Option<&str>,
    i: usize,
    ty: Status,
    named: Status,
) -> Vec<Part> {
    let spelling = spelling.trim();
    let name = name.filter(|n| !n.is_empty());
    if let Some((mut base, count)) = atlas_shared::types::array(spelling) {
        let mut counts = vec![count];
        while let Some((element, count)) = atlas_shared::types::array(base) {
            base = element;
            counts.push(count);
        }
        let bounds = counts
            .iter()
            .rev()
            .map(|n| format!("[{n}]"))
            .collect::<String>();
        let name = match name {
            Some(n) => part(n, named),
            None => on_screen(format!("arg{i}"), Status::Unknown),
        };
        return vec![part(base.trim(), ty), syntax(" "), name, part(&bounds, ty)];
    }
    if let Some((before, gap, after)) = around(spelling) {
        let after = part(&after, ty);
        return match name {
            Some(n) => vec![part(&before, ty), syntax(gap), part(n, named), after],
            None => vec![
                part(&before, ty),
                on_screen(format!("{gap}arg{i}"), Status::Unknown),
                after,
            ],
        };
    }
    let gap = if spelling.ends_with('*') { "" } else { " " };
    match name {
        Some(n) => vec![part(spelling, ty), syntax(gap), part(n, named)],
        None => vec![
            part(spelling, ty),
            on_screen(format!("{gap}arg{i}"), Status::Unknown),
        ],
    }
}

/// The declaration a names entry gives, over its measurement if there is one. A fixed parameter
/// list, `(void)` among them, is refused where the measurement does not fix it (ps4-abi decision-14's
/// conditions, ps4-abi ABI-97); `sizes` sizes the structures the entry's types may name.
pub(super) fn named_declaration(
    entry: &Value,
    record: Option<&Function>,
    sizes: &(impl atlas_shared::types::TypeSizes + ?Sized),
) -> Result<Declaration, Refused> {
    named_declaration_as(entry, record, sizes, false)
}

/// [`named_declaration`], or with `written` the list exactly as the entry writes it even where it
/// waits for exact arity (ps4-abi ABI-97 option D): what a display may show as the person's, never a header.
pub(super) fn named_declaration_as(
    entry: &Value,
    record: Option<&Function>,
    sizes: &(impl atlas_shared::types::TypeSizes + ?Sized),
    written: bool,
) -> Result<Declaration, Refused> {
    let name = entry["function"].as_str().unwrap_or("");
    let returns = entry["returns"].as_str().unwrap_or("");
    let backed = names::backed_parts("function", entry);
    let chosen = |p: &str| {
        if backed.contains(p) {
            Status::Sourced
        } else {
            Status::Unsourced
        }
    };
    // A measured function's name is the one that hashes to its NID (ps4-abi decision-8).
    let name_status = if record.is_some() {
        Status::Measured
    } else {
        chosen("function")
    };
    let (mut parts, close) = head(returns, chosen("returns"), part(name, name_status));
    let params = entry.get("params").and_then(Value::as_array);
    if let (Some(record), Some(params), false) = (record, params, entry["variadic"] == true) {
        let chosen = names::chosen_arity(entry);
        let (waiting, wrong): (Vec<_>, Vec<_>) = names::not_exact(params, chosen, record, sizes)
            .into_iter()
            .partition(|(code, _)| names::is_pending(code));
        // A list that contradicts the measurement is drawn as written, for a screen to mark: no
        // header carries it, since `ps4-abi check` refuses the file first.
        if !written && wrong.is_empty() && !waiting.is_empty() {
            // Option D: pending, waiting for exact arity. Unspecified, which claims nothing.
            parts.push(part("", Status::Unknown));
            parts.extend(close);
            return Ok(Declaration { parts });
        }
    }
    match (record, params) {
        (Some(_), Some(params)) if params.is_empty() => {
            // (void): every argument register, vector register and stack slot bounded at 0.
            parts.push(part("void", Status::Measured));
        }
        (Some(_), Some(params)) => {
            for (i, p) in params.iter().enumerate() {
                if i > 0 {
                    parts.push(syntax(", "));
                }
                let backed = names::backed_parts("param", p);
                let status = |k: &str| {
                    if backed.contains(k) {
                        Status::Sourced
                    } else {
                        Status::Unsourced
                    }
                };
                parts.extend(declarator(
                    p["type"].as_str().unwrap_or(""),
                    p["name"].as_str(),
                    i,
                    status("type"),
                    status("name"),
                ));
            }
            if entry["variadic"] == true {
                // The ellipsis is measured (ps4-abi ABI-6); the fixed parameters before it are the names file's.
                parts.push(syntax(", "));
                parts.push(part("...", Status::Measured));
            }
        }
        // Nothing measured, or no parameter declared: unspecified, which claims nothing.
        _ => parts.push(part("", Status::Unknown)),
    }
    parts.extend(close);
    Ok(Declaration { parts })
}

/// A declaration from the measurement alone (ps4-abi decision-14): unnamed parameters, `void *` for a
/// measured pointer and `int64_t` for every other integer argument.
pub(super) fn measured_only_declaration(
    name: &str,
    nid: &str,
    record: &Function,
) -> Result<Declaration, Refused> {
    let (returns, _) =
        return_type(record).ok_or_else(|| Refused(format!("{nid}: no return type")))?;
    let count = ceiling_value(record, "arity").unwrap_or(0) as usize;
    let mut parts = vec![
        part(&returns, Status::Measured),
        syntax(" "),
        part(name, Status::Measured),
        syntax("("),
    ];
    if count == 0 {
        parts.push(part("void", Status::Measured));
    }
    for i in 0..count {
        if i > 0 {
            parts.push(syntax(", "));
        }
        let spelling = match param_class(record, i) {
            Some("pointer") => "void *",
            _ => "int64_t",
        };
        parts.extend(declarator(
            spelling,
            None,
            i,
            Status::Measured,
            Status::Unknown,
        ));
    }
    parts.push(syntax(");"));
    Ok(Declaration { parts })
}

/// The declaration of `nid` as a names entry writes it, and whether the header waits (option D):
/// the list a person wrote reaches a display (the decompiler, ps4-abi decision-25) while the header still
/// declares it unspecified. Without a names entry, [`function_declaration`]'s own.
pub fn function_declaration_as_written(
    measured: &Value,
    names_doc: &Map<String, Value>,
    nid: &str,
    known: Option<&str>,
) -> Result<(Declaration, bool), String> {
    let carried = carried_declaration(measured, names_doc, nid, known)?;
    let pending = carried.differs();
    Ok((carried.written, pending))
}

/// The declaration the header carries for a function beside the list its names entry writes, and
/// why the header's claims nothing of its arguments where it does (ATL-54): what the Workbench
/// shows as the header's, and what check holds an entry marked ready to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Carried {
    /// As the header declares it ([`function_declaration`]).
    pub header: Declaration,
    /// As the names entry writes it, the list it waits with included (option D): the header's
    /// own where there is no names entry.
    pub written: Declaration,
    /// Why the header declares unspecified arguments, `sceFoo()`, where it does.
    pub unspecified: Option<String>,
}

impl Carried {
    /// Whether the header declares other than the names entry writes.
    pub fn differs(&self) -> bool {
        self.header.text() != self.written.text()
    }

    /// What the header would write less of than the names entry says, where it would (ATL-61):
    /// an unspecified list, or a declaration other than the entry's. Ready is refused while it
    /// is, and check holds an entry marked ready to it. `None` where the header writes all of it.
    pub fn writes_less(&self) -> Option<WritesLess> {
        let why = match (&self.unspecified, self.differs()) {
            (Some(why), _) => why.clone(),
            (None, true) => "the header declares otherwise".to_string(),
            (None, false) => return None,
        };
        let header = self.header.params().unwrap_or_default();
        let params = self
            .written
            .params()
            .unwrap_or_default()
            .into_iter()
            .enumerate()
            .filter(|(i, p)| header.get(*i) != Some(p))
            .collect();
        Some(WritesLess { params, why })
    }
}

/// What the header leaves out of a names entry (ATL-61, [`Carried::writes_less`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WritesLess {
    /// Each parameter the entry lists and the header does not write, by its index in the list,
    /// as the entry writes it. Empty where the entry lists none either: the header then claims
    /// nothing of the arguments, and the entry no more.
    pub params: Vec<(usize, String)>,
    /// Why, as [`Carried::unspecified`] says it.
    pub why: String,
}

/// [`Carried`] for `nid`: the header's declaration by [`function_declaration`]'s code, the names
/// entry's as written, and why the header's is unspecified. The error says why the header carries
/// none.
pub fn carried_declaration(
    measured: &Value,
    names_doc: &Map<String, Value>,
    nid: &str,
    known: Option<&str>,
) -> Result<Carried, String> {
    let record = record_of(measured, nid);
    let record = record.as_ref();
    let Some(entry) = function_entry_of(names_doc, nid) else {
        let header = function_declaration(measured, names_doc, nid, known)?;
        return Ok(Carried {
            written: header.clone(),
            header,
            unspecified: None,
        });
    };
    let sizes = names::structure_sizes(names_doc, measured);
    let header = named_declaration(entry, record, &sizes).map_err(|r| r.0)?;
    let written = named_declaration_as(entry, record, &sizes, true).map_err(|r| r.0)?;
    let unspecified = header
        .is_unspecified()
        .then(|| match (record, entry["params"].as_array()) {
            (None, _) => "nothing measured it".to_string(),
            (Some(_), None) => "the names entry lists no parameter".to_string(),
            (Some(record), Some(_)) => {
                let waiting: Vec<String> = pending(entry, record, &sizes)
                    .iter()
                    .map(|(code, _)| names::pending_phrase(code, record))
                    .collect();
                if waiting.is_empty() {
                    "nothing fixes the list".to_string()
                } else {
                    format!("waiting for exact arity: {}", waiting.join("; "))
                }
            }
        });
    Ok(Carried {
        header,
        written,
        unspecified,
    })
}

/// The names entry of `nid` in `names_doc`: the one whose name hashes to it.
fn function_entry_of<'d>(names_doc: &'d Map<String, Value>, nid: &str) -> Option<&'d Value> {
    names_doc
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

/// The declaration of `nid` that the header for `measured`'s library carries now, from `names_doc`,
/// or from the measurement alone under `known`, the export's name (ps4libdoc). The error says why
/// the header carries none.
pub fn function_declaration(
    measured: &Value,
    names_doc: &Map<String, Value>,
    nid: &str,
    known: Option<&str>,
) -> Result<Declaration, String> {
    let record = record_of(measured, nid);
    let record = record.as_ref();
    if let Some(entry) = function_entry_of(names_doc, nid) {
        return named_declaration(entry, record, &names::structure_sizes(names_doc, measured))
            .map_err(|r| r.0);
    }
    let record = record.ok_or_else(|| format!("{nid} is not measured and not named"))?;
    let name = known.ok_or("not declared: no names entry, and no known name")?;
    if !identifier(name) {
        return Err(format!("not declared: {name} is not a C identifier"));
    }
    if !names::is_sony_api(name) {
        return Err("not declared here: no sce prefix, libc declares it (decision-17)".into());
    }
    if let Some(why) = not_declarable(record) {
        return Err(format!(
            "not declared from measurement alone: {why} (decision-14)"
        ));
    }
    measured_only_declaration(name, nid, record).map_err(|r| r.0)
}

/// The block the header for `measured`'s library carries for `nid` — its provenance comment and
/// its declaration, with the `/** */` block above it that `docs` and the names give (ps4-abi decision-24) —
/// by the code [`header_text_with`] writes it with, or why the header carries none (ps4-abi doc-5 §3.2,
/// ps4-abi ABI-70). `known` is every export name by NID; `names_path` and `measured_path` are as
/// [`input_path`] spells them. In ASCII, as the header spells it ([`crate::ascii::plain`]).
#[allow(clippy::too_many_arguments)]
pub fn function_block(
    measured: &Value,
    names_doc: &Map<String, Value>,
    headers: &dyn names::HeaderMembers,
    nid: &str,
    known: &BTreeMap<String, String>,
    names_path: &str,
    measured_path: &str,
    docs: Option<&atlas_external::freebsd_doc::Docs>,
) -> Result<Vec<String>, String> {
    block_lines(
        measured,
        names_doc,
        headers,
        nid,
        known,
        names_path,
        measured_path,
        docs,
    )
    .map(|lines| lines.iter().map(|l| crate::ascii::plain(l)).collect())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn block_lines(
    measured: &Value,
    names_doc: &Map<String, Value>,
    headers: &dyn names::HeaderMembers,
    nid: &str,
    known: &BTreeMap<String, String>,
    names_path: &str,
    measured_path: &str,
    docs: Option<&atlas_external::freebsd_doc::Docs>,
) -> Result<Vec<String>, String> {
    let entry = names_doc
        .get("functions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|e| {
            e["function"]
                .as_str()
                .is_some_and(|n| atlas_shared::nid(n) == nid)
        });
    if let Some(entry) = entry {
        return named_block(
            entry,
            names_doc,
            headers,
            nid,
            measured,
            &names::structure_sizes(names_doc, measured),
            names_path,
            measured_path,
            &header_library(names_doc, measured),
            known,
            docs,
        )
        .map(|(lines, _)| lines)
        .map_err(|r| r.0);
    }
    let own = known.get(nid).map(String::as_str);
    // The same refusals as the declaration's, which are measured_section's conditions.
    function_declaration(measured, names_doc, nid, own)?;
    let record = record_of(measured, nid).ok_or_else(|| format!("{nid} is not measured"))?;
    let name = own.ok_or("not declared: no names entry, and no known name")?;
    alone_block(name, nid, &record, measured, known, docs)
        .map(|(lines, _)| lines)
        .map_err(|r| r.0)
}

/// The provenance comment [`function_block`] writes above `nid`'s declaration, unwrapped: what a
/// manual page's PROVENANCE lists (ps4-abi decision-33). The error says why the header carries none.
pub fn function_provenance_of(
    measured: &Value,
    names_doc: &Map<String, Value>,
    nid: &str,
    known: &BTreeMap<String, String>,
    names_path: &str,
    measured_path: &str,
) -> Result<Provenance, String> {
    let entry = names_doc
        .get("functions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|e| {
            e["function"]
                .as_str()
                .is_some_and(|n| atlas_shared::nid(n) == nid)
        });
    if let Some(entry) = entry {
        let mut provenance = function_provenance(
            entry,
            measured,
            &names::structure_sizes(names_doc, measured),
            names_path,
            measured_path,
        )
        .map_err(|r| r.0)?;
        // decision-20: an entry taken from the other platform says so, its sources kept as they are.
        if let Some(from) = entry["from"]
            .as_str()
            .and_then(crate::platform::Target::of_platform)
        {
            provenance.sentences.insert(
                0,
                format!(
                    "The entry is taken from {}'s (from: \"{}\"), its sources as they are there.",
                    from.os, from.platform
                ),
            );
        }
        return Ok(provenance);
    }
    let own = known.get(nid).map(String::as_str);
    function_declaration(measured, names_doc, nid, own)?;
    let record = record_of(measured, nid).ok_or_else(|| format!("{nid} is not measured"))?;
    let name = own.ok_or("not declared: no names entry, and no known name")?;
    measured_provenance(name, nid, &record, measured).map_err(|r| r.0)
}

/// A declaration's provenance before it is placed: its first line, each sentence of it, and the
/// lines after it, the declaration or the `#ifdef` pair of one. The header carries only a link to
/// the evidence and [`Self::note`] (ATL-34); the manual page's EVIDENCE and the site's list the
/// sentences (ps4-abi decision-33, ABI-141).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Provenance {
    pub head: String,
    pub sentences: Vec<String>,
    pub after: Vec<String>,
    /// Where the prototype claims more than the measurement proves, one line (ATL-34): an arity no
    /// caller bounds, or a return type no measurement supports.
    pub note: Option<String>,
    /// Whether the function is measured, so its evidence is on the site: an unmeasured one is
    /// declared `sceFoo()` with no comment.
    pub measured: bool,
}

impl Provenance {
    /// As the header for `library` carries it (ATL-34): the evidence link, the note, the declaration.
    pub fn lines(self, target: crate::platform::Target, library: &str, name: &str) -> Vec<String> {
        let mut out = Vec::new();
        if self.measured {
            out.push(format!(
                "/* evidence: {} */",
                crate::reader::evidence_url(target, library, name)
            ));
        }
        if let Some(note) = self.note {
            out.push(format!("/* {note} */"));
        }
        out.extend(self.after);
        out
    }

    /// The comment the header carried before ATL-34, wrapped: what [`Self::sentences`] hold.
    pub fn comment(&self) -> Vec<String> {
        let mut out = vec![self.head.clone()];
        for s in &self.sentences {
            out.extend(wrap(s, 108, " * "));
        }
        out.push(" */".into());
        out
    }
}

/// What the callers show of a return type that stands on a reading ([`names::return_by_reading`]).
/// ⚠ Also true where no caller was measured, which is why it never says that the callers show it.
const UNREAD: &str = "no measured caller reads it";

/// What the return type of `entry` rests on where a reading of the code gives it over a measured
/// write of rax of another width ([`names::return_by_reading`]): in short, for the header's note,
/// and as a sentence of the evidence, with the write's basis. ⚠ Neither says that the measurement
/// supports the type.
fn read_return(
    entry: &Value,
    record: &Function,
    sizes: &(impl atlas_shared::types::TypeSizes + ?Sized),
) -> Option<(String, String)> {
    let names::ReturnByReading { claim, basis } = names::return_by_reading(entry, record, sizes)?;
    Some(match claim {
        names::ReadReturn::Void => (
            format!(
                "return type void: a reading of the code, over a measured write of rax; {UNREAD}"
            ),
            format!(
                "return void by a reading of the code, over the measured write of rax: {basis}. \
                 {UNREAD}."
            ),
        ),
        names::ReadReturn::Wider { bits, written } => {
            let returns = entry["returns"].as_str().unwrap_or("").trim();
            // A float or a double comes back in xmm0: the write of rax is no part of it.
            if names::is_vector(returns) {
                return Some((
                    format!("return type {returns}: a reading of the code, returned in xmm0"),
                    format!(
                        "return {returns}, {bits} bits, by a reading of the code, returned in \
                         xmm0; the measured write of rax says nothing of it: {basis}. {UNREAD}."
                    ),
                ));
            }
            (
                format!(
                    "return type {returns}: a reading of the code, wider than the measured \
                     {written}-bit write of rax; {UNREAD}"
                ),
                format!(
                    "return {returns}, {bits} bits, by a reading of the code; the measured write \
                     of rax is {written} bits wide and does not support it: {basis}. {UNREAD}."
                ),
            )
        }
    })
}

/// The one-line note over a named declaration (ATL-34): what its prototype claims beyond the
/// measurement. `fixed`: whether the list is declared, rather than unspecified.
pub fn claim_note(
    entry: &Value,
    record: &Function,
    sizes: &(impl atlas_shared::types::TypeSizes + ?Sized),
    fixed: bool,
) -> Option<String> {
    let mut notes = Vec::new();
    if let Some(n) = names::fixed_before_ellipsis(entry, record).filter(|_| fixed) {
        notes.push(format!(
            "{n} parameter(s) before the ellipsis: a reading, not measured"
        ));
    }
    if fixed && entry["variadic"] != true {
        let arity = record.arity.as_ref();
        // The floor a choice is held to, and beside it the one only FreeBSD's table gives.
        let floor = names::floor_of(record, "arity").unwrap_or(0);
        let table = names::table_floor_words(record);
        let ceiling = arity.and_then(|a| a.ceiling.as_ref()).map(|c| c.value);
        match (ceiling, names::chosen_arity(entry)) {
            // atl-107.57: past the registers, the stack's bounds are what holds the choice.
            (_, Some(n)) if n > names::MAX_INTEGER_ARITY => notes.push(format!(
                "arity {n}, {} on the stack: a person's choice; {}",
                names::stack_arguments(n, 0),
                names::stack_basis(record)
            )),
            // A count chosen with no ceiling is the person's, said as such, never "≥0" beside it.
            (None, Some(n)) => {
                notes.push(format!("arity {n}: a person's choice; no caller bounds it{table}"))
            }
            (None, None) => notes.push(format!("arity ≥{floor}: no caller bounds it{table}")),
            (Some(c), Some(n)) if floor < c => notes.push(format!(
                "arity {n}: a person's choice within the measured floor {floor} .. ceiling {c}{table}"
            )),
            // The code and its callers agree, and only FreeBSD's table says more.
            (Some(c), Some(n)) if names::table_floor(record).is_some_and(|t| t > c) => {
                notes.push(format!(
                    "arity {n}: a person's choice, the measured floor and ceiling{table}"
                ))
            }
            _ => {}
        }
        if let Some(what) = list_bounds(entry, record, sizes) {
            notes.push(match names::chosen_arity(entry) {
                // ATL-78: the count chosen, 0, says no argument of any kind.
                Some(0) => format!("no {what} argument: the chosen count 0's, not measured"),
                _ => format!("no {what} argument: the chosen parameter list's, not measured"),
            });
        }
    }
    if measured_return(record).is_none() {
        let returns = entry["returns"].as_str().unwrap_or("");
        notes.push(format!("return type {returns}: no measurement supports it"));
    } else if let Some((note, _)) = read_return(entry, record, sizes) {
        notes.push(note);
    }
    (!notes.is_empty()).then(|| notes.join("; "))
}

/// The kinds of argument `entry`'s chosen parameter list says there are none of, where the
/// measurement of `record` leaves that open (decision-15, [`names::list_settles`]), in words:
/// `float or stack`, `float`, `stack`, or `None`. Never `stack` where the list puts one there.
pub fn list_bounds(
    entry: &Value,
    record: &Function,
    sizes: &(impl atlas_shared::types::TypeSizes + ?Sized),
) -> Option<&'static str> {
    let params = entry["params"].as_array()?;
    if entry["variadic"] == true {
        return None;
    }
    let list = names::list_settles(params, names::chosen_arity(entry), sizes);
    let open = |key: &str| {
        let bounds = names::bounds_of(record, key);
        let floor = bounds.and_then(|b| b.floor.as_ref()).map(|f| f.value);
        match bounds.and_then(|b| b.ceiling.as_ref()).map(|c| c.value) {
            None => true,
            Some(0) => false,
            Some(c) => floor != Some(c),
        }
    };
    match (
        list.float && open("float_arity"),
        list.stack && params.len() as u64 <= names::MAX_INTEGER_ARITY && open("stack_arity"),
    ) {
        (true, true) => Some("float or stack"),
        (true, false) => Some("float"),
        (false, true) => Some("stack"),
        (false, false) => None,
    }
}

pub(super) fn function_text(
    entry: &Value,
    measured: &Value,
    sizes: &(impl atlas_shared::types::TypeSizes + ?Sized),
    names_path: &str,
    measured_path: &str,
    library: &str,
) -> Result<Vec<String>, Refused> {
    let name = entry["function"].as_str().unwrap_or("");
    function_provenance(entry, measured, sizes, names_path, measured_path)
        .map(|p| p.lines(crate::platform::Target::of(measured), library, name))
}

pub(super) fn function_provenance(
    entry: &Value,
    measured: &Value,
    sizes: &(impl atlas_shared::types::TypeSizes + ?Sized),
    names_path: &str,
    measured_path: &str,
) -> Result<Provenance, Refused> {
    let name = entry["function"].as_str().unwrap_or("");
    let returns = entry["returns"].as_str().unwrap_or("");
    let nid = atlas_shared::nid(name);
    let head = format!("/* {name} — NID {nid}.");
    let mut lines: Vec<String> = Vec::new();
    let w = |s: String| [s];
    if let Some(line) = ready_line(entry, names_path) {
        lines.extend(w(line));
    }

    let Some(record) = record_of(measured, &nid) else {
        lines.extend(w(format!(
            "NOT MEASURED: nothing in the measurements of this library is {nid}. The declaration \
             below makes no claim about its arguments."
        )));
        lines.extend(w(format!(
            "The name is a choice from {names_path} and is verified against the image only by its \
             NID, which nothing here measured."
        )));
        return Ok(Provenance {
            head,
            sentences: lines,
            after: unspecified(returns, name, &named_declaration(entry, None, sizes)?),
            note: None,
            measured: false,
        });
    };

    let record = &record;
    let read = read_return(entry, record, sizes).map(|(_, sentence)| sentence);
    lines.extend(measured_sentences(
        &nid,
        record,
        measured,
        measured_path,
        read,
    )?);

    let Some(params) = entry.get("params").and_then(Value::as_array) else {
        lines.extend(w(
            "⚠ No parameter is declared, and that is deliberate: this prototype has \
                        UNSPECIFIED arguments and claims nothing about them. It is not (void), \
                        which would claim there are none."
                .into(),
        ));
        for s in names::describe_published_sources(entry) {
            lines.extend(w(format!("source of the {s}")));
        }
        return Ok(Provenance {
            head,
            sentences: lines,
            after: unspecified(
                returns,
                name,
                &named_declaration(entry, Some(record), sizes)?,
            ),
            note: claim_note(entry, record, sizes, false),
            measured: true,
        });
    };

    if entry["unsure"] == true {
        lines.extend(w(
            "⚠ UNSURE: the person who wrote this declaration marked the whole of it \
                        as a guess."
                .into(),
        ));
    }
    lines.extend(w(format!(
        "⚠ Every parameter name and type below, and the return type, are choices from \
         {names_path}. Nothing here measures a name or a return type."
    )));
    for s in names::describe_published_sources(entry) {
        lines.extend(w(format!("source of the {s}")));
    }
    for (i, param) in params.iter().enumerate() {
        let mut marks = Vec::new();
        if param["unsure"] == true {
            marks.push("⚠ UNSURE: this type is a guess and may be wrong".to_string());
        }
        if let Some(note) = param["note"].as_str().filter(|n| !n.is_empty()) {
            marks.push(note.to_string());
        }
        marks.extend(
            names::describe_published_sources(param)
                .into_iter()
                .map(|s| format!("source of the {s}")),
        );
        if !marks.is_empty() {
            lines.extend(w(format!(
                "param {i} ({}): {}",
                param["name"].as_str().unwrap_or("unnamed"),
                marks.join("; ")
            )));
        }
    }
    if let Some(n) = names::fixed_before_ellipsis(entry, record) {
        lines.extend(w(format!(
            "The {n} parameter(s) before the ellipsis are a reading, by their sources above. No \
             measurement gives their number: a variadic function saves its argument registers \
             whether they carry arguments or not."
        )));
    }
    if let Some(n) = names::chosen_arity(entry) {
        // ps4-abi decision-39: the person's number, beside the bounds recorded above, never over them.
        let within = if n > names::MAX_INTEGER_ARITY {
            format!(
                "{} of them in registers, which the measured {} counts alone, so it does not fix \
                 the number",
                names::MAX_INTEGER_ARITY,
                names::bounds_phrase(record)
            )
        } else {
            format!(
                "within the measured {}, which do not fix the number alone",
                names::bounds_phrase(record)
            )
        };
        lines.extend(w(format!(
            "⚠ ARITY CHOSEN BY A PERSON: {names_path} gives {n} integer argument(s), {within}. \
             The list below is declared on that choice (decision-39); the bounds above stay the \
             measurement."
        )));
        for s in names::describe_published_sources(&entry["arity"]) {
            lines.extend(w(format!("source of the {s}")));
        }
        if n > names::MAX_INTEGER_ARITY {
            lines.extend(w(format!(
                "{} of them on the stack, one eightbyte each, from the seventh integer argument \
                 on: {}, and the number rests on the arity's source (orbatlas decision-15).",
                names::stack_arguments(n, 0),
                names::stack_basis(record)
            )));
        }
        if let Some(what) = list_bounds(entry, record, sizes) {
            // decision-15: the bounds the list settles are the person's, never a measurement's.
            lines.extend(w(if n == 0 {
                // ATL-78: 0 chosen is a reading that the function takes no argument of any kind.
                format!(
                    "No {what} argument: this follows from the argument count chosen, 0, a \
                     person's reading that the function takes no argument, not from a \
                     measurement (orbatlas decision-15)."
                )
            } else {
                format!(
                    "No {what} argument: this follows from the parameter list chosen with the \
                     arity, every parameter an integer or a pointer with a sourced type, not from \
                     a measurement (orbatlas decision-15)."
                )
            }));
        }
    }
    let waiting = pending(entry, record, sizes);
    if !waiting.is_empty() {
        // Option D (ps4-abi ABI-97): the person's list is kept in names/ and shown here, and the
        // declaration claims nothing until the measurement fixes the list.
        lines.extend(w(format!(
            "⚠ PENDING, waiting for exact arity: {names_path} proposes {name}({}), and the \
             declaration below has UNSPECIFIED arguments until the measurement fixes that list. \
             Missing: {}. Once measured, it is declared exactly with no edit to {names_path}.",
            proposed(params),
            waiting
                .iter()
                .map(|(code, _)| names::pending_phrase(code, record))
                .collect::<Vec<_>>()
                .join("; ")
        )));
        return Ok(Provenance {
            head,
            sentences: lines,
            after: unspecified(
                returns,
                name,
                &named_declaration(entry, Some(record), sizes)?,
            ),
            note: claim_note(entry, record, sizes, false),
            measured: true,
        });
    }
    Ok(Provenance {
        head,
        sentences: lines,
        after: vec![named_declaration(entry, Some(record), sizes)?.text()],
        note: claim_note(entry, record, sizes, true),
        measured: true,
    })
}

/// What the measurement of `record` says, a sentence each, as a named declaration's provenance
/// comment carries it: the integer, float and stack bounds with their methods, the variadic and
/// thin-wrapper verdicts, the syscall a stub makes, the return width, what was not established, the SDK gates, and the image
/// and tasks it all rests on. `read`: the sentence of [`read_return`] on the entry, where its return
/// type stands on a reading over a measured write of rax, so no width is held to.
pub(super) fn measured_sentences(
    nid: &str,
    record: &Function,
    measured: &Value,
    measured_path: &str,
    read: Option<String>,
) -> Result<Vec<String>, Refused> {
    let mut lines: Vec<String> = Vec::new();
    let w = |s: String| [s];
    let arity = record.arity.as_ref();
    let floor = arity.and_then(|a| a.floor.as_ref());
    let ceiling = arity.and_then(|a| a.ceiling.as_ref());
    let mut tasks = BTreeSet::new();
    if let Some(floor) = floor {
        let (method, task) = fact(
            &format!("{nid}.arity.floor"),
            Some(&floor.basis),
            "the arity floor",
        )?;
        tasks.insert(task);
        lines.extend(w(format!(
            "arity floor {} — {}.",
            floor.value,
            said(&floor.basis.source)
        )));
        lines.extend(w(format!("floor method: {method}")));
        lines.extend(w(format!("floor assumes: {}", said(&floor.basis.assumes))));
        if let Some(line) = kernel_table_line(floor) {
            tasks.insert("ABI-89".to_string());
            lines.extend(w(line));
        }
        if let Some(line) = through_memory_line(floor) {
            tasks.insert("ABI-125".to_string());
            lines.extend(w(line));
        }
        if let Some(line) = through_operands_line(floor) {
            tasks.insert("ABI-130".to_string());
            lines.extend(w(line));
        }
        if let Some(line) = answered_calls_line(floor) {
            tasks.insert("ABI-144".to_string());
            lines.extend(w(line));
        }
    }
    if let Some(ceiling) = ceiling {
        let (method, task) = fact(
            &format!("{nid}.arity.ceiling"),
            Some(&ceiling.basis),
            "the arity ceiling",
        )?;
        tasks.insert(task);
        lines.extend(w(format!(
            "arity ceiling {} — {}, from {} call site(s): {}.",
            ceiling.value,
            said(&ceiling.basis.source),
            ceiling.callers.len(),
            ceiling.callers.join(", ")
        )));
        lines.extend(w(format!("ceiling method: {method}")));
        lines.extend(w(format!(
            "ceiling assumes: {}",
            said(&ceiling.basis.assumes)
        )));
    }
    // The vector and stack arguments, which a fixed parameter list rests on too (ps4-abi ABI-97).
    for (key, what) in [("float_arity", "float"), ("stack_arity", "stack")] {
        let bounds = names::bounds_of(record, key);
        let floor = bounds
            .and_then(|b| b.floor.as_ref())
            .map(|f| (f.value, &f.basis));
        let ceiling = bounds
            .and_then(|b| b.ceiling.as_ref())
            .map(|c| (c.value, &c.basis));
        for (bound, fact_value) in [("floor", floor), ("ceiling", ceiling)] {
            let Some((value, basis)) = fact_value else {
                continue;
            };
            let (method, task) = fact(
                &format!("{nid}.{key}.{bound}"),
                Some(basis),
                &format!("the {what} {bound}"),
            )?;
            tasks.insert(task);
            lines.extend(w(format!(
                "{what} {bound} {value} — {}.",
                said(&basis.source)
            )));
            lines.extend(w(format!("{what} {bound} method: {method}")));
        }
    }
    if let Some(verdict) = &record.variadic {
        let (method, task) = attributed(
            &format!("{nid}.variadic"),
            verdict.method.as_deref(),
            verdict.task.as_deref(),
            "the variadic verdict",
        )?;
        let yes = if verdict.value { "YES" } else { "no" };
        lines.extend(w(format!("variadic: {yes}.")));
        lines.extend(w(format!("variadic method: {method}")));
        tasks.insert(task);
    }
    if let Some(wrapper) = &record.wrapper {
        let (method, task) = fact(
            &format!("{nid}.wrapper"),
            Some(&wrapper.basis),
            "the thin-wrapper verdict",
        )?;
        let pins: Vec<Pin> = model::read(&measured["pins"]).unwrap_or_default();
        let commit = pins
            .iter()
            .find(|p| p.name == "freebsd/sys/kern/syscalls.master")
            .map_or_else(
                || "an unpinned table".to_string(),
                |p| format!("FreeBSD {}", said(&p.revision)),
            );
        if wrapper.value == Some(true) {
            lines.extend(w(format!(
                "thin wrapper: YES, over syscall {} as sys/kern/syscalls.master at {commit} numbers \
                 it — one syscall, every argument unmoved, floor equal to its arity.",
                wrapper
                    .syscall
                    .flatten()
                    .map_or_else(|| "null".to_string(), |n| n.to_string())
            )));
        } else {
            let failing = wrapper.failing.clone().unwrap_or_default();
            lines.extend(w(format!("thin wrapper: no — {}.", failing.join("; "))));
        }
        lines.extend(w(format!("wrapper method: {method}")));
        lines.extend(w(format!(
            "wrapper assumes: {}",
            said(&wrapper.basis.assumes)
        )));
        tasks.insert(task);
    }
    lines.extend(syscall_stub_lines(nid, record, &mut tasks)?);
    // The return width the names entry's return type is held to (ps4-abi ABI-97), where one is established.
    if let Some(sentence) = read {
        lines.extend(w(sentence));
    } else if let Some((_, basis)) = measured_return(record) {
        lines.extend(w(format!("return width held to: {basis}.")));
    }
    let not_established = record.not_established.as_ref();
    for key in ["arity", "ceiling", "variadic", "end"] {
        if let Some(value) = not_established.and_then(|n| n.get(key)) {
            lines.extend(w(format!("not established — {key}: {}", text(value))));
        }
    }
    if let Some(gate) = gate_lines(record) {
        tasks.insert("ABI-112".to_string());
        lines.extend(gate.into_iter().flat_map(w));
    }
    let attribution = if tasks.is_empty() {
        format!(
            "no fact of this declaration is measured; the absences above are what the run \
             recorded in {measured_path} did not establish"
        )
    } else {
        tasks.into_iter().collect::<Vec<_>>().join(", ")
    };
    lines.extend(w(format!(
        "{}. {attribution}.",
        image_line_of(measured, record.only_in.as_deref())
    )));
    Ok(lines)
}

/// What keeps a names entry's fixed list, `(void)` among them, pending (ps4-abi ABI-97, option D): each
/// bound the measurement has not yet given, as a code and a sentence. Empty for an exact list, a
/// variadic one, or an entry with no `params`.
pub fn pending(
    entry: &Value,
    record: &impl FunctionRecord,
    sizes: &(impl atlas_shared::types::TypeSizes + ?Sized),
) -> Vec<(&'static str, String)> {
    match entry["params"].as_array() {
        Some(params) if entry["variadic"] != true => {
            names::not_exact(params, names::chosen_arity(entry), record, sizes)
                .into_iter()
                .filter(|(code, _)| names::is_pending(code))
                .collect()
        }
        _ => Vec::new(),
    }
}

/// A names entry's parameter list as C spells it: `void *, uint32_t *`, `char *from`, or `void`.
pub fn proposed(params: &[Value]) -> String {
    if params.is_empty() {
        return "void".into();
    }
    params
        .iter()
        .enumerate()
        .map(|(i, p)| {
            Declaration {
                parts: declarator(
                    p["type"].as_str().unwrap_or(""),
                    p["name"].as_str(),
                    i,
                    Status::Sourced,
                    Status::Sourced,
                ),
            }
            .text()
        })
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod array_tests {
    use super::*;

    #[test]
    fn nested_array_parameters_keep_dimensions_after_named_or_unnamed_identifiers() {
        let declared = |ty, name| {
            Declaration {
                parts: declarator(ty, name, 0, Status::Sourced, Status::Sourced),
            }
            .text()
        };
        assert_eq!(
            "uint32_t matrix[2][3]",
            declared("uint32_t [2][3]", Some("matrix"))
        );
        assert_eq!("uint32_t [2][3]", declared("uint32_t [2][3]", None));
        assert_eq!("uint32_t matrix", declared("uint32_t", Some("matrix")));
        assert_ne!(
            declared("uint32_t [2][3]", Some("matrix")),
            declared("uint32_t [3][2]", Some("matrix"))
        );
    }
}
