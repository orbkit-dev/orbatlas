// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Synthetic measured accesses, with removed facts and changed ranges as controls.
use atlas_api::{Atlas, DataXrefsAsk, FunctionId, Refusal, Revision, TouchKind};
use atlas_app::{api::App, launch::Inputs, settings::Settings, tiny, NamesPath, Session};
use serde_json::{json, Value};

fn ask() -> DataXrefsAsk {
    DataXrefsAsk {
        library: tiny::TINY.into(),
        image: None,
        address: 0x8000,
        size: 16,
        limit: 100,
    }
}

fn measured() -> Value {
    json!({"library":tiny::TINY,"functions":{},
        "image":{"name":"libSceTiny.sprx","source_path":"libSceTiny.sprx",
            "platform":"ps4","firmware":"11.00","sha256":"00".repeat(32)},
        "globals":{"method":"synthetic scan","assumes":"only recorded addresses are seen",
            "functions":{},"addresses":[
                {"address":"0x8000","accesses":[
                    {"function":"0x1000","at":"0x1007","access":"write","width":4},
                    {"function":"0x1000","at":"0x1000","access":"read","width":8}]},
                {"address":"0x8008","accesses":[
                    {"function":"0x2000","at":"0x2000","access":"address","width":null}]},
                {"address":"0x8010","accesses":[
                    {"function":"0x3000","at":"0x3000","access":"read-write","width":8}]}]}})
}

fn session(root: &std::path::Path, measured: &Value) -> Session {
    Session::from_parts(
        NamesPath::new(root.join("names/libSceTiny.yaml")).unwrap(),
        measured.clone(),
        None,
    )
    .unwrap()
}

const FOREIGN_OWNER: &str = "libSyntheticOwner";
const FOREIGN_NAME: &str = "sceSyntheticOwnerRead";

fn foreign_project(root: &std::path::Path) -> Value {
    let mut scan = measured();
    scan["schema"] = json!("orbatlas/1");
    let nid = atlas_shared::nid(FOREIGN_NAME);
    scan["globals"]["functions"]["0x1000"] = json!([format!("{FOREIGN_OWNER}:{nid}")]);
    scan["globals"]["not_established"] = json!({"undecoded":["0x1000 at 0x1007"]});
    let mut owner = measured();
    owner["schema"] = json!("orbatlas/1");
    owner["library"] = json!(FOREIGN_OWNER);
    owner["image"]["name"] = json!("libSyntheticOwner.sprx");
    owner["image"]["source_path"] = json!("libSyntheticOwner.sprx");
    owner["functions"] = json!({nid:{"address":"0x9000"}});
    for doc in [&scan, &owner] {
        atlas_format::layout::write(
            &root
                .join("measured/ps4")
                .join(doc["library"].as_str().unwrap()),
            doc,
            atlas_format::layout::Family::Library,
            &|_| "0".repeat(64),
            None,
        )
        .unwrap();
    }
    scan
}

fn open_project(root: &std::path::Path) -> App {
    let mut inputs = Inputs::new(root, root.join("store"), Settings::located().unwrap());
    inputs.pinned_pages = false;
    App::opened(inputs, None, None, "synthetic foreign global accesses").unwrap()
}

#[test]
fn foreign_export_retains_the_scanned_image_with_different_owner_base_control() {
    let root = atlas_testkit::temp::TempDir::new().unwrap();
    let scan = foreign_project(&root);
    let app = open_project(&root);
    let at = app.revision();
    let answer = app.data_xrefs(at, &ask()).unwrap();
    let expected = FunctionId::in_image(
        FOREIGN_OWNER,
        atlas_shared::nid(FOREIGN_NAME),
        "libSceTiny.sprx",
    );
    assert_eq!(
        answer.accesses[0].function.as_ref().unwrap().function,
        expected
    );
    // This owner's omitted image would mean a different binary and a different start.
    let owner = atlas_format::layout::read(&root.join("measured/ps4"), FOREIGN_OWNER).unwrap();
    assert_ne!(owner["image"]["name"], scan["image"]["name"]);
    assert_eq!(
        owner["functions"][atlas_shared::nid(FOREIGN_NAME)]["address"],
        "0x9000"
    );
    let detail = app.range_detail(at, tiny::TINY, 0x8000, 0x8010).unwrap();
    assert_eq!(detail.users[0], expected);
    let touches = app.touches(at, tiny::TINY, 0x8000).unwrap();
    assert_eq!(touches.functions[0].function, expected);
    assert_eq!(touches.undecoded[0], expected);
    // Taking away foreign ownership restores the ordinary base identity.
    let s = Session::open(
        NamesPath::new(root.join("names/libSceTiny.yaml")).unwrap(),
        &root.join("measured/ps4/libSceTiny"),
    )
    .unwrap();
    let mut local = scan.clone();
    local["globals"]["functions"]["0x1000"] = json!([format!(
        "{}:{}",
        tiny::TINY,
        atlas_shared::nid(FOREIGN_NAME)
    )]);
    assert_eq!(
        s.data_xrefs(&local, &ask()).unwrap().accesses[0]
            .function
            .as_ref()
            .unwrap()
            .function,
        FunctionId::base(tiny::TINY, atlas_shared::nid(FOREIGN_NAME))
    );
}

