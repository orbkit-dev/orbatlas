// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Documentation in the generated headers (ps4-abi decision-24): FreeBSD's one-line description of a function
//! (its page's `.Nd`), transposed into `external/freebsd-man/` from the pinned trees, and the `/** */`
//! block the generator writes above a declaration from it or from a person's `doc` in names/.
//!
//! ⚠ Only the `.Nd` line reaches a header, never the page's prose: that describes FreeBSD's
//! behaviour, which nothing here measures. A manual page may carry sections a person chose, marked
//! as FreeBSD's ([`crate::freebsd_carry`], ps4-abi decision-40). And it is carried only where the function is matched to the page by
//! [`crate::freebsd_man::freebsd_name`] — the TUI's own matching — and the page's prototype agrees
//! with the measurement (ps4-abi decision-15).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::Value;

use crate::freebsd_compare::disagreements;
use crate::freebsd_man::{freebsd_name, Prototype};

/// Where `ps4-abi external-freebsd-man` writes, relative to the repository root.
pub const DIR: &str = "external/freebsd-man";
/// The one file of descriptions, in [`DIR`].
pub const FILE: &str = "descriptions.tsv";
/// Its first line: the columns, tab-separated.
pub const COLUMNS: &str = "name\tsection\tdescription\tpage\tcommit";

/// One function's one-line description, from one pinned tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Description {
    pub name: String,
    /// The manual section, `2` or `3`: the page's extension.
    pub section: String,
    /// The `.Nd` text, rendered to plain text.
    pub text: String,
    /// The page, relative to the tree: `lib/libc/sys/munmap.2`.
    pub page: String,
    /// The tree's full commit.
    pub commit: String,
}

/// A description's text as one line of a tab-separated file: whitespace of any kind is one space.
fn one_line(text: &str) -> String {
    text.replace('\u{a0}', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The descriptions of every function with a prototype in one tree at `root`, pinned at `commit`: the
/// `.Nd` of the page [`crate::freebsd_man::scan`] lists first for the name, which is the page the TUI
/// proposes from. A page without an `.Nd` gives no line.
pub fn tree_descriptions(root: &Path, commit: &str) -> Result<Vec<Description>, String> {
    let pages = crate::freebsd_man::scan(root)?;
    let mut rendered: BTreeMap<String, Option<String>> = BTreeMap::new();
    let mut out = Vec::new();
    for (name, protos) in &pages {
        let Some(proto) = protos.first() else {
            continue;
        };
        let text = rendered
            .entry(proto.page.clone())
            .or_insert_with(|| {
                std::fs::read_to_string(root.join(&proto.page))
                    .ok()
                    .and_then(|t| crate::mdoc::description(&t))
                    .map(|d| one_line(&d))
                    .filter(|d| !d.is_empty())
            })
            .clone();
        let Some(text) = text else { continue };
        let section = Path::new(&proto.page)
            .extension()
            .map(|e| e.to_string_lossy().into_owned())
            .unwrap_or_default();
        out.push(Description {
            name: name.clone(),
            section,
            text,
            page: proto.page.clone(),
            commit: commit.to_string(),
        });
    }
    Ok(out)
}

/// The descriptions' files `ps4-abi external-freebsd-man` writes, as name → text, from `trees`
/// (every tree `pins.toml` pins, in its order). ⚠ A tree not fetched is an error, never a tree left
/// out. Nothing is written.
pub fn transpose(trees: &[crate::Tree]) -> Result<BTreeMap<String, String>, String> {
    let descriptions = pinned_descriptions(trees)?;
    files_with_notices(trees, &descriptions)
}

/// Description files with the notices of their source pages.
pub fn files_with_notices(
    trees: &[crate::Tree],
    descriptions: &[Description],
) -> Result<BTreeMap<String, String>, String> {
    let mut files = descriptions_files(descriptions);
    let mut notices = crate::freebsd_notice::Notices::default();
    for d in descriptions {
        let tree = trees
            .iter()
            .find(|t| t.commit == d.commit)
            .ok_or("description tree missing")?;
        notices.read(tree, &d.page)?;
    }
    files.insert("LICENSE-FreeBSD".into(), notices.render());
    Ok(files)
}

/// The descriptions of every tree of `trees`, in their order. ⚠ A tree not fetched is an error.
pub fn pinned_descriptions(trees: &[crate::Tree]) -> Result<Vec<Description>, String> {
    let mut out = Vec::new();
    for tree in trees {
        out.extend(tree_descriptions(tree.checkout()?, &tree.commit)?);
    }
    Ok(out)
}

/// [`FILE`] and the README, as [`transpose`] writes them from `descriptions`.
pub fn descriptions_files(descriptions: &[Description]) -> BTreeMap<String, String> {
    let mut text = format!("{COLUMNS}\n");
    for d in descriptions {
        text.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\n",
            d.name, d.section, d.text, d.page, d.commit
        ));
    }
    let mut out = BTreeMap::new();
    out.insert(FILE.to_string(), text);
    out.insert("README.md".to_string(), README.to_string());
    out
}

