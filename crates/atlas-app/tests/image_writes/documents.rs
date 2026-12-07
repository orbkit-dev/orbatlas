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
