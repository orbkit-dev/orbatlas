// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Persistent structure identity, shared by editors, submission and review. IDs are scoped
//! to one document. Ordinary documents require IDs; legacy input is accepted only by migration.
use serde_json::{Map, Value};

use crate::names::Fault;

/// The format key, independent of mutable layout and spelling. Invalid entries have no identity.
pub fn key(entry: &Value, _annotations: bool) -> String {
    entry
        .get("id")
        .and_then(Value::as_str)
        .map_or_else(String::new, |id| format!("id:{id}"))
}

/// One variant's comparison identity. Ownership uses `key`, shared across variants.
pub fn entry_key(entry: &Value, annotations: bool) -> String {
    let key = key(entry, annotations);
    match entry.get("when") {
        Some(when) if !annotations => {
            let when = crate::scopes::parse_when(when).map_or_else(
                |_| when.clone(),
                |scope| {
                    let mut when = Map::new();
                    if let Some(firmware) = scope.firmware {
                        when.insert("firmware".into(), serde_json::json!(firmware));
                    }
                    if let Some((from, below)) = scope.sdk {
                        when.insert(
                            "sdk".into(),
                            serde_json::json!({
                                "from":from.map(atlas_format::conventions::hex32),
                                "below":below.map(atlas_format::conventions::hex32),
                            }),
                        );
                    }
                    Value::Object(when)
                },
            );
            format!("{key} when {when}")
        }
        _ => key,
    }
}

/// Legacy variants of one logical public structure share a spelling or a bound layout.
/// The ID remains authoritative after a rename or relayout; this relation is only for
/// discovering a legacy family during explicit migration, never for validating explicit IDs.
pub fn related(a: &Value, b: &Value) -> bool {
    let name = if a.get("structure").is_some() {
        "structure"
    } else {
        "name"
    };
    a.get(name).is_some() && a.get(name) == b.get(name)
        || crate::names::bound_keys(a)
            .iter()
            .any(|key| crate::names::bound_keys(b).contains(key))
}

/// Record an ID transition before replacing a payload. Both entries require IDs;
/// `original_id` is the stored pre-edit ID. Replacement retains the old identity and history.
/// Repeated calls and equal-ID retakes are idempotent.
pub fn record_transition(before: &Value, original_id: &Value, after: &mut Value) {
    let mut previous = std::collections::BTreeSet::new();
    for entry in [before, &*after] {
        previous.extend(
            entry
                .get("previous_ids")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_string),
        );
    }
    let current = after
        .get("id")
        .expect("an ID replacement needs an ID")
        .clone();
    if let Some(old) = original_id.as_str().filter(|_| original_id != &current) {
        previous.insert(old.into());
    }
    if let Some(id) = current.as_str() {
        previous.remove(id);
    }
    if !previous.is_empty() {
        after["previous_ids"] = serde_json::json!(previous);
    } else if let Some(entry) = after.as_object_mut() {
        entry.remove("previous_ids");
    }
}

/// One association calculation for a complete ordered document pair. Applicability matches
/// entries; ownership alone collapses variants. A replacement must explicitly retain the
/// previous ID; a shared spelling or layout cannot assert that two explicit IDs are one.
pub fn associations(before: &[Value], after: &[Value], _annotations: bool) -> Vec<(usize, usize)> {
    before
        .iter()
        .enumerate()
        .flat_map(|(i, old)| {
            let id = old.get("id");
            after.iter().enumerate().filter_map(move |(j, new)| {
                let same = id.is_some_and(|id| {
                    new.get("id") == Some(id)
                        || new
                            .get("previous_ids")
                            .and_then(Value::as_array)
                            .is_some_and(|previous| previous.contains(id))
                });
                (same && same_applicability(old, new)).then_some((i, j))
            })
        })
        .collect()
}

/// Recognize an explicitly recorded ID replacement from the original document.
pub fn adoption_in(before: &Value, after: &Value, annotations: bool, entries: &[Value]) -> bool {
    if after.get("id").is_none() || key(before, annotations) == key(after, annotations) {
        return false;
    }
    associations(entries, std::slice::from_ref(after), annotations)
        .iter()
        .any(|(i, _)| &entries[*i] == before)
}

