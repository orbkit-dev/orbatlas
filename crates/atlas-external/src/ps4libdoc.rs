// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Facts about Sony's binaries that were established elsewhere, transposed into this repository's
//! format so they survive their source (ps4-abi decision-8). The first source is ps4libdoc: per firmware,
//! every dumped module's export and import tables with the names its authors recovered.
//!
//! ⚠ Every name is checked before it is kept: it must hash to the NID it is listed under. A name
//! that does not is kept apart as unverified — never used, never dropped.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};

use crate::known::{Known, List};
use crate::program::Program;

use serde::Deserialize;
use serde_json::{json, Value};

use atlas_shared::nid;

pub const SCHEMA: &str = "orbatlas-external/1";
/// The list's name, as words name whose a name is.
pub const NAME: &str = "ps4libdoc";
pub const URL: &str = "https://github.com/idc/ps4libdoc";

/// A branch of the source repository and the commit it was read at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Branch {
    pub name: String,
    pub commit: String,
}

/// `git --git-dir <repo>` with every GIT_* variable of this process cleared: a hook's GIT_DIR or
/// GIT_INDEX_FILE must never point git at another repository than the clone.
fn git_command(repo: &Path) -> Command {
    let mut command = atlas_shared::git::git();
    command.arg("--git-dir").arg(repo);
    command
}

fn git(repo: &Path, args: &[&str]) -> Result<String, String> {
    let done = git_command(repo)
        .args(args)
        .answered()
        .map_err(|e| format!("git: {e}"))?;
    if !done.status.success() {
        return Err(format!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&done.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&done.stdout).into_owned())
}

/// A firmware branch's sort key: `6.80_beta2` sorts after `6.72` and before `7.00`.
fn version_key(name: &str) -> (u32, u32, String) {
    let (number, rest) = name.split_once('_').unwrap_or((name, ""));
    let (major, minor) = number.split_once('.').unwrap_or((number, "0"));
    (
        major.parse().unwrap_or(u32::MAX),
        minor.parse().unwrap_or(u32::MAX),
        rest.to_string(),
    )
}

/// The firmware branches, oldest first, and the `doc` branch if there is one.
pub fn branches(repo: &Path) -> Result<(Vec<Branch>, Option<Branch>), String> {
    let listed = git(
        repo,
        &[
            "for-each-ref",
            "--format=%(refname:short) %(objectname)",
            "refs/heads",
        ],
    )?;
    let mut firmware = Vec::new();
    let mut doc = None;
    for line in listed.lines() {
        let Some((name, commit)) = line.split_once(' ') else {
            continue;
        };
        let branch = Branch {
            name: name.to_string(),
            commit: commit.to_string(),
        };
        if name.starts_with(|c: char| c.is_ascii_digit()) {
            firmware.push(branch);
        } else if name == "doc" {
            doc = Some(branch);
        }
    }
    firmware.sort_by_key(|b| version_key(&b.name));
    Ok((firmware, doc))
}

/// `git cat-file --batch` over `specs`, returning each object's bytes in order.
fn read_objects(repo: &Path, specs: &[String]) -> Result<Vec<Vec<u8>>, String> {
    let mut child = git_command(repo)
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .started()
        .map_err(|e| format!("git cat-file: {e}"))?;
    let mut stdin = child.stdin.take().ok_or("git cat-file: no stdin")?;
    let input = specs.join("\n") + "\n";
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
    let stdout = child.stdout.take().ok_or("git cat-file: no stdout")?;
    let mut reader = BufReader::new(stdout);
    let mut out = Vec::with_capacity(specs.len());
    for spec in specs {
        let mut header = String::new();
        reader
            .read_line(&mut header)
            .map_err(|e| format!("git cat-file: {e}"))?;
        let size: usize = header
            .split_whitespace()
            .nth(2)
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| format!("{spec}: {}", header.trim()))?;
        let mut body = vec![0u8; size + 1];
        reader
            .read_exact(&mut body)
            .map_err(|e| format!("git cat-file: {e}"))?;
        body.pop();
        out.push(body);
    }
    let _ = writer.join();
    let _ = child.wait();
    Ok(out)
}