/// The files of `files` that `dir` does not hold byte for byte, each as a line saying so.
pub fn stale(dir: &Path, files: &BTreeMap<String, String>) -> Vec<String> {
    files
        .iter()
        .filter(|(name, text)| {
            std::fs::read_to_string(dir.join(name)).ok().as_deref() != Some(text.as_str())
        })
        .map(|(name, _)| {
            format!(
                "{}: not what the transposition writes now",
                dir.join(name).display()
            )
        })
        .collect()
}

const README: &str = "\
# FreeBSD's one-line descriptions, transposed

GENERATED by `atlas-cli external-freebsd-man` from the FreeBSD trees `pins.toml` pins. Do not edit;
regenerate. decision-24.

One line per function with a prototype in the SYNOPSIS of a section 2 or 3 manual page, per pinned
tree, in `pins.toml`'s order: its name, the page's section, the page's one-line description (the `.Nd`
of its NAME section, rendered to plain text), the page relative to the tree, and the tree's commit.
Where several pages give a prototype for one name, the page named for the function is the one taken,
as the naming TUI takes it.

Only that one line reaches the headers: no DESCRIPTION, RETURN VALUES or ERRORS. That prose describes
FreeBSD's behaviour, which nothing here measures. The generated headers carry a description from here
only for a function matched to the page whose prototype agrees with the measurement (decision-15,
decision-24), or matched to it by a person (decision-40).

`sections/<commit>/<page>` holds, for each page a `carry` in names/ carries from, the paragraphs
chosen of each section carried, each after a line naming its id, byte for byte as the page at that
commit has them, after the page's own notice (decision-40). The manual pages read them from here,
marked as FreeBSD's, with the page's function name replaced by Sony's. A page nothing carries from has
no file here.