/// Match a pre-edit entry to its edited entry, including recorded ID replacement.
pub fn same_entry(before: &Value, after: &Value, annotations: bool, entries: &[Value]) -> bool {
    (before.get("id").is_some()
        && after.get("id").is_some()
        && entry_key(before, annotations) == entry_key(after, annotations))
        || adoption_in(before, after, annotations, entries)
}

/// Compare semantic applicability, so firmware-list order does not create another variant.
pub fn same_applicability(a: &Value, b: &Value) -> bool {
    match (a.get("when"), b.get("when")) {
        (None, None) => true,
        (Some(a), Some(b)) => match (crate::scopes::parse_when(a), crate::scopes::parse_when(b)) {
            (Ok(a), Ok(b)) => a == b,
            _ => a == b,
        },
        _ => false,
    }
}

/// The default is the fallback outside explicit variants, not an overlapping variant.
fn overlapping_applicability(a: &Value, b: &Value) -> bool {
    match (a.get("when"), b.get("when")) {
        (Some(a), Some(b)) => match (crate::scopes::parse_when(a), crate::scopes::parse_when(b)) {
            (Ok(a), Ok(b)) => a.overlaps(&b),
            _ => a == b,
        },
        (None, None) => true,
        _ => false,
    }
}

/// A structure ID has a versioned prefix and a SHA-256 digest in lowercase hex.
pub fn valid(id: &str) -> bool {
    id.strip_prefix("str_").is_some_and(|s| {
        s.len() == 64
            && s.bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    })
}

/// Require a valid ID on every structure, throughout the complete document.
pub fn check(doc: &Map<String, Value>) -> Vec<Fault> {
    let mut faults = Vec::new();
    let mut seen: Vec<&Value> = Vec::new();
    for (i, entry) in structures(doc).iter().enumerate() {
        let at = format!("structures[{i}].id");
        if let Some(previous) = entry.get("previous_ids") {
            let valid_previous = entry.get("id").is_some()
                && previous.as_array().is_some_and(|ids| {
                    !ids.is_empty()
                        && ids
                            .iter()
                            .all(|id| id.as_str().is_some_and(valid) && Some(id) != entry.get("id"))
                        && ids
                            .iter()
                            .filter_map(Value::as_str)
                            .collect::<std::collections::BTreeSet<_>>()
                            .len()
                            == ids.len()
                });
            if !valid_previous {
                faults.push(Fault {
                    arguments: None,
                    at: format!("structures[{i}].previous_ids"),
                    code: "bad-structure-id-transition",
                    message:
                        "previous_ids needs distinct prior structure IDs, an id, and no current ID"
                            .into(),
                });
            }
        }

        let error = match entry.get("id") {
            None => {
                let name = entry
                    .get("structure")
                    .or_else(|| entry.get("name"))
                    .and_then(Value::as_str)
                    .unwrap_or("<unnamed>");
                faults.push(Fault {
                    arguments: None, at: at.clone(), code: "missing-structure-id",
                    message: format!("structure {name:?} needs an id; run `atlas-cli migrate-structure-ids <file>`"),
                });
                continue;
            }
            Some(Value::String(id)) if valid(id) => {
                let duplicate = seen.iter().any(|old| {
                    identities(old).any(|id| identities(entry).any(|other| other == id))
                        && overlapping_applicability(old, entry)
                });
                seen.push(entry);
                duplicate.then_some((
                    "duplicate-structure-id",
                    "an id cannot name two entries with the same or overlapping applicability",
                ))
            }
            Some(_) => Some((
                "bad-structure-id",
                "id is str_ followed by 64 lowercase hex digits",
            )),
        };
        if let Some((code, message)) = error {
            faults.push(Fault {
                arguments: None,
                at,
                code,
                message: message.into(),
            });
        }
    }
    faults
}

/// Validate legacy input for the explicit migration command only. Missing IDs are its input.
pub fn check_for_migration(doc: &Map<String, Value>) -> Vec<Fault> {
    check(doc)
        .into_iter()
        .filter(|fault| fault.code != "missing-structure-id")
        .collect()
}

/// Refuse missing IDs at the text-reader boundary, preserving entry-specific diagnostics.
pub(crate) fn require_ids(doc: &Map<String, Value>) -> Result<(), crate::names::FormatError> {
    if let Some(fault) = check(doc)
        .into_iter()
        .find(|f| f.code == "missing-structure-id")
    {
        return Err(crate::names::FormatError {
            line: 0,
            text: fault.at,
            why: fault.message,
        });
    }
    Ok(())
}

