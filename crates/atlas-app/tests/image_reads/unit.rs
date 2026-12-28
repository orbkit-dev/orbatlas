// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

use super::*;
use serde_json::json;

#[test]
fn read_key_invalidates_changed_identity_digest_and_revision_with_unchanged_control() {
    let root = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let measured = json!({
        "library":"synthetic", "functions":{},
        "image":{"source_path":"base.sprx","sha256":"same bytes", "platform":"ps4","firmware":"1.00"}
    });
    let session = || {
        Session::from_parts(
            crate::NamesPath::new(root.join("names/synthetic.yaml")).unwrap(),
            measured.clone(),
            None,
        )
        .unwrap()
    };
    let first = session();
    let key = Code::key(&first, &measured, &BTreeSet::new());
    assert!(Code::is_current(&first, &measured, &key));
    for (field, value) in [
        ("source_path", "alternate.sprx"),
        ("sha256", "changed bytes"),
        ("platform", "ps5"),
        ("firmware", "2.00"),
    ] {
        let mut changed = measured.clone();
        changed["image"][field] = json!(value);
        assert!(!Code::is_current(&first, &changed, &key), "{field}");
    }
    assert!(!Code::is_current(&session(), &measured, &key));
    assert!(Code::is_current(&first, &measured, &key));
}

#[test]
fn identical_bytes_keep_each_images_facts_with_same_image_hit_control() {
    let root = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let built = atlas_testkit::sce::build_cells(&root.join("build")).unwrap();
    let modules = root.join("store/ps4/firmware/1.00/system/common/lib");
    std::fs::create_dir_all(&modules).unwrap();
    let base = modules.join("libSceCells.sprx");
    std::fs::copy(&built, &base).unwrap();
    std::fs::copy(&built, modules.join("libSceCells_sys.sprx")).unwrap();
    let mut measured = atlas_measure::ingest::ingest(
        &base,
        &atlas_measure::ingest::Options {
            library: "libSceCells".into(),
            ..Default::default()
        },
    )
    .unwrap();
    measured["other_images"] = json!({"libSceCells_sys.sprx":{
        "name":"libSceCells_sys.sprx", "source_path":"system/common/lib/libSceCells_sys.sprx",
        "sha256":measured["image"]["sha256"], "firmware":"1.00"
    }});
    let base = measured_image(&measured, "libSceCells.sprx").unwrap();
    let other = measured_image(&measured, "libSceCells_sys.sprx").unwrap();
    let session = Session::from_parts(
        crate::NamesPath::new(root.join("names/libSceCells.yaml")).unwrap(),
        measured.clone(),
        None,
    )
    .unwrap();
    for views in [
        [base.as_ref(), other.as_ref()],
        [other.as_ref(), base.as_ref()],
    ] {
        let code = Code::open(&root.join("store"), &measured)
            .with_ghidra(crate::settings::Settings::located().unwrap().decomp);
        let first = code.facts_of(&session, views[0]).unwrap();
        let second = code.facts_of(&session, views[1]).unwrap();
        // These are observably different facts, despite equal image bytes.
        assert_ne!(first.functions, second.functions);
        assert!(Arc::ptr_eq(
            &first,
            &code.facts_of(&session, views[0]).unwrap()
        ));
        assert!(Arc::ptr_eq(
            &second,
            &code.facts_of(&session, views[1]).unwrap()
        ));
    }
}

/// atl-107.76: opening an image reads no jump table; a function decomp read wrong is what asks for
/// them, and they stay with the image when it is opened in decomp again for what a person changed.
#[test]
fn jump_tables_are_read_when_a_reading_is_wrong_and_kept_with_the_image() {
    let root = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let built = atlas_testkit::sce::build_jumps(&root.join("build")).unwrap();
    let modules = root.join("store/ps4/firmware/1.00/system/common/lib");
    std::fs::create_dir_all(&modules).unwrap();
    let placed = modules.join("libSceJumps.sprx");
    std::fs::copy(&built, &placed).unwrap();
    let options = atlas_measure::ingest::Options {
        library: "libSceJumps".into(),
        ..Default::default()
    };
    let measured = atlas_measure::ingest::ingest(&placed, &options).unwrap();
    let session = || {
        let names = crate::NamesPath::new(root.join("names/libSceJumps.yaml")).unwrap();
        Session::from_parts(names, measured.clone(), None).unwrap()
    };
    let code = Code::open(&root.join("store"), &measured)
        .with_ghidra(crate::settings::Settings::located().unwrap().decomp);
    let tables = || {
        let images = code.images.borrow();
        let opened = images[&image_key(&measured)].opened.as_ref().ok().unwrap();
        Arc::clone(opened.tables.get().expect("given to decomp"))
    };
    let first = session();
    code.open_image(&first, &measured);
    let kept = tables();
    assert_eq!((0, false), kept.asked());
    let c = |session: &Session, name: &str| {
        let at = code
            .with_image_of(session, &measured, Vec::new(), |image, _| {
                Ok(image.export_address(&atlas_testkit::nid(name)))
            })
            .unwrap()
            .expect("exported");
        let c = code.decompile_of(session, &measured, at).unwrap();
        c.lines
            .iter()
            .flat_map(|l| &l.tokens)
            .map(|t| t.text.as_str())
            .collect::<String>()
    };
    assert!(c(&first, "sceJumpsPlain").contains("0x7000a00"));
    assert_eq!((0, false), kept.asked(), "read right");
    let byte = c(&first, "sceJumpsByte");
    assert!(
        byte.contains("0x7000b03") && !byte.contains("0x7005e0"),
        "{byte}"
    );
    let asked = kept.asked();
    assert!(asked.1, "{asked:?}");
    let second = session();
    code.open_image(&second, &measured);
    assert!(Arc::ptr_eq(&kept, &tables()));
    assert_eq!(byte, c(&second, "sceJumpsByte"));
    assert_eq!(asked, kept.asked());
}

