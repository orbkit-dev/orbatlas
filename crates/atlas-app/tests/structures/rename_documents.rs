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
            {"structure":"BaseType", "measured":"base-layout", "opaque":true},
            {"structure":"AlternateType", "measured":"alternate-layout", "opaque":true}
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
    assert_eq!(docs[&base_path].doc, docs[&base_path].saved_document());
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
