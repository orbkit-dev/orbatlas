// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Persistent structure identity, shared by editors, submission and review. IDs are scoped
//! to one document. Legacy entries retain their name identity until explicitly migrated.
use std::collections::BTreeSet;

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
    let mut seen = BTreeSet::new();
    for (i, entry) in structures(doc).iter().enumerate() {
        let at = format!("structures[{i}].id");
        let error = match entry.get("id") {
            None if required => Some(("missing-structure-id", "a new structure needs an id")),
            None => None,
            Some(Value::String(id)) if valid(id) => (!seen.insert(id))
                .then_some(("duplicate-structure-id", "two structures share an id")),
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
        let id = allocate(entries, entry);
        entry["id"] = Value::String(id);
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
    fn duplicate_ids_in_unselected_name_variants_are_refused_with_unique_control() {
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
        assert!(check(&doc)
            .iter()
            .any(|f| f.code == "duplicate-structure-id"));
        doc["structures"][1]["id"] = json!(format!("str_{}", "b".repeat(64)));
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
