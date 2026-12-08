// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Validate a complete rename trial in every scope in which its references are read.

use std::collections::{BTreeMap, BTreeSet};

use atlas_choices::{constant_sets, scopes};
use serde_json::{json, Map, Value};

use crate::Refusal;

type Document = Map<String, Value>;

fn items<'a>(doc: &'a Document, section: &str) -> &'a [Value] {
    doc.get(section)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

// Array position is retained only inside this rename trial, before publication. It identifies
// the same declaration/reference on both sides, including legacy declarations acquiring IDs.
fn indexed(doc: &Document) -> Document {
    let mut doc = doc.clone();
    for entries in doc.values_mut().filter_map(Value::as_array_mut) {
        for (i, entry) in entries.iter_mut().enumerate() {
            if entry.is_object() {
                entry["_rename_index"] = json!(i);
            }
        }
    }
    doc
}

// Recognize only associations actually adopted by the trial, using the original ordered
// document. Untouched legacy families retain exactly their existing resolution semantics.
fn indexed_before(before: &Document, after: &Document) -> Document {
    let original = items(before, "structures");
    let ids = atlas_choices::structure_id::adoption_ids(original);
    let mut before = indexed(before);
    if let Some(entries) = before.get_mut("structures").and_then(Value::as_array_mut) {
        for (entry, id) in entries.iter_mut().zip(ids) {
            if entry.get("id").is_none() {
                if let Some(id) = id.filter(|id| {
                    items(after, "structures").iter().any(|new| {
                        new.get("id") == Some(id)
                            && atlas_choices::structure_id::same_applicability(entry, new)
                    })
                }) {
                    entry["id"] = id;
                }
            }
        }
    }
    before
}

fn declarations(doc: &Document, annotations: bool) -> Result<BTreeMap<String, String>, Refusal> {
    let key = if annotations { "name" } else { "structure" };
    let mut resolved = BTreeMap::new();
    for entry in items(doc, "structures") {
        let Some(name) = entry[key].as_str() else {
            continue;
        };
        let identity = format!(
            "\0rename:{}:{}\0",
            if annotations { "local" } else { "public" },
            entry["_rename_index"]
        );
        if resolved.insert(name.into(), identity).is_some() {
            return Err(Refusal(format!(
                "the projected name {name} collides with another structure"
            )));
        }
    }
    Ok(resolved)
}

fn reference_fields(value: &Value, path: &str, out: &mut BTreeMap<String, Value>) {
    match value {
        Value::Array(values) => {
            for (i, value) in values.iter().enumerate() {
                reference_fields(value, &format!("{path}[{i}]"), out);
            }
        }
        Value::Object(object) => {
            for (key, value) in object {
                if ["sources", "image"].contains(&key.as_str()) {
                    continue;
                }
                let path = format!("{path}.{key}");
                if ["type", "returns"].contains(&key.as_str()) {
                    out.insert(path, value.clone());
                } else {
                    reference_fields(value, &path, out);
                }
            }
        }
        _ => {}
    }
}

fn references(doc: &Document, resolved: &BTreeMap<String, String>) -> BTreeMap<String, Value> {
    let names: Vec<_> = resolved
        .iter()
        .map(|(name, id)| (name.as_str(), id.as_str()))
        .collect();
    let mut out = BTreeMap::new();
    for (section, entries) in doc {
        for entry in entries.as_array().into_iter().flatten() {
            let path = format!("{section}[{}]", entry["_rename_index"]);
            let mut entry = entry.clone();
            constant_sets::respell_references(&mut entry, &names);
            reference_fields(&entry, &path, &mut out);
            if section == "bindings" {
                if let Some(name) = entry["structure"].as_str() {
                    out.insert(
                        format!("{path}.structure"),
                        json!(resolved.get(name).map_or(name, String::as_str)),
                    );
                }
            }
        }
    }
    out
}