`matched.tsv`, in the columns above, holds the one-line description of each page a person matched to
a function (`freebsd_page` in names/), which that function's header then carries, marked matched by a
person (decision-40's amendment). There is no such file where no person matched a page.

`constants/<commit>/<header>/<prefix>.tsv` holds, for each FreeBSD family a constant set in names/
takes (decision-41), every `#define` of that header whose name begins with the prefix and that the
pinned clang evaluates to an integer constant for amd64: its value, its name and its line. The
decompiler and serve read the values from here; the gate holds them to the tree.

The text is FreeBSD's, from its manual pages, under the terms in LICENSE-FreeBSD, at the commit each line names.
";

/// The descriptions in `dir` ([`DIR`]), as written by [`transpose`].
pub fn read(dir: &Path) -> Result<Vec<Description>, String> {
    let path = dir.join(FILE);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut lines = text.lines();
    if lines.next() != Some(COLUMNS) {
        return Err(format!(
            "{}: the first line is not {COLUMNS:?}",
            path.display()
        ));
    }
    let mut out = Vec::new();
    for (i, line) in lines.enumerate() {
        let cells: Vec<&str> = line.split('\t').collect();
        let [name, section, text, page, commit] = cells.as_slice() else {
            return Err(format!(
                "{}:{}: not five tab-separated cells",
                path.display(),
                i + 2
            ));
        };
        out.push(Description {
            name: (*name).to_string(),
            section: (*section).to_string(),
            text: (*text).to_string(),
            page: (*page).to_string(),
            commit: (*commit).to_string(),
        });
    }
    Ok(out)
}

/// One pinned tree as the generator reads it: its prototypes, and the descriptions transposed from it.
#[derive(Debug, Clone, Default)]
pub struct Tree {
    pub commit: String,
    /// How a proposal names the tree: `FreeBSD 11 @ 5ed7eb0d97ba` ([`crate::Tree::label`]).
    pub label: String,
    /// Where it is fetched.
    pub dir: std::path::PathBuf,
    pub pages: BTreeMap<String, Vec<Prototype>>,
    pub descriptions: BTreeMap<String, Description>,
    /// Every manual page file in the tree, as (name, section) with its paths in order:
    /// `lib/libc/gen/usleep.3` is (`usleep`, `3`). What a `see_also` in names/ may name (ps4-abi
    /// decision-33).
    pub files: PageFiles,
}

/// The manual page files of a tree by (name, section), each with its paths.
pub type PageFiles = BTreeMap<(String, String), Vec<std::path::PathBuf>>;

/// Every manual page file under `root`'s `lib`, `share/man`, `bin`, `sbin`, `usr.bin` and `usr.sbin`,
/// as (name, section): a file whose extension is a section, a digit and an optional lowercase suffix.
pub fn page_files(root: &Path) -> PageFiles {
    let mut out = PageFiles::new();
    walk_pages(root, &mut |path, stem, ext| {
        out.entry((stem.to_string(), ext.to_string()))
            .or_default()
            .push(path.to_path_buf());
    });
    out
}

/// Every manual page file [`page_files`] lists, with its path, to `f` as (path, name, section).
fn walk_pages(root: &Path, f: &mut dyn FnMut(&Path, &str, &str)) {
    fn walk(dir: &Path, f: &mut dyn FnMut(&Path, &str, &str)) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                walk(&path, f);
                continue;
            }
            let (Some(stem), Some(ext)) = (path.file_stem(), path.extension()) else {
                continue;
            };
            let (stem, ext) = (stem.to_string_lossy(), ext.to_string_lossy());
            if crate::page_ref(&format!("{stem}({ext})")).is_some() {
                f(&path, &stem, &ext);
            }
        }
    }
    for sub in ["lib", "share/man", "bin", "sbin", "usr.bin", "usr.sbin"] {
        walk(&root.join(sub), f);
    }
}

/// Every file of `tree` that is the page `name(section)` as [`Docs::has_page`] finds it:
/// a file of that name, or a page of that section whose SYNOPSIS declares `name` (`tree`'s
/// prototypes). Sorted, each once.
pub fn page_paths(tree: &Tree, name: &str, section: &str) -> Vec<std::path::PathBuf> {
    let root = tree.dir.as_path();
    let mut out: BTreeSet<_> = tree
        .files
        .get(&(name.to_string(), section.to_string()))
        .into_iter()
        .flatten()
        .cloned()
        .collect();
    for p in tree.pages.get(name).into_iter().flatten() {
        if Path::new(&p.page)
            .extension()
            .is_some_and(|e| e.to_string_lossy() == section)
        {
            out.insert(root.join(&p.page));
        }
    }
    out.into_iter().collect()
}

impl Tree {
    /// The first twelve characters of the commit, as references name the tree.
    pub fn short(&self) -> &str {
        self.commit.get(..12).unwrap_or(&self.commit)
    }
}

