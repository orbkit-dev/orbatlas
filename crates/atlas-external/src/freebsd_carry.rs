// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Sections of FreeBSD's page carried into a Sony function's manual page (ps4-abi decision-40): the page
//! matched to the function, by measurement ([`crate::freebsd_doc::Docs::describe`], ps4-abi decision-24's
//! match) or by a person (`freebsd_page` in names/), and the sections a person chose to carry
//! (`carry`). names/ holds only the choice; the text is transposed into
//! `external/freebsd-man/sections/` from the pinned tree ([`transpose`]) and read back from there.
//!
//! ⚠ What the measurement contradicts is refused ([`section_faults`]): RETURN VALUES where SCE's
//! errno conversion is measured, and a section naming (`.Fa`) a parameter the entry does not have.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Serialize;
use serde_json::Value;

use crate::freebsd_doc::{Description, Docs, Freebsd, DIR};

/// The sections that may be carried, in the order a page has them.
pub const SECTIONS: &[&str] = &["DESCRIPTION", "RETURN VALUES", "ERRORS"];
/// `freebsd_page: none`: no page is the function's, the automatic match removed.
pub const NONE: &str = "none";
/// Where the transposed sections live under [`DIR`].
pub const SUBDIR: &str = "sections";

/// What names/ says of the function's FreeBSD page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chosen<'a> {
    /// Nothing: the automatic match stands.
    Absent,
    /// `none`: no page.
    None,
    /// `name(section)`.
    Page(&'a str, &'a str),
    /// Neither: `names::check` reports it.
    Bad,
}

/// What `entry` (a names entry) says of its FreeBSD page.
pub fn chosen(entry: Option<&Value>) -> Chosen<'_> {
    match entry.map(|e| &e["freebsd_page"]) {
        None | Some(Value::Null) => Chosen::Absent,
        Some(Value::String(s)) if s == NONE => Chosen::None,
        Some(Value::String(s)) => match crate::page_ref(s) {
            Some((n, sec)) => Chosen::Page(n, sec),
            None => Chosen::Bad,
        },
        Some(_) => Chosen::Bad,
    }
}

/// One section `carry` names, and the ids of its paragraphs chosen ([`Paragraph`]); or, ERRORS of
/// an errno-wrapper, its entries chosen by their keys ([`ErrorItem`], orbatlas decision-17).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Carry<'a> {
    pub section: &'a str,
    pub paragraphs: Vec<&'a str>,
    pub errors: Vec<&'a str>,
}

impl Carry<'_> {
    /// How many paragraphs, or ERRORS' entries, it chooses.
    pub fn chosen(&self) -> usize {
        self.paragraphs.len() + self.errors.len()
    }
}

/// The sections `entry` carries, as written: `carry: [{"section": ..., "paragraphs": [...]}]`, or
/// `{"section": "ERRORS", "errors": [...]}`.
pub fn carry(entry: Option<&Value>) -> Vec<Carry<'_>> {
    entry
        .and_then(|e| e["carry"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|c| {
            let list = |k: &str| -> Vec<&str> {
                c[k].as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .collect()
            };
            Some(Carry {
                section: c["section"].as_str()?,
                paragraphs: list("paragraphs"),
                errors: list("errors"),
            })
        })
        .collect()
}

/// The page a function is matched to, and how.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Match {
    /// The page's function name, and its section: `unlink`, `2`.
    pub name: String,
    pub section: String,
    /// The page, relative to its tree: `lib/libc/sys/unlink.2`.
    pub page: String,
    /// The tree's full commit, and its label, `FreeBSD 11 @ 5ed7eb0d97ba`.
    pub commit: String,
    pub label: String,
    /// A person matched it (`freebsd_page`), rather than the measurement.
    pub by_person: bool,
    /// How: the automatic match's reason, or that a person chose it.
    pub how: String,
}

impl Match {
    /// `unlink(2)`.
    pub fn reference(&self) -> String {
        format!("{}({})", self.name, self.section)
    }

    fn short(&self) -> &str {
        self.commit.get(..12).unwrap_or(&self.commit)
    }

    /// Its transposed file, under [`DIR`]: `sections/5ed7eb0d97ba/lib/libc/sys/unlink.2`.
    pub fn file(&self) -> String {
        format!("{SUBDIR}/{}/{}", self.short(), self.page)
    }

    /// The sentence after every carried section's text: whose the `paragraphs` paragraphs above it
    /// are (those carried, not Sony's own text before them), from which page at which commit, and
    /// how the page was matched (ps4-abi decision-40). The text comes first, its origin below it.
    /// `licence_file` is the manual pages' file of FreeBSD's notices, under `man/`. A manual page
    /// states facts, not how they were learned: the task a match's way names (`(ABI-43)`) is the
    /// evidence's, and left out here ([`without_tasks`]).
    pub fn origin(&self, licence_file: &str, paragraphs: usize) -> String {
        self.origin_of(licence_file, paragraphs, ("paragraph", "paragraphs"))
    }

    /// As [`Match::origin`], naming what is counted by `noun`, singular and plural: the entries of
    /// an errno-wrapper's ERRORS (orbatlas decision-17).
    pub fn origin_of(&self, licence_file: &str, paragraphs: usize, noun: (&str, &str)) -> String {
        let how = if self.by_person {
            "matched to the function by a person in names/".to_string()
        } else {
            format!(
                "matched to the function by measurement ({})",
                without_tasks(&self.how)
            )
        };
        let (whose, they) = match paragraphs {
            1 => (format!("The {} above is", noun.0), "It describes"),
            n => (
                format!("The {} {} above are", count(n), noun.1),
                "They describe",
            ),
        };
        format!(
            "{whose} FreeBSD's, from its page {} ({}) at {}, {how}. {they} FreeBSD's function; \
             Sony's behaviour is not measured. Its notice is in man/{}.",
            self.reference(),
            self.page,
            self.short(),
            licence_file
        )
    }
}

