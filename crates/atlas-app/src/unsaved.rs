// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What a session holds that its names files do not (ps4-abi ABI-136.8): each entry an edit changed since
//! the file was read or last saved, and the parts of it that differ, so a front end can mark each
//! field it shows as unsaved. Computed from the names as edited and the file's text as it was read,
//! never from what a front end remembers sending.

use std::path::PathBuf;

use serde::Serialize;
use serde_json::{Map, Value};

/// Every unsaved edit of every library opened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Unsaved {
    pub files: Vec<File>,
    /// The parts changed across every file: what a top bar counts.
    pub edits: usize,
}

/// One names file with edits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct File {
    pub library: String,
    pub path: PathBuf,
    pub entries: Vec<Entry>,
    /// Top-level keys of the file that changed, besides its functions and structures.
    pub other: Vec<String>,
    /// ATL-73: the platform of a names file of another platform than the session's.
    pub platform: Option<String>,
}

/// One entry of `functions` or `structures` that differs from the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Entry {
    /// `functions` or `structures`.
    pub list: String,
    /// A function's NID, or a structure's name.
    pub id: String,
    /// The entry's `when`, where it is a variant (ps4-abi decision-29 §7).
    pub when: Option<Value>,
    /// What differs: a key (`function`, `returns`, `doc`, `sources`, …), a parameter's or field's
    /// key (`params.0.name`), a whole parameter or field added or removed (`params.1`), or
    /// `removed` for an entry the file has and the session no longer does; ATL-70: `from` for every
    /// part a take wrote, the structures taken with it included ([`folded`]).
    pub parts: Vec<String>,
}

/// An entry's identity across the file and the session: its list, its NID or name, its `when`.
fn identity(list: &str, entry: &Value) -> (String, Option<Value>) {
    if list == "structures" && entry.get("id").is_some() {
        return (atlas_choices::structure_id::entry_key(entry, false), None);
    }
    let id = match list {
        "functions" => entry["function"]
            .as_str()
            .map(atlas_shared::nid)
            .unwrap_or_default(),
        _ => entry["structure"].as_str().unwrap_or_default().to_string(),
    };
    (id, entry.get("when").cloned())
}

/// The keys of an entry's members, as its list names them.
fn members(list: &str) -> &'static str {
    if list == "functions" {
        "params"
    } else {
        "fields"
    }
}

/// The parts of `now` that differ from `before` (either absent: every key of the other).
fn parts(list: &str, before: Option<&Value>, now: Option<&Value>) -> Vec<String> {
    let empty = Map::new();
    let b = before.and_then(Value::as_object).unwrap_or(&empty);
    let n = now.and_then(Value::as_object).unwrap_or(&empty);
    let mut keys: Vec<&String> = b.keys().chain(n.keys()).collect();
    keys.sort();
    keys.dedup();
    let key_of_members = members(list);
    let mut out = Vec::new();
    for key in keys {
        // IDs are automatic metadata, not a choice to show in the unsaved list.
        if key == "id" || key == "previous_ids" || b.get(key) == n.get(key) {
            continue;
        }
        if key == key_of_members {
            let none = Vec::new();
            let bm = b.get(key).and_then(Value::as_array).unwrap_or(&none);
            let nm = n.get(key).and_then(Value::as_array).unwrap_or(&none);
            for i in 0..bm.len().max(nm.len()) {
                match (bm.get(i), nm.get(i)) {
                    (Some(x), Some(y)) if x == y => {}
                    (Some(x), Some(y)) => {
                        let (x, y) = (x.as_object(), y.as_object());
                        let mut inner: Vec<&String> =
                            x.into_iter().chain(y).flat_map(|m| m.keys()).collect();
                        inner.sort();
                        inner.dedup();
                        for k in inner {
                            if x.and_then(|m| m.get(k)) != y.and_then(|m| m.get(k)) {
                                out.push(format!("{key}.{i}.{k}"));
                            }
                        }
                    }
                    _ => out.push(format!("{key}.{i}")),
                }
            }
        } else {
            out.push(key.clone());
        }
    }
    out
}

/// ATL-70 (decision-20): one take counts as one unsaved edit. In an entry recorded as taken
/// (`from`), every part the take writes is one part, `from`, its readiness with it (a take drops
/// it, or, sent from the other side, marks it, ATL-73); the entry's own `note` and `when`, which a
/// take keeps, stay parts of their own, as `ready` does where nothing else changed. In an entry an
/// edit made its own (its `from` dropped, [`crate::take::settle`]), the edit's parts are counted
/// and the `from` dropped with them is not.
fn folded(p: Vec<String>, now: &Value) -> Vec<String> {
    if now.get("from").is_some() {
        let (mut kept, taken): (Vec<String>, Vec<String>) = p
            .into_iter()
            .partition(|q| matches!(q.as_str(), "note" | "when" | "ready"));
        if !taken.is_empty() {
            kept.retain(|q| q != "ready");
            kept.push("from".into());
            kept.sort();
        }
        kept
    } else if p.len() > 1 {
        p.into_iter().filter(|q| q != "from").collect()
    } else {
        p
    }
}