#[test]
fn image_view_retains_only_facts_of_its_image_with_base_control() {
    let base = json!({
        "library":"synthetic", "image":{"source_path":"base.sprx","sha256":"base", "platform":"ps4","firmware":"1.00"},
        "module":"base", "globals":{"addresses":[{"address":"0x100"}]},
        "objects":{"base":{}}, "kernel":{"calls":[1]}, "caller_relocations":{"images":[1]},
        "functions":{"base":{"address":"0x10"}, "alternate":{"only_in":"other.sprx","address":"0x20"}},
        "structures":{"base":{},"alternate":{"only_in":"other.sprx"}},
        "other_images":{"other.sprx":{"name":"other.sprx","source_path":"other.sprx","sha256":"other","module":"other"}}
    });
    let other = measured_image(&base, "other.sprx").unwrap();
    for field in [
        "globals",
        "objects",
        "kernel",
        "caller_relocations",
        "other_images",
    ] {
        assert!(other.get(field).is_none(), "{field}");
        assert!(
            measured_image(&base, "base.sprx")
                .unwrap()
                .get(field)
                .is_some(),
            "{field}"
        );
    }
    for field in ["functions", "structures"] {
        assert!(other[field].get("base").is_none());
        assert!(other[field].get("alternate").is_some());
        let base_view = measured_image(&base, "base.sprx").unwrap();
        assert!(base_view[field].get("base").is_some());
        assert!(base_view[field].get("alternate").is_none());
    }
    let mut elsewhere = base.clone();
    elsewhere["functions"]
        .as_object_mut()
        .unwrap()
        .remove("base");
    elsewhere["other_images"]["other.sprx"]["task"] = json!("ABI-154");
    let empty_base = measured_image(&elsewhere, "base.sprx").unwrap();
    assert!(empty_base.get("globals").is_none());
    assert!(base.get("globals").is_some());
    let elsewhere_view = measured_image(&elsewhere, "other.sprx").unwrap();
    for field in ["globals", "objects", "kernel", "caller_relocations"] {
        assert_eq!(elsewhere_view.get(field), elsewhere.get(field), "{field}");
        assert!(empty_base.get(field).is_none(), "{field}");
    }
    // All exports happening to belong to an alternate is not provenance for the scans.
    elsewhere["other_images"]["other.sprx"]
        .as_object_mut()
        .unwrap()
        .remove("task");
    assert!(measured_image(&elsewhere, "base.sprx")
        .unwrap()
        .get("globals")
        .is_some());
    assert!(measured_image(&elsewhere, "other.sprx")
        .unwrap()
        .get("globals")
        .is_none());
    // A section's explicit image wins over the document provenance, in either direction.
    elsewhere["kernel"]["image"] = json!("other.sprx");
    assert!(measured_image(&elsewhere, "other.sprx")
        .unwrap()
        .get("kernel")
        .is_some());
    assert!(measured_image(&elsewhere, "base.sprx")
        .unwrap()
        .get("kernel")
        .is_none());
    elsewhere["other_images"]["other.sprx"]["task"] = json!("ABI-154");
    elsewhere["kernel"]["image"] = json!("base.sprx");
    assert!(measured_image(&elsewhere, "base.sprx")
        .unwrap()
        .get("kernel")
        .is_some());
    assert!(measured_image(&elsewhere, "other.sprx")
        .unwrap()
        .get("kernel")
        .is_none());
    assert_eq!(other["image"]["sha256"], "other");
    assert_eq!(other["module"], "other");
    assert_eq!(other["image"]["firmware"], "1.00");
    assert!(measured_image(&base, "missing.sprx").is_err());
}