fn identities(entry: &Value) -> impl Iterator<Item = &Value> {
    entry.get("id").into_iter().chain(
        entry
            .get("previous_ids")
            .and_then(Value::as_array)
            .into_iter()
            .flatten(),
    )
}

fn structures(doc: &Map<String, Value>) -> &[Value] {
    doc.get("structures")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// Allocate once, deterministically, avoiding every ID already in the document. The seed is
/// used only at creation; changing the name/layout afterwards never calls this allocator.
pub fn allocate(entries: &[Value], seed: &Value) -> String {
    for salt in 0_u64.. {
        let digest =
            atlas_shared::sha256(format!("orbatlas-structure-v1\n{seed}\n{salt}").as_bytes());
        let id = format!("str_{digest}");
        if !entries
            .iter()
            .any(|entry| identities(entry).any(|reserved| reserved.as_str() == Some(&id)))
        {
            return id;
        }
    }
    unreachable!("all SHA-256 IDs exhausted")
}

/// Ensure a newly created entry carries identity before entering the ordinary edit gate.
pub fn assign(entries: &[Value], entry: &mut Value) {
    if entry.get("id").is_none() {
        let id = entries
            .iter()
            .find(|old| old.get("id").is_some() && related(old, entry))
            .and_then(|old| old.get("id"))
            .cloned()
            .unwrap_or_else(|| Value::String(allocate(entries, entry)));
        entry["id"] = id;
    }
}

/// Calculate IDs for explicit migration from one ordered legacy document. Existing IDs
/// reserve their bytes and remain authoritative. Ordinary comparison never calls this allocator.
pub fn adoption_ids(entries: &[Value]) -> Vec<Option<Value>> {
    let mut adopted = entries.to_vec();
    for index in 0..entries.len() {
        if adopted[index].get("id").is_some() {
            continue;
        }
        let mut seed = entries[index].clone();
        assign(&adopted, &mut seed);
        let id = seed["id"].clone();
        for entry in &mut adopted {
            if entry.get("id").is_none() && related(entry, &entries[index]) {
                entry["id"] = id.clone();
            }
        }
    }
    adopted
        .into_iter()
        .map(|entry| entry.get("id").cloned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ids_are_required_and_unique_in_both_checks() {
        let mut entry = json!({"name": "Synthetic", "structure": "Synthetic", "opaque": true});
        let doc = |entries| json!({"structures": entries}).as_object().unwrap().clone();
        assert_eq!(
            check(&doc(vec![entry.clone()]))[0].code,
            "missing-structure-id"
        );
        assign(&[], &mut entry);
        assert!(valid(entry["id"].as_str().unwrap()));
        assert!(check(&doc(vec![entry.clone()])).is_empty());
        let mut second = entry.clone();
        second["name"] = json!("Other");
        second["structure"] = json!("Other");
        let duplicate = doc(vec![entry.clone(), second.clone()]);
        let codes = |doc: &Map<String, Value>| {
            let annotation = crate::annotations::check(doc, None).faults;
            let names = crate::names::document_faults(doc, &json!({}));
            [annotation, names]
                .map(|faults| faults.iter().any(|f| f.code == "duplicate-structure-id"))
        };
        assert_eq!(codes(&duplicate), [true, true]);
        second.as_object_mut().unwrap().remove("id");
        assign(&[entry.clone()], &mut second);
        assert_eq!(codes(&doc(vec![entry.clone(), second])), [false, false]);
        let original = entry.clone();
        assign(&[], &mut entry);
        assert_eq!(entry, original);
        entry["id"] = json!("str_bad");
        assert_eq!(check(&doc(vec![entry]))[0].code, "bad-structure-id");
    }
}

#[cfg(test)]
mod scope_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn logical_structure_id_allows_rename_and_relayout_with_overlapping_applicability_control() {
        let id = format!("str_{}", "a".repeat(64));
        let mut doc = json!({"schema":crate::names::SCHEMA, "library":"Synthetic", "structures":[
            {"structure":"S", "opaque":true, "id":id},
            {"structure":"S", "opaque":true, "id":id, "when":{"firmware":["1.00"]}}
        ]})
        .as_object()
        .unwrap()
        .clone();
        struct NoHeaders;
        impl crate::names::HeaderMembers for NoHeaders {
            fn member(&self, _: &str, _: &str) -> Result<crate::names::HeaderMember, String> {
                Err("no header in this synthetic fixture".into())
            }
        }
        let check =
            |doc: &Map<String, Value>| crate::names::check_all(doc, None, None, &[], &NoHeaders);
        assert!(!check(&doc)
            .iter()
            .any(|f| f.code == "duplicate-structure-id"));
        let valid = doc.clone();
        doc["structures"][1].as_object_mut().unwrap().remove("when");
        assert!(check(&doc)
            .iter()
            .any(|f| f.code == "duplicate-structure-id"));
        doc = valid;
        doc["structures"][0]["measured"] = json!("old-layout");
        doc["structures"][1]["structure"] = json!("Renamed");
        doc["structures"][1]["measured"] = json!("new-layout");
        assert!(!check(&doc)
            .iter()
            .any(|f| f.code == "duplicate-structure-id"));
        // Control: sharing the ID does not permit overlapping explicit firmware scopes.
        doc["structures"][0]["when"] = json!({"firmware":["1.00", "2.00"]});
        assert!(check(&doc)
            .iter()
            .any(|f| f.code == "duplicate-structure-id"));
        doc["structures"][1]["when"] = json!({"firmware":["3.00"]});
        assert!(!check(&doc)
            .iter()
            .any(|f| f.code == "duplicate-structure-id"));
        // SDK intervals intersect even when neither interval contains the other.
        doc["structures"][0]["when"] = json!({"sdk":{"from":null,"below":"0x06000000"}});
        doc["structures"][1]["when"] = json!({"sdk":{"from":"0x05000000","below":null}});
        assert!(check(&doc)
            .iter()
            .any(|f| f.code == "duplicate-structure-id"));
        doc["structures"][1]["when"]["sdk"]["from"] = json!("0x06000000");
        assert!(!check(&doc)
            .iter()
            .any(|f| f.code == "duplicate-structure-id"));
    }
}

#[cfg(test)]
mod document_tests {
    use super::*;
    use serde_json::json;

    struct NoHeaders;
    impl crate::names::HeaderMembers for NoHeaders {
        fn member(&self, _: &str, _: &str) -> Result<crate::names::HeaderMember, String> {
            Err("no header in this synthetic fixture".into())
        }
    }

    #[test]
    fn full_and_partial_checks_require_structure_ids_with_present_id_controls() {
        let source = json!({"for":["structure"], "kind":"reading", "image":"libSynthetic.sprx", "at":"0x10"});
        let measured = json!({"library":"libSynthetic", "functions":{}, "structures":{}});
        for annotations in [false, true] {
            let entries: Vec<Value> = ["First", "Second"]
                .into_iter()
                .map(|name| {
                    let mut entry = if annotations {
                        json!({"name":name,"size":4,"sources":[source]})
                    } else {
                        json!({"structure":name,"opaque":true,"sources":[source]})
                    };
                    assign(&[], &mut entry);
                    entry
                })
                .collect();
            let mut doc = if annotations {
                crate::annotations::empty(
                    "libSynthetic",
                    "/synthetic/libSynthetic.sprx",
                    &"a".repeat(64),
                )
            } else {
                json!({"schema":crate::names::SCHEMA,"library":"libSynthetic"})
                    .as_object()
                    .unwrap()
                    .clone()
            };
            doc.insert("structures".into(), json!(entries));
            let faults = |doc: &Map<String, Value>| {
                if annotations {
                    crate::annotations::check(doc, None).faults
                } else {
                    crate::names::check_all(doc, Some(&measured), None, &[], &NoHeaders)
                }
            };
            assert_eq!(faults(&doc), [], "unique IDs pass the complete check");
            if annotations {
                assert_eq!(
                    crate::annotations::Annotations::of(&doc).structures[0]
                        .id
                        .as_str(),
                    doc["structures"][0]["id"].as_str().unwrap()
                );
            } else {
                assert_eq!(
                    crate::entries::Names::structures_of(&doc)[0].id.as_str(),
                    doc["structures"][0]["id"].as_str().unwrap()
                );
            }
            doc["structures"][1]["id"] = doc["structures"][0]["id"].clone();
            assert!(faults(&doc)
                .iter()
                .any(|f| f.code == "duplicate-structure-id"));
            // The identical document passes when its missing ID is restored.
            doc["structures"][1]["id"] = entries[1]["id"].clone();
            for index in 0..entries.len() {
                let mut missing = doc.clone();
                missing["structures"][index]
                    .as_object_mut()
                    .unwrap()
                    .remove("id");
                let checks = if annotations {
                    vec![faults(&missing), crate::structure_id::check(&missing)]
                } else {
                    vec![
                        faults(&missing),
                        crate::names::document_faults(&missing, &measured),
                        crate::scopes::report_versions(
                            &missing,
                            Some(&measured),
                            None,
                            &[],
                            &[],
                            &NoHeaders,
                            &crate::names::NotAssessed,
                        )
                        .faults,
                    ]
                };
                for found in checks {
                    let fault = found
                        .iter()
                        .find(|f| f.code == "missing-structure-id")
                        .expect("every full/partial check refuses a missing ID");
                    assert_eq!(fault.at, format!("structures[{index}].id"));
                    assert!(fault.message.contains(
                        entries[index][if annotations { "name" } else { "structure" }]
                            .as_str()
                            .unwrap()
                    ));
                    assert!(fault
                        .message
                        .contains("atlas-cli migrate-structure-ids <file>"));
                }
                let text = if annotations {
                    crate::annotations::write(&missing, "")
                } else {
                    crate::names::write(&missing, "")
                };
                let error = if annotations {
                    crate::annotations::read(&text).unwrap_err()
                } else {
                    crate::names::read(&text).unwrap_err()
                };
                assert!(error.why.contains("atlas-cli migrate-structure-ids <file>"));
                if annotations {
                    assert_eq!(
                        crate::annotations::Annotations::of(&missing)
                            .structures
                            .len(),
                        1
                    );
                    assert!(crate::annotations::read(&crate::annotations::write(&doc, "")).is_ok());
                    assert_eq!(crate::annotations::check(&doc, None).faults, []);
                } else {
                    assert_eq!(crate::entries::Names::structures_of(&missing).len(), 1);
                    assert!(crate::entries::Names::from_map(&missing).is_err());
                    assert!(crate::names::read(&crate::names::write(&doc, "")).is_ok());
                    assert_eq!(crate::names::document_faults(&doc, &measured), []);
                    assert_eq!(
                        crate::scopes::report_versions(
                            &doc,
                            Some(&measured),
                            None,
                            &[],
                            &[],
                            &NoHeaders,
                            &crate::names::NotAssessed
                        )
                        .faults,
                        []
                    );
                }
                assert_eq!(faults(&doc), []);
            }
        }
    }
}

#[cfg(test)]
mod adoption_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn migration_allocates_one_family_with_changed_seed_and_unrelated_variant_controls() {
        let original = vec![
            json!({"structure":"Legacy", "fields":[{"type":"int32_t"}]}),
            json!({"structure":"Legacy", "opaque":true,"when":{"firmware":["1.00"]}}),
        ];
        let ids = adoption_ids(&original);
        assert_eq!(ids[0], ids[1]);
        let mut changed = original.clone();
        changed[0]["fields"][0]["type"] = json!("uint32_t");
        assert_ne!(adoption_ids(&changed), ids);
        let mut unrelated = original.clone();
        unrelated[1]["structure"] = json!("Other");
        assert_ne!(adoption_ids(&unrelated)[0], adoption_ids(&unrelated)[1]);
        // Migration creates IDs, but comparisons do not infer legacy ownership by name.
        let mut migrated = original.clone();
        for (entry, id) in migrated.iter_mut().zip(ids) {
            entry["id"] = id.unwrap();
        }
        assert!(associations(&original, &migrated, false).is_empty());
        assert_eq!(associations(&migrated, &migrated, false), [(0, 0), (1, 1)]);
    }

    #[test]
    fn duplicate_applicability_compares_firmware_sets_with_different_scope_control() {
        let id = format!("str_{}", "a".repeat(64));
        let mut doc = json!({"structures":[
            {"structure":"S","id":id,"when":{"firmware":["1.00","2.00"]}},
            {"structure":"S","id":id,"when":{"firmware":["2.00","1.00"]}}
        ]})
        .as_object()
        .unwrap()
        .clone();
        assert_eq!(check(&doc)[0].code, "duplicate-structure-id");
        assert_eq!(
            entry_key(&doc["structures"][0], false),
            entry_key(&doc["structures"][1], false)
        );
        doc["structures"][1]["when"] = json!({"firmware":["3.00"]});
        assert_ne!(
            entry_key(&doc["structures"][0], false),
            entry_key(&doc["structures"][1], false)
        );
        assert!(check(&doc).is_empty());
        // Equivalent SDK spellings and omitted open bounds also identify one applicability.
        doc["structures"][0]["when"] = json!({"sdk":{"from":"0x0A000000"}});
        doc["structures"][1]["when"] = json!({"sdk":{"from":"0x0a000000","below":null}});
        assert!(same_applicability(
            &doc["structures"][0],
            &doc["structures"][1]
        ));
        assert_eq!(
            entry_key(&doc["structures"][0], false),
            entry_key(&doc["structures"][1], false)
        );
        doc["structures"][1]["when"]["sdk"]["from"] = json!("0x0b000000");
        assert_ne!(
            entry_key(&doc["structures"][0], false),
            entry_key(&doc["structures"][1], false)
        );
    }
}

