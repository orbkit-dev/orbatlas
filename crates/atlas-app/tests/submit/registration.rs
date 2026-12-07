//! Submission differences exclude annotation loading and retain actual edits.
use super::*;
use serde_json::json;

#[test]
fn late_document_registration_ignores_loading_but_detects_real_additions_and_removals() {
    let root = atlas_testkit::temp::TempDir::new().unwrap();
    let function = FunctionId::base("libSynthetic", atlas_shared::nid("sceSynthetic"));
    let measured = json!({
        "schema": atlas_format::schema::MEASURED,
        "library": function.library,
        "image": {"platform": "ps4", "firmware": "11.00",
            "source_path": "libSynthetic.sprx", "sha256": "0".repeat(64)},
        "functions": {&function.function: {"address": "0x100"}}
    });
    atlas_format::layout::write(
        &root.join("measured/ps4").join(&function.library),
        &measured,
        atlas_format::layout::Family::Library,
        &|_| "0".repeat(64),
        None,
    )
    .unwrap();
    let mut inputs = crate::launch::Inputs::new(
        &root,
        root.join("store"),
        crate::settings::Settings::located().unwrap(),
    );
    inputs.pinned_pages = false;
    let app = App::open(inputs, None, &function.library, "late annotation loading").unwrap();
    let before = app.edits_of(&function.library).unwrap();
    let targets = References::default();
    let found = |after: &Edits| {
        let mut issues = Vec::new();
        app.submit_difference(
            &function,
            [&before, after],
            [&targets, &targets],
            &mut issues,
        )
        .unwrap();
        issues
    };
    let mut foreign = measured.clone();
    foreign["library"] = json!("libSyntheticDependency");
    foreign["image"]["source_path"] = json!("libSyntheticDependency.sprx");
    for saved in [false, true] {
        let annotations = root.join(if saved {
            "saved/annotations"
        } else {
            "new/annotations"
        });
        let mut file =
            crate::annotations::File::open(&annotations, "ps4", "11.00", &foreign).unwrap();
        let entry = json!({"address": "0x200", "name": "dependency_worker",
            "sources": [{"kind": "reading", "image": "libSyntheticDependency.sprx", "at": "0x200", "for": ["name"]}]});
        if saved {
            file.doc.insert("functions".into(), json!([entry]));
            std::fs::create_dir_all(file.path.as_path().parent().unwrap()).unwrap();
            std::fs::write(
                file.path.as_path(),
                atlas_choices::annotations::write(&file.doc, ""),
            )
            .unwrap();
            file = crate::annotations::File::open(&annotations, "ps4", "11.00", &foreign).unwrap();
        }
        let path = file.path.as_path().to_path_buf();
        let mut after = before.clone();
        after.annotations.insert(path.clone(), file);
        assert!(
            found(&after).is_empty(),
            "registration alone is no edit (saved={saved})"
        );
        // Controls: contents decide the difference, even without an editor's dirty flag.
        // Removing a saved entry or adding a new unsourced choice is still outside this function.
        let file = after.annotations.get_mut(&path).unwrap();
        if saved {
            file.doc.remove("functions");
        } else {
            file.doc.insert(
                "functions".into(),
                json!([{"address": "0x200", "name": "new_worker"}]),
            );
        }
        assert!(
            found(&after)
                .iter()
                .any(|issue| matches!(issue.item, SubmitItem::Choice { .. })
                    && issue.why.contains("not referenced")),
            "a real edit must refuse (saved={saved})"
        );
    }
}
