// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A public rename and its references are one ordinary edit, over the pre-edit resolver.

use crate::*;
use atlas_choices::scopes::{self, Arm};
use std::collections::{BTreeMap, BTreeSet};

fn items<'a>(doc: &'a Map<String, Value>, section: &str) -> &'a [Value] {
    doc.get(section)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// Resolve a spelling in a names entry's own applicability. Unscoped choices refer to the
/// default declaration; scoped choices prefer the variant covering their entire scope.
fn in_scope(structures: &[Value], name: &str, when: Option<&Value>) -> BTreeSet<Option<usize>> {
    let Some(when) = when else {
        return BTreeSet::from([structures
            .iter()
            .position(|s| s["structure"].as_str() == Some(name) && s.get("when").is_none())]);
    };
    let Ok(scope) = scopes::parse_when(when) else {
        return BTreeSet::new();
    };
    let scopes: Vec<_> = structures
        .iter()
        .filter_map(|s| s.get("when"))
        .filter_map(|w| scopes::parse_when(w).ok())
        .chain(std::iter::once(scope.clone()))
        .collect();
    let mut firmwares: BTreeSet<_> = scopes
        .iter()
        .flat_map(|s| s.firmware.iter().flatten().cloned())
        .collect();
    // A representative outside all explicitly named firmwares covers the open remainder.
    firmwares.insert(String::new());
    let bounds: BTreeSet<_> = scopes
        .iter()
        .filter_map(|s| s.sdk)
        .flat_map(|(from, below)| [from, below].into_iter().flatten())
        .collect();
    let mut arms = Vec::new();
    let mut from = None;
    for below in bounds {
        arms.push((from, Some(below)));
        from = Some(below);
    }
    arms.push((from, None));
    firmwares
        .iter()
        .flat_map(|firmware| {
            arms.iter()
                .filter(|arm| scope.covers(firmware, **arm))
                .map(|arm| at_version(structures, name, firmware, *arm))
        })
        .collect()
}

/// Resolve at one actual firmware and SDK arm, retaining the selected entry's index.
fn at_version(structures: &[Value], name: &str, firmware: &str, arm: Arm) -> Option<usize> {
    let doc = Map::from_iter([(
        "structures".into(),
        json!(structures
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let mut s = s.clone();
                s["_index"] = json!(i);
                s
            })
            .collect::<Vec<_>>()),
    )]);
    let (resolved, _) = scopes::resolve(&doc, firmware, &|_, _| arm);
    items(&resolved, "structures")
        .iter()
        .find(|s| s["structure"].as_str() == Some(name))
        .and_then(|s| s["_index"].as_u64())
        .map(|i| i as usize)
}

/// Intersect the owner's arm with every structure interval before selecting a declaration.
fn structure_arms(structures: &[Value], arm: Arm) -> Vec<Arm> {
    let bounds: BTreeSet<_> = structures
        .iter()
        .filter_map(|s| s.get("when"))
        .filter_map(|when| scopes::parse_when(when).ok()?.sdk)
        .flat_map(|(from, below)| [from, below].into_iter().flatten())
        .filter(|bound| *bound > arm.0.unwrap_or(0) && arm.1.is_none_or(|below| *bound < below))
        .collect();
    let mut arms = Vec::new();
    let mut from = arm.0;
    for below in bounds {
        arms.push((from, Some(below)));
        from = Some(below);
    }
    arms.push((from, arm.1));
    arms
}

fn refers(value: &Value, from: &str) -> bool {
    let mut rewritten = value.clone();
    crate::annotations::rename_references(&mut rewritten, from, "\0");
    rewritten != *value
}