#[cfg(test)]
mod migration_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn migration_reuses_existing_variant_id_with_unrelated_structure_control() {
        let id = format!("str_{}", "a".repeat(64));
        let original = vec![
            json!({"structure":"Before", "measured":"layout", "opaque":true}),
            json!({"structure":"After", "id":id, "measured":"layout", "opaque":true,
                "when":{"firmware":["1.00"]}}),
        ];
        let ids = adoption_ids(&original);
        assert_eq!(ids, [Some(json!(id)), Some(json!(id))]);
        let mut migrated = original.clone();
        migrated[0]["id"] = ids[0].clone().unwrap();
        let mut doc = json!({"structures":migrated, "functions":[{"function":"synthetic", "returns":"Before *"}]})
            .as_object().unwrap().clone();
        let resolve = |doc: &Map<String, Value>| {
            crate::scopes::resolve(doc, "1.00", &|_, _| crate::scopes::EVERY_SDK).0
        };
        let resolved = resolve(&doc);
        assert_eq!(resolved["structures"].as_array().unwrap().len(), 1);
        assert_eq!(resolved["functions"][0]["returns"], "After *");
        // Only the ID establishes a variant family, even when layouts and names match.
        doc["structures"][1]["id"] = json!(format!("str_{}", "b".repeat(64)));
        let unrelated = resolve(&doc);
        assert_eq!(unrelated["structures"].as_array().unwrap().len(), 2);
        assert_eq!(unrelated["functions"][0]["returns"], "Before *");
    }
}