/// Every pinned tree, in `pins.toml`'s order: what the generator needs to describe a function from
/// FreeBSD's pages.
#[derive(Debug, Clone, Default)]
pub struct Docs {
    pub trees: Vec<Tree>,
    /// The sections transposed into [`DIR`]'s [`crate::freebsd_carry::SUBDIR`] (ps4-abi decision-40), by
    /// their path under [`DIR`]: what a manual page carries.
    pub carried: BTreeMap<String, String>,
    /// The one-line description of each page a person matched, by (commit, page), as
    /// [`crate::freebsd_carry::MATCHED`] holds it (ps4-abi decision-40's amendment).
    pub matched: BTreeMap<(String, String), Description>,
    /// Whether a carried section not transposed yet is read from its tree instead: serve's preview
    /// and `ps4-abi check`, which hold a person's choice to the pinned tree itself. `ps4-abi
    /// manuals` reads only what is transposed.
    pub live: bool,
    /// FreeBSD's error numbers, `sys/sys/errno.h` of the first pinned tree (FreeBSD 11): what an
    /// errno-wrapper's ERRORS are written as (orbatlas decision-17). `None` where no pinned tree
    /// holds it.
    pub errnos: Option<std::sync::Arc<crate::errno::Errnos>>,
    /// What a reader took of a page's text, by the page's path, so that each page is read once
    /// for as long as the trees are held (atl-107.97). The clones of these docs share it.
    pub digests: Digests,
}

/// The digests of the pages read so far ([`Docs::digests`]).
pub type Digests =
    std::sync::Arc<std::sync::Mutex<BTreeMap<std::path::PathBuf, std::sync::Arc<Vec<u64>>>>>;

/// FreeBSD's description of one function, with where it came from and how it was matched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Freebsd {
    pub description: Description,
    /// How the function is matched to the page: [`crate::freebsd_man::freebsd_name`]'s answer.
    pub how: String,
}

impl Docs {
    /// Every tree of `trees` (those `pins.toml` pins), scanned for its prototypes, with its
    /// descriptions from `man` (`external/freebsd-man`). ⚠ A tree not fetched, or one with no
    /// description in `man`, is an error: a header generated without it would read as FreeBSD
    /// describing nothing.
    pub fn load(trees: &[crate::Tree], man: &Path) -> Result<Docs, String> {
        let mut docs = Docs::of(trees, &read(man)?, &man.join(FILE))?;
        docs.carried = crate::freebsd_carry::read_transposed(man)?;
        docs.matched = crate::freebsd_carry::read_matched(man)?;
        Ok(docs)
    }

    /// Every tree of `pinned`, scanned for its prototypes, with `descriptions` (read from `shown`, or
    /// transposed now), and nothing of [`DIR`]'s sections.
    pub fn of(
        pinned: &[crate::Tree],
        descriptions: &[Description],
        shown: &Path,
    ) -> Result<Docs, String> {
        let mut trees = Vec::new();
        for pinned in pinned {
            let dir = pinned.checkout()?.to_path_buf();
            let mine: BTreeMap<String, Description> = descriptions
                .iter()
                .filter(|d| d.commit == pinned.commit)
                .map(|d| (d.name.clone(), d.clone()))
                .collect();
            if mine.is_empty() {
                return Err(format!(
                    "{}: nothing from FreeBSD {} at {}; run atlas-cli external-freebsd-man",
                    shown.display(),
                    pinned.name,
                    pinned.short()
                ));
            }
            trees.push(Tree {
                commit: pinned.commit.clone(),
                label: pinned.label(),
                pages: crate::freebsd_man::scan(&dir)?,
                descriptions: mine,
                files: page_files(&dir),
                dir,
            });
        }
        Ok(Docs {
            trees,
            errnos: pinned
                .first()
                .and_then(|t| t.errnos().ok())
                .map(std::sync::Arc::new),
            ..Docs::default()
        })
    }

    /// These trees and one more at `dir`, pinned at `commit` and named `label`: a tree a test or
    /// serve's fixtures write, scanned and described as a pinned one is.
    pub fn with_tree(mut self, dir: &Path, label: &str, commit: &str) -> Result<Docs, String> {
        let descriptions = tree_descriptions(dir, commit)?
            .into_iter()
            .map(|d| (d.name.clone(), d))
            .collect();
        self.trees.push(Tree {
            commit: commit.to_string(),
            label: label.to_string(),
            dir: dir.to_path_buf(),
            pages: crate::freebsd_man::scan(dir)?,
            descriptions,
            files: page_files(dir),
        });
        Ok(self)
    }

    /// Every tree's prototypes under its label, in pins.toml's order, without scanning the trees
    /// again.
    pub fn prototypes(&self) -> Vec<(String, BTreeMap<String, Vec<Prototype>>)> {
        self.trees
            .iter()
            .map(|t| (t.label.clone(), t.pages.clone()))
            .collect()
    }

