// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `sets/<name>.list`: a person's list of which functions to work on first (ps4-abi ABI-129). One entry per
//! line, a name or a NID and the source of the choice to list it, and nothing measured. The checker
//! refuses an entry that names no export measured here or listed by ps4libdoc; `ps4-abi progress
//! --set` shows the set's progress in the order to name it. docs/sets-schema.md.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use atlas_external::ps4libdoc::ExportIndex;
use atlas_shared::nid;

pub const SCHEMA: &str = "orbatlas-set/1";

/// Where the sets live, beside `names/`.
pub const DIR: &str = "sets";

/// One line of a set: `[<library>:]<name or NID>`, then its source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Its line, from 1.
    pub line: usize,
    pub library: Option<String>,
    pub token: String,
    pub source: String,
}

impl Entry {
    /// The entry as written, without its source.
    pub fn written(&self) -> String {
        match &self.library {
            Some(l) => format!("{l}:{}", self.token),
            None => self.token.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Set {
    pub name: String,
    pub entries: Vec<Entry>,
}

/// Whether `token` could be a C identifier, the only thing a function name is here.
fn is_identifier(token: &str) -> bool {
    let mut chars = token.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Whether `name` could be a library's: an identifier, or several with a dot between them
/// (libSceMsgDialog.native).
fn is_library(name: &str) -> bool {
    name.split('.').all(is_identifier)
}

/// Whether `token` has a NID's shape: 11 characters of Sony's base64 alphabet.
fn is_nid_shape(token: &str) -> bool {
    token.len() == 11
        && token
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '-')
}

/// Set `name`'s text with its `schema` line naming orbatlas's schema ([`SCHEMA`], ATL-9.3), every
/// other byte kept: `None` where it does already. Refused where the text is not a set [`read`]
/// reads.
pub fn renamed(name: &str, text: &str) -> Result<Option<String>, String> {
    let before = read(name, text)?;
    let mut out = String::with_capacity(text.len());
    let mut changed = false;
    let mut seen = false;
    for line in text.split_inclusive('\n') {
        let t = line.trim();
        if !seen && !t.is_empty() && !t.starts_with('#') {
            seen = true;
            let words: Vec<&str> = t.split_whitespace().collect();
            if let ["schema", found] = words.as_slice() {
                if *found != SCHEMA {
                    out.push_str(&line.replacen(found, SCHEMA, 1));
                    changed = true;
                    continue;
                }
            }
        }
        out.push_str(line);
    }
    if read(name, &out)? != before {
        return Err(format!("{name}: renaming the schema changed an entry"));
    }
    Ok(changed.then_some(out))
}

/// Read set `name` from `text`. Strict: the first line that is not blank or a comment is
/// `schema <SCHEMA>`; every other is an entry and its source, separated by whitespace. A line it does
/// not understand is an error naming the line, never a line skipped.
pub fn read(name: &str, text: &str) -> Result<Set, String> {
    let mut entries = Vec::new();
    let mut schema = false;
    let mut faults = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let line = i + 1;
        let t = raw.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if !schema {
            let words: Vec<&str> = t.split_whitespace().collect();
            if words.len() == 2
                && words[0] == "schema"
                && atlas_format::schema::accepts(words[1], SCHEMA)
            {
                schema = true;
            } else {
                faults.push(format!(":{line}: the first line is `schema {SCHEMA}`"));
            }
            continue;
        }
        let (head, source) = t
            .split_once(char::is_whitespace)
            .map_or((t, ""), |(h, s)| (h, s.trim()));
        if source.is_empty() {
            faults.push(format!(":{line}: {head}: no source"));
            continue;
        }
        let (library, token) = match head.split_once(':') {
            Some((l, n)) => (Some(l.to_string()), n),
            None => (None, head),
        };
        if library.as_deref().is_some_and(|l| !is_library(l))
            || !(is_identifier(token) || is_nid_shape(token))
        {
            faults.push(format!(":{line}: {head}: not `[<library>:]<name or NID>`"));
            continue;
        }
        entries.push(Entry {
            line,
            library,
            token: token.to_string(),
            source: source.to_string(),
        });
    }
    if !schema && faults.is_empty() {
        faults.push(format!(": no `schema {SCHEMA}` line"));
    }
    if faults.is_empty() {
        Ok(Set {
            name: name.to_string(),
            entries,
        })
    } else {
        Err(faults.join("\n"))
    }
}

/// `sets/<name>.list` under `dir`, read.
pub fn load(dir: &Path, name: &str) -> Result<Set, String> {
    let path = path(dir, name);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    read(name, &text).map_err(|e| {
        e.lines()
            .map(|l| format!("{}{l}", path.display()))
            .collect::<Vec<_>>()
            .join("\n")
    })
}

pub fn path(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}.list"))
}

/// Every set in `dir`, by name.
pub fn names_in(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            e.file_name()
                .to_string_lossy()
                .strip_suffix(".list")
                .map(str::to_string)
        })
        .collect();
    out.sort();
    out
}