impl Match {
    /// The origin below an errno-wrapper's ERRORS (decision-17; owner, 2026-10-10: facts, not
    /// history): whose the `n` entries or paragraphs (`noun`) are, from which page at which
    /// commit, where its notice is, and that which of them the console returns is not measured.
    pub fn errors_origin(&self, licence_file: &str, n: usize, noun: (&str, &str)) -> String {
        let whose = match n {
            1 => format!("The {} above is", noun.0),
            n => format!("The {} {} above are", count(n), noun.1),
        };
        format!(
            "{whose} FreeBSD's, from {} at {}; its notice is in man/{licence_file}. Which of \
             them the console returns is not measured.",
            self.reference(),
            self.short(),
        )
    }
}

/// `n` in words to ten, in figures above.
fn count(n: usize) -> String {
    const WORDS: [&str; 11] = [
        "no", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
    ];
    WORDS
        .get(n)
        .map_or_else(|| n.to_string(), |w| (*w).to_string())
}

/// `how`, a match's way as [`crate::freebsd_man::freebsd_name`] gives it, without the ps4-abi tasks
/// it names: ` (ABI-43)` and `, ABI-75` are taken out, the rest kept as it is.
pub fn without_tasks(how: &str) -> String {
    let mut out = how.to_string();
    while let Some((start, end)) = task_at(&out) {
        out.replace_range(start..end, "");
    }
    out
}

/// The first task [`without_tasks`] takes out of `s`, as the byte range to remove.
fn task_at(s: &str) -> Option<(usize, usize)> {
    let mut from = 0;
    while let Some(i) = s[from..].find("ABI-").map(|i| from + i) {
        let digits = s[i + 4..].bytes().take_while(u8::is_ascii_digit).count();
        let end = i + 4 + digits;
        if digits > 0 {
            if s[..i].ends_with(" (") && s[end..].starts_with(')') {
                return Some((i - 2, end + 1));
            }
            if s[..i].ends_with(", ") {
                return Some((i - 2, end));
            }
        }
        from = end;
    }
    None
}

/// The page `nid` is matched to: the person's `freebsd_page` in `entry`, else the automatic match
/// of `record` as the header's doc block has it ([`Docs::describe`]); `None` for `none`, or where
/// neither gives one. `known` is a NID's export name.
pub fn matched(
    docs: &Docs,
    nid: &str,
    record: Option<&Value>,
    entry: Option<&Value>,
    known: &dyn Fn(&str) -> Option<String>,
) -> Option<Match> {
    match chosen(entry) {
        Chosen::None | Chosen::Bad => None,
        Chosen::Page(name, section) => docs.trees.iter().find_map(|tree| {
            let paths = crate::freebsd_doc::page_paths(tree, name, section);
            let own = paths
                .iter()
                .find(|p| p.file_stem().is_some_and(|s| s.to_string_lossy() == name));
            let path = own.or(paths.first())?;
            Some(Match {
                name: name.to_string(),
                section: section.to_string(),
                page: path
                    .strip_prefix(&tree.dir)
                    .unwrap_or(path)
                    .to_string_lossy()
                    .into_owned(),
                commit: tree.commit.clone(),
                label: tree.label.clone(),
                by_person: true,
                how: "a person (names/)".into(),
            })
        }),
        Chosen::Absent => {
            let written = entry.and_then(|e| e["function"].as_str());
            let f = docs.describe(nid, record?, written, known)?;
            let d = f.description;
            let label = docs
                .trees
                .iter()
                .find(|t| t.commit == d.commit)
                .map(|t| t.label.clone())
                .unwrap_or_default();
            Some(Match {
                name: d.name,
                section: d.section,
                page: d.page,
                commit: d.commit,
                label,
                by_person: false,
                how: f.how,
            })
        }
    }
}

// --- the text -------------------------------------------------------------------------------------

/// One paragraph of a section: its lines, split at a `.Pp` outside any list or display, a list kept
/// with the paragraph that introduces it; and its id, the first 8 hex digits of the sha256 of its
/// lines joined by newlines. The id is what names/ records (ps4-abi decision-40): it survives an edit of
/// every other paragraph, and an edit of this one makes the choice refused, never silently changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Paragraph {
    pub id: String,
    pub lines: Vec<String>,
}

/// The id of a paragraph of `lines` ([`Paragraph`]).
pub fn paragraph_id(lines: &[String]) -> String {
    let mut id = atlas_shared::sha256(lines.join("\n").as_bytes());
    id.truncate(8);
    id
}

/// Whether `s` is spelled as a paragraph's id: 8 lowercase hex digits.
pub fn is_paragraph_id(s: &str) -> bool {
    s.len() == 8
        && s.chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
}

/// A section's lines as its paragraphs.
pub fn paragraphs(lines: &[String]) -> Vec<Paragraph> {
    let mut out = Vec::new();
    let mut current: Vec<String> = Vec::new();
    let mut depth = 0usize;
    let close = |current: &mut Vec<String>, out: &mut Vec<Paragraph>| {
        if current.iter().any(|l| !l.trim().is_empty()) {
            let lines = std::mem::take(current);
            out.push(Paragraph {
                id: paragraph_id(&lines),
                lines,
            });
        }
        current.clear();
    };
    for line in lines {
        let mac = line.split_whitespace().next().unwrap_or("");
        if depth == 0 && matches!(mac, ".Pp" | ".Lp" | ".PP") {
            close(&mut current, &mut out);
            continue;
        }
        match mac {
            ".Bl" | ".Bd" => depth += 1,
            ".El" | ".Ed" => depth = depth.saturating_sub(1),
            _ => {}
        }
        current.push(line.clone());
    }
    close(&mut current, &mut out);
    out
}

