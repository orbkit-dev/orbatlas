// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `sets/<name>.list`: a person's list of which functions to work on first (ABI-129). One entry per
//! line, a name or a NID and the source of the choice to list it, and nothing measured. The checker
//! refuses an entry that names no export measured here or listed by ps4libdoc; `ps4-abi progress
//! --set` shows the set's progress in the order to name it. docs/sets-schema.md.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use atlas_external::ps4libdoc::ExportIndex;
use atlas_generate::progress::{self, Group};
use atlas_shared::nid;

pub const SCHEMA: &str = "ps4-abi-set/1";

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

/// Whether `token` has a NID's shape: 11 characters of Sony's base64 alphabet.
fn is_nid_shape(token: &str) -> bool {
    token.len() == 11
        && token
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '-')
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
            if t.split_whitespace().collect::<Vec<_>>() == ["schema", SCHEMA] {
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
        if library.as_deref().is_some_and(|l| !is_identifier(l))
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
    /// The functions of every `measured_dir/<lib>.json`, and `external`'s tables.
    pub fn load(measured_dir: &Path, external: &Path) -> Result<Exports, String> {
        let mut measured: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for library in atlas_generate::generate::measured_libraries(measured_dir) {
            let path = measured_dir.join(format!("{library}.json"));
            let text =
                std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let doc: serde_json::Value =
                serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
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

/// The layouts of `library` the set's `members` reach (ABI-138), by key: each an argument or the
/// return of a member ([`progress::Row::reached_from`]), and every other layout bound to a structure
/// that one of those is bound to (decision-22). What `tui --set` lists on the structure screen.
pub fn layouts(
    members: &BTreeSet<(String, String)>,
    library: &progress::Library,
) -> BTreeSet<String> {
    let layouts = || {
        library
            .entries
            .iter()
            .map(|e| &e.row)
            .filter(|r| r.kind == atlas_choices::names::Kind::Structure && !r.key.is_empty())
    };
    let reached: Vec<&progress::Row> = layouts()
        .filter(|r| {
            r.reached_from
                .as_ref()
                .is_some_and(|nid| members.contains(&(library.library.clone(), nid.clone())))
        })
        .collect();
    let bound: BTreeSet<&str> = reached.iter().filter_map(|r| r.name.as_deref()).collect();
    layouts()
        .filter(|r| {
            reached.iter().any(|x| x.key == r.key)
                || r.name.as_deref().is_some_and(|n| bound.contains(n))
        })
        .map(|r| r.key.clone())
        .collect()
}

/// One row of a set's progress: an entry, the library its row is from (none where nothing measured
/// it), and its row.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub resolved: Resolved,
    pub library: Option<String>,
    pub entry: progress::Entry,
}

/// Where a group comes in the order to name a set: what blocks the header first (contradicts), then
/// what only a person's part is left on (exhausted), then the rest of the work by how far it is,
/// then what nothing has touched, then what is done (ready), and last what libc declares, which is
/// no one's to name here (ABI-145).
pub fn naming_rank(group: Group) -> usize {
    match group {
        Group::Contradicts => 0,
        Group::Exhausted => 1,
        Group::InProgress => 2,
        Group::Untouched => 3,
        Group::Ready => 4,
        Group::Linked => 5,
        // Never a set's row: a set that names one queues it by its checklist (ABI-154).
        Group::System => 6,
    }
}

/// The rows of `resolved`, one per library measured that exports each entry, else one for the
/// unmeasured export, from `libraries` (each measured library's progress, by name). In the order to
/// name them: by [`naming_rank`], the measured before the unmeasured, then the higher percentage
/// first, then the set's own order.
pub fn rows(resolved: &[Resolved], libraries: &BTreeMap<String, progress::Library>) -> Vec<Row> {
    let mut out: Vec<(usize, Row)> = Vec::new();
    for (i, r) in resolved.iter().enumerate() {
        let mut found = false;
        for library in &r.measured {
            let entry = libraries.get(library).and_then(|lib| {
                lib.entries.iter().find(|e| {
                    e.row.kind == atlas_choices::names::Kind::Function && e.row.key == r.nid
                })
            });
            if let Some(entry) = entry {
                found = true;
                // ABI-154: a set that names a function only a system image exports queues it.
                let mut entry = entry.clone();
                if entry.group == Group::System {
                    entry.group = progress::queue_group(&entry.row, &entry.faults);
                }
                out.push((
                    i,
                    Row {
                        resolved: r.clone(),
                        library: Some(library.clone()),
                        entry,
                    },
                ));
            }
        }
        if !found {
            out.push((
                i,
                Row {
                    resolved: r.clone(),
                    library: None,
                    entry: progress::unmeasured_entry(&r.nid, r.name.as_deref(), &r.known),
                },
            ));
        }
    }
    out.sort_by(|(i, a), (j, b)| {
        naming_rank(a.entry.group)
            .cmp(&naming_rank(b.entry.group))
            // Within a group, what is measured before what is not.
            .then(a.library.is_none().cmp(&b.library.is_none()))
            .then(
                b.entry
                    .row
                    .progress
                    .percent()
                    .total_cmp(&a.entry.row.progress.percent()),
            )
            .then(i.cmp(j))
    });
    out.into_iter().map(|(_, r)| r).collect()
}

/// What `ps4-abi progress --set` prints: a summary line, then each row in the order to name it,
/// with its library, group, percentage and next step.
pub fn render(name: &str, rows: &[Row]) -> String {
    let count = |g: Group| rows.iter().filter(|r| r.entry.group == g).count();
    // The naming queue alone, as a library's progress counts it (ABI-145).
    let queue: Vec<&Row> = rows.iter().filter(|r| r.entry.group.queued()).collect();
    let mean = if queue.is_empty() {
        0.0
    } else {
        queue
            .iter()
            .map(|r| r.entry.row.progress.percent())
            .sum::<f64>()
            / queue.len() as f64
    };
    let mut out = format!(
        "set {name}: {} rows; ready {}, exhausted {}, in progress {}, untouched {}, contradicts {}; \
         mean {mean:.1}%; linked by libc {}\n",
        queue.len(),
        count(Group::Ready),
        count(Group::Exhausted),
        count(Group::InProgress),
        count(Group::Untouched),
        count(Group::Contradicts),
        count(Group::Linked),
    );
    for (i, r) in rows.iter().enumerate() {
        let p = &r.entry.row.progress;
        let next = progress::next_text(&r.entry);
        let library = r
            .library
            .clone()
            .unwrap_or_else(|| format!("not measured; {}", r.resolved.known.join(", ")));
        out.push_str(&format!(
            "  {:>3}. {} ({library})  {}  {:.0}% ({}/{})  {next}\n",
            i + 1,
            r.entry.row.shown(),
            r.entry.group.word(),
            p.percent(),
            p.established(),
            p.applicable()
        ));
    }
    out
}

#[cfg(test)]
mod tests {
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

    /// A library of `layouts`, each `(key, reached from, structure bound)`.
    fn library(layouts: &[(&str, &str, Option<&str>)]) -> progress::Library {
        let entry = |key: &str, from: &str, name: Option<&str>| progress::Entry {
            row: progress::Row {
                kind: atlas_choices::names::Kind::Structure,
                key: key.into(),
                name: name.map(str::to_string),
                ready: false,
                reached_from: Some(from.into()),
                progress: progress::Progress {
                    elements: Vec::new(),
                    not_applicable: Vec::new(),
                },
                libc: None,
                system: None,
            },
            faults: Vec::new(),
            group: Group::Untouched,
        };
        progress::Library {
            library: "libX".into(),
            entries: layouts.iter().map(|(k, f, n)| entry(k, f, *n)).collect(),
        }
    }

    fn keys(members: &[(&str, &str)], lib: &progress::Library) -> Vec<String> {
        let members = members
            .iter()
            .map(|(l, n)| (l.to_string(), n.to_string()))
            .collect();
        layouts(&members, lib).into_iter().collect()
    }

    #[test]
    fn a_sets_layouts_are_its_functions_and_those_bound_to_the_same_structure() {
        let lib = library(&[
            ("libX:A:arg0", "A", Some("S")),
            ("libX:B:arg1", "B", Some("S")),
            ("libX:B:arg2", "B", None),
            ("libX:C:arg0", "C", Some("T")),
        ]);
        assert_eq!(
            vec!["libX:A:arg0", "libX:B:arg1"],
            keys(&[("libX", "A")], &lib)
        );
        assert_eq!(
            vec!["libX:A:arg0", "libX:B:arg1", "libX:B:arg2"],
            keys(&[("libX", "B")], &lib)
        );
        // The control: the binding taken away leaves only A's own; A of another library, nothing.
        let unbound = library(&[("libX:A:arg0", "A", Some("S")), ("libX:B:arg1", "B", None)]);
        assert_eq!(vec!["libX:A:arg0"], keys(&[("libX", "A")], &unbound));
        assert!(keys(&[("libY", "A")], &lib).is_empty());
    }
}
