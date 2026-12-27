// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! On-disk rename fixtures live outside src, whose write path is held to the atomic saver.

use super::tests::session;
use super::*;

#[test]
fn alternate_layout_rename_uses_catalog_documents_with_base_rename_control() {
    let root = atlas_testkit::temp::TempDir::new().unwrap();
    let mut session = session(&root)
        .with_annotations(&root.join("annotations"))
        .unwrap();
    session.lib.image["other_images"] = json!({"other.sprx":{
        "name":"other.sprx", "source_path":"/synthetic/other.sprx", "sha256":"b".repeat(64)}});
    session.lib.image["structures"] = json!({
        "base-layout":{}, "alternate-layout":{"only_in":"other.sprx"}
    });
    session.lib.measured = session.lib.image.clone();
    session.lib.names.insert(
        "structures".into(),
        json!([
            {"id":"str_50d0082d3c55751f260f08bff1f39134f3c1587d413f6b68716a5618747a86ee", "structure":"BaseType", "measured":"base-layout", "opaque":true},
            {"id":"str_149fbc0bff95fb7b9af9544b596e549b31a9fe08ddbfefb6d307e1a28d3ca9a8", "structure":"AlternateType", "measured":"alternate-layout", "opaque":true}
        ]),
    );
    let current = session.lib.image.clone();
    let alternate = crate::code::measured_image(&current, "other.sprx")
        .unwrap()
        .into_owned();
    let mut older = current.clone();
    older["image"]["firmware"] = json!("1.00");
    older.as_object_mut().unwrap().remove("other_images");
    older["structures"] = json!({"base-layout":{}});
    session.lib.older.push(("1.00".into(), older.clone()));
    let base_path = session.open_edit_annotations(&current).unwrap().unwrap();
    let alternate_path = session.open_edit_annotations(&alternate).unwrap().unwrap();
    let older_path = session.open_edit_annotations(&older).unwrap().unwrap();
    // Persist fixtures so the test also checks the exact base bytes retained by the edit.
    for (path, ty) in [
        (&base_path, "BaseType *"),
        (&alternate_path, "AlternateType *"),
        (&older_path, "AlternateType *"),
    ] {
        let mut docs = session.annotation_documents.borrow_mut();
        let file = docs.get_mut(path).unwrap();
        file.doc.insert(
            "locals".into(),
            json!([
                {"function":"0x10", "stack":"-0x8", "name":"p", "type":ty}
            ]),
        );
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            path,
            atlas_choices::annotations::write(&file.doc, "# synthetic fixture\n"),
        )
        .unwrap();
    }
    // Reopen from disk through the resolver, as a session with undisplayed documents does.
    session.annotation_documents.borrow_mut().clear();
    let base_bytes = std::fs::read(&base_path).unwrap();
    let mut wb = crate::workbench::Workbench::new(session);
    wb.editing_image(alternate, Some(alternate_path.clone()), |wb| {
        assert!(
            wb.session.lib.older.is_empty(),
            "the editing projection omits the old root"
        );
        wb.session
            .name_structure("alternate-layout", "AlternateAfter")
    })
    .unwrap();
    let docs = wb.session.annotation_documents.borrow();
    assert_eq!(
        docs[&alternate_path].doc["locals"][0]["type"],
        "AlternateAfter *"
    );
    assert!(docs[&alternate_path].dirty);
    assert_eq!(
        docs[&older_path].doc["locals"][0]["type"],
        "AlternateAfter *"
    );
    assert_eq!(*docs[&base_path].doc, docs[&base_path].saved_document());
    assert!(!docs[&base_path].dirty);
    assert_eq!(std::fs::read(&base_path).unwrap(), base_bytes);
    drop(docs);
    // Control: a rename through the base layout really rewrites the base document.
    let alternate_after = wb.session.annotation_documents.borrow()[&alternate_path]
        .doc
        .clone();
    wb.editing_image(current, Some(base_path.clone()), |wb| {
        wb.session.name_structure("base-layout", "BaseAfter")
    })
    .unwrap();
    let docs = wb.session.annotation_documents.borrow();
    assert_eq!(docs[&base_path].doc["locals"][0]["type"], "BaseAfter *");
    assert!(docs[&base_path].dirty);
    assert_eq!(docs[&alternate_path].doc, alternate_after);
}

fn projected_fixture(root: &Path) -> Session {
    let nid = atlas_shared::nid("sceSyntheticRename");
    let layout = format!("libSynthetic:{nid}:arg0");
    let source =
        json!({"for":["structure","returns"], "kind":"reading", "image":"base.sprx", "at":"0x10"});
    let a = format!("str_{}", "a".repeat(64));
    let b = format!("str_{}", "b".repeat(64));
    let doc = json!({"schema":names::SCHEMA,"library":"libSynthetic", "structures":[
        {"structure":"After", "id":b, "opaque":true, "sources":[source]},
        {"structure":"Before", "id":a, "measured":layout, "opaque":true, "sources":[source]},
        {"structure":"Before", "id":a, "measured":layout, "opaque":true, "when":{"firmware":["1.00"]}, "sources":[source]},
        {"structure":"Before", "id":a, "measured":layout, "opaque":true, "when":{"firmware":["2.00"]}, "sources":[source]}
    ], "functions":[
        {"function":"sceSyntheticRename", "returns":"Before *", "sources":[source]},
        {"function":"sceSyntheticRename", "returns":"Before *", "when":{"firmware":["1.00"]}, "sources":[source]},
        {"function":"sceSyntheticRename", "returns":"Before *", "when":{"firmware":["2.00"]}, "sources":[source]}
    ]}).as_object().unwrap().clone();
    let path = root.join("names/libSynthetic.yaml");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, names::write(&doc, "")).unwrap();
    let measured = |fw: &str, width| {
        json!({"library":"libSynthetic", "image":{"firmware":fw,"platform":"ps4",
        "name":"base.sprx", "source_path":"/synthetic/base.sprx","sha256":"a".repeat(64)},
        "functions":{&nid:{"address":"0x10","arity":{"floor":{"value":width,"method":"sceSyntheticRename"}}}},
        "structures":{&layout:{"from":{"function_nid":nid,"arg":0},"access_extent":{"bytes":width, "method":"sceSyntheticRename"}}}})
    };
    let mut session = Session::from_parts(
        NamesPath::new(path).unwrap(),
        measured("3.00", 3),
        Some(&names::write(&doc, "")),
    )
    .unwrap();
    session.lib.older = vec![
        ("1.00".into(), measured("1.00", 1)),
        ("2.00".into(), measured("2.00", 2)),
    ];
    session
}