/// One entry of a section's tagged lists, `.It Bq Er EINVAL` and the lines under it to the next
/// entry (orbatlas decision-17): what an errno-wrapper's ERRORS carries one by one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ErrorItem {
    /// What names/ records it by: its error, and the n-th entry of one error on the page
    /// `<error>#<n>` from the second on (`EFAULT`, `EFAULT#2`).
    pub key: String,
    /// The error it names: `EINVAL`.
    pub code: String,
    /// Its lines, its `.It` first.
    pub lines: Vec<String>,
    /// The id of the paragraph it is in ([`Paragraph`]): what the transposition keeps of it.
    pub paragraph: String,
}

/// Whether `s` is spelled as an entry's key ([`ErrorItem`]): an error, `E` and capitals or digits,
/// and `#n` from the second entry of one error on.
pub fn is_error_key(s: &str) -> bool {
    let (code, n) = match s.split_once('#') {
        Some((c, n)) => (c, Some(n)),
        None => (s, None),
    };
    code.len() > 1
        && code.starts_with('E')
        && code[1..]
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        && n.is_none_or(|n| n.parse::<u32>().is_ok_and(|n| n >= 2) && !n.starts_with('0'))
}

/// The error a key names: `EFAULT` of `EFAULT#2`.
pub fn key_error(key: &str) -> &str {
    key.split_once('#').map_or(key, |(c, _)| c)
}

/// The error an `.It` line names with `Er`: `EINVAL` in `.It Bq Er EINVAL`.
pub fn error_of(line: &str) -> Option<&str> {
    if !line.starts_with(".It") {
        return None;
    }
    let ws: Vec<&str> = words(line).iter().map(|&(a, b)| &line[a..b]).collect();
    let at = ws.iter().position(|w| *w == "Er")?;
    let code = ws.get(at + 1)?.trim_matches('"');
    (code.starts_with('E') && is_ident(code)).then_some(code)
}

/// Every entry of the tagged lists of `paras` (a section's paragraphs), in the page's order: an
/// `.It` naming an error with `Er`, at the first depth of a list, and its lines to the next `.It`
/// or the list's `.El`; a list nested in an entry is its own.
pub fn error_items(paras: &[Paragraph]) -> Vec<ErrorItem> {
    let mut out: Vec<ErrorItem> = Vec::new();
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for p in paras {
        let mut depth = 0usize;
        let mut current: Option<ErrorItem> = None;
        let close = |current: &mut Option<ErrorItem>, out: &mut Vec<ErrorItem>| {
            if let Some(item) = current.take() {
                out.push(item);
            }
        };
        for line in &p.lines {
            let mac = line.split_whitespace().next().unwrap_or("");
            match mac {
                ".Bl" | ".Bd" if depth == 0 => {
                    depth = 1;
                    continue;
                }
                ".El" | ".Ed" if depth == 1 => {
                    close(&mut current, &mut out);
                    depth = 0;
                    continue;
                }
                ".It" if depth == 1 => {
                    close(&mut current, &mut out);
                    if let Some(code) = error_of(line) {
                        let n = seen.entry(code.to_string()).or_default();
                        *n += 1;
                        current = Some(ErrorItem {
                            key: match *n {
                                1 => code.to_string(),
                                n => format!("{code}#{n}"),
                            },
                            code: code.to_string(),
                            lines: vec![line.clone()],
                            paragraph: p.id.clone(),
                        });
                    }
                    continue;
                }
                ".Bl" | ".Bd" => depth += 1,
                ".El" | ".Ed" => depth = depth.saturating_sub(1),
                _ => {}
            }
            if let Some(item) = current.as_mut() {
                item.lines.push(line.clone());
            }
        }
        close(&mut current, &mut out);
    }
    out
}

/// The parameters `lines` name with `.Fa` that `entry` has none of.
pub fn lacking_in(entry: &Value, lines: &[String]) -> Vec<String> {
    let params: BTreeSet<&str> = entry["params"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p["name"].as_str())
        .collect();
    fa_names(lines)
        .into_iter()
        .filter(|n| !params.contains(n.as_str()))
        .collect()
}

/// The entries of `items` chosen by default for `entry`: each naming no parameter it lacks.
pub fn default_errors(entry: &Value, items: &[ErrorItem]) -> Vec<String> {
    items
        .iter()
        .filter(|i| lacking_in(entry, &i.lines).is_empty())
        .map(|i| i.key.clone())
        .collect()
}

/// An `.It` naming FreeBSD's error `code` as the value an errno-wrapper returns for it
/// (orbatlas decision-17): its constant, then the value, `ORBIS_KERNEL_ERROR_EINVAL (0x80020016)`.
pub fn kernel_item(code: &str, value: u32) -> String {
    format!(".It Er {} Pq 0x{value:08x}", crate::errno::constant(code))
}

/// `lines` (a carried ERRORS section's) with each `.It` that names an error of `errnos` as the
/// value an errno-wrapper returns for it ([`kernel_item`]); every other line as it is.
pub fn for_kernel(lines: &[String], errnos: &crate::errno::Errnos) -> Vec<String> {
    lines
        .iter()
        .map(|l| match error_of(l).and_then(|c| errnos.get(c)) {
            Some(e) => kernel_item(&e.name, e.value()),
            None => l.clone(),
        })
        .collect()
}

/// What is carried from one page: its notice (its leading comment lines, verbatim) and its sections
/// by name, each as its paragraphs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Carried {
    pub notice: Vec<String>,
    pub sections: BTreeMap<String, Vec<Paragraph>>,
}

impl Carried {
    /// Paragraph `id` of `section`.
    pub fn paragraph(&self, section: &str, id: &str) -> Option<&Paragraph> {
        self.sections.get(section)?.iter().find(|p| p.id == id)
    }