#[test]
fn foreign_export_uses_owners_selected_firmware_name_with_removed_owner_name_control() {
    let root = atlas_testkit::temp::TempDir::new().unwrap();
    foreign_project(&root);
    let path = root.join(format!("names/{FOREIGN_OWNER}.yaml"));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let write_names = |firmware: &str| {
        std::fs::write(
            &path,
            format!(
                "schema: {}\nlibrary: {}\nfunctions:\n- function: {}\n  when: {}\n",
                json!("orbatlas-names/1"),
                json!(FOREIGN_OWNER),
                json!(FOREIGN_NAME),
                json!({"firmware":[firmware]})
            ),
        )
        .unwrap();
    };
    let check = |expected: &str| {
        let app = open_project(&root);
        let at = app.revision();
        assert_eq!(
            app.data_xrefs(at, &ask()).unwrap().accesses[0]
                .function
                .as_ref()
                .unwrap()
                .name,
            expected
        );
        assert_eq!(
            app.range_detail(at, tiny::TINY, 0x8000, 0x8010)
                .unwrap()
                .accesses[0]
                .function,
            expected
        );
        assert_eq!(
            app.touches(at, tiny::TINY, 0x8000).unwrap().functions[0].name,
            expected
        );
    };
    write_names("11.00");
    check(FOREIGN_NAME);
    // A name outside the selected firmware does not leak into this image's access list.
    write_names("9.00");
    check(&atlas_shared::nid(FOREIGN_NAME));
    std::fs::remove_file(path).unwrap();
    check(&atlas_shared::nid(FOREIGN_NAME));
}

#[test]
fn measured_reads_writes_and_addresses_overlap_the_range_and_bound_with_removed_access_controls() {
    let root = atlas_testkit::temp::TempDir::new().unwrap();
    let measured = measured();
    let session = session(&root, &measured);
    let ask = ask();
    let answer = session.data_xrefs(&measured, &ask).unwrap();
    assert_eq!(answer.total, 3);
    assert_eq!(
        answer
            .accesses
            .iter()
            .map(|r| r.access.kind.clone())
            .collect::<Vec<_>>(),
        vec![TouchKind::Read, TouchKind::Write, TouchKind::Address]
    );
    assert_eq!(
        answer
            .accesses
            .iter()
            .map(|r| (r.access.at, r.access.width))
            .collect::<Vec<_>>(),
        vec![(0x1000, Some(8)), (0x1007, Some(4)), (0x2000, None)]
    );
    assert_eq!(
        answer.accesses[0].function.as_ref().unwrap().name,
        "fn_1000"
    );
    assert_eq!(answer.accesses[0].function.as_ref().unwrap().start, 0x1000);
    assert!(answer
        .accesses
        .iter()
        .all(|r| r.access.address < answer.end));
    assert_eq!(
        (&*answer.image, &*answer.platform, &*answer.firmware),
        ("libSceTiny.sprx", "ps4", "11.00")
    );
    assert_eq!(
        serde_json::from_value::<atlas_api::DataXrefs>(json!(answer)).unwrap(),
        answer
    );
    // Each positive kind disappears when its measured instruction is taken away.
    for at in ["0x1000", "0x1007", "0x2000"] {
        let mut removed = measured.clone();
        for group in removed["globals"]["addresses"].as_array_mut().unwrap() {
            group["accesses"]
                .as_array_mut()
                .unwrap()
                .retain(|a| a["at"] != at);
        }
        assert_eq!(session.data_xrefs(&removed, &ask).unwrap().total, 2);
    }
    let cut = session
        .data_xrefs(
            &measured,
            &DataXrefsAsk {
                limit: 2,
                ..ask.clone()
            },
        )
        .unwrap();
    assert_eq!(cut.total, 3);
    assert_eq!(cut.accesses, answer.accesses[..2]);
    assert!(cut.notes.iter().any(|n| n.contains("Showing 2 of 3")));
    assert!(!answer.notes.iter().any(|n| n.contains("Showing")));
    let empty = session
        .data_xrefs(
            &measured,
            &DataXrefsAsk {
                address: 0x9000,
                ..ask.clone()
            },
        )
        .unwrap();
    assert_eq!(empty.total, 0);
    assert!(empty.accesses.is_empty());
    // Half-open bounds: an interior byte intersects only the wide read, then no access at its end.
    assert_eq!(
        session
            .data_xrefs(
                &measured,
                &DataXrefsAsk {
                    address: 0x8007,
                    size: 1,
                    ..ask.clone()
                }
            )
            .unwrap()
            .accesses,
        answer.accesses[..1]
    );
    assert_eq!(
        session
            .data_xrefs(
                &measured,
                &DataXrefsAsk {
                    address: 0x800c,
                    size: 4,
                    ..ask.clone()
                }
            )
            .unwrap()
            .total,
        0
    );
    assert_eq!(
        session
            .data_xrefs(
                &measured,
                &DataXrefsAsk {
                    address: 0x8010,
                    size: 1,
                    ..ask
                }
            )
            .unwrap()
            .accesses[0]
            .access
            .kind,
        TouchKind::ReadWrite
    );
}

