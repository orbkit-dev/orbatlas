// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps5rs's list of names (atl-107.78), a second list beside ps4libdoc's: `data/nids.csv` of the
//! pinned commit, a NID and a name per line with columns this reads nothing of. What is written into
//! external/ps5rs ([`written`]) is only the names of the exports measured/ holds that ps4libdoc does
//! not name, and [`crate::known`] reads them back.
//!
//! ⚠ Names only: no library, prototype or meaning is taken from that project. The list is a
//! stranger's text, and a name goes into C, headers, the decompiler's console and paths, so a name
//! that is no C identifier is left out, when the file is written and again when it is read.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::json;

use atlas_shared::nid;

use crate::known::{Known, List};

/// The list's name, as a proposal's source says it, and its directory in external/.
pub const NAME: &str = "ps5rs";
pub const URL: &str = "https://github.com/claimore22/ps5rs";
pub const SCHEMA: &str = "orbatlas-external/1";
/// The file external/ps5rs holds its names in.
pub const FILE: &str = "known-names.json";
/// The list's first line, whose first and third columns are read.
const HEADER: &str = "nid,nid_hex,name,library,derived,sources";

/// The pinned list, as the caller found it: pins.toml's `[ps5rs]` and where the file is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct At {
    /// The file (or, for a test, a synthetic one).
    pub file: PathBuf,
    /// The full 40-digit commit it is of.
    pub commit: String,
    /// The file's path in the repository.
    pub path: String,
    pub sha256: String,
}

impl At {
    /// The list's text; an error where the file is missing or is not the pinned one, since the
    /// commit written beside the names would not be theirs.
    pub fn read(&self) -> Result<String, String> {
        let shown = self.file.display();
        let bytes = std::fs::read(&self.file)
            .map_err(|e| format!("{shown}: {e}; run `cargo xtask bootstrap`"))?;
        let have = atlas_shared::sha256(&bytes);
        if have != self.sha256 {
            return Err(format!("{shown} is {have}, pins.toml says {}", self.sha256));
        }
        String::from_utf8(bytes).map_err(|e| format!("{shown}: {e}"))
    }
}

/// What became of the list's lines: each is counted once, in the order of the fields.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Counts {
    /// Lines after the header that are not empty.
    pub lines: usize,
    /// Lines that are not the header's six columns.
    pub unread: usize,
    /// Names that do not hash to the NID they are listed under.
    pub other_hash: usize,
    /// Names that hash to their NID and are no C identifier.
    pub not_identifiers: usize,
    /// Names of a NID that no measured library exports.
    pub not_exported: usize,
    /// Names of an export ps4libdoc names.
    pub ps4libdoc: usize,
    /// Names of a NID listed under two names that both hash to it: neither is kept.
    pub ambiguous: usize,
    /// NIDs named in the file written.
    pub kept: usize,
}

impl Counts {
    pub fn said(&self) -> String {
        format!(
            "{} line(s): {} not six columns, {} whose name does not hash to its NID, {} whose name \
             is no C identifier, {} of a NID no measured library exports, {} ps4libdoc names, {} \
             where two names hash to one NID; {} name(s) kept",
            self.lines,
            self.unread,
            self.other_hash,
            self.not_identifiers,
            self.not_exported,
            self.ps4libdoc,
            self.ambiguous,
            self.kept
        )
    }
}