fn parse_json<T: for<'de> Deserialize<'de>>(bytes: &[u8]) -> Result<T, String> {
    let text = String::from_utf8_lossy(bytes);
    serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())
}

/// One of ps4libdoc's dumps of a module path: its modules, their libraries and symbols.
#[derive(Debug, Default, Deserialize)]
struct Dump {
    #[serde(default)]
    modules: Vec<DumpModule>,
}

#[derive(Debug, Default, Deserialize)]
struct DumpModule {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    libraries: Vec<DumpLibrary>,
}

#[derive(Debug, Default, Deserialize)]
struct DumpLibrary {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    is_export: Option<bool>,
    #[serde(default)]
    symbols: Vec<DumpSymbol>,
}

#[derive(Debug, Default, Deserialize)]
struct DumpSymbol {
    #[serde(default)]
    encoded_id: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default, rename = "type")]
    kind: Option<String>,
}

/// A transposed module file as [`transpose`] writes it, as far as its readers need it.
#[derive(Debug, Default, Deserialize)]
struct Table {
    #[serde(default)]
    libraries: Vec<TableLibrary>,
}

#[derive(Debug, Default, Deserialize)]
struct TableLibrary {
    #[serde(default)]
    library: Option<String>,
    #[serde(default)]
    export: Option<bool>,
    #[serde(default)]
    symbols: Vec<TableRow>,
}

impl TableLibrary {
    /// The library's name, where the table lists its exports.
    fn exported(&self) -> Option<&str> {
        self.library
            .as_deref()
            .filter(|_| self.export == Some(true))
    }
}

/// A symbol row, `[nid, firmware]`, `[nid, firmware, name]` or `[nid, firmware, name, type]`; a
/// cell that is not text reads as absent.
#[derive(Debug, Default, Deserialize)]
#[serde(from = "Vec<Value>")]
struct TableRow {
    nid: Option<String>,
    firmware: Option<String>,
    name: Option<String>,
}

impl From<Vec<Value>> for TableRow {
    fn from(cells: Vec<Value>) -> Self {
        let text = |i: usize| cells.get(i).and_then(Value::as_str).map(str::to_string);
        TableRow {
            nid: text(0),
            firmware: text(1),
            name: text(2),
        }
    }
}

/// `known-names.json`: ps4libdoc's known names by the NID each hashes to; a name that is not text
/// reads as absent.
#[derive(Debug, Default, Deserialize)]
struct KnownNames {
    #[serde(default)]
    names: BTreeMap<String, Value>,
}

impl KnownNames {
    fn names(&self) -> impl Iterator<Item = (&String, &str)> {
        self.names
            .iter()
            .filter_map(|(id, n)| n.as_str().map(|n| (id, n)))
    }
}

/// `path`'s JSON, as `T`.
fn read_json<T: for<'de> Deserialize<'de>>(path: &Path, text: &str) -> Result<T, String> {
    serde_json::from_str(text).map_err(|e| format!("{}: {e}", path.display()))
}

/// The branches a fact holds on, as ranges over the branch order: `1.05-4.55,5.05-9.00`.
pub fn ranges(present: &BTreeSet<usize>, order: &[Branch]) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut run: Option<(usize, usize)> = None;
    for i in 0..=order.len() {
        let here = present.contains(&i);
        run = match (run, here) {
            (None, true) => Some((i, i)),
            (Some((s, _)), true) => Some((s, i)),
            (Some((s, e)), false) => {
                out.push(if s == e {
                    order[s].name.clone()
                } else {
                    format!("{}-{}", order[s].name, order[e].name)
                });
                None
            }
            (None, false) => None,
        };
    }
    out.join(",")
}