#[test]
fn absent_function_kind_width_or_scan_is_reported_without_inference() {
    let root = atlas_testkit::temp::TempDir::new().unwrap();
    let mut measured = measured();
    let session = session(&root, &measured);
    let before = session.data_xrefs(&measured, &ask()).unwrap();
    let entry = &mut measured["globals"]["addresses"][0]["accesses"][1];
    entry.as_object_mut().unwrap().remove("function");
    entry.as_object_mut().unwrap().remove("width");
    entry["access"] = json!("future-kind");
    measured["globals"]["not_established"] = json!({"undecoded":["0x4000 at 0x4007"]});
    let answer = session.data_xrefs(&measured, &ask()).unwrap();
    assert!(answer.accesses[0].function.is_none());
    assert_eq!(answer.accesses[0].access.width, None);
    assert_eq!(
        answer.accesses[0].access.kind,
        TouchKind::Unclassified {
            measured: "future-kind".into()
        }
    );
    for text in [
        "no recorded width",
        "no containing function",
        "could not decode 0x4000 at 0x4007",
    ] {
        assert!(answer.notes.iter().any(|n| n.contains(text)), "{answer:?}");
        assert!(!before.notes.iter().any(|n| n.contains(text)));
    }
    assert_eq!(
        session
            .data_xrefs(
                &measured,
                &DataXrefsAsk {
                    address: 0x8007,
                    size: 1,
                    ..ask()
                }
            )
            .unwrap()
            .total,
        0
    );
    let mut without_at = measured.clone();
    without_at["globals"]["addresses"][0]["accesses"][1]
        .as_object_mut()
        .unwrap()
        .remove("at");
    assert!(matches!(session.data_xrefs(&without_at, &ask()),
        Err(Refusal::NotFound {why}) if why.contains("no recorded instruction address")));
    measured.as_object_mut().unwrap().remove("globals");
    assert!(matches!(
        session.data_xrefs(&measured, &ask()),
        Err(Refusal::NotFound { .. })
    ));
}

#[test]
fn data_accesses_use_module_state_export_names_and_internal_labels_with_removed_name_controls() {
    let root = atlas_testkit::temp::TempDir::new().unwrap();
    let mut measured = measured();
    let public = "sceSyntheticRead";
    measured["globals"]["functions"]["0x1000"] =
        json!([format!("{}:{}", tiny::TINY, atlas_shared::nid(public))]);
    let names = format!(
        "schema: {}\nlibrary: {}\nfunctions:\n- function: {}\n",
        json!("orbatlas-names/1"),
        json!(tiny::TINY),
        json!(public)
    );
    let session = Session::from_parts(
        NamesPath::new(root.join("names/libSceTiny.yaml")).unwrap(),
        measured.clone(),
        Some(&names),
    )
    .unwrap();
    let named = session.data_xrefs(&measured, &ask()).unwrap();
    assert_eq!(named.accesses[0].function.as_ref().unwrap().name, public);
    assert_eq!(
        named.accesses[0]
            .function
            .as_ref()
            .unwrap()
            .function
            .function,
        atlas_shared::nid(public)
    );
    let unnamed = Session::from_parts(
        NamesPath::new(root.join("names/libSceTiny.yaml")).unwrap(),
        measured.clone(),
        None,
    )
    .unwrap();
    assert_eq!(
        unnamed.data_xrefs(&measured, &ask()).unwrap().accesses[0]
            .function
            .as_ref()
            .unwrap()
            .name,
        atlas_shared::nid(public)
    );
    let annotations = root.join("annotations");
    let file = annotations.join("ps4/11.00/libSceTiny.yaml");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(
        &file,
        format!(
            "schema: {}\nlibrary: {}\nimage: {}\nfunctions:\n- {}\n",
            json!("orbatlas-annotations/1"),
            json!(tiny::TINY),
            json!({"path":"libSceTiny.sprx","sha256":"00".repeat(32)}),
            json!({"address":"0x2000","name":"synthetic_internal"})
        ),
    )
    .unwrap();
    let session = session.with_annotations(&annotations).unwrap();
    let named = session.data_xrefs(&measured, &ask()).unwrap();
    assert_eq!(
        named.accesses[2].function.as_ref().unwrap().name,
        "synthetic_internal"
    );
    // Removing the label changes this function to the GUI's fallback, without touching exports.
    std::fs::remove_file(file).unwrap();
    let session = Session::from_parts(
        NamesPath::new(root.join("names/libSceTiny.yaml")).unwrap(),
        measured.clone(),
        Some(&names),
    )
    .unwrap()
    .with_annotations(&annotations)
    .unwrap();
    let unlabelled = session.data_xrefs(&measured, &ask()).unwrap();
    assert_eq!(
        unlabelled.accesses[2].function.as_ref().unwrap().name,
        "fn_2000"
    );
    assert_eq!(unlabelled.accesses[0].function, named.accesses[0].function);
    // Export ownership follows the scan even when another library exports it in this image.
    measured["globals"]["functions"]["0x1000"] =
        json!([format!("libSyntheticOwner:{}", atlas_shared::nid(public))]);
    let foreign = session.data_xrefs(&measured, &ask()).unwrap();
    assert_eq!(
        foreign.accesses[0]
            .function
            .as_ref()
            .unwrap()
            .function
            .library,
        "libSyntheticOwner"
    );
    assert_eq!(
        unlabelled.accesses[0]
            .function
            .as_ref()
            .unwrap()
            .function
            .library,
        tiny::TINY
    );
}

