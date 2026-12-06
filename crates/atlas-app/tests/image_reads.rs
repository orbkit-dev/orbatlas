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
        &[
            "fnBumps",
            "fnNoArgs",
            "sceTinySdkViaCallee",
            "sceTinySdkGatedCallee",
        ],
        tiny::TINY,
    )
    .unwrap();
    let fixture =
        tiny::image_reads(&root, &base, &alternate, &Settings::located().unwrap()).unwrap();
    let app = &fixture.app;
    let at = app.revision();
    assert!(
        matches!(app.call_sites_at(atlas_api::Revision(at.0 + 1), tiny::TINY,
        Some("libSceTiny_sys.sprx"), 0), Err(Refusal::Stale { now }) if now == at)
    );
    let before = app.unsaved(at).unwrap();
    let base_c = app.function_c(at, &fixture.base).unwrap();
    let base_reading = app.reading(at, &fixture.base).unwrap();
    let panels = FunctionId::in_image(
        tiny::TINY,
        atlas_shared::nid("sceTinySdkViaCallee"),
        "libSceTiny_sys.sprx",
    );
    let c = app.function_c(at, &panels).unwrap();
    let (line, call) = c
        .lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| (!l.calls.is_empty()).then_some((i, 0)))
        .expect("alternate C calls a function");
    let call = atlas_api::CallAt {
        function: panels.clone(),
        line,
        call,
    };
    let card = app.call_card(at, &call).unwrap();
    assert!(!card.followable);
    assert_eq!(card.callee.image, panels.image);
    let listing = app.listing(at, &panels).unwrap();
    let line = listing
        .lines
        .iter()
        .position(|l| !l.line.calls.is_empty())
        .expect("alternate listing calls a function");
    let listing_call = atlas_api::CallAt {
        line,
        ..call.clone()
    };
    assert!(!app.listing_card(at, &listing_call).unwrap().followable);
    assert_eq!(app.summary(at, &panels).unwrap().function, panels);
    let callee = FunctionId::in_image(
        tiny::TINY,
        atlas_shared::nid("sceTinySdkGatedCallee"),
        "libSceTiny_sys.sprx",
    );
    assert!(matches!(app.summary(at, &callee).unwrap().direct,
        Some(atlas_api::DirectCalls::Called { sites }) if sites > 0));
    missing(app.summary(at, &FunctionId::base(&callee.library, &callee.function)));
    app.type_card(
        at,
        &atlas_api::TypeAt {
            function: panels.clone(),
            name: "int32_t".into(),
        },
    )
    .unwrap();
    missing(app.kept_c(at, &panels));
    missing(app.kept_current(at, &panels));
    assert_eq!(app.call_sites(at, &panels).unwrap().function, panels);
    let dropped = FunctionId::base(&panels.library, &panels.function);
    missing(app.call_card(
        at,
        &atlas_api::CallAt {
            function: dropped.clone(),
            ..call.clone()
        },
    ));
    missing(app.listing_card(
        at,
        &atlas_api::CallAt {
            function: dropped.clone(),
            ..listing_call
        },
    ));
    missing(app.summary(at, &dropped));
    missing(app.call_sites(at, &dropped));
    // Read panels do not grant edit or navigation authority.
    assert!(app.follow(at, atlas_api::View::C, &call).is_err());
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

#[test]
fn alternate_c_cannot_borrow_base_global_values_with_base_c_control() {
    use atlas_app::{api::App, launch::Inputs};
    use serde_json::json;
    let root = std::env::temp_dir().join(format!("atlas-image-globals-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let built = atlas_testkit::sce::build_cells(&root.join("build")).unwrap();
    let modules = root.join("store/ps4/firmware/1.00/system/common/lib");
    std::fs::create_dir_all(&modules).unwrap();
    let base = modules.join("libSceCells.sprx");
    std::fs::copy(&built, &base).unwrap();
    let mut alternate = std::fs::read(&built).unwrap();
    // Distinct synthetic image identity; its instructions are identical. There is deliberately
    // no globals measurement for this image, so it cannot assert any initial value is stable.
    alternate.extend_from_slice(b"synthetic alternate image");
    let other = modules.join("libSceCells_sys.sprx");
    std::fs::write(&other, &alternate).unwrap();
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
        "sha256":atlas_shared::sha256(&alternate), "firmware":"1.00"
    }});
    atlas_format::layout::write(
        &root.join("measured/ps4/libSceCells"),
        &measured,
        atlas_format::layout::Family::Library,
        &|_| "0".repeat(64),
        None,
    )
    .unwrap();
    let mut inputs = Inputs::new(&root, root.join("store"), Settings::located().unwrap());
    inputs.pinned_pages = false;
    let app = App::opened(inputs, None, None, "synthetic globals").unwrap();
    let at = app.revision();
    let text = |c: atlas_api::FunctionC| {
        c.lines
            .iter()
            .map(|l| l.tokens.iter().map(|t| t.text.as_str()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    };
    let base_id = FunctionId::base("libSceCells", atlas_shared::nid("sceCellsLength"));
    let base_c = text(app.function_c(at, &base_id).unwrap());
    assert!(base_c.contains("/* → \"vm.budget\" */"), "{base_c}");
    let mut alternate_id = base_id.clone();
    alternate_id.image = Some("libSceCells_sys.sprx".into());
    let alternate_c = text(app.function_c(at, &alternate_id).unwrap());
    assert!(!alternate_c.contains("/* →"), "{alternate_c}");
    assert_eq!(text(app.function_c(at, &base_id).unwrap()), base_c);
    std::fs::remove_dir_all(root).unwrap();
}