/// One row of a module's tables: which library, export or import, which NID.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Row {
    module: String,
    library: String,
    export: bool,
    nid: String,
}

#[derive(Debug, Default)]
struct Seen {
    firmware: BTreeSet<usize>,
    names: BTreeSet<String>,
    kind: Option<String>,
}

#[derive(Debug, Default)]
struct File {
    firmware: BTreeSet<usize>,
    rows: BTreeMap<Row, Seen>,
}

/// Every file the transposition writes, as relative path → text. Nothing is written.
pub fn transpose(repo: &Path) -> Result<BTreeMap<String, String>, String> {
    let (order, doc) = branches(repo)?;
    let mut files: BTreeMap<String, File> = BTreeMap::new();
    for (index, branch) in order.iter().enumerate() {
        let listed = git(repo, &["ls-tree", "-r", "--name-only", &branch.commit])?;
        let paths: Vec<&str> = listed.lines().filter(|p| p.ends_with(".json")).collect();
        let specs: Vec<String> = paths
            .iter()
            .map(|p| format!("{}:{p}", branch.commit))
            .collect();
        for (path, bytes) in paths.iter().zip(read_objects(repo, &specs)?) {
            let doc: Dump =
                parse_json(&bytes).map_err(|e| format!("{}:{path}: {e}", branch.name))?;
            let file = files.entry((*path).to_string()).or_default();
            file.firmware.insert(index);
            for module in doc.modules {
                let module_name = module.name.unwrap_or_default();
                for library in module.libraries {
                    let export = library.is_export == Some(true);
                    let library_name = library.name.unwrap_or_default();
                    for symbol in library.symbols {
                        let Some(id) = symbol.encoded_id else {
                            continue;
                        };
                        let row = Row {
                            module: module_name.clone(),
                            library: library_name.clone(),
                            export,
                            nid: id,
                        };
                        let seen = file.rows.entry(row).or_default();
                        seen.firmware.insert(index);
                        if let Some(name) = symbol.name.filter(|n| !n.is_empty()) {
                            seen.names.insert(name);
                        }
                        if let Some(kind) = symbol.kind {
                            seen.kind = Some(kind);
                        }
                    }
                }
            }
        }
    }

    let mut out = BTreeMap::new();
    let pins: Vec<Value> = order
        .iter()
        .chain(&doc)
        .map(|b| json!({"branch": b.name, "commit": b.commit}))
        .collect();
    for (path, file) in &files {
        let mut text = String::new();
        let _ = writeln!(text, "{{");
        let _ = writeln!(text, "  \"schema\": {},", json!(SCHEMA));
        let _ = writeln!(text, "  \"source\": {},", json!(URL));
        let _ = writeln!(
            text,
            "  \"path\": {},",
            json!(path.trim_end_matches(".json"))
        );
        let _ = writeln!(
            text,
            "  \"firmware\": {},",
            json!(ranges(&file.firmware, &order))
        );
        // Rows grouped by (module, library, export), each `[nid, firmware]` or `[nid, firmware,
        // name]`, with a symbol's type after the name where ps4libdoc gave one.
        let mut groups: BTreeMap<(&str, &str, bool), Vec<String>> = BTreeMap::new();
        let mut unverified = Vec::new();
        for (row, seen) in &file.rows {
            let verified = seen.names.iter().find(|n| nid(n) == row.nid);
            for bad in seen.names.iter().filter(|n| nid(n) != row.nid) {
                unverified.push(json!({"nid": row.nid, "name": bad, "hashes_to": nid(bad)}));
            }
            let mut cells = vec![json!(row.nid), json!(ranges(&seen.firmware, &order))];
            match (verified, &seen.kind) {
                (Some(name), Some(kind)) => cells.extend([json!(name), json!(kind)]),
                (Some(name), None) => cells.push(json!(name)),
                (None, Some(kind)) => cells.extend([Value::Null, json!(kind)]),
                (None, None) => {}
            }
            groups
                .entry((&row.module, &row.library, row.export))
                .or_default()
                .push(Value::Array(cells).to_string());
        }
        let _ = writeln!(text, "  \"unverified\": {},", Value::Array(unverified));
        let _ = writeln!(
            text,
            "  \"row\": [\"nid\", \"firmware\", \"name\", \"type\"],"
        );
        let _ = writeln!(text, "  \"libraries\": [");
        let last_group = groups.len().saturating_sub(1);
        for (g, ((module, library, export), rows)) in groups.iter().enumerate() {
            let _ = writeln!(
                text,
                "    {{\"module\": {}, \"library\": {}, \"export\": {export}, \"symbols\": [",
                json!(module),
                json!(library)
            );
            let last = rows.len().saturating_sub(1);
            for (i, row) in rows.iter().enumerate() {
                let _ = writeln!(text, "      {row}{}", if i == last { "" } else { "," });
            }
            let _ = writeln!(text, "    ]}}{}", if g == last_group { "" } else { "," });
        }
        let _ = writeln!(text, "  ]");
        let _ = writeln!(text, "}}");
        out.insert(path.clone(), text);
    }

    if let Some(doc) = &doc {
        let bytes = read_objects(repo, &[format!("{}:known_names.txt", doc.commit)])?;
        let names: BTreeMap<String, String> = String::from_utf8_lossy(&bytes[0])
            .trim_start_matches('\u{feff}')
            .lines()
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(|n| (nid(n), n.to_string()))
            .collect();
        let mut text = String::from("{\n");
        let _ = writeln!(text, "  \"schema\": {},", json!(SCHEMA));
        let _ = writeln!(text, "  \"source\": {},", json!(URL));
        let _ = writeln!(text, "  \"path\": \"doc:known_names.txt\",");
        let _ = writeln!(text, "  \"names\": {{");
        let last = names.len().saturating_sub(1);
        for (i, (id, name)) in names.iter().enumerate() {
            let _ = writeln!(
                text,
                "    {}: {}{}",
                json!(id),
                json!(name),
                if i == last { "" } else { "," }
            );
        }
        let _ = writeln!(text, "  }}\n}}");
        out.insert("known-names.json".into(), text);
    }

    let source = json!({
        "schema": SCHEMA,
        "source": URL,
        "branches": pins,
        "firmware_order": order.iter().map(|b| b.name.clone()).collect::<Vec<_>>(),
        "not_taken": {
            "header": "a C header: not a measurement, and CLAUDE.md forbids one as a source of content",
            "doc:unknown_nids.txt": "NIDs with no name, which adds nothing here",
            "misc": "not a firmware dump",
        },
    });
    let mut source_text = serde_json::to_string_pretty(&source).unwrap_or_default();
    source_text.push('\n');
    out.insert("source.json".into(), source_text);
    out.insert("README.md".into(), README.to_string());
    Ok(out)
}

