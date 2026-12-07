//! Annotation document identity at the image-editing boundary.
use super::*;
use crate::tiny;
use atlas_api::{Atlas, Command};
use serde_json::json;

#[test]
fn alternate_edit_saves_only_the_selected_firmware_with_unchanged_older_control() {
    let root = atlas_testkit::temp::TempDir::new().unwrap();
    let flags = ["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"];
    let base = atlas_testkit::sce::build_copy_as(
        &root.join("base"),
        &[
            flags[0],
            flags[1],
            "-DTINY_VERSIONS",
            "-DTINY_VERSIONS_NEWER",
        ],
        &["fnNoArgs", "sceTinyStoresPair", "sceTinyAddedLater"],
        tiny::TINY,
    )
    .unwrap();
    let alternate = atlas_testkit::sce::build_copy_as(
        &root.join("alternate"),
        &flags,
        &[
            "fnBumps",
            "fnNoArgs",
            "sceTinyStoresPair",
            "sceTinySdkViaCallee",
        ],
        tiny::TINY,
    )
    .unwrap();
    let settings = crate::settings::Settings::located().unwrap();
    let f = tiny::image_reads(&root, &base, &alternate, &settings).unwrap();
    let id = f.internal;
    drop(f.app);
    let mut older = atlas_format::layout::read(&root.join("measured/ps4"), tiny::TINY).unwrap();
    older["image"]["firmware"] = json!("10.00");
    for image in older["other_images"].as_object_mut().unwrap().values_mut() {
        image["firmware"] = json!("10.00");
    }
    atlas_format::layout::write(
        &root.join("measured/ps4/firmware/10.00").join(tiny::TINY),
        &older,
        atlas_format::layout::Family::Library,
        &|_| "0".repeat(64),
        None,
    )
    .unwrap();
    let modules = "system/common/lib";
    std::fs::create_dir_all(root.join(format!("store/ps4/firmware/10.00/{modules}"))).unwrap();
    for file in ["libSceTiny.sprx", "libSceTiny_sys.sprx"] {
        std::fs::copy(
            root.join(format!("store/ps4/firmware/11.00/{modules}/{file}")),
            root.join(format!("store/ps4/firmware/10.00/{modules}/{file}")),
        )
        .unwrap();
    }
    // Both files exist before opening; their identical image path and digest are deliberate.
    for firmware in ["10.00", "11.00"] {
        let image = older["other_images"]
            .as_object()
            .unwrap()
            .values()
            .next()
            .unwrap();
        let mut doc = atlas_choices::annotations::empty(
            tiny::TINY,
            image["source_path"].as_str().unwrap(),
            image["sha256"].as_str().unwrap(),
        );
        doc.remove("library");
        let path = root.join(format!(
            "annotations/ps4/{firmware}/libSceTiny_sys.sprx.yaml"
        ));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, atlas_choices::annotations::write(&doc, "")).unwrap();
    }
    let old_path = root.join("annotations/ps4/10.00/libSceTiny_sys.sprx.yaml");
    let old_bytes = std::fs::read(&old_path).unwrap();
    let new_path = root.join("annotations/ps4/11.00/libSceTiny_sys.sprx.yaml");
    let new_bytes = std::fs::read(&new_path).unwrap();
    let mut inputs = crate::launch::Inputs::new(&root, root.join("store"), settings);
    inputs.pinned_pages = false;
    inputs.firmware = Some("10.00".into());
    let mut app = App::open(inputs, None, tiny::TINY, "firmware document keys").unwrap();
    app.function_c(app.revision(), &id).unwrap();
    app.on(&id.library, |wb| {
        wb.session
            .select(atlas_generate::versions::Selection {
                platform: "ps4".into(),
                firmware: "11.00".into(),
                arm: None,
            })
            .map_err(unread)
    })
    .unwrap();
    let listing = app.listing(app.revision(), &id).unwrap();
    let at = listing.lines.iter().find_map(|l| l.address).unwrap();
    let address = app.function_c(app.revision(), &id).unwrap().address;
    app.command(Command {
        against: app.revision(),
        edit: Edit::Label {
            function: id.clone(),
            address,
            name: "selected_firmware_worker".into(),
            source: Source::Reading {
                corpus: None,
                image: listing.image.unwrap(),
                at: format!("{at:#x}"),
            },
            prototype: None,
            description: None,
        },
    })
    .unwrap();
    app.command(Command {
        against: app.revision(),
        edit: Edit::Save { confirmed: vec![] },
    })
    .unwrap();
    assert!(app.unsaved(app.revision()).unwrap().is_empty());
    assert_eq!(
        std::fs::read(old_path).unwrap(),
        old_bytes,
        "10.00 is untouched"
    );
    let saved = std::fs::read(new_path).unwrap();
    assert_ne!(saved, new_bytes, "11.00 owns the edit");
    let doc = atlas_choices::annotations::read(std::str::from_utf8(&saved).unwrap()).unwrap();
    assert_eq!(doc["functions"][0]["name"], "selected_firmware_worker");
}