#[cfg(test)]
mod transition_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn replacements_record_transitive_identity_once_with_equal_id_and_missing_association_controls()
    {
        for annotations in [false, true] {
            for scoped in [false, true] {
                let name = if annotations { "name" } else { "structure" };
                let mut legacy =
                    json!({name:"Original", "opaque":true, "id":format!("str_{}", "a".repeat(64))});
                if scoped {
                    legacy["when"] = json!({"firmware":["1.00"],"sdk":{"from":"0x01000000","below":"0x02000000"}});
                }
                let original = vec![legacy.clone()];
                let id = adoption_ids(&original)[0].clone().unwrap();
                let mut adopted = legacy.clone();
                record_transition(&legacy, &id, &mut adopted);
                assert_eq!(
                    associations(&original, &[adopted.clone()], annotations),
                    [(0, 0)]
                );
                assert!(adopted.get("previous_ids").is_none());
                let mut replacement = adopted.clone();
                replacement["id"] = json!(format!("str_{}", "b".repeat(64)));
                replacement[name] = json!("Replaced");
                record_transition(&adopted, &id, &mut replacement);
                assert_eq!(replacement["previous_ids"], json!([id]));
                for before in [&legacy, &adopted] {
                    assert!(same_entry(
                        before,
                        &replacement,
                        annotations,
                        std::slice::from_ref(before)
                    ));
                }
                let once = replacement.clone();
                record_transition(&adopted, &id, &mut replacement);
                record_transition(&once, &once["id"], &mut replacement);
                assert_eq!(
                    replacement, once,
                    "equal-ID retakes retain the association byte for byte"
                );
                let mut again = legacy.clone();
                again["id"] = json!(format!("str_{}", "c".repeat(64)));
                record_transition(&replacement, &replacement["id"], &mut again);
                assert_eq!(again["previous_ids"].as_array().unwrap().len(), 2);
                assert_eq!(
                    associations(&original, &[again.clone()], annotations),
                    [(0, 0)]
                );
                assert_eq!(
                    associations(&[adopted], &[again.clone()], annotations),
                    [(0, 0)]
                );
                assert_eq!(
                    associations(&[replacement.clone()], &[again.clone()], annotations),
                    [(0, 0)]
                );
                // An arbitrary new ID does not inherit ownership by name/layout.
                again.as_object_mut().unwrap().remove("previous_ids");
                assert!(
                    associations(&[replacement.clone()], &[again.clone()], annotations).is_empty()
                );
                again["previous_ids"] = once["previous_ids"].clone();
                again["when"] = json!({"firmware":["2.00"]});
                assert!(
                    associations(&original, &[again], annotations).is_empty(),
                    "another applicability is a distinct comparison entry"
                );
            }
        }
    }

    #[test]
    fn allocation_reserves_previous_ids_with_removed_history_control() {
        let seed = json!({"structure":"Recreated", "opaque":true});
        let previous = allocate(&[], &seed);
        let existing = json!({"structure":"Renamed", "opaque":true,
            "id":format!("str_{}", "a".repeat(64)), "previous_ids":[previous]});
        let mut created = seed.clone();
        assign(std::slice::from_ref(&existing), &mut created);
        assert_ne!(
            created["id"], previous,
            "a historical identity cannot be reused"
        );
        let doc = json!({"structures":[existing.clone(), created]})
            .as_object()
            .unwrap()
            .clone();
        assert!(check(&doc).is_empty());
        let mut without_history = existing;
        without_history
            .as_object_mut()
            .unwrap()
            .remove("previous_ids");
        assert_eq!(
            allocate(&[without_history], &seed),
            previous,
            "control: removing the history reuses the old identity"
        );
    }

    #[test]
    fn transition_metadata_roundtrips_and_checks_in_both_formats_with_malformed_controls() {
        let id = format!("str_{}", "a".repeat(64));
        let previous = format!("str_{}", "b".repeat(64));
        for annotations in [false, true] {
            let entry = if annotations {
                json!({"name":"Synthetic", "size":4, "id":id,"previous_ids":[previous]})
            } else {
                json!({"structure":"Synthetic", "opaque":true,"id":id,"previous_ids":[previous]})
            };
            let mut doc = if annotations {
                crate::annotations::empty("Synthetic", "/synthetic", &"a".repeat(64))
            } else {
                json!({"schema":crate::names::SCHEMA,"library":"Synthetic","functions":[]})
                    .as_object()
                    .unwrap()
                    .clone()
            };
            doc.insert("structures".into(), json!([entry]));
            let text = if annotations {
                crate::annotations::write(&doc, "")
            } else {
                crate::names::write(&doc, "")
            };
            let read = if annotations {
                crate::annotations::read(&text).unwrap()
            } else {
                crate::names::read(&text).unwrap()
            };
            assert_eq!(read, doc);
            let faults = |doc: &Map<String, Value>| {
                if annotations {
                    crate::annotations::check(doc, None).faults
                } else {
                    crate::names::document_faults(doc, &json!({"structures":{}}))
                }
            };
            assert!(!faults(&doc)
                .iter()
                .any(|f| f.code == "unknown-key" || f.code.contains("structure-id")));
            let mut other = doc["structures"][0].clone();
            other["id"] = json!(previous);
            other.as_object_mut().unwrap().remove("previous_ids");
            other[if annotations { "name" } else { "structure" }] = json!("Other");
            doc["structures"].as_array_mut().unwrap().push(other);
            assert!(check(&doc)
                .iter()
                .any(|f| f.code == "duplicate-structure-id"));
            doc["structures"].as_array_mut().unwrap().pop();
            assert!(check(&doc).is_empty());
            for invalid in [
                json!(["str_bad"]),
                json!([id]),
                json!([previous, previous]),
                json!(previous),
                json!([]),
            ] {
                doc["structures"][0]["previous_ids"] = invalid;
                assert!(faults(&doc)
                    .iter()
                    .any(|f| f.code == "bad-structure-id-transition"));
            }
            doc["structures"][0]["previous_ids"] = json!([previous]);
            doc["structures"][0].as_object_mut().unwrap().remove("id");
            assert!(faults(&doc)
                .iter()
                .any(|f| f.code == "bad-structure-id-transition"));
        }
    }
}