const README: &str = "\
# ps4libdoc, transposed

GENERATED by `atlas-cli external-ps4libdoc` from a clone of [ps4libdoc](https://github.com/idc/ps4libdoc).
Do not edit; regenerate. decision-8.

**Thank you, idc and ps4libdoc's contributors.** Every function name in these files was recovered and
published by ps4libdoc: the module export and import tables of the PlayStation 4's system software, per
firmware from 1.05 to 9.00, with the symbol names its authors found. This repository keeps its own copy,
transposed, so the facts outlive any one place that hosts them; the source is ps4libdoc's, and the
commit of every branch read is in `source.json`.

What changed in the transposition, and nothing else:

- one file per module path, as in ps4libdoc, with all 22 firmware branches merged: each symbol row says
  on which firmware branches it appears, as ranges over `source.json`'s `firmware_order`;
- ⚠ every name was checked: it must hash to the NID it is listed under (SHA-1 with the fixed suffix,
  `crates/atlas-shared/src/lib.rs`). A name that does not is under `unverified`, with what it hashes to, and is
  never used;
- `known-names.json` is ps4libdoc's `doc:known_names.txt` keyed by the NID each name hashes to.

\"Since firmware X\" read from here means the first of ps4libdoc's dumps that lists a symbol. The dumps
have gaps, so it bounds when the symbol appeared from above; it does not date it.
";

/// Names for the NIDs `library` exports: from the transposed module at `source_path` (a console
/// path, e.g. `/system/common/lib/libkernel.sprx`), then from the known names. ⚠ The hash is
/// checked again here, so a hand-edited `external/` cannot slip a wrong name through. ⚠ ps4libdoc's
/// alone: a reader of known names asks [`crate::known`], which adds what other lists give.
pub fn names_in(
    library: &str,
    source_path: &str,
    external: &Path,
) -> Result<BTreeMap<String, Known>, String> {
    let mut out = BTreeMap::new();
    let module = format!("{}.json", source_path.trim_start_matches('/'));
    let module_file = external.join(&module);
    if let Ok(text) = std::fs::read_to_string(&module_file) {
        let doc: Table = read_json(&module_file, &text)?;
        for lib in &doc.libraries {
            if lib.exported() != Some(library) {
                continue;
            }
            for row in &lib.symbols {
                let (Some(id), Some(name)) = (&row.nid, &row.name) else {
                    continue;
                };
                if nid(name) == *id {
                    out.insert(
                        id.clone(),
                        Known {
                            name: name.clone(),
                            firmware: row.firmware.clone(),
                            file: module.clone(),
                            list: List::Ps4libdoc,
                        },
                    );
                }
            }
        }
    }
    let known_file = external.join("known-names.json");
    if let Ok(text) = std::fs::read_to_string(&known_file) {
        let doc: KnownNames = read_json(&known_file, &text)?;
        for (id, name) in doc.names() {
            if nid(name) == *id && !out.contains_key(id) {
                out.insert(
                    id.clone(),
                    Known {
                        name: name.to_string(),
                        firmware: None,
                        file: "known-names.json".into(),
                        list: List::Ps4libdoc,
                    },
                );
            }
        }
    }
    Ok(out)
}

/// As [`names_in`], for the library `measured` measures: its base image's module first, then
/// each other image's (ps4-abi ABI-149), which names an export only that image has, and dates one the base
/// image's module does not list (ps4-abi ABI-154).
pub fn names_of(
    library: &str,
    measured: &Value,
    external: &Path,
) -> Result<BTreeMap<String, Known>, String> {
    let source = |v: &Value| v["source_path"].as_str().unwrap_or("").to_string();
    let mut out = names_in(library, &source(&measured["image"]), external)?;
    for (_, other) in measured["other_images"].as_object().into_iter().flatten() {
        for (nid, k) in names_in(library, &source(other), external)? {
            match out.get(&nid) {
                Some(have) if have.firmware.is_some() || k.firmware.is_none() => {}
                _ => {
                    out.insert(nid, k);
                }
            }
        }
    }
    Ok(out)
}

/// Every export in `external`'s module tables, by NID: the libraries that export it and a name that
/// hashes to it, from the tables or the known names (ps4-abi ABI-91), else ps5rs's.
#[derive(Debug, Default)]
pub struct ExportIndex {
    by_nid: BTreeMap<String, (BTreeSet<String>, Option<String>)>,
    libraries: BTreeSet<String>,
}

/// What [`ExportIndex::check_import`] finds wrong with one import.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportFault {
    /// No table lists the NID as an export of any library.
    NotExported,
    /// Exported, but not by the library the image names.
    OtherLibrary(Vec<String>),
    /// Exported, and no name that hashes to it is known.
    Unnamed,
}

