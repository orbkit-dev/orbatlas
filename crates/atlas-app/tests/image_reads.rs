//! Explicit image reads over two synthetic binaries; dropping the image is each path's control.
use atlas_api::{Atlas, FunctionId, Refusal};
use atlas_app::{settings::Settings, tiny};

fn missing<T: std::fmt::Debug>(answer: Result<T, Refusal>) {
    assert!(
        matches!(answer, Err(Refusal::NotFound { .. })),
        "{answer:?}"
    );
}

#[test]
fn alternate_export_and_internal_read_their_image_with_dropped_image_controls() {
    let root = std::env::temp_dir().join(format!("atlas-image-reads-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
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
    let alternate = atlas_testkit::sce::build_copy_as(
        &root.join("alternate"),
        &["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"],
        &["fnBumps", "fnNoArgs"],
        tiny::TINY,
    )
    .unwrap();
    let fixture =
        tiny::image_reads(&root, &base, &alternate, &Settings::located().unwrap()).unwrap();
    let app = &fixture.app;
    let at = app.revision();
    let before = app.unsaved(at).unwrap();
    let base_c = app.function_c(at, &fixture.base).unwrap();
    let base_reading = app.reading(at, &fixture.base).unwrap();
    let shared = FunctionId::in_image(
        &fixture.base.library,
        &fixture.base.function,
        "libSceTiny_sys.sprx",
    );
    let shared_c = app.function_c(at, &shared).unwrap();
    assert_ne!(shared_c.address, base_c.address);
    assert_eq!(shared_c.image.as_deref(), shared.image.as_deref());
    assert_eq!(app.reading(at, &shared).unwrap().address, shared_c.address);
    for id in [&fixture.export, &fixture.internal] {
        let c = app.function_c(at, id).unwrap();
        let listing = app.listing(at, id).unwrap();
        let reading = app.reading(at, id).unwrap();
        assert_eq!(&c.function, id);
        assert_eq!(&reading.function, id);
        assert_eq!(c.image.as_deref(), id.image.as_deref());
        assert_eq!(listing.image, c.image);
        assert_eq!(reading.image, id.image.as_deref().unwrap());
        assert_eq!(reading.address, c.address);
        assert!(listing.lines.iter().any(|l| l.address == Some(c.address)));
        assert!(!c.lines.is_empty());
        assert!(c
            .lines
            .iter()
            .flat_map(|l| &l.calls)
            .all(|call| call.target.is_none()));
        assert!(listing
            .lines
            .iter()
            .flat_map(|l| &l.line.calls)
            .all(|call| call.target.is_none()));
        if id == &fixture.export {
            assert!(listing.exports.contains(&id.function));
        } else {
            assert!(reading
                .items
                .iter()
                .any(|i| i.key == format!("function:{:#x}", c.address)));
        }
        let url = app.preview_url(at, id).unwrap();
        let page = app.preview_page(at, &url).unwrap();
        let html = String::from_utf8(page.body).unwrap();
        assert!(html.contains(&reading.image));
        assert!(html.contains(&format!("{:#x}", c.address)));
        // Removing the image must reach the base and fail there, even after caching the C.
        let dropped = FunctionId::base(&id.library, &id.function);
        missing(app.function_c(at, &dropped));
        missing(app.listing(at, &dropped));
        missing(app.reading(at, &dropped));
        // The image-specific preview route also resolves an omitted image in the base.
        let key: String = serde_json::to_vec(&dropped)
            .unwrap()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        missing(app.preview_page(at, &format!("/.preview/function/{key}.html")));
        let explicit_base = FunctionId::in_image(&id.library, &id.function, "libSceTiny.sprx");
        missing(app.preview_url(at, &explicit_base));
        assert_eq!(app.function_c(at, id).unwrap(), c);
        // Edits, source validation and jumps belong to later slices.
        assert!(app.steps(at, id).is_err());
    }
    assert_eq!(app.function_c(at, &fixture.base).unwrap(), base_c);
    assert_eq!(app.reading(at, &fixture.base).unwrap(), base_reading);
    let mut explicit = fixture.base.clone();
    explicit.image = Some("libSceTiny.sprx".into());
    let mut c = app.function_c(at, &explicit).unwrap();
    c.function = fixture.base.clone();
    assert_eq!(c, base_c);
    for id in [&fixture.export, &fixture.internal] {
        let mut unknown = id.clone();
        unknown.image = Some("missing-synthetic.sprx".into());
        for error in [
            app.function_c(at, &unknown).unwrap_err(),
            app.listing(at, &unknown).unwrap_err(),
            app.reading(at, &unknown).unwrap_err(),
            app.preview_url(at, &unknown).unwrap_err(),
        ] {
            assert!(error
                .to_string()
                .contains("no measured image for missing-synthetic.sprx"));
        }
    }
    assert_eq!(app.revision(), at);
    assert_eq!(app.unsaved(at).unwrap(), before);
    for path in [
        "/.preview/function/x.html",
        "/.preview/function/zz.html",
        "/.preview/function/éé.html",
    ] {
        missing(app.preview_page(at, path));
    }
    // A read-only annotations file is applied only in its own image. It never becomes a
    // session write target; the control swaps only its image digest to the base's.
    let address =
        u64::from_str_radix(fixture.internal.function.trim_start_matches("fn_"), 16).unwrap();
    let annotations = root.join("annotations/ps4/11.00/libSceTiny.yaml");
    std::fs::create_dir_all(annotations.parent().unwrap()).unwrap();
    let other_sha = atlas_shared::sha256(&std::fs::read(&alternate).unwrap());
    let mut doc = atlas_choices::annotations::empty(tiny::TINY, "libSceTiny_sys.sprx", &other_sha);
    doc.insert("functions".into(), serde_json::json!([{
        "address": format!("{address:#x}"), "name": "alternateInternal",
        "sources": [{"for":["name"],"kind":"reading","image":"libSceTiny_sys.sprx","at":format!("{address:#x}")}]
    }]));
    std::fs::write(&annotations, atlas_choices::annotations::write(&doc, "")).unwrap();
    let annotated =
        tiny::image_reads(&root, &base, &alternate, &Settings::located().unwrap()).unwrap();
    let reading = annotated
        .app
        .reading(annotated.app.revision(), &fixture.internal)
        .unwrap();
    let key = format!("function:{address:#x}");
    assert_eq!(
        reading.items.iter().find(|i| i.key == key).unwrap().label,
        "alternateInternal"
    );
    assert_eq!(
        annotated
            .app
            .function_c(annotated.app.revision(), &fixture.internal)
            .unwrap()
            .name,
        "alternateInternal"
    );
    doc.get_mut("image").unwrap()["sha256"] =
        serde_json::json!(atlas_shared::sha256(&std::fs::read(&base).unwrap()));
    std::fs::write(&annotations, atlas_choices::annotations::write(&doc, "")).unwrap();
    let foreign =
        tiny::image_reads(&root, &base, &alternate, &Settings::located().unwrap()).unwrap();
    let reading = foreign
        .app
        .reading(foreign.app.revision(), &fixture.internal)
        .unwrap();
    assert_eq!(
        reading.items.iter().find(|i| i.key == key).unwrap().label,
        fixture.internal.function
    );
    std::fs::remove_dir_all(root).unwrap();
}