/// What an entry may name: every function measured here, by NID, with the libraries it was measured
/// in; and ps4libdoc's export tables.
#[derive(Debug, Default)]
pub struct Exports {
    pub measured: BTreeMap<String, BTreeSet<String>>,
    pub known: ExportIndex,
}

impl Exports {
    /// The functions of each of `libraries`' measurement in `measured_dir` (decision-26), and
    /// `external`'s tables.
    pub fn load(
        measured_dir: &Path,
        libraries: &[String],
        external: &Path,
    ) -> Result<Exports, String> {
        let mut measured: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for library in libraries {
            let doc = atlas_format::layout::read(measured_dir, library)?;
            for nid in doc["functions"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(k, _)| k)
            {
                measured
                    .entry(nid.clone())
                    .or_default()
                    .insert(library.clone());
            }
        }
        Ok(Exports {
            measured,
            known: ExportIndex::load(external)?,
        })
    }

    fn measured_in(&self, id: &str) -> Vec<String> {
        self.measured
            .get(id)
            .map(|l| l.iter().cloned().collect())
            .unwrap_or_default()
    }

    fn known_in(&self, id: &str) -> Vec<String> {
        self.known
            .exporters(id)
            .map(|(l, _)| l.iter().cloned().collect())
            .unwrap_or_default()
    }

    fn exported(&self, id: &str) -> bool {
        self.measured.contains_key(id) || self.known.exporters(id).is_some()
    }
}

/// An entry and the export it names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub entry: Entry,
    pub nid: String,
    /// The name that hashes to it: the entry's own, else ps4libdoc's.
    pub name: Option<String>,
    /// The libraries measured here that export it, restricted to the entry's library if it names one.
    pub measured: Vec<String>,
    /// The libraries ps4libdoc lists it as an export of, restricted the same way.
    pub known: Vec<String>,
}

/// Every entry of `set` resolved against `exports`, and every fault: an entry that names no measured
/// or ps4libdoc-known export, one its library does not export, or one listed twice. A name is looked
/// up by its hash first; a token that is no exported name is looked up as a NID.
pub fn resolve(set: &Set, exports: &Exports) -> (Vec<Resolved>, Vec<String>) {
    let mut out = Vec::new();
    let mut faults = Vec::new();
    let mut seen: BTreeMap<(Option<String>, String), usize> = BTreeMap::new();
    for e in &set.entries {
        let hashed = nid(&e.token);
        let (id, name) = if is_identifier(&e.token) && exports.exported(&hashed) {
            (hashed, Some(e.token.clone()))
        } else if is_nid_shape(&e.token) && exports.exported(&e.token) {
            let name = exports
                .known
                .exporters(&e.token)
                .and_then(|(_, n)| n.map(str::to_string));
            (e.token.clone(), name)
        } else {
            faults.push(format!(
                "{}:{}: {}: names no export measured here or listed by ps4libdoc",
                set.name, e.line, e.token
            ));
            continue;
        };
        let only = |libs: Vec<String>| -> Vec<String> {
            libs.into_iter()
                .filter(|l| e.library.as_ref().is_none_or(|want| want == l))
                .collect()
        };
        let (measured, known) = (only(exports.measured_in(&id)), only(exports.known_in(&id)));
        if measured.is_empty() && known.is_empty() {
            faults.push(format!(
                "{}:{}: {}: {} exports no such function, measured or in ps4libdoc",
                set.name,
                e.line,
                e.written(),
                e.library.as_deref().unwrap_or("?")
            ));
            continue;
        }
        if let Some(first) = seen.insert((e.library.clone(), id.clone()), e.line) {
            faults.push(format!(
                "{}:{}: {}: listed already, at line {first}",
                set.name,
                e.line,
                e.written()
            ));
            continue;
        }
        out.push(Resolved {
            entry: e.clone(),
            nid: id,
            name,
            measured,
            known,
        });
    }
    (out, faults)
}