    /// What a page carries of `section`: the paragraphs `ids` in the page's order, a `.Pp` between
    /// each two, or, where entries of ERRORS are chosen (`errors`, decision-17), one list of them.
    pub fn lines(&self, section: &str, ids: &[&str], errors: &[&str]) -> Vec<String> {
        let paragraphs = self.sections.get(section).map_or(&[][..], Vec::as_slice);
        let mut out = Vec::new();
        if section == "ERRORS" && !errors.is_empty() {
            out.push(".Bl -tag -width Er".to_string());
            for item in error_items(paragraphs) {
                if errors.contains(&item.key.as_str()) {
                    out.extend(item.lines);
                }
            }
            out.push(".El".to_string());
            return out;
        }
        for p in paragraphs.iter().filter(|p| ids.contains(&p.id.as_str())) {
            if !out.is_empty() {
                out.push(".Pp".to_string());
            }
            out.extend(p.lines.iter().cloned());
        }
        out
    }
}

/// A `.Sh` line's section name, its quotes taken off.
fn section_name(line: &str) -> Option<&str> {
    let rest = line.strip_prefix(".Sh")?;
    rest.starts_with([' ', '\t'])
        .then(|| rest.trim().trim_matches('"'))
}

/// The leading comment lines of an mdoc page: its copyright and licence.
pub fn notice(text: &str) -> Vec<String> {
    text.lines()
        .take_while(|l| l.starts_with(".\\\""))
        .map(str::to_string)
        .collect()
}

/// The sections of [`SECTIONS`] in `text`, each its lines up to the next `.Sh`.
pub fn sections(text: &str) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        if let Some(name) = section_name(line) {
            current = SECTIONS.contains(&name).then(|| name.to_string());
            if let Some(c) = &current {
                out.entry(c.clone()).or_default();
            }
            continue;
        }
        if let Some(c) = &current {
            out.entry(c.clone()).or_default().push(line.to_string());
        }
    }
    out
}

/// One page's text as carried: its notice and its sections' paragraphs.
pub fn of_page(text: &str) -> Carried {
    Carried {
        notice: notice(text),
        sections: sections(text)
            .into_iter()
            .map(|(s, lines)| (s, paragraphs(&lines)))
            .collect(),
    }
}

/// The first line of a transposed file.
fn marker(m: &Match) -> String {
    format!(
        ".\\\" GENERATED by atlas-cli external-freebsd-man from {} of {} ({}). Do not edit; decision-40.",
        m.page, m.label, m.commit
    )
}

/// The comment line before each paragraph of a transposed file.
const PARAGRAPH: &str = ".\\\" orbatlas paragraph ";
/// The same line as ps4-abi wrote it (decision-11), read so that its transposed files still open.
const PS4_ABI_PARAGRAPH: &str = ".\\\" ps4-abi paragraph ";

/// The transposed file for `m`, from its page's `text`: the marker, the page's notice, then for each
/// section of `wanted` the page has, its heading and each paragraph chosen, in the page's order,
/// after a line naming its id, its lines as the page has them.
pub fn transposed(m: &Match, text: &str, wanted: &BTreeMap<String, BTreeSet<String>>) -> String {
    let page = of_page(text);
    let mut out = vec![marker(m)];
    out.extend(page.notice.iter().cloned());
    for s in SECTIONS {
        let (Some(ids), Some(paras)) = (wanted.get(*s), page.sections.get(*s)) else {
            continue;
        };
        out.push(format!(".Sh {s}"));
        for p in paras.iter().filter(|p| ids.contains(&p.id)) {
            out.push(format!("{PARAGRAPH}{}", p.id));
            out.extend(p.lines.iter().cloned());
        }
    }
    out.join("\n") + "\n"
}

/// A transposed file read back: its notice, and the paragraphs it holds of each section.
pub fn of_transposed(text: &str) -> Carried {
    let rest = text.split_once('\n').map_or("", |(_, r)| r);
    let mut out = Carried {
        notice: notice(rest),
        sections: BTreeMap::new(),
    };
    let mut section: Option<String> = None;
    for line in rest.lines().skip(out.notice.len()) {
        if let Some(name) = section_name(line) {
            section = Some(name.to_string());
            out.sections.entry(name.to_string()).or_default();
        } else if let (Some(id), Some(s)) = (
            line.strip_prefix(PARAGRAPH)
                .or_else(|| line.strip_prefix(PS4_ABI_PARAGRAPH)),
            &section,
        ) {
            out.sections.entry(s.clone()).or_default().push(Paragraph {
                id: id.to_string(),
                lines: Vec::new(),
            });
        } else if let Some(p) = section
            .as_ref()
            .and_then(|s| out.sections.get_mut(s))
            .and_then(|ps| ps.last_mut())
        {
            p.lines.push(line.to_string());
        }
    }
    out
}

/// Every transposed file under `man`'s [`SUBDIR`], by its path under `man`. None is no error.
pub fn read_transposed(man: &Path) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    let mut todo = vec![man.join(SUBDIR)];
    while let Some(dir) = todo.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                todo.push(path);
                continue;
            }
            let text =
                std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let key = path
                .strip_prefix(man)
                .unwrap_or(&path)
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            out.insert(key, text);
        }
    }
    Ok(out)
}

impl Docs {
    /// These docs with the sections and the persons' matches of `files` (what [`transpose`] makes,
    /// by path under [`DIR`]) in place of those read from [`DIR`]: what a session reads before the
    /// transposition is written (ATL-36), as [`Docs::load`] reads it after.
    pub fn with_transposed(mut self, files: &BTreeMap<String, String>) -> Result<Docs, String> {
        let under = format!("{SUBDIR}/");
        self.carried = files
            .iter()
            .filter(|(path, _)| path.starts_with(&under))
            .map(|(path, text)| (path.clone(), text.clone()))
            .collect();
        self.matched = match files.get(MATCHED) {
            Some(text) => matched_of(text, &format!("{DIR}/{MATCHED}"))?,
            None => BTreeMap::new(),
        };
        Ok(self)
    }