    /// Whether some pinned tree has the manual page `name(section)`: a file of that name, or a page
    /// of that section whose SYNOPSIS declares `name` (`fstat(2)` is `stat.2`'s).
    pub fn has_page(&self, name: &str, section: &str) -> bool {
        self.trees.iter().any(|t| {
            t.files
                .contains_key(&(name.to_string(), section.to_string()))
                || t.pages.get(name).into_iter().flatten().any(|p| {
                    Path::new(&p.page)
                        .extension()
                        .is_some_and(|e| e.to_string_lossy() == section)
                })
        })
    }

    /// FreeBSD's description of the function `nid`, whose measurement is `record`: matched by
    /// [`freebsd_name`], from the first tree in `pins.toml`'s order whose page agrees with the
    /// measurement and has a description. `written` is its name in names/, `known` a NID's export
    /// name.
    pub fn describe(
        &self,
        nid: &str,
        record: &Value,
        written: Option<&str>,
        known: &dyn Fn(&str) -> Option<String>,
    ) -> Option<Freebsd> {
        let has_page = |name: &str| self.trees.iter().any(|t| t.pages.contains_key(name));
        let (name, how) = freebsd_name(nid, record, written, known, &has_page)?;
        self.trees.iter().find_map(|tree| {
            let proto = tree.pages.get(&name)?.first()?;
            if !disagreements(proto, record).is_empty() {
                return None;
            }
            let description = tree.descriptions.get(&name)?;
            (description.page == proto.page).then(|| Freebsd {
                description: description.clone(),
                how: how.clone(),
            })
        })
    }
}

/// The sentence a header carries once, at its top, when any block in it is FreeBSD's (ps4-abi decision-24).
pub const LICENCE: &str = "Descriptions marked FreeBSD are the one-line descriptions (.Nd) of \
    FreeBSD's manual pages, under the terms in LICENSE-FreeBSD, at the pinned commit each names (pins.toml; \
    transposed into external/freebsd-man, decision-24).";

/// The sentence for a function whose measurement shows SCE's error conversion: the header's block and
/// the manual page's RETURN VALUES state it alike (ps4-abi ABI-141).
pub const ERRNO: &str = "On failure it returns 0x80020000 | errno.";

/// The sentence after FreeBSD's text.
pub const NOT_MEASURED: &str = "Sony's behaviour is not measured.";

/// Text safe inside a C comment: `*/` would end it.
fn in_comment(text: &str) -> String {
    text.replace("*/", "* /")
}

fn wrap(text: &str, first: &str, rest: &str) -> Vec<String> {
    let width = 108;
    let mut out = Vec::new();
    let mut line = first.to_string();
    let mut empty = true;
    for word in text.split_whitespace() {
        if !empty && line.chars().count() + 1 + word.chars().count() > width {
            out.push(std::mem::replace(&mut line, format!("{rest}{word}")));
        } else {
            if !empty {
                line.push(' ');
            }
            line.push_str(word);
        }
        empty = false;
    }
    out.push(line);
    out
}

/// A description's first sentence and the text after it, for headers and manual summaries.
pub fn description_parts(text: &str) -> (&str, &str) {
    let text = text.trim();
    let mut closing = Vec::new();
    for (at, c) in text.char_indices() {
        if closing.last() == Some(&c) {
            closing.pop();
        } else if let Some(close) = match c {
            '(' => Some(')'),
            '[' => Some(']'),
            '“' => Some('”'),
            '"' => Some('"'),
            '\'' if at == 0 || text[..at].ends_with(char::is_whitespace) => Some('\''),
            _ => None,
        } {
            closing.push(close);
        }
        if matches!(c, '.' | '!' | '?') {
            let mut end = at + c.len_utf8();
            let mut remaining = closing.as_slice();
            for next in text[end..].chars() {
                if remaining.last() != Some(&next) {
                    break;
                }
                remaining = &remaining[..remaining.len() - 1];
                end += next.len_utf8();
            }
            let word = text[..at + c.len_utf8()]
                .split_whitespace()
                .next_back()
                .unwrap_or("")
                .trim_start_matches(['(', '[', '"', '\'']);
            let abbreviation = c == '.'
                && ["e.g.", "i.e.", "etc.", "vs."].contains(&word.to_ascii_lowercase().as_str());
            let next_word = text[end..].split_whitespace().next().unwrap_or("");
            let identifier = next_word.chars().all(|c| !c.is_lowercase())
                && next_word.chars().any(|c| c == '_' || c.is_ascii_digit());
            let starts_sentence = next_word.starts_with(char::is_uppercase) && !identifier;
            if remaining.is_empty()
                && (!abbreviation || starts_sentence)
                && text[end..].starts_with(char::is_whitespace)
            {
                return (&text[..end], text[end..].trim());
            }
        }
    }
    (text, "")
}