/// Every `(library, nid)` the resolved entries name among the libraries measured: what the
/// workbench's list shows with the set on.
pub fn members(resolved: &[Resolved]) -> BTreeSet<(String, String)> {
    resolved
        .iter()
        .flat_map(|r| r.measured.iter().map(|l| (l.clone(), r.nid.clone())))
        .collect()
}

#[cfg(test)]
mod tests {

    /// ATL-9.3: a set's schema line renamed, every other byte kept; current once renamed. The
    /// control: a text that is no set is refused.
    #[test]
    fn a_sets_schema_line_is_renamed_and_nothing_else() {
        let text = "# a person's\nschema ps4-abi-set/1\nsceFoo the owner, 2026-09-28\n";
        let out = renamed("x", text).expect("reads").expect("changed");
        assert_eq!(text.replace("ps4-abi-set/1", SCHEMA), out);
        assert_eq!(Ok(None), renamed("x", &out));
        assert!(renamed("x", "sceFoo no schema\n").is_err());
    }

    use super::*;

    fn exports() -> Exports {
        let mut e = Exports::default();
        e.measured
            .entry(nid("sceKernelUsleep"))
            .or_default()
            .insert("libkernel".into());
        e
    }

    #[test]
    fn an_entry_s_library_may_have_a_dot_in_its_name() {
        let read = |head: &str| read("t", &format!("schema {SCHEMA}\n{head}  owner: a reason\n"));
        let set = read("libSceInvented.native:sceInvented").expect("reads");
        assert_eq!(
            Some("libSceInvented.native"),
            set.entries[0].library.as_deref()
        );
        // The controls: a dot with nothing beside it, and a function's name with one.
        for head in [
            "libSceInvented.:sceInvented",
            ".native:sceInvented",
            "sceInvented.native",
        ] {
            assert!(read(head).is_err(), "{head}");
        }
    }

    #[test]
    fn an_entry_resolves_by_name_or_nid_with_its_library() {
        let text = format!(
            "# a comment\nschema {SCHEMA}\nsceKernelUsleep  owner, 2026-09-27: a reason\n\
             libkernel:{}  the same export by its NID, another reason\n",
            nid("sceKernelUsleep")
        );
        let set = read("t", &text).expect("reads");
        assert_eq!(2, set.entries.len());
        let (resolved, faults) = resolve(&set, &exports());
        // The same export twice, once unqualified and once in its library, is two entries.
        assert_eq!(Vec::<String>::new(), faults);
        assert_eq!(Some("sceKernelUsleep".into()), resolved[0].name);
        assert_eq!(vec!["libkernel".to_string()], resolved[1].measured);
    }

    #[test]
    fn control_an_unknown_name_a_wrong_library_a_repeat_and_a_bare_line_are_refused() {
        let text = format!(
            "schema {SCHEMA}\nsceKernelUsleep  a reason\nsceKernelUsleepPlanted  a reason\n\
             libScePad:sceKernelUsleep  a reason\nsceKernelUsleep  again\n"
        );
        let set = read("t", &text).expect("reads");
        let (resolved, faults) = resolve(&set, &exports());
        assert_eq!(1, resolved.len());
        assert_eq!(3, faults.len(), "{faults:#?}");
        assert!(faults[0].contains("sceKernelUsleepPlanted: names no export"));
        assert!(faults[1].contains("libScePad exports no such function"));
        assert!(faults[2].contains("listed already, at line 2"));
        // A line without a source, a schema missing, and a token of no shape.
        let e = read("t", &format!("schema {SCHEMA}\nsceKernelUsleep\n")).expect_err("no source");
        assert!(e.contains(":2: sceKernelUsleep: no source"), "{e}");
        let e = read("t", "sceKernelUsleep a reason\n").expect_err("no schema");
        assert!(e.contains(":1: the first line is"), "{e}");
        let e = read("t", &format!("schema {SCHEMA}\nsce.Kernel a\n")).expect_err("no shape");
        assert!(e.contains("not `[<library>:]<name or NID>`"), "{e}");
    }
}