/// The NIDs of the functions whose entry a take made since the file was read, each with the
/// platform it names: the structures taken with them are parts of the same take.
fn takes(before: &Map<String, Value>, now: &Map<String, Value>) -> Vec<(String, Value)> {
    let none = Vec::new();
    let b = before
        .get("functions")
        .and_then(Value::as_array)
        .unwrap_or(&none);
    now.get("functions")
        .and_then(Value::as_array)
        .unwrap_or(&none)
        .iter()
        .filter_map(|entry| {
            let from = entry.get("from")?;
            let who = identity("functions", entry);
            let was = b.iter().find(|e| identity("functions", e) == who);
            folded(parts("functions", was, Some(entry)), entry)
                .iter()
                .any(|q| q == "from")
                .then(|| (who.0, from.clone()))
        })
        .collect()
}

/// What differs between `before`, the names file as read, and `now`, the session's names.
pub fn file(
    library: &str,
    path: PathBuf,
    before: &Map<String, Value>,
    now: &Map<String, Value>,
) -> File {
    let taken = takes(before, now);
    let of_a_take = |list: &str, entry: &Value| {
        list == "structures"
            && entry.get("from").is_some_and(|from| {
                atlas_choices::names::bound_keys(entry).iter().any(|k| {
                    taken
                        .iter()
                        .any(|(nid, f)| f == from && k.split(':').nth(1) == Some(nid))
                })
            })
    };
    let mut entries = Vec::new();
    for list in ["functions", "structures"] {
        let none = Vec::new();
        let b = before.get(list).and_then(Value::as_array).unwrap_or(&none);
        let n = now.get(list).and_then(Value::as_array).unwrap_or(&none);
        let mut unmatched: Vec<&Value> = b.iter().collect();
        for entry in n {
            let who = identity(list, entry);
            let was = unmatched
                .iter()
                .position(|e| {
                    if list == "structures" {
                        atlas_choices::structure_id::same_entry(e, entry, false, b)
                    } else {
                        identity(list, e) == who
                    }
                })
                .map(|i| unmatched.remove(i));
            if of_a_take(list, entry) {
                continue;
            }
            let p = folded(parts(list, was, Some(entry)), entry);
            if !p.is_empty() {
                entries.push(Entry {
                    list: list.into(),
                    id: if list == "structures" {
                        entry["structure"].as_str().unwrap_or_default().into()
                    } else {
                        who.0
                    },
                    when: entry.get("when").cloned(),
                    parts: p,
                });
            }
        }
        for gone in unmatched {
            if of_a_take(list, gone) {
                continue;
            }
            let (id, when) = identity(list, gone);
            entries.push(Entry {
                list: list.into(),
                id: if list == "structures" {
                    gone["structure"].as_str().unwrap_or_default().into()
                } else {
                    id
                },
                when: gone.get("when").cloned().or(when),
                parts: vec!["removed".into()],
            });
        }
    }
    let mut other: Vec<String> = before
        .keys()
        .chain(now.keys())
        .filter(|k| !matches!(k.as_str(), "functions" | "structures"))
        .filter(|k| before.get(*k) != now.get(*k))
        .cloned()
        .collect();
    other.sort();
    other.dedup();
    File {
        library: library.into(),
        path,
        entries,
        other,
        platform: None,
    }
}

impl Unsaved {
    /// The files, with what they count.
    pub fn of(files: Vec<File>) -> Unsaved {
        let edits = files
            .iter()
            .map(|f| f.other.len() + f.entries.iter().map(|e| e.parts.len()).sum::<usize>())
            .sum();
        Unsaved { files, edits }
    }
}