/// The `/** */` block clangd shows for a declaration (ps4-abi decision-24), or `None` when nothing
/// describes it: a person's `doc` (which wins), else FreeBSD's description; the errno sentence where
/// `errno` (the measurement shows SCE's error conversion); a person's parameter docs as `@param`;
/// and last, below every fact, the FreeBSD description's reference. `params` are (name, doc) in
/// order.
pub fn block(
    doc: Option<&str>,
    freebsd: Option<&Freebsd>,
    params: &[(String, String)],
    errno: bool,
) -> Option<Vec<String>> {
    block_with_returns(doc, freebsd, params, errno, &[])
}

/// As [`block`], with return paragraphs in their written order.
pub fn block_with_returns(
    doc: Option<&str>,
    freebsd: Option<&Freebsd>,
    params: &[(String, String)],
    errno: bool,
    returns: &[String],
) -> Option<Vec<String>> {
    let freebsd = freebsd.filter(|_| doc.is_none());
    if doc.is_none() && freebsd.is_none() && params.is_empty() && returns.is_empty() {
        return None;
    }
    let mut out = vec!["/**".to_string()];
    let brief = doc
        .map(str::to_string)
        .or_else(|| freebsd.map(|f| f.description.text.clone()));
    let mut paragraphs: Vec<Vec<String>> = Vec::new();
    if let Some(brief) = brief {
        let (brief, rest) = description_parts(&brief);
        paragraphs.push(wrap(&in_comment(brief), " * @brief ", " *        "));
        for paragraph in rest.split("\n\n").filter(|p| !p.trim().is_empty()) {
            paragraphs.push(wrap(&in_comment(paragraph), " * ", " * "));
        }
    }
    if errno {
        paragraphs.push(vec![format!(" * {ERRNO}")]);
    }
    let mut lines: Vec<String> = Vec::new();
    for (name, text) in params {
        lines.extend(wrap(
            &in_comment(text),
            &format!(" * @param {name} "),
            " *        ",
        ));
    }
    if !lines.is_empty() {
        paragraphs.push(lines);
    }
    for (i, paragraph) in returns.iter().enumerate() {
        paragraphs.push(wrap(
            &in_comment(paragraph),
            if i == 0 { " * @return " } else { " *         " },
            " *         ",
        ));
    }
    // Whose the brief is, last: the facts come first, the provenance below them.
    if let Some(f) = freebsd {
        let d = &f.description;
        let short = d.commit.get(..12).unwrap_or(&d.commit);
        paragraphs.push(wrap(
            &in_comment(&format!(
                "FreeBSD {}({}) at {short} ({}), matched by {}. See LICENSE-FreeBSD for its notice. {NOT_MEASURED}",
                d.name, d.section, d.page, f.how
            )),
            " * ",
            " * ",
        ));
    }
    for (i, p) in paragraphs.into_iter().enumerate() {
        if i > 0 {
            out.push(" *".into());
        }
        out.extend(p);
    }
    out.push(" */".into());
    Some(out)
}