/// Whether `name` may be used as it is wherever a name goes.
fn identifier(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The files of external/ps5rs, by path under it, from the list `text` of `at`: `unnamed` is every
/// NID a measured library exports with no name of ps4libdoc's, `exported` every NID one exports.
/// Nothing is written. A list whose first line is another is refused: its columns are not known.
pub fn written(
    at: &At,
    text: &str,
    exported: &BTreeSet<String>,
    unnamed: &BTreeSet<String>,
) -> Result<(BTreeMap<String, String>, Counts), String> {
    let mut lines = text.lines();
    let first = lines.next().unwrap_or_default();
    if first != HEADER {
        return Err(format!(
            "{}: the first line is {first:?}, not {HEADER:?}",
            at.file.display()
        ));
    }
    let mut counts = Counts::default();
    let mut found: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for line in lines.filter(|l| !l.trim().is_empty()) {
        counts.lines += 1;
        let cells: Vec<&str> = line.split(',').collect();
        let [id, _, name, _, _, _] = cells[..] else {
            counts.unread += 1;
            continue;
        };
        let count = if nid(name) != id {
            &mut counts.other_hash
        } else if !identifier(name) {
            &mut counts.not_identifiers
        } else if !exported.contains(id) {
            &mut counts.not_exported
        } else if !unnamed.contains(id) {
            &mut counts.ps4libdoc
        } else {
            let names = found.entry(id).or_default();
            if !names.contains(&name) {
                names.push(name);
            }
            continue;
        };
        *count += 1;
    }
    let mut names: BTreeMap<&str, &str> = BTreeMap::new();
    for (id, all) in found {
        match all[..] {
            [one] => {
                names.insert(id, one);
            }
            _ => counts.ambiguous += all.len(),
        }
    }
    counts.kept = names.len();

    let mut out = String::from("{\n");
    for (key, value) in [
        ("schema", SCHEMA),
        ("source", URL),
        ("commit", &at.commit),
        ("path", &at.path),
        ("sha256", &at.sha256),
    ] {
        let _ = writeln!(out, "  {}: {},", json!(key), json!(value));
    }
    out.push_str("  \"names\": {");
    for (i, (id, name)) in names.iter().enumerate() {
        let comma = if i == 0 { "" } else { "," };
        let _ = write!(out, "{comma}\n    {}: {}", json!(id), json!(name));
    }
    out.push_str(if names.is_empty() {
        "}\n}\n"
    } else {
        "\n  }\n}\n"
    });
    Ok((
        BTreeMap::from([
            (FILE.to_string(), out),
            ("README.md".to_string(), README.to_string()),
        ]),
        counts,
    ))
}

const README: &str = "\
# ps5rs's names

GENERATED by `atlas-cli external-ps5rs` from `data/nids.csv` of [ps5rs](https://github.com/claimore22/ps5rs)
at the commit `known-names.json` records. Do not edit; regenerate.

**Thank you, claimore22 and ps5rs's contributors, and everyone whose lists it brings together.** Every
name in `known-names.json` is one ps5rs published for an export that ps4libdoc does not name. ps5rs's
README says that its NID name database was sourced from the community-maintained catalog of
[SharpEmu](https://github.com/sharpemu/sharpemu) (GPL-2.0): thank you, SharpEmu's contributors.

What is here, and nothing else:

- a name by the NID of an export that `measured/` holds and `external/ps4libdoc/` gives no name;
- \u{26a0} every name was checked: it hashes to the NID it is under (SHA-1 with the fixed suffix,
  `crates/atlas-shared/src/lib.rs`). A name that does not, or that is no C identifier, is left out, and
  so is a NID listed under two names that both hash to it;
- names only: no prototype, library or meaning is taken from that project.

ps5rs is released under GPL-2.0-only (its `LICENSE`). A name here is a proposal: it is a choice only
where a person takes it into `names/`.
";

/// ps5rs's directory in external/, beside ps4libdoc's `external`.
pub fn beside(external: &Path) -> PathBuf {
    external.with_file_name(NAME)
}

/// `known-names.json` as its reader needs it.
#[derive(Debug, Deserialize)]
struct Names {
    commit: String,
    names: BTreeMap<String, String>,
}

/// The names of `dir` (external/ps5rs) by the NID each hashes to; none where the project holds no
/// such list.
pub(crate) fn names(dir: &Path) -> Result<BTreeMap<String, Known>, String> {
    let path = dir.join(FILE);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let doc: Names = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    if doc.commit.len() != 40 || !doc.commit.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!(
            "{}: its commit is not 40 hex digits",
            path.display()
        ));
    }
    Ok(doc
        .names
        .into_iter()
        .filter(|(id, name)| identifier(name) && nid(name) == *id)
        .map(|(id, name)| {
            let known = Known {
                name,
                firmware: None,
                file: FILE.into(),
                list: List::Ps5rs {
                    commit: doc.commit.clone(),
                },
            };
            (id, known)
        })
        .collect())
}