#[test]
fn annotation_base_or_alternate_role_comes_only_from_the_requested_firmware() {
    let root = atlas_testkit::temp::TempDir::new().unwrap();
    let image = |firmware: &str, name: &str| {
        json!({
            "name": name, "source_path": format!("/synthetic/{name}"),
            "platform": "ps4", "firmware": firmware, "sha256": "1".repeat(64)
        })
    };
    let newer =
        json!({"library": "libSynthetic", "image": image("11.00", "shared.sprx"), "functions": {}});
    let older = json!({"library": "libSynthetic", "image": image("10.00", "older.sprx"),
        "functions": {}, "other_images": {"shared.sprx": image("10.00", "shared.sprx")}});
    let mut session = crate::Session::from_parts(
        crate::NamesPath::new(root.join("names/libSynthetic.yaml")).unwrap(),
        newer.clone(),
        None,
    )
    .unwrap();
    session.lib.older.push(("10.00".into(), older.clone()));
    let session = session.with_annotations(&root.join("annotations")).unwrap();
    // Identical path and bytes belonged to an alternate at 10.00, but the base at 11.00
    // must keep its per-library file. The other firmware cannot supply its ownership.
    assert_eq!(
        session.annotations_path(&newer),
        Some(root.join("annotations/ps4/11.00/libSynthetic.yaml"))
    );
    let alternate = crate::code::measured_image(&older, "shared.sprx").unwrap();
    assert_eq!(
        session.annotations_path(&alternate),
        Some(root.join("annotations/ps4/10.00/shared.sprx.yaml"))
    );
    // Control: asking for 10.00's own base still uses its separate library document.
    assert_eq!(
        session.annotations_path(&older),
        Some(root.join("annotations/ps4/10.00/libSynthetic.yaml"))
    );
}

#[test]
fn imported_context_uses_the_requested_firmware_with_unmeasured_version_control() {
    let root = atlas_testkit::temp::TempDir::new().unwrap();
    let mut newer = json!({"schema": atlas_format::schema::MEASURED,
        "library": "libSynthetic", "image": {"firmware": "11.00"},
        "functions": {"synthetic-nid": {"address": "0x20"}}});
    let mut older = json!({"schema": atlas_format::schema::MEASURED,
        "library": "libSynthetic", "image": {"firmware": "10.00"},
        "functions": {"synthetic-nid": {"address": "0x10"}}});
    for library in ["libSynthetic", "libNeighbor"] {
        newer["library"] = json!(library);
        older["library"] = json!(library);
        for (dir, doc) in [
            ("measured/ps4", &newer),
            ("measured/ps4/firmware/10.00", &older),
        ] {
            atlas_format::layout::write(
                &root.join(dir).join(library),
                doc,
                atlas_format::layout::Family::Library,
                &atlas_format::layout::unmeasured,
                None,
            )
            .unwrap();
        }
    }
    let mut session = crate::Session::open(
        crate::NamesPath::new(root.join("names/libSynthetic.yaml")).unwrap(),
        &root.join("measured/ps4/libSynthetic"),
    )
    .unwrap();
    session.selection.firmware = "10.00".into();
    let opened = session.libraries();
    assert_eq!(session.library_parts("libNeighbor").unwrap().0, older);
    // Reading imports preserves the original read behavior: it does not open a new library.
    assert_eq!(session.libraries(), opened);
    // Comparison asks for a firmware different from the selected one, explicitly.
    assert_eq!(
        session.library_parts_at("libNeighbor", "11.00").unwrap().0,
        newer
    );
    assert_eq!(session.libraries(), opened);
    // Controls: an unavailable version never borrows the declared measurement, and an
    // explicitly opened library uses exactly the same requested-firmware lookup.
    assert!(session.library_parts_at("libNeighbor", "9.00").is_none());
    session.switch_to("libNeighbor").unwrap();
    assert_ne!(session.libraries(), opened);
    assert_eq!(session.library_parts("libNeighbor").unwrap().0, older);
}