fn annotation_targets(
    structures: &[Value],
    name: &str,
    entry: &Value,
    measured: &Value,
) -> BTreeSet<Option<usize>> {
    let firmware = scopes::firmware_of(measured);
    let address = entry
        .get("function")
        .or_else(|| entry.get("address"))
        .and_then(Value::as_str)
        .and_then(names::parse_address);
    let record = measured["functions"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(_, r)| r)
        .find(|r| r["address"].as_str().and_then(names::parse_address) == address);
    let arms = record
        .map(atlas_generate::versions::arms)
        .unwrap_or_default();
    if arms.is_empty() {
        in_scope(structures, name, Some(&json!({"firmware":[firmware]})))
    } else {
        arms.into_iter()
            .flat_map(|arm| structure_arms(structures, arm))
            .map(|arm| at_version(structures, name, &firmware, arm))
            .collect()
    }
}

impl Session {
    pub(super) fn rename_public_structure(
        &mut self,
        index: usize,
        to: &str,
    ) -> Result<(), Refusal> {
        let structures = self.list("structures").to_vec();
        let Some(from) = structures[index]["structure"].as_str() else {
            return refuse("that structure has no name");
        };
        if from == to {
            return Ok(());
        }
        let mut renamed = structures.clone();
        atlas_choices::structure_id::adopt(&mut renamed, index);
        renamed[index]["structure"] = json!(to);
        let mut names = self.lib.names.clone();
        atlas_choices::structure_id::adopt(
            names
                .get_mut("structures")
                .and_then(Value::as_array_mut)
                .expect("structures"),
            index,
        );
        for (section, entries) in &mut names {
            let Some(entries) = entries.as_array_mut() else {
                continue;
            };
            for entry in entries.iter_mut() {
                let binding = section == "bindings" && entry["structure"].as_str() == Some(from);
                let destination_binding =
                    section == "bindings" && entry["structure"].as_str() == Some(to);
                if (destination_binding || refers(entry, to))
                    && in_scope(&structures, to, entry.get("when"))
                        != in_scope(&renamed, to, entry.get("when"))
                {
                    return refuse(format!(
                        "renaming {from} to {to} would capture an existing names type reference"
                    ));
                }
                if !binding && !refers(entry, from) {
                    continue;
                }
                let targets = in_scope(&structures, from, entry.get("when"));
                let selected = targets.contains(&Some(index));
                if selected {
                    if targets.len() > 1 {
                        return refuse("the type spans different structure variants; narrow its applicability before renaming");
                    }
                    if in_scope(&renamed, to, entry.get("when")) != BTreeSet::from([Some(index)])
                        || in_scope(&structures, to, entry.get("when"))
                            .iter()
                            .any(Option::is_some)
                    {
                        return refuse(format!("renaming {from} to {to} would bind a names type reference to another structure"));
                    }
                    crate::annotations::rename_references(entry, from, to);
                    if binding {
                        entry["structure"] = json!(to);
                    }
                }
            }
        }
        if let Some(entries) = names.get_mut("structures").and_then(Value::as_array_mut) {
            atlas_choices::structure_id::adopt_changes(&structures, entries);
        }

        names["structures"][index]["structure"] = json!(to);
        crate::type_rename::validate(&self.lib.names, &names, None, None)?;

        // Enumerate the unprojected catalog, including firmware/images absent from this edit view.
        let opened: Result<BTreeMap<PathBuf, Value>, Refusal> = (|| {
            let mut contexts = BTreeMap::new();
            for measured in self.complete_measurements() {
                let images = std::iter::once(crate::code::record_image(measured, &Value::Null))
                    .chain(
                        measured["other_images"]
                            .as_object()
                            .into_iter()
                            .flatten()
                            .map(|(n, _)| n.as_str()),
                    );
                for image in images {
                    let projected =
                        crate::code::measured_image(measured, image).map_err(Refusal)?;
                    if let Some(path) = self.catalog_annotation_key(&projected).map_err(Refusal)? {
                        contexts.insert(path, projected.into_owned());
                    }
                }
            }
            Ok(contexts)
        })();
        let contexts: BTreeMap<PathBuf, Value> = opened?;
        let mut documents = self.annotation_documents.borrow().clone();
        let mut changed = BTreeSet::new();
        for (path, measured) in contexts {
            let file = documents
                .get_mut(&path)
                .expect("opened annotation document");
            let local_from = items(&file.doc, "structures")
                .iter()
                .any(|s| s["name"].as_str() == Some(from));
            let local_to = items(&file.doc, "structures")
                .iter()
                .any(|s| s["name"].as_str() == Some(to));
            let before = file.doc.clone();
            for entries in file.doc.values_mut().filter_map(Value::as_array_mut) {
                for entry in entries {
                    if !local_to
                        && refers(entry, to)
                        && annotation_targets(&structures, to, entry, &measured)
                            != annotation_targets(&renamed, to, entry, &measured)
                    {
                        return refuse(format!("renaming {from} to {to} would capture an existing annotation type reference"));
                    }
                    if local_from || !refers(entry, from) {
                        continue;
                    }
                    let targets = annotation_targets(&structures, from, entry, &measured);
                    if targets.contains(&Some(index)) {
                        if targets.len() != 1 {
                            return refuse("the annotation type spans different SDK structure variants; one C spelling cannot represent this rename");
                        }
                        if local_to
                            || annotation_targets(&renamed, to, entry, &measured) != targets
                            || annotation_targets(&structures, to, entry, &measured)
                                .iter()
                                .any(Option::is_some)
                        {
                            return refuse(format!("renaming {from} to {to} would bind an annotation type reference to another structure (shadowing)"));
                        }
                        crate::annotations::rename_references(entry, from, to);
                    }
                }
            }
            crate::type_rename::validate(
                &self.lib.names,
                &names,
                Some((&before, &file.doc)),
                Some(&measured),
            )?;
            if file.doc != before {
                if let Some(entries) = file.doc.get_mut("structures").and_then(Value::as_array_mut)
                {
                    atlas_choices::structure_id::adopt_changes(
                        items(&before, "structures"),
                        entries,
                    );
                }
                file.dirty = true;
                changed.insert(path);
            }
        }
        // Publish only after every reference has been resolved successfully.
        let entries = names
            .get_mut("structures")
            .and_then(Value::as_array_mut)
            .expect("structures");
        entries[index]["structure"] = json!(to);
        unsource(
            entries[index].as_object_mut().expect("structure"),
            &[json!("structure")],
        );
        self.lib.names = names;
        *self.annotation_documents.get_mut() = documents;
        self.lib
            .comments
            .rename("structures", &json!(from), &json!(to));
        self.invalidate_annotations(&changed);
        self.lib.touch();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn session(root: &Path) -> Session {
        Session::from_parts(
            NamesPath::new(root.join("names/libSynthetic.yaml")).unwrap(),
            json!({"library":"libSynthetic", "image":{"firmware":"2.00", "platform":"ps4",
                "name":"base.sprx", "source_path":"/synthetic/base.sprx", "sha256":"a".repeat(64)},
                "functions":{}, "structures":{}}),
            None,
        )
        .unwrap()
    }

    fn choices(session: &mut Session) {
        let id = format!("str_{}", "a".repeat(64));
        session.lib.names.insert(
            "structures".into(),
            json!([
                {"structure":"Before", "id":id, "measured":"layout", "opaque":true},
                {"structure":"Before", "id":id, "measured":"layout", "opaque":true,
                    "when":{"firmware":["1.00"]}},
                {"structure":"BeforeX", "opaque":true}
            ]),
        );
        session.lib.names.insert(
            "functions".into(),
            json!([
                {"function":"synthetic", "returns":"Before *"},
                {"function":"synthetic", "returns":"Before *", "when":{"firmware":["1.00"]}},
                {"function":"other", "returns":"BeforeX *"},
            {"function":"default_only", "returns":"Before *"}
            ]),
        );
        session.lib.names.insert(
            "bindings".into(),
            json!([
                {"set":"Synthetic", "structure":"Before", "field":0}
            ]),
        );
    }

    #[test]
    fn public_rename_refuses_local_shadowing_with_unshadowed_control() {
        for shadow in [true, false] {
            let root = atlas_testkit::temp::TempDir::new().unwrap();
            let mut session = session(&root)
                .with_annotations(&root.join("annotations"))
                .unwrap();
            choices(&mut session);
            let measured = session.lib.image.clone();
            let path = session.open_edit_annotations(&measured).unwrap().unwrap();
            {
                let mut docs = session.annotation_documents.borrow_mut();
                let file = docs.get_mut(&path).unwrap();
                file.doc.insert(
                    "locals".into(),
                    json!([
                        {"function":"0x10","stack":"-0x8","name":"p","type":"Before *"}
                    ]),
                );
                if shadow {
                    file.doc
                        .insert("structures".into(), json!([{"name":"After","size":8}]));
                }
            }
            let names_before = session.names().clone();
            let documents_before = session.annotation_documents.borrow()[&path].doc.clone();
            let revision = session.lib.revision;
            let result = session.name_structure("layout", "After");
            if shadow {
                assert!(result.unwrap_err().0.contains("shadowing"));
                assert_eq!(session.names(), &names_before);
                assert_eq!(
                    session.annotation_documents.borrow()[&path].doc,
                    documents_before
                );
                assert!(!session.annotation_documents.borrow()[&path].dirty);
                assert_eq!(session.lib.revision, revision);
            } else {
                result.unwrap();
                assert_eq!(
                    session.annotation_documents.borrow()[&path].doc["locals"][0]["type"],
                    "After *"
                );
            }
        }
    }

    #[test]
    fn public_rename_refuses_destination_capture_in_both_formats_with_absent_reference_control() {
        for annotations in [false, true] {
            for capture in [true, false] {
                let root = atlas_testkit::temp::TempDir::new().unwrap();
                let mut session = session(&root)
                    .with_annotations(&root.join("annotations"))
                    .unwrap();
                choices(&mut session);
                let measured = session.lib.image.clone();
                let path = session.open_edit_annotations(&measured).unwrap().unwrap();
                let ty = if capture { "After *" } else { "BeforeX *" };
                if annotations {
                    session
                        .annotation_documents
                        .borrow_mut()
                        .get_mut(&path)
                        .unwrap()
                        .doc
                        .insert(
                            "locals".into(),
                            json!([
                                {"function":"0x10","stack":"-0x8","name":"p","type":ty}
                            ]),
                        );
                } else {
                    session.lib.names["functions"]
                        .as_array_mut()
                        .unwrap()
                        .push(json!({"function":"capture", "returns":ty}));
                }
                let before = session.names().clone();
                let doc = session.annotation_documents.borrow()[&path].doc.clone();
                let result = session.name_structure("layout", "After");
                if capture {
                    assert!(result.unwrap_err().0.contains("capture"));
                    assert_eq!(session.names(), &before);
                    assert_eq!(session.annotation_documents.borrow()[&path].doc, doc);
                    assert!(!session.annotation_documents.borrow()[&path].dirty);
                } else {
                    result.unwrap();
                }
            }
        }
    }

    #[test]
    fn public_rename_refuses_public_destination_shadowing_with_disjoint_scope_control() {
        for collision in [true, false] {
            let root = atlas_testkit::temp::TempDir::new().unwrap();
            let mut session = session(&root);
            choices(&mut session);
            let mut other = json!({"structure":"After", "opaque":true});
            if !collision {
                other["when"] = json!({"firmware":["1.00"]});
            }
            session.lib.names["structures"]
                .as_array_mut()
                .unwrap()
                .push(other);
            let before = session.names().clone();
            let result = session.name_structure("layout", "After");
            if collision {
                assert!(result.unwrap_err().0.contains("another structure"));
                assert_eq!(session.names(), &before);
            } else {
                result.unwrap();
                assert_eq!(session.names()["functions"][0]["returns"], "After *");
                assert_eq!(session.names()["functions"][1]["returns"], "Before *");
            }
        }
    }

    #[test]
    fn renaming_a_firmware_variant_leaves_default_references_with_default_rename_control() {
        let root = atlas_testkit::temp::TempDir::new().unwrap();
        let mut session = session(&root);
        choices(&mut session);
        session.selection.firmware = "1.00".into();
        session.name_structure("layout", "Variant").unwrap();
        assert_eq!(session.names()["structures"][0]["structure"], "Before");
        assert_eq!(session.names()["functions"][0]["returns"], "Before *");
        assert_eq!(session.names()["functions"][1]["returns"], "Variant *");
        assert_eq!(session.names()["bindings"][0]["structure"], "Before");
        assert!(atlas_choices::structure_id::check(session.names(), false).is_empty());
        let (resolved, _) = scopes::resolve(session.names(), "1.00", &|_, _| scopes::EVERY_SDK);
        assert_eq!(items(&resolved, "structures").len(), 2);
        assert_eq!(resolved["structures"][0]["structure"], "Variant");
        assert_eq!(session.names()["functions"][3]["returns"], "Before *");
        assert_eq!(resolved["functions"][2]["returns"], "Variant *");
        assert_eq!(resolved["bindings"][0]["structure"], "Variant");
        // Control: those references do follow a rename of the default.
        session.selection.firmware = "2.00".into();
        session.name_structure("layout", "Default").unwrap();
        assert_eq!(session.names()["functions"][0]["returns"], "Default *");
        assert_eq!(session.names()["bindings"][0]["structure"], "Default");
        assert_eq!(session.names()["functions"][1]["returns"], "Variant *");
        assert_eq!(session.names()["functions"][2]["returns"], "BeforeX *");
    }

    #[test]
    fn public_rename_updates_annotation_prototypes_and_locals_with_other_type_and_image_controls() {
        let root = atlas_testkit::temp::TempDir::new().unwrap();
        let mut session = session(&root)
            .with_annotations(&root.join("annotations"))
            .unwrap();
        choices(&mut session);
        let mut older = session.lib.image.clone();
        older["image"]["firmware"] = json!("1.00");
        session.lib.older.push(("1.00".into(), older.clone()));
        let current = session.lib.image.clone();
        let mut alternate = current.clone();
        alternate["image"]["name"] = json!("other.sprx");
        alternate["image"]["source_path"] = json!("/synthetic/other.sprx");
        session.lib.image["other_images"] = json!({"other.sprx":{
            "name":"other.sprx", "source_path":"/synthetic/other.sprx", "sha256":"a".repeat(64)}});
        let other_path = session.open_edit_annotations(&alternate).unwrap().unwrap();
        let base_path = session.open_edit_annotations(&current).unwrap().unwrap();
        let older_path = session.open_edit_annotations(&older).unwrap().unwrap();
        for path in [&base_path, &older_path, &other_path] {
            let mut docs = session.annotation_documents.borrow_mut();
            let file = docs.get_mut(path).unwrap();
            file.doc.insert("functions".into(), json!([
                {"address":"0x10", "name":"helper", "returns":"Before *", "params":[{"type":"BeforeX *"}]}
            ]));
            file.doc.insert(
                "locals".into(),
                json!([
                    {"function":"0x10", "stack":"-0x8", "name":"p", "type":"const\tBefore *"},
                    {"function":"0x10", "stack":"-0x10", "name":"other", "type":"BeforeX *"}
                ]),
            );
            file.dirty = false;
        }
        // The same spelling is a different image structure in this image.
        session
            .annotation_documents
            .borrow_mut()
            .get_mut(&other_path)
            .unwrap()
            .doc
            .insert("structures".into(), json!([{"name":"Before", "size":8}]));
        let before = session.edits();
        session.name_structure("layout", "After").unwrap();
        let docs = session.annotation_documents.borrow();
        assert_eq!(docs[&base_path].doc["functions"][0]["returns"], "After *");
        assert_eq!(docs[&base_path].doc["locals"][0]["type"], "const\tAfter *");
        assert!(docs[&base_path].dirty);
        // Controls: similar spelling, other firmware's variant, and a shadowing image type stay.
        assert_eq!(docs[&base_path].doc["locals"][1]["type"], "BeforeX *");
        assert_eq!(
            docs[&base_path].doc["functions"][0]["params"][0]["type"],
            "BeforeX *"
        );
        for path in [&older_path, &other_path] {
            assert_eq!(docs[path].doc["functions"][0]["returns"], "Before *");
            assert!(!docs[path].dirty);
        }
        drop(docs);
        session.restore_edits(before).unwrap();
        assert_eq!(
            session.annotation_documents.borrow()[&base_path].doc["locals"][0]["type"],
            "const\tBefore *"
        );
    }

    #[test]
    fn every_type_spelling_uses_tokens_with_substring_and_source_controls() {
        for (before, after) in [
            ("void (*)(Before *)", "void (*)(After *)"),
            ("const\tBefore *", "const\tAfter *"),
            ("Before[4]", "After[4]"),
            (
                "void (*(*)(Before[2]))(struct Before **)",
                "void (*(*)(After[2]))(struct After **)",
            ),
            ("BeforeX *", "BeforeX *"),
        ] {
            let mut doc = json!({"functions":[{"returns":before,"params":[{"type":before}]}],
                "structures":[{"fields":[{"type":before}]}], "locals":[{"type":before}],
                "sources":[{"type":before,"insn":"Before"}]});
            crate::annotations::rename_references(&mut doc, "Before", "After");
            assert_eq!(doc["functions"][0]["returns"], after);
            assert_eq!(doc["functions"][0]["params"][0]["type"], after);
            assert_eq!(doc["structures"][0]["fields"][0]["type"], after);
            assert_eq!(doc["locals"][0]["type"], after);
            assert_eq!(doc["sources"][0]["type"], before);
        }
    }
}

#[cfg(test)]
mod sdk_tests {
    use super::*;