    /// What is carried from `m`'s page. Where [`Docs::live`] (serve, `ps4-abi check`), the page in
    /// its tree, every paragraph of it: a choice is held to the pinned tree itself. Otherwise its
    /// transposed file, the paragraphs chosen; ⚠ its absence is an error, naming what writes it.
    pub fn carried_text(&self, m: &Match) -> Result<Carried, String> {
        if self.live {
            return self.page_text(m).map(|t| of_page(&t));
        }
        self.carried
            .get(&m.file())
            .map(|t| of_transposed(t))
            .ok_or_else(|| {
                format!(
                    "{DIR}/{}: not transposed; run atlas-cli external-freebsd-man",
                    m.file()
                )
            })
    }

    /// `m`'s page as its tree has it.
    pub fn page_text(&self, m: &Match) -> Result<String, String> {
        let tree = self
            .trees
            .iter()
            .find(|t| t.commit == m.commit)
            .ok_or_else(|| format!("{}: no such tree", m.label))?;
        let path = tree.dir.join(&m.page);
        std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// The one-line description of `m`'s page: the descriptions' where the page is the one they
    /// list for its name, else the one transposed for a person's match ([`MATCHED`]), else, where
    /// [`Docs::live`], read from the tree now, as the transposition reads it.
    pub fn page_description(&self, m: &Match) -> Option<Description> {
        let listed = self
            .trees
            .iter()
            .find(|t| t.commit == m.commit)
            .and_then(|t| t.descriptions.get(&m.name))
            .filter(|d| d.page == m.page);
        if let Some(d) = listed {
            return Some(d.clone());
        }
        if let Some(d) = self.matched.get(&(m.commit.clone(), m.page.clone())) {
            return Some(d.clone());
        }
        self.live
            .then(|| self.page_text(m).ok().and_then(|t| describe_page(m, &t)))
            .flatten()
    }
}

/// `m`'s page's one-line description, from its `text`, as the descriptions spell it.
pub fn describe_page(m: &Match, text: &str) -> Option<Description> {
    let line = crate::mdoc::description(text)?;
    let line = line
        .replace('\u{a0}', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    (!line.is_empty()).then(|| Description {
        name: m.name.clone(),
        section: m.section.clone(),
        text: line,
        page: m.page.clone(),
        commit: m.commit.clone(),
    })
}

/// The file, in [`DIR`], of the one-line descriptions of the pages persons matched (ps4-abi decision-40's
/// amendment): the columns of the descriptions, one line per page, written only where there is one.
pub const MATCHED: &str = "matched.tsv";

/// What the names carry and match, as the transposition needs it: each transposed file by its
/// [`Match::file`], with the match and the paragraphs chosen of each section; and every page a
/// person matched, by (commit, page).
#[derive(Debug, Clone, Default)]
pub struct Wanted {
    pub sections: BTreeMap<String, (Match, BTreeMap<String, BTreeSet<String>>)>,
    pub persons: BTreeMap<(String, String), Match>,
}

/// Every file of [`SUBDIR`] and [`MATCHED`] `wanted` needs, transposed from the trees of `docs`, by
/// path under [`DIR`].
pub fn wanted_files(docs: &Docs, wanted: &Wanted) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    let mut notices = crate::freebsd_notice::Notices::default();
    for tree in &docs.trees {
        for d in tree.descriptions.values() {
            notices.read(
                &crate::Tree {
                    name: tree.label.clone(),
                    commit: tree.commit.clone(),
                    dir: tree.dir.clone(),
                },
                &d.page,
            )?;
        }
    }
    for m in wanted
        .sections
        .values()
        .map(|(m, _)| m)
        .chain(wanted.persons.values())
    {
        docs.read_notice(&mut notices, &m.commit, &m.page)?;
    }
    out.insert("LICENSE-FreeBSD".into(), notices.render());
    for (file, (m, sections)) in &wanted.sections {
        out.insert(file.clone(), transposed(m, &docs.page_text(m)?, sections));
    }
    let mut lines = Vec::new();
    for m in wanted.persons.values() {
        if let Some(d) = describe_page(m, &docs.page_text(m)?) {
            lines.push(format!(
                "{}\t{}\t{}\t{}\t{}",
                d.name, d.section, d.text, d.page, d.commit
            ));
        }
    }
    if !lines.is_empty() {
        out.insert(
            MATCHED.to_string(),
            format!("{}\n{}\n", crate::freebsd_doc::COLUMNS, lines.join("\n")),
        );
    }
    Ok(out)
}

/// [`MATCHED`] in `man` read back, by (commit, page); none is no error.
pub fn read_matched(man: &Path) -> Result<BTreeMap<(String, String), Description>, String> {
    let path = man.join(MATCHED);
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Ok(BTreeMap::new());
    };
    matched_of(&text, &path.display().to_string())
}

/// [`MATCHED`]'s `text` read, by (commit, page); an error names the line of `shown`.
pub fn matched_of(
    text: &str,
    shown: &str,
) -> Result<BTreeMap<(String, String), Description>, String> {
    let mut out = BTreeMap::new();
    for (i, line) in text.lines().enumerate().skip(1) {
        let cells: Vec<&str> = line.split('\t').collect();
        let [name, section, text, page, commit] = cells.as_slice() else {
            return Err(format!("{shown}:{}: not five cells", i + 1));
        };
        out.insert(
            ((*commit).to_string(), (*page).to_string()),
            Description {
                name: (*name).to_string(),
                section: (*section).to_string(),
                text: (*text).to_string(),
                page: (*page).to_string(),
                commit: (*commit).to_string(),
            },
        );
    }
    Ok(out)
}