fn annotation_scope(doc: &Document, measured: Option<&Value>, arm: scopes::Arm) -> Document {
    let mut doc = doc.clone();
    let Some(measured) = measured else { return doc };
    for entries in doc.values_mut().filter_map(Value::as_array_mut) {
        entries.retain(|entry| {
            let address = entry
                .get("function")
                .or_else(|| entry.get("address"))
                .and_then(Value::as_str)
                .and_then(atlas_choices::names::parse_address);
            let Some(address) = address else { return true };
            let record = measured["functions"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(_, record)| record)
                .find(|record| {
                    record["address"]
                        .as_str()
                        .and_then(atlas_choices::names::parse_address)
                        == Some(address)
                });
            let arms = record
                .map(atlas_generate::versions::arms)
                .unwrap_or_default();
            arms.is_empty()
                || arms.into_iter().any(|sdk| {
                    scopes::Scope {
                        firmware: None,
                        sdk: Some(sdk),
                    }
                    .covers("", arm)
                })
        });
    }
    doc
}

/// One validator for public and image-local renames. Project the whole names file at each
/// firmware and SDK interval, then compare the resolved identity of every type reference.
/// Annotation spellings use the same projected public declarations, overridden by local ones.
/// With a firmware, only that exact annotation document's scope is read; without one, every
/// firmware named by the file and the open remainder are read. Nothing is published here.
pub(crate) fn validate(
    before: &Document,
    after: &Document,
    annotations: Option<(&Document, &Document)>,
    measured: Option<&Value>,
) -> Result<(), Refusal> {
    let before = indexed_before(before, after);
    let after = indexed(after);
    let entries = before
        .values()
        .chain(after.values())
        .filter_map(Value::as_array)
        .flatten();
    let scopes: Vec<_> = entries
        .filter_map(|entry| entry.get("when"))
        .filter_map(|when| scopes::parse_when(when).ok())
        .collect();
    let firmware = measured.map(scopes::firmware_of);
    let firmwares: BTreeSet<_> = firmware
        .as_deref()
        .map(|fw| BTreeSet::from([fw.to_string()]))
        .unwrap_or_else(|| {
            scopes
                .iter()
                .flat_map(|s| s.firmware.iter().flatten().cloned())
                .chain(std::iter::once(String::new()))
                .collect()
        });
    let mut bounds: BTreeSet<_> = scopes
        .iter()
        .filter_map(|s| s.sdk)
        .flat_map(|(from, below)| [from, below].into_iter().flatten())
        .collect();
    if let Some(measured) = measured {
        bounds.extend(
            measured["functions"]
                .as_object()
                .into_iter()
                .flatten()
                .flat_map(|(_, record)| atlas_generate::versions::arms(record))
                .flat_map(|(from, below)| [from, below].into_iter().flatten()),
        );
    }
    let mut arms = Vec::new();
    let mut from = None;
    for below in bounds {
        arms.push((from, Some(below)));
        from = Some(below);
    }
    arms.push((from, None));
    let annotations = annotations.map(|(old, new)| (indexed_before(old, new), indexed(new)));
    for fw in firmwares {
        for arm in &arms {
            let projected = [&before, &after].map(|doc| scopes::resolve(doc, &fw, &|_, _| *arm).0);
            let [old, new] = [&projected[0], &projected[1]].map(|doc| declarations(doc, false));
            let (mut old, mut new) = (old?, new?);
            let names_before = references(&projected[0], &old);
            let names_after = references(&projected[1], &new);
            let annotations_match = if let Some((before, after)) = &annotations {
                old.extend(declarations(before, true)?);
                new.extend(declarations(after, true)?);
                references(&annotation_scope(before, measured, *arm), &old)
                    == references(&annotation_scope(after, measured, *arm), &new)
            } else {
                true
            };
            if names_before != names_after || !annotations_match {
                return Err(Refusal(format!("the rename would capture or change a type reference after projection (firmware {fw:?}, SDK {})", scopes::arm_shown(*arm))));
            }
        }
    }
    Ok(())
}