impl Docs {
    /// Read one source page's notice from its pinned tree.
    pub fn read_notice(
        &self,
        notices: &mut crate::freebsd_notice::Notices,
        commit: &str,
        page: &str,
    ) -> Result<(), String> {
        let tree = self
            .trees
            .iter()
            .find(|t| t.commit == commit)
            .ok_or_else(|| format!("no pinned FreeBSD tree at {commit}"))?;
        notices.read(
            &crate::Tree {
                name: tree.label.clone(),
                commit: tree.commit.clone(),
                dir: tree.dir.clone(),
            },
            page,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sentences_keep_abbreviations_and_enclosed_punctuation() {
        for first in [
            "Accepts CLOCK_REALTIME, CLOCK_MONOTONIC, etc.",
            "Accepts clock IDs, e.g.",
            "Accepts clock IDs, i.e.",
            "Compares cached vs.",
            "Accepts clock IDs, e.g. CLOCK_REALTIME.",
            "Accepts clock IDs, e.g. CLOCK2.",
            "Accepts clock IDs, i.e. clock constants.",
            "Reads clocks etc. from the cache.",
            "Compares cached vs. current state.",
            "Reads version 1.2 of the state.",
            "Reads the status (including cached. state).",
            "Reads the status \"including cached. state\".",
            "Reads the status (including cached state.)",
            "Reads the status \"including cached state.\"",
            "Reads the status ‘cached’ (including state!)",
            "Reads the status “including cached state?”",
            "Reads the status 'including cached state.'",
        ] {
            let text = format!("{first} Processes pending events.");
            assert_eq!(
                (first, "Processes pending events."),
                description_parts(&text)
            );
            let comment = block(Some(&text), None, &[], false).unwrap().join("\n");
            assert!(
                comment.contains(&format!(
                    " * @brief {first}\n *\n * Processes pending events."
                )),
                "{comment}"
            );
            // Without the second sentence there is no separate description paragraph.
            assert_eq!((first, ""), description_parts(first));
            let control = block(Some(first), None, &[], false).unwrap().join("\n");
            assert!(!control.contains("\n *\n"), "{control}");
        }
        assert_eq!(
            ("Reads status.", "Processes events."),
            description_parts("Reads status. Processes events.")
        );
    }

    #[test]
    fn a_description_is_one_line() {
        assert_eq!("a b c", one_line("a\u{a0}b\t c\n"));
    }

    #[test]
    fn nothing_to_say_is_no_block_and_a_person_wins() {
        assert_eq!(None, block(None, None, &[], true));
        let f = Freebsd {
            description: Description {
                name: "munmap".into(),
                section: "2".into(),
                text: "remove a mapping".into(),
                page: "lib/libc/sys/munmap.2".into(),
                commit: "5ed7eb0d97ba4436218e810f61bd059acba984c2".into(),
            },
            how: "its name".into(),
        };
        let theirs = block(None, Some(&f), &[], false)
            .expect("a block")
            .join("\n")
            .replace("\n * ", " ");
        assert!(theirs.contains("@brief remove a mapping"));
        assert!(theirs.contains("FreeBSD munmap(2) at 5ed7eb0d97ba"));
        assert!(theirs.contains(NOT_MEASURED));
        // The facts first, the provenance last; the control is the old order, the provenance
        // straight after the brief.
        let params = [("addr".to_string(), "the mapping".to_string())];
        let ordered = block(None, Some(&f), &params, true)
            .expect("a block")
            .join("\n");
        let at = |s: &str| {
            ordered
                .find(s)
                .unwrap_or_else(|| panic!("{s} in {ordered}"))
        };
        assert!(at("@brief") < at(ERRNO), "{ordered}");
        assert!(at(ERRNO) < at("@param addr"), "{ordered}");
        assert!(at("@param addr") < at("FreeBSD munmap(2)"), "{ordered}");
        assert!(
            ordered
                .replace("\n * ", " ")
                .ends_with(&format!("{NOT_MEASURED}\n */")),
            "{ordered}"
        );
        assert!(
            !ordered.contains("@brief remove a mapping\n *\n * FreeBSD"),
            "{ordered}"
        );
        let mine = block(Some("mine */ here"), Some(&f), &[], true)
            .expect("a block")
            .join("\n");
        assert!(mine.contains("@brief mine * / here"));
        assert!(!mine.contains("FreeBSD"));
        assert!(mine.contains(ERRNO));
    }
}