/// Every file `ps4-abi external-freebsd-man` writes (ps4-abi decision-24, decision-40, decision-41), from
/// `trees` (every tree `pins.toml` pins, in its order): the descriptions of every tree; the
/// paragraphs carried and the one-line description of each page a person matched, as `wanted` says
/// over the trees' [`Docs`] (what names/ carries and matches); and each constant family of
/// `families`, `(tree, header, prefix)`, read by the pinned clang in `bin`. Nothing is written.
pub fn transpose(
    trees: &[crate::Tree],
    bin: &Path,
    wanted: &dyn Fn(&Docs) -> Result<Wanted, String>,
    families: &BTreeSet<(String, String, String)>,
) -> Result<BTreeMap<String, String>, String> {
    let base = Base::of(trees)?;
    let carried = wanted_files(&base.docs, &wanted(&base.docs)?)?;
    let constants = crate::constants::transpose(trees, bin, families)?;
    Ok(joined(&base.files, &carried, &constants))
}

/// The part of [`transpose`] that only the pinned trees decide (ATL-53): the descriptions of every
/// tree, as files, and the trees' [`Docs`] the carried sections are transposed from.
#[derive(Debug, Clone)]
pub struct Base {
    pub files: BTreeMap<String, String>,
    pub docs: Docs,
}

impl Base {
    /// Every tree of `trees` (`pins.toml`'s, in its order), its descriptions read and its pages
    /// scanned.
    pub fn of(trees: &[crate::Tree]) -> Result<Base, String> {
        let descriptions = crate::freebsd_doc::pinned_descriptions(trees)?;
        let files = crate::freebsd_doc::files_with_notices(trees, &descriptions)?;
        let docs = Docs::of(trees, &descriptions, Path::new(crate::freebsd_doc::FILE))?;
        Ok(Base { files, docs })
    }
}

/// One transposition's files from its three parts, as [`transpose`] joins them: the [`Base`]'s,
/// the carried sections' and matches' ([`wanted_files`]) and the constant families'
/// ([`crate::constants::transpose`]); a later part's file in place of an earlier's of the same path.
pub fn joined(
    base: &BTreeMap<String, String>,
    carried: &BTreeMap<String, String>,
    constants: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut files = base.clone();
    for part in [carried, constants] {
        files.extend(part.iter().map(|(k, v)| (k.clone(), v.clone())));
    }
    files
}

/// FreeBSD's description of the function `nid` for its header's `.Nd` block (ps4-abi decision-24, and
/// ps4-abi decision-40's amendment): none where `freebsd_page` is `none`; the page a person matched, its
/// one line, "matched by a person"; else the measurement's match ([`Docs::describe`]).
pub fn description(
    docs: &Docs,
    nid: &str,
    record: Option<&Value>,
    entry: Option<&Value>,
    known: &dyn Fn(&str) -> Option<String>,
) -> Option<Freebsd> {
    match chosen(entry) {
        Chosen::None | Chosen::Bad => None,
        Chosen::Absent => docs.describe(
            nid,
            record?,
            entry.and_then(|e| e["function"].as_str()),
            known,
        ),
        Chosen::Page(..) => {
            let m = matched(docs, nid, record, entry, known)?;
            Some(Freebsd {
                description: docs.page_description(&m)?,
                how: "a person (freebsd_page in names/)".into(),
            })
        }
    }
}

// --- the Sony page's text -------------------------------------------------------------------------

/// Whether `w` is a macro name mdoc calls inside a line: a capital and one or two lowercase letters.
fn is_macro(w: &str) -> bool {
    let mut c = w.chars();
    c.next().is_some_and(|f| f.is_ascii_uppercase())
        && (2..=3).contains(&w.len())
        && c.all(|x| x.is_ascii_lowercase())
}

fn is_ident(w: &str) -> bool {
    w.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && w.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Every word of a macro line, with its byte range, as mdoc splits it: a quoted group is one word.
fn words(line: &str) -> Vec<(usize, usize)> {
    let b = line.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        let start = i;
        if b[i] == b'"' {
            i += 1;
            while i < b.len() && b[i] != b'"' {
                i += 1;
            }
            i = (i + 1).min(b.len());
        } else {
            while i < b.len() && !b[i].is_ascii_whitespace() {
                i += 1;
            }
        }
        out.push((start, i));
    }
    out
}

/// Every parameter a carried section's `.Fa` names: the words after `Fa` in a macro line until a
/// delimiter or another macro; a quoted one by the name in it.
pub fn fa_names(lines: &[String]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for line in lines.iter().filter(|l| l.starts_with('.')) {
        let ws: Vec<&str> = words(line).iter().map(|&(a, b)| &line[a..b]).collect();
        let mut after_fa = false;
        for w in ws {
            let bare = w.trim_start_matches('.');
            if bare == "Fa" {
                after_fa = true;
                continue;
            }
            if !after_fa {
                continue;
            }
            if w.starts_with('"') {
                let inner = w.trim_matches('"');
                let name = if is_ident(inner) {
                    Some(inner.to_string())
                } else {
                    crate::freebsd_man::split_param(inner).name
                };
                out.extend(name);
                continue;
            }
            if is_macro(w) || !is_ident(w) {
                after_fa = false;
                continue;
            }
            out.insert(w.to_string());
        }
    }
    out
}

/// Every page a carried section's `.Xr` names, as (section, name).
pub fn xr_targets(lines: &[String]) -> BTreeSet<(String, String)> {
    let mut out = BTreeSet::new();
    for line in lines.iter().filter(|l| l.starts_with('.')) {
        let ws: Vec<&str> = words(line).iter().map(|&(a, b)| &line[a..b]).collect();
        for i in 0..ws.len() {
            if ws[i].trim_start_matches('.') != "Xr" {
                continue;
            }
            if let (Some(name), Some(section)) = (ws.get(i + 1), ws.get(i + 2)) {
                let name = name.trim_matches('"');
                if crate::page_ref(&format!("{name}({section})")).is_some() {
                    out.insert((section.to_string(), name.to_string()));
                }
            }
        }
    }
    out
}