impl Unsaved {
    /// As atlas-api answers it (ATL-20): each file by its library and kind, each part as `<list>
    /// <id> <part>`, a variant's `when` after its id; no path, which is the host's.
    pub fn api(&self) -> atlas_api::Unsaved {
        let files = self
            .files
            .iter()
            .map(|f| {
                let annotations = f.entries.iter().any(|e| e.list.starts_with("annotations."));
                let mut parts: Vec<String> = f.other.clone();
                for e in &f.entries {
                    let id = match &e.when {
                        Some(when) => format!("{} {when}", e.id),
                        None => e.id.clone(),
                    };
                    for p in &e.parts {
                        parts.push(format!("{} {id} {p}", e.list));
                    }
                }
                atlas_api::UnsavedFile {
                    library: f.library.clone(),
                    file: if annotations { "annotations" } else { "names" }.into(),
                    parts,
                    platform: f.platform.clone(),
                }
            })
            .collect();
        atlas_api::Unsaved { files }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn count(before: &Value, now: &Value) -> usize {
        let (b, n) = (before.as_object().expect("b"), now.as_object().expect("n"));
        Unsaved::of(vec![file("libSceTiny", PathBuf::new(), b, n)]).edits
    }

    #[test]
    fn structure_applicability_matches_firmware_sets_with_different_scope_control() {
        let id = format!("str_{}", "a".repeat(64));
        let before = json!({"structures":[
            {"id":id,"structure":"Default","opaque":true},
            {"id":id,"structure":"Variant","opaque":true,"when":{"firmware":["1.00","2.00"]}}
        ]});
        let mut after = before.clone();
        after["structures"][1]["structure"] = json!("Renamed");
        after["structures"][1]["when"]["firmware"] = json!(["2.00", "1.00"]);
        let changed = |after: &Value| {
            file(
                "Synthetic",
                PathBuf::new(),
                before.as_object().unwrap(),
                after.as_object().unwrap(),
            )
        };
        let result = changed(&after);
        assert_eq!(result.entries.len(), 1);
        assert_eq!(result.entries[0].parts, ["structure", "when"]);
        // Control: another applicability is a removal and addition, despite the shared ID.
        after["structures"][1]["when"]["firmware"] = json!(["3.00"]);
        assert_eq!(changed(&after).entries.len(), 2);
    }

    #[test]
    fn structure_rename_is_one_unsaved_entry_with_dropped_id_control() {
        let before = json!({"structures":[{"id":format!("str_{}", "a".repeat(64)), "structure":"Before", "fields":[{"offset":0,"name":"value","type":"int"}]}]});
        let mut after = before.clone();
        after["structures"][0]["structure"] = json!("After");
        after["structures"][0]["previous_ids"] = json!([format!("str_{}", "b".repeat(64))]);
        let changed = |after: &Value| {
            file(
                "Synthetic",
                PathBuf::new(),
                before.as_object().unwrap(),
                after.as_object().unwrap(),
            )
        };
        let result = changed(&after);
        assert_eq!(result.entries.len(), 1);
        assert_eq!(result.entries[0].id, "After");
        assert_eq!(result.entries[0].parts, ["structure"]);
        after["structures"][0].as_object_mut().unwrap().remove("id");
        assert_eq!(changed(&after).entries.len(), 2);
    }

    /// ATL-70 (decision-20): one take counts as one unsaved edit, the structure taken with it,
    /// the parts it replaced and the readiness it dropped included; this entry's own note, edited
    /// beside it, is one more. The control: the same parts written with no `from` count by parts.
    #[test]
    fn one_take_is_one_unsaved_edit() {
        let nid = atlas_shared::nid("sceTinyTakesMode");
        let key = format!("libSceTiny:{nid}:arg0");
        let before = json!({"functions": [{"function": "sceTinyTakesMode", "ready": true,
            "returns": "int64_t", "note": "mine"}]});
        let taken = |from: Option<&str>, note: &str| {
            let mut f = json!({"function": "sceTinyTakesMode", "returns": "int32_t",
                "params": [{"name": "mode", "type": "struct Mode *"}],
                "sources": [{"for": ["returns"], "kind": "reading"}], "note": note});
            let mut s = json!({"structure": "Mode", "measured": key, "fields": []});
            if let Some(from) = from {
                f["from"] = from.into();
                s["from"] = from.into();
            }
            json!({"functions": [f], "structures": [s]})
        };
        assert_eq!(count(&before, &taken(Some("ps4"), "mine")), 1);
        assert_eq!(count(&before, &taken(Some("ps4"), "other words")), 2);
        // Control: the same parts, no take, count by parts.
        assert!(count(&before, &taken(None, "mine")) > 2);
        // An edit that made the taken entry its own counts its own parts, not the `from` dropped.
        let saved = taken(Some("ps4"), "mine");
        let mut edited = saved.clone();
        edited["functions"][0]
            .as_object_mut()
            .expect("an object")
            .remove("from");
        edited["functions"][0]["params"][0]["name"] = "how".into();
        assert_eq!(count(&saved, &edited), 1);
    }
}