fn source_renamed(session: &mut Session, index: usize) {
    let entry = &session.names()["structures"][index];
    let key = entry["measured"].as_str().unwrap().to_string();
    session.selection.firmware = entry["when"]["firmware"][0]
        .as_str()
        .unwrap_or("3.00")
        .into();
    session
        .set_source(
            &key,
            Sourced::Structure,
            json!({
                "for":["structure"], "kind":"reading", "image":"base.sprx", "at":"0x10"
            }),
        )
        .unwrap();
}

#[test]
fn projected_variant_collision_refuses_atomically_with_absent_destination_control() {
    for collision in [true, false] {
        let root = atlas_testkit::temp::TempDir::new().unwrap();
        let mut session = projected_fixture(&root);
        // Unscoped references alone reproduce the review finding: their persisted spelling
        // stays Before, but firmware projection reads it as After.
        session.lib.names["functions"]
            .as_array_mut()
            .unwrap()
            .truncate(1);
        if !collision {
            session.lib.names["structures"]
                .as_array_mut()
                .unwrap()
                .remove(0);
        }
        let before = session.edits();
        let revision = session.lib.revision;
        let dirty = session.lib.dirty;
        let bytes = std::fs::read(session.lib.path.as_path()).unwrap();
        let index = if collision { 2 } else { 1 };
        let result = session.rename_public_structure(index, "After");
        if collision {
            let refusal = result.unwrap_err();
            assert!(
                refusal.0.contains("projected") && refusal.0.contains("another structure"),
                "{refusal}"
            );
            assert_eq!(session.names(), &before.names);
            assert_eq!(session.lib.revision, revision);
            assert_eq!(session.lib.dirty, dirty);
            assert_eq!(std::fs::read(session.lib.path.as_path()).unwrap(), bytes);
        } else {
            result.unwrap();
            let (projected, _) =
                scopes::resolve(session.names(), "1.00", &|_, _| scopes::EVERY_SDK);
            assert_eq!(projected["functions"][0]["returns"], "After *");
            source_renamed(&mut session, index);
            session.save().unwrap();
        }
    }
}

#[test]
fn every_candidate_rename_saves_cleanly_in_all_scopes_or_refuses_without_writing() {
    struct NoHeaders;
    impl names::HeaderMembers for NoHeaders {
        fn member(&self, _: &str, _: &str) -> Result<names::HeaderMember, String> {
            Err("this synthetic fixture has no header sources".into())
        }
    }
    for scoped_references in [true, false] {
        for index in 1..4 {
            for candidate in ["Before", "After", "Fresh", "BeforeX"] {
                let root = atlas_testkit::temp::TempDir::new().unwrap();
                let mut session = projected_fixture(&root);
                if !scoped_references {
                    session.lib.names["functions"]
                        .as_array_mut()
                        .unwrap()
                        .truncate(1);
                }
                assert_eq!(session.save_check().unwrap(), [], "baseline");
                let before = session.edits();
                let revision = session.lib.revision;
                let dirty = session.lib.dirty;
                let bytes = std::fs::read(session.lib.path.as_path()).unwrap();
                match session.rename_public_structure(index, candidate) {
                    Ok(()) => {
                        source_renamed(&mut session, index);
                        session.save().unwrap();
                        assert_eq!(session.save_check().unwrap(), [], "{index} -> {candidate}");
                        for fw in ["1.00", "2.00", "3.00"] {
                            let (projected, _) =
                                scopes::resolve(session.names(), fw, &|_, _| scopes::EVERY_SDK);
                            let measured = session
                                .lib
                                .older
                                .iter()
                                .find(|(version, _)| version == fw)
                                .map_or(&session.lib.image, |(_, measured)| measured);
                            assert_eq!(
                                names::check_all(&projected, Some(measured), None, &[], &NoHeaders),
                                [],
                                "{index} -> {candidate}, firmware {fw}"
                            );
                            let names: Vec<_> = items(&projected, "structures")
                                .iter()
                                .map(|s| s["structure"].as_str().unwrap())
                                .collect();
                            assert_eq!(names.len(), names.iter().collect::<BTreeSet<_>>().len());
                        }
                    }
                    Err(_) => {
                        assert_eq!(session.names(), &before.names);
                        assert_eq!(session.lib.revision, revision);
                        assert_eq!(session.lib.dirty, dirty);
                        assert_eq!(std::fs::read(session.lib.path.as_path()).unwrap(), bytes);
                    }
                }
            }
        }
    }
}