#[test]
fn api_uses_measured_image_and_session_context_without_the_binary_with_ownership_controls() {
    let root = atlas_testkit::temp::TempDir::new().unwrap();
    let flags = ["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"];
    let base = atlas_testkit::sce::build_copy_as(
        &root.join("base"),
        &[
            "-DTINY_VERSIONS",
            "-DTINY_VERSIONS_NEWER",
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
        ],
        &["fnNoArgs"],
        tiny::TINY,
    )
    .unwrap();
    let other = atlas_testkit::sce::build_copy_as(
        &root.join("other"),
        &flags,
        &["fnBumps", "fnNoArgs"],
        tiny::TINY,
    )
    .unwrap();
    drop(tiny::image_reads(&root, &base, &other, &Settings::located().unwrap()).unwrap());
    let path = root.join("measured/ps4").join(tiny::TINY);
    let mut document = atlas_format::layout::read(&root.join("measured/ps4"), tiny::TINY).unwrap();
    document["globals"] = measured()["globals"].clone();
    let write = |document: &Value| {
        atlas_format::layout::write(
            &path,
            document,
            atlas_format::layout::Family::Library,
            &|_| "0".repeat(64),
            None,
        )
        .unwrap()
    };
    let open = || {
        let mut inputs = Inputs::new(&root, root.join("store"), Settings::located().unwrap());
        inputs.pinned_pages = false;
        App::opened(inputs, None, None, "synthetic data xrefs").unwrap()
    };
    // The global scan belongs to this image; its absence in the base is not an empty scan.
    document["globals"]["image"] = json!("libSceTiny_sys.sprx");
    write(&document);
    std::fs::remove_dir_all(root.join("store")).unwrap();
    let app = open();
    let at = app.revision();
    let ask = DataXrefsAsk {
        image: Some("libSceTiny_sys.sprx".into()),
        ..ask()
    };
    let answer = app.data_xrefs(at, &ask).unwrap();
    assert_eq!(answer.total, 3);
    assert_eq!(
        (&*answer.platform, &*answer.firmware, &*answer.image),
        ("ps4", "11.00", "libSceTiny_sys.sprx")
    );
    assert!(answer
        .accesses
        .iter()
        .all(|row| row.function.as_ref().unwrap().function.image == ask.image));
    assert!(matches!(
        app.data_xrefs(Revision(at.0 + 1), &ask),
        Err(Refusal::Stale { .. })
    ));
    for image in [None, Some("missing.sprx".into())] {
        assert!(matches!(
            app.data_xrefs(
                at,
                &DataXrefsAsk {
                    image,
                    ..ask.clone()
                }
            ),
            Err(Refusal::NotFound { .. })
        ));
    }
    assert!(app.unsaved(at).unwrap().files.is_empty());
    assert_eq!(app.revision(), at);
    // Move only the scan's ownership; the exact same query must stop seeing its accesses.
    document["globals"].as_object_mut().unwrap().remove("image");
    write(&document);
    assert!(matches!(
        open().data_xrefs(at, &ask),
        Err(Refusal::NotFound { .. })
    ));
}