    #[test]
    fn structure_boundary_inside_owner_arm_refuses_with_aligned_boundaries_control() {
        let root = atlas_testkit::temp::TempDir::new().unwrap();
        let low = json!({"from":null,"below":"0x05000000"});
        let high = json!({"from":"0x05000000","below":null});
        let measured = json!({"library":"libSynthetic", "image":{"firmware":"2.00", "platform":"ps4",
            "name":"base.sprx", "source_path":"/synthetic/base.sprx", "sha256":"a".repeat(64)},
            "functions":{"synthetic":{"address":"0x10","sdk_gates":{"arms":[
                {"sdk":{"from":null,"below":"0x06000000"}},
                {"sdk":{"from":"0x06000000","below":null}}
            ]}}}, "structures":{}});
        let mut session = Session::from_parts(
            NamesPath::new(root.join("names/libSynthetic.yaml")).unwrap(),
            measured.clone(),
            None,
        )
        .unwrap()
        .with_annotations(&root.join("annotations"))
        .unwrap();
        let id = format!("str_{}", "a".repeat(64));
        session.lib.names.insert(
            "structures".into(),
            json!([
                {"structure":"Before", "id":id,"measured":"layout","opaque":true},
                {"structure":"Before", "id":id,"measured":"layout","opaque":true,"when":{"sdk":low}}
            ]),
        );
        let path = session.open_edit_annotations(&measured).unwrap().unwrap();
        session
            .annotation_documents
            .borrow_mut()
            .get_mut(&path)
            .unwrap()
            .doc
            .insert(
                "locals".into(),
                json!([{"function":"0x10","stack":"-0x8","name":"p","type":"Before *"}]),
            );
        let before = session.edits();
        let refusal = session.rename_public_structure(0, "After").unwrap_err();
        assert!(
            refusal.0.contains("different SDK structure variants"),
            "{refusal}"
        );
        assert_eq!(session.names(), &before.names);
        assert_eq!(
            session.annotation_documents.borrow()[&path].doc,
            before.annotations[&path].doc
        );
        assert_eq!(
            session.annotation_documents.borrow()[&path].dirty,
            before.annotations[&path].dirty
        );
        // Control: aligned boundaries with an owner confined to the renamed arm are representable.
        session.lib.image["functions"]["synthetic"]["sdk_gates"]["arms"] = json!([{"sdk":high}]);
        session.rename_public_structure(0, "After").unwrap();
        assert_eq!(
            session.annotation_documents.borrow()[&path].doc["locals"][0]["type"],
            "After *"
        );
        assert_eq!(session.names()["structures"][1]["structure"], "Before");
    }