/// A carried section's lines for Sony's page: in each macro line, the page's function `from` named
/// by `Fn`, `Fo`, `Nm` or `Rv -std` is `to`. Nothing else changes, byte for byte.
pub fn for_sony(lines: &[String], from: &str, to: &str) -> Vec<String> {
    lines
        .iter()
        .map(|line| {
            if !line.starts_with('.') {
                return line.clone();
            }
            // `.Rv -std a b` names each function after `-std`.
            let rv = line.starts_with(".Rv");
            let mut out = String::new();
            let mut last = 0;
            let mut naming = false;
            for (a, b) in words(line) {
                let w = &line[a..b];
                out.push_str(&line[last..a]);
                out.push_str(if naming && w == from { to } else { w });
                last = b;
                naming = match w.trim_start_matches('.') {
                    "Fn" | "Fo" | "Nm" => true,
                    "-std" => rv,
                    _ => rv && naming && is_ident(w),
                };
            }
            out.push_str(&line[last..]);
            out
        })
        .collect()
}

// --- what is refused ------------------------------------------------------------------------------

/// Why carrying `section` of `carried` (from `m`) onto `entry`, measured as `record`, is refused,
/// each as (code, message): RETURN VALUES under SCE's errno conversion, a section the page lacks,
/// and a `.Fa` naming a parameter the entry lacks. The rule check, manuals and serve share.
pub fn section_faults(
    entry: &Value,
    record: Option<&Value>,
    m: &Match,
    carried: &Carried,
    section: &str,
    chosen: &[&str],
) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    if section == "RETURN VALUES" && record.is_some_and(crate::freebsd_man::converts_errno) {
        out.push((
            "carry-errno-return-values",
            format!(
                "{}'s RETURN VALUES say what FreeBSD returns; the measurement shows SCE's errno \
                 conversion: {} (decision-40)",
                m.reference(),
                crate::freebsd_doc::ERRNO
            ),
        ));
    }
    let Some(paras) = carried.sections.get(section) else {
        out.push((
            "carry-no-such-section",
            format!("{} has no {section} section", m.reference()),
        ));
        return out;
    };
    let gone: Vec<&str> = chosen
        .iter()
        .copied()
        .filter(|id| !paras.iter().any(|p| p.id == *id))
        .collect();
    if !gone.is_empty() {
        out.push((
            "carry-paragraph-gone",
            format!(
                "{}'s {section} has no paragraph {} at {}: the page changed, choose again \
                 (decision-40)",
                m.reference(),
                gone.join(", "),
                m.commit.get(..12).unwrap_or(&m.commit)
            ),
        ));
    }
    let mut lacking_in: Vec<String> = Vec::new();
    for p in paras.iter().filter(|p| chosen.contains(&p.id.as_str())) {
        let lacking = lacking(entry, p);
        if !lacking.is_empty() {
            lacking_in.push(format!("paragraph {} names {}", p.id, lacking.join(", ")));
        }
    }
    if !lacking_in.is_empty() {
        out.push((
            "carry-unknown-parameter",
            format!(
                "{}'s {section}: {}, with .Fa, and the entry has no parameter of that name \
                 (decision-40)",
                m.reference(),
                lacking_in.join("; ")
            ),
        ));
    }
    out
}

/// Why carrying the entries `chosen` (their keys) of ERRORS of `carried` (from `m`) onto `entry`
/// is refused, each as (code, message): a page with no ERRORS, an entry the page does not have, and
/// a `.Fa` naming a parameter the entry lacks (orbatlas decision-17). That the function is a
/// measured errno-wrapper and that each error is FreeBSD's are the names check's.
pub fn error_faults(
    entry: &Value,
    m: &Match,
    carried: &Carried,
    chosen: &[&str],
) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    let Some(paras) = carried.sections.get("ERRORS") else {
        out.push((
            "carry-no-such-section",
            format!("{} has no ERRORS section", m.reference()),
        ));
        return out;
    };
    let items = error_items(paras);
    let gone: Vec<&str> = chosen
        .iter()
        .copied()
        .filter(|k| !items.iter().any(|i| i.key == *k))
        .collect();
    if !gone.is_empty() {
        out.push((
            "carry-error-gone",
            format!(
                "{}'s ERRORS lists no {} at {}: the page changed, choose again (decision-17)",
                m.reference(),
                gone.join(", "),
                m.commit.get(..12).unwrap_or(&m.commit)
            ),
        ));
    }
    let lacking: Vec<String> = items
        .iter()
        .filter(|i| chosen.contains(&i.key.as_str()))
        .filter_map(|i| {
            let l = lacking_in(entry, &i.lines);
            (!l.is_empty()).then(|| format!("{} names {}", i.key, l.join(", ")))
        })
        .collect();
    if !lacking.is_empty() {
        out.push((
            "carry-unknown-parameter",
            format!(
                "{}'s ERRORS: {}, with .Fa, and the entry has no parameter of that name \
                 (decision-40)",
                m.reference(),
                lacking.join("; ")
            ),
        ));
    }
    out
}

/// The parameters paragraph `p` names with `.Fa` that `entry` has none of.
pub fn lacking(entry: &Value, p: &Paragraph) -> Vec<String> {
    lacking_in(entry, &p.lines)
}

