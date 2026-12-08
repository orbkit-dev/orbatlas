// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Persistent structure identity, shared by editors, submission and review. IDs are scoped
//! to one document. Legacy entries retain their name identity until explicitly migrated.
use serde_json::{Map, Value};

use crate::names::Fault;

/// The format key, independent of mutable layout and spelling when an ID is present.
pub fn key(entry: &Value, annotations: bool) -> String {
    if let Some(id) = entry.get("id").and_then(Value::as_str) {
        return format!("id:{id}");
    }
    let name = if annotations { "name" } else { "structure" };
    // Keep legacy review keys byte for byte, including their historical scope behaviour.
    entry[name].as_str().unwrap_or("").to_string()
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
/// discovering a legacy family during adoption, never for validating explicit IDs.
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

/// Recognize adoption from the original ordered document, including its reserved IDs.
pub fn adoption_in(before: &Value, after: &Value, annotations: bool, entries: &[Value]) -> bool {
    let name = if annotations { "name" } else { "structure" };
    if before.get("id").is_some()
        || after.get("id").is_none()
        || before.get(name).is_none()
        || !same_applicability(before, after)
    {
        return false;
    }
    // Only the ordered pre-edit document defines adoption. A missing entry cannot be
    // reconstructed from a comparison map or from the edited payload.
    entries
        .iter()
        .position(|entry| entry == before)
        .is_some_and(|index| adoption_ids(entries)[index].as_ref() == after.get("id"))
}

/// Match a pre-edit entry to its edited entry, including first-touch ID adoption.
/// Applicability distinguishes variants; only ownership collapses them to `key`.
pub fn same_entry(before: &Value, after: &Value, annotations: bool, entries: &[Value]) -> bool {
    entry_key(before, annotations) == entry_key(after, annotations)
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

/// Validate present IDs. Editors may require IDs on a set of newly created entries; readers
/// deliberately do not require them during the migration period.
pub fn check(doc: &Map<String, Value>, required: bool) -> Vec<Fault> {
    let mut faults = Vec::new();
    let mut seen: Vec<&Value> = Vec::new();
    for (i, entry) in structures(doc).iter().enumerate() {
        let at = format!("structures[{i}].id");
        let error = match entry.get("id") {
            None if required => Some(("missing-structure-id", "a new structure needs an id")),
            None => None,
            Some(Value::String(id)) if valid(id) => {
                let same: Vec<_> = seen
                    .iter()
                    .filter(|old| old.get("id") == entry.get("id"))
                    .collect();
                let duplicate = same.iter().any(|old| overlapping_applicability(old, entry));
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
            .any(|entry| entry["id"].as_str() == Some(&id))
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

/// Calculate every legacy association from one ordered, committed pre-edit document.
/// Consumers may retain this result, but must never rebuild the input from sorted keys or
/// projected entries. Existing IDs reserve their bytes and remain authoritative.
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

/// Adopt identity for a legacy structure and all its legacy variants on its first edit.
pub fn adopt(entries: &mut [Value], index: usize) {
    let ids = adoption_ids(entries);
    let family = entries[index].clone();
    for (entry, id) in entries.iter_mut().zip(ids) {
        if entry.get("id").is_none() && related(entry, &family) {
            if let Some(id) = id {
                entry["id"] = id;
            }
        }
    }
}

/// Associate changed legacy entries with their pre-edit identities. Editors that trial
/// arbitrary field changes use this before publishing; explicit renames adopt before
/// changing the name. Unchanged structures remain byte-identical.
pub fn adopt_changes(before: &[Value], after: &mut [Value]) {
    let ids = adoption_ids(before);
    let mut original = before.to_vec();
    for (index, old) in before.iter().enumerate() {
        if after.iter().any(|entry| {
            entry != old
                && entry.get("id").is_none()
                && related(old, entry)
                && same_applicability(old, entry)
        }) {
            for (entry, id) in original.iter_mut().zip(&ids) {
                if entry.get("id").is_none() && related(entry, &before[index]) {
                    if let Some(id) = id {
                        entry["id"] = id.clone();
                    }
                }
            }
        }
    }
    for entry in after {
        if entry.get("id").is_none() {
            if let Some((_, old)) = original.iter().enumerate().find(|(index, old)| {
                before[*index].get("id").is_none()
                    && old.get("id").is_some()
                    && related(old, entry)
                    && same_applicability(old, entry)
            }) {
                entry["id"] = old["id"].clone();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ids_are_optional_for_legacy_required_for_creation_and_unique_in_both_checks() {
        let mut entry = json!({"name": "Synthetic", "structure": "Synthetic", "opaque": true});
        let doc = |entries| json!({"structures": entries}).as_object().unwrap().clone();
        assert!(check(&doc(vec![entry.clone()]), false).is_empty());
        assert_eq!(
            check(&doc(vec![entry.clone()]), true)[0].code,
            "missing-structure-id"
        );
        assign(&[], &mut entry);
        assert!(valid(entry["id"].as_str().unwrap()));
        assert!(check(&doc(vec![entry.clone()]), true).is_empty());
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
        assert_eq!(check(&doc(vec![entry]), false)[0].code, "bad-structure-id");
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
    fn full_checks_refuse_duplicate_structure_ids_with_valid_unique_and_legacy_controls() {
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
                        .as_deref(),
                    doc["structures"][0]["id"].as_str()
                );
            } else {
                assert_eq!(
                    crate::entries::Names::structures_of(&doc)[0].id.as_deref(),
                    doc["structures"][0]["id"].as_str()
                );
            }
            doc["structures"][1]["id"] = doc["structures"][0]["id"].clone();
            assert!(faults(&doc)
                .iter()
                .any(|f| f.code == "duplicate-structure-id"));
            for entry in doc["structures"].as_array_mut().unwrap() {
                entry.as_object_mut().unwrap().remove("id");
            }
            assert_eq!(
                faults(&doc),
                [],
                "legacy documents still pass the complete check"
            );
        }
    }
}

#[cfg(test)]
mod adoption_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn adoption_uses_original_family_once_with_changed_seed_and_touch_order_controls() {
        for annotations in [false, true] {
            let name = if annotations { "name" } else { "structure" };
            let original = vec![
                json!({name:"Legacy", "fields":[{"type":"int32_t"}]}),
                json!({name:"Legacy", "opaque":true,"when":{"firmware":["1.00"]}}),
            ];
            let mut first = original.clone();
            adopt(&mut first, 0);
            let mut variant_first = original.clone();
            adopt(&mut variant_first, 1);
            assert_eq!(first, variant_first);
            let mut changed = original.clone();
            changed[0]["fields"][0]["type"] = json!("uint32_t");
            adopt_changes(&original, &mut changed);
            assert_eq!(changed[0]["id"], first[0]["id"]);
            changed[0][name] = json!("Renamed");
            adopt(&mut changed, 0);
            assert_eq!(changed[0]["id"], first[0]["id"]);
            assert!(same_entry(
                &original[0],
                &changed[0],
                annotations,
                &original
            ));
            // Control: allocating after the field changed does not establish that association,
            // even while its old spelling is still present.
            let mut wrong = original.clone();
            wrong[0]["fields"][0]["type"] = json!("uint32_t");
            adopt(&mut wrong, 0);
            assert!(!same_entry(&original[0], &wrong[0], annotations, &original));
            // Untouched legacy documents do not acquire IDs merely by being compared.
            let mut unchanged = original.clone();
            adopt_changes(&original, &mut unchanged);
            assert_eq!(unchanged, original);
        }
    }

    #[test]
    fn first_edit_adoption_survives_rename_with_post_rename_allocation_control() {
        for annotations in [false, true] {
            let name = if annotations { "name" } else { "structure" };
            let before = json!({name:"Before", "opaque":true});
            let mut entries = vec![before.clone()];
            adopt(&mut entries, 0);
            entries[0][name] = json!("After");
            assert!(adoption_in(
                &before,
                &entries[0],
                annotations,
                std::slice::from_ref(&before)
            ));
            // Control: allocating after discarding legacy identity cannot establish adoption.
            entries[0].as_object_mut().unwrap().remove("id");
            assign(&[], &mut entries[0]);
            assert!(!adoption_in(
                &before,
                &entries[0],
                annotations,
                std::slice::from_ref(&before)
            ));
        }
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
        assert_eq!(check(&doc, false)[0].code, "duplicate-structure-id");
        assert_eq!(
            entry_key(&doc["structures"][0], false),
            entry_key(&doc["structures"][1], false)
        );
        doc["structures"][1]["when"] = json!({"firmware":["3.00"]});
        assert_ne!(
            entry_key(&doc["structures"][0], false),
            entry_key(&doc["structures"][1], false)
        );
        assert!(check(&doc, false).is_empty());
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
mod partial_adoption_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn first_edit_can_adopt_an_existing_variants_id_with_unrelated_id_control() {
        let id = format!("str_{}", "a".repeat(64));
        let before = json!({"structure":"Before", "measured":"layout", "opaque":true});
        let variant = json!({"structure":"Before", "id":id, "measured":"layout", "opaque":true,
            "when":{"firmware":["1.00"]}});
        let original = vec![before.clone(), variant];
        let mut entries = original.clone();
        adopt(&mut entries, 0);
        entries[0]["structure"] = json!("After");
        assert_eq!(entries[0]["id"], id);
        assert!(adoption_in(&before, &entries[0], false, &original));
        // Control: an unrelated structure reserving that ID is not a family to inherit.
        let unrelated = vec![
            before.clone(),
            json!({"structure":"Other", "measured":"elsewhere", "id":id}),
        ];
        assert!(!adoption_in(&before, &entries[0], false, &unrelated));
    }

    #[test]
    fn partial_migration_resolves_and_projects_one_family_with_unrelated_structure_control() {
        let id = format!("str_{}", "a".repeat(64));
        let mut doc = json!({"structures":[
            {"structure":"Before", "measured":"layout", "opaque":true},
            {"structure":"After", "id":id, "measured":"layout", "opaque":true,"when":{"firmware":["1.00"]}}
        ], "functions":[{"function":"synthetic", "returns":"Before *"}]})
            .as_object().unwrap().clone();
        let resolve = |doc: &Map<String, Value>| {
            crate::scopes::resolve(doc, "1.00", &|_, _| crate::scopes::EVERY_SDK).0
        };
        let resolved = resolve(&doc);
        assert_eq!(resolved["structures"].as_array().unwrap().len(), 1);
        assert_eq!(resolved["functions"][0]["returns"], "After *");
        doc["structures"][1]["measured"] = json!("unrelated-layout");
        let unrelated = resolve(&doc);
        assert_eq!(unrelated["structures"].as_array().unwrap().len(), 2);
        assert_eq!(unrelated["functions"][0]["returns"], "Before *");
    }
}

#[cfg(test)]
mod ordered_document_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ordered_adoption_is_shared_by_edits_and_comparisons_with_sorted_document_control() {
        let default = json!({"structure":"Legacy", "fields":[{"type":"int32_t"}], "ready":true});
        let mut variant = default.clone();
        variant["when"] = json!({"firmware":["1.00"]});
        for original in [
            vec![variant.clone(), default.clone()],
            vec![default.clone(), variant.clone()],
        ] {
            let ids = adoption_ids(&original);
            for index in 0..original.len() {
                let mut edited = original.clone();
                adopt(&mut edited, index);
                edited[index]["fields"][0]["type"] = json!("uint32_t");
                for (i, entry) in edited.iter().enumerate() {
                    assert_eq!(entry.get("id"), ids[i].as_ref());
                    assert!(adoption_in(&original[i], entry, false, &original));
                }
                assert!(!adoption_in(&original[index], &edited[index], false, &[]));
                // Control: reconstructing the same document in another order changes its seed.
                let reversed: Vec<_> = original.iter().rev().cloned().collect();
                assert!(!adoption_in(
                    &original[index],
                    &edited[index],
                    false,
                    &reversed
                ));
            }
        }
    }
}