impl ExportIndex {
    pub fn load(external: &Path) -> Result<ExportIndex, String> {
        fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) -> Result<(), String> {
            let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, out)?;
                } else if path.extension().is_some_and(|e| e == "json") {
                    out.push(path);
                }
            }
            Ok(())
        }
        let mut files = Vec::new();
        for top in ["system", "system_ex"] {
            walk(&external.join(top), &mut files)?;
        }
        let mut index = ExportIndex::default();
        for path in files {
            let text =
                std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let doc: Table = read_json(&path, &text)?;
            for lib in &doc.libraries {
                let Some(library) = lib.exported() else {
                    continue;
                };
                index.libraries.insert(library.to_string());
                for row in &lib.symbols {
                    let Some(id) = &row.nid else { continue };
                    let entry = index.by_nid.entry(id.clone()).or_default();
                    entry.0.insert(library.to_string());
                    if let Some(name) = row.name.as_ref().filter(|n| nid(n) == *id) {
                        entry.1 = Some(name.clone());
                    }
                }
            }
        }
        let known = external.join("known-names.json");
        let text =
            std::fs::read_to_string(&known).map_err(|e| format!("{}: {e}", known.display()))?;
        let doc: KnownNames = read_json(&known, &text)?;
        for (id, name) in doc.names() {
            if let Some(entry) = index.by_nid.get_mut(id) {
                if entry.1.is_none() && nid(name) == *id {
                    entry.1 = Some(name.to_string());
                }
            }
        }
        for (id, known) in crate::ps5rs::names(&crate::ps5rs::beside(external))? {
            if let Some(entry) = index.by_nid.get_mut(&id) {
                entry.1.get_or_insert(known.name);
            }
        }
        Ok(index)
    }

    /// Whether any table lists exports of `library`.
    pub fn knows_library(&self, library: &str) -> bool {
        self.libraries.contains(library)
    }

    /// The libraries whose tables list `id` as an export, and a name that hashes to it; `None` when
    /// no table lists it (ps4-abi ABI-129).
    pub fn exporters(&self, id: &str) -> Option<(&BTreeSet<String>, Option<&str>)> {
        self.by_nid
            .get(id)
            .map(|(libs, name)| (libs, name.as_deref().filter(|n| nid(n) == id)))
    }

    /// The name `nid` hashes from, when ps4libdoc lists it as an export of `library`.
    pub fn check_import(&self, id: &str, library: &str) -> Result<&str, ImportFault> {
        let (libraries, name) = self.by_nid.get(id).ok_or(ImportFault::NotExported)?;
        if !libraries.contains(library) {
            return Err(ImportFault::OtherLibrary(
                libraries.iter().cloned().collect(),
            ));
        }
        // Checked again: the index is only as good as the hash.
        name.as_deref()
            .filter(|n| nid(n) == id)
            .ok_or(ImportFault::Unnamed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(names: &[&str]) -> Vec<Branch> {
        names
            .iter()
            .map(|n| Branch {
                name: (*n).into(),
                commit: String::new(),
            })
            .collect()
    }

    #[test]
    fn presence_is_written_as_ranges_over_the_branch_order() {
        let o = order(&["1.05", "1.06", "1.76", "2.00", "9.00"]);
        let set = |v: &[usize]| v.iter().copied().collect::<BTreeSet<_>>();
        assert_eq!("1.05-9.00", ranges(&set(&[0, 1, 2, 3, 4]), &o));
        assert_eq!("1.05-1.06,2.00", ranges(&set(&[0, 1, 3]), &o));
        assert_eq!("9.00", ranges(&set(&[4]), &o));
        assert_eq!("", ranges(&set(&[]), &o));
    }

    #[test]
    fn a_beta_sorts_between_its_neighbours() {
        let mut v = vec!["7.00", "6.80_beta2", "10.00", "6.72", "1.05"];
        v.sort_by_key(|n| version_key(n));
        assert_eq!(vec!["1.05", "6.72", "6.80_beta2", "7.00", "10.00"], v);
    }
}