    #[test]
    fn mixed_sdk_annotation_refuses_atomically_with_unambiguous_arm_control() {
        let root = atlas_testkit::temp::TempDir::new().unwrap();
        let low = json!({"from":null,"below":"0x05000000"});
        let high = json!({"from":"0x05000000","below":null});
        let measured = json!({"library":"libSynthetic", "image":{"firmware":"2.00", "platform":"ps4",
            "name":"base.sprx", "source_path":"/synthetic/base.sprx", "sha256":"a".repeat(64)},
            "functions":{"synthetic":{"address":"0x10","sdk_gates":{"arms":[{"sdk":low},{"sdk":high}]}}},
            "structures":{}});
        let mut session = Session::from_parts(
            NamesPath::new(root.join("names/libSynthetic.yaml")).unwrap(),
            measured.clone(),
            None,
        )
        .unwrap()
        .with_annotations(&root.join("annotations"))
        .unwrap();
        let id = format!("str_{}", "a".repeat(64));
        session.lib.names.insert(
            "structures".into(),
            json!([
                {"structure":"Before", "id":id,"measured":"layout","opaque":true},
                {"structure":"Before", "id":id,"measured":"layout","opaque":true,"when":{"sdk":low}}
            ]),
        );
        let path = session.open_edit_annotations(&measured).unwrap().unwrap();
        session
            .annotation_documents
            .borrow_mut()
            .get_mut(&path)
            .unwrap()
            .doc
            .insert(
                "locals".into(),
                json!([{"function":"0x10","stack":"-0x8","name":"p","type":"Before *"}]),
            );
        let before = session.edits();
        let refusal = session.rename_public_structure(1, "After").unwrap_err();
        assert!(
            refusal.0.contains("different SDK structure variants"),
            "{refusal}"
        );
        assert_eq!(session.names(), &before.names);
        assert_eq!(
            session.annotation_documents.borrow()[&path].doc,
            before.annotations[&path].doc
        );
        // A missing gate measurement cannot silently choose the default declaration.
        session.lib.image["functions"]["synthetic"]["sdk_gates"]["arms"] = json!([]);
        assert!(session.rename_public_structure(1, "After").is_err());
        assert_eq!(session.names(), &before.names);
        assert_eq!(
            session.annotation_documents.borrow()[&path].doc,
            before.annotations[&path].doc
        );
        // Control: a function measured in just that SDK arm has one resolvable type.
        session.lib.image["functions"]["synthetic"]["sdk_gates"]["arms"] = json!([{"sdk":low}]);
        session.rename_public_structure(1, "After").unwrap();
        assert_eq!(
            session.annotation_documents.borrow()[&path].doc["locals"][0]["type"],
            "After *"
        );
    }
}

#[cfg(test)]
#[path = "../../tests/structures/rename_documents.rs"]
mod document_tests;