/// The paragraphs of `paras` chosen by default for `entry`: each naming no parameter it lacks.
pub fn default_paragraphs(entry: &Value, paras: &[Paragraph]) -> Vec<String> {
    paras
        .iter()
        .filter(|p| lacking(entry, p).is_empty())
        .map(|p| p.id.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(s: &str) -> Vec<String> {
        s.lines().map(str::to_string).collect()
    }

    /// Each way freebsd_name gives loses its task and keeps the rest, and the origin sentence names
    /// none. The control: a way naming no task, and a word that only looks like one, are kept whole.
    #[test]
    fn a_matchs_way_is_stated_without_the_task_that_found_it() {
        for (how, want) in [
            (
                "the errno-wrapper template: every argument goes to _fstat (ABI-43)",
                "the errno-wrapper template: every argument goes to _fstat",
            ),
            (
                "a forwarder: every argument goes to fstat (ABI-71)",
                "a forwarder: every argument goes to fstat",
            ),
            (
                "Sony's export name sceKernelFstat → fstat (the rule sceKernel, ABI-75)",
                "Sony's export name sceKernelFstat → fstat (the rule sceKernel)",
            ),
            ("its export name", "its export name"),
            ("an ABI-x (ABI-) way", "an ABI-x (ABI-) way"),
        ] {
            assert_eq!(want, without_tasks(how), "{how}");
        }
        let m = Match {
            name: "fstat".into(),
            section: "2".into(),
            page: "lib/libc/sys/stat.2".into(),
            commit: "5ed7eb0d97ba4436218e810f61bd059acba984c2".into(),
            label: "FreeBSD 11 @ 5ed7eb0d97ba".into(),
            by_person: false,
            how: "the errno-wrapper template: every argument goes to _fstat (ABI-43)".into(),
        };
        let origin = m.origin("LICENSE-FreeBSD", 1);
        assert!(
            origin.contains(
                "by measurement (the errno-wrapper template: every argument goes to _fstat). It"
            ),
            "{origin}"
        );
        assert!(!origin.contains("ABI-"), "{origin}");
    }

    /// decision-17: ERRORS' entries, each an `.It` naming an error at a list's first depth, one
    /// error twice keyed apart, a list nested in an entry kept with it, and each turned into the
    /// value an errno-wrapper returns. The control: an `.It` naming no error, and one in a nested
    /// list, are no entry; a line that names none is left as it is.
    #[test]
    fn errors_entries_are_keyed_by_their_error_and_written_as_the_value_returned() {
        let paras = paragraphs(&lines(
            "The call fails if:\n.Bl -tag -width Er\n.It Bq Er EINVAL\nThe\n.Fa x\nis bad.\n\
             .It Bq Er EFAULT\nOne:\n.Bl -bullet\n.It\nnested\n.El\n.It Sy not an error\nskip\n.El\n\
             .Pp\nAnd if:\n.Bl -tag -width Er\n.It Bq Er EFAULT\nThe\n.Fa y\nis bad.\n.El",
        ));
        let items = error_items(&paras);
        let keys: Vec<&str> = items.iter().map(|i| i.key.as_str()).collect();
        assert_eq!(vec!["EINVAL", "EFAULT", "EFAULT#2"], keys);
        assert_eq!(
            lines(".It Bq Er EINVAL\nThe\n.Fa x\nis bad."),
            items[0].lines
        );
        assert_eq!(
            lines(".It Bq Er EFAULT\nOne:\n.Bl -bullet\n.It\nnested\n.El"),
            items[1].lines
        );
        assert_eq!(paras[0].id, items[0].paragraph);
        assert_eq!(paras[1].id, items[2].paragraph);
        let entry = serde_json::json!({"params": [{"name": "x"}]});
        assert_eq!(vec!["EINVAL", "EFAULT"], default_errors(&entry, &items));
        for k in ["EINVAL", "EFAULT#2", "E2BIG"] {
            assert!(is_error_key(k), "{k}");
        }
        for k in ["EFAULT#1", "EFAULT#02", "einval", "E", "0x80020016"] {
            assert!(!is_error_key(k), "{k}");
        }
        assert_eq!("EFAULT", key_error("EFAULT#2"));
        let errnos = crate::errno::parse("#define\tEINVAL\t22\t/* Invalid argument */\n");
        assert_eq!(
            lines(".It Er ORBIS_KERNEL_ERROR_EINVAL Pq 0x80020016\nThe\n.It Bq Er EFAULT"),
            for_kernel(&lines(".It Bq Er EINVAL\nThe\n.It Bq Er EFAULT"), &errnos)
        );
    }

    #[test]
    fn fa_names_every_parameter_and_stops_at_a_delimiter_or_a_macro() {
        let got = fa_names(&lines(
            ".Fa path ,\nThe\n.Fa fd\nand\n.Fa \"int flag\"\n.It Fa mode Ns : x\n.Fn unlink",
        ));
        let want: BTreeSet<String> = ["fd", "flag", "mode", "path"]
            .into_iter()
            .map(String::from)
            .collect();
        assert_eq!(want, got);
        // Control: no .Fa, no name.
        assert!(fa_names(&lines(".Fn path\npath")).is_empty());
    }

    #[test]
    fn the_pages_name_is_sonys_where_a_macro_names_the_function_and_nowhere_else() {
        let got = for_sony(
            &lines(".Fn unlink\n.Fn unlinkat\nthe unlink call\n.Rv -std unlink\n.Nm unlink ,\n.Xr unlink 2"),
            "unlink",
            "sceKernelUnlink",
        );
        assert_eq!(
            lines(
                ".Fn sceKernelUnlink\n.Fn unlinkat\nthe unlink call\n.Rv -std sceKernelUnlink\n\
                 .Nm sceKernelUnlink ,\n.Xr unlink 2"
            ),
            got
        );
    }

    #[test]
    fn sections_are_read_to_the_next_and_the_notice_is_the_leading_comment() {
        let page =
            ".\\\" Copyright x\n.\\\" all\n.Dd d\n.Sh NAME\n.Nm a\n.Sh DESCRIPTION\none\n.Pp\n\
                    two\n.Sh \"RETURN VALUES\"\nrv\n.Sh SEE ALSO\n.Xr b 2\n";
        let c = of_page(page);
        assert_eq!(lines(".\\\" Copyright x\n.\\\" all"), c.notice);
        let text = |s: &str| -> Vec<Vec<String>> {
            c.sections[s].iter().map(|p| p.lines.clone()).collect()
        };
        assert_eq!(vec![lines("one"), lines("two")], text("DESCRIPTION"));
        assert_eq!(vec![lines("rv")], text("RETURN VALUES"));
        assert_eq!(None, c.sections.get("ERRORS"));
    }
}
