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
    let root = atlas_testkit::temp::TempDir::new().expect("fixture directory");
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
            "sceTinySdkGate",
            "sceKernelGetCompiledSdkVersion",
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
    let base_listing = app.listing(at, &fixture.base).unwrap();
    let gate = FunctionId::in_image(
        tiny::TINY,
        atlas_shared::nid("sceTinySdkGate"),
        "libSceTiny_sys.sprx",
    );
    let gate_listing = app.listing(at, &gate).unwrap();
    let notes: Vec<_> = gate_listing.lines.iter().flat_map(|l| &l.notes).collect();
    assert!(
        notes.iter().any(|n| n.contains("SDK gate: branch taken")),
        "{notes:?}"
    );
    assert!(notes.iter().any(|n| n.contains("rsi = arg1")), "{notes:?}");
    let mut inputs =
        atlas_app::launch::Inputs::new(&root, root.join("store"), Settings::located().unwrap());
    inputs.pinned_pages = false;
    let wb = atlas_app::launch::open_library(tiny::TINY, &inputs).unwrap();
    let own = atlas_measure::ingest::ingest(
        &root.join("store/ps4/firmware/11.00/system/common/lib/libSceTiny_sys.sprx"),
        &atlas_measure::ingest::Options {
            library: tiny::TINY.into(),
            ..Default::default()
        },
    )
    .unwrap();
    let code = atlas_app::code::Code::open(&root.join("store"), &own);
    let measured_uses = |doc: &serde_json::Value| {
        code.export_lines(&wb.session, doc, &gate.function)
            .unwrap()
            .into_iter()
            .flat_map(|l| l.marks)
            .filter(|m| matches!(m, atlas_decomp::listing::Mark::Use { .. }))
            .collect::<Vec<_>>()
    };
    assert!(!measured_uses(&own).is_empty());
    let mut without_uses = own.clone();
    without_uses["functions"][&gate.function]
        .as_object_mut()
        .unwrap()
        .remove("uses");
    without_uses.as_object_mut().unwrap().remove("structures");
    assert!(measured_uses(&without_uses).is_empty());
    missing(app.listing(at, &FunctionId::base(&gate.library, &gate.function)));
    // The base export keeps its measured listing, before and after the alternate read.
    assert_eq!(app.listing(at, &fixture.base).unwrap(), base_listing);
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
    let token = c.lines[call.line]
        .tokens
        .iter()
        .position(|t| matches!(t.subject, Some(atlas_api::Subject::Call { call: 0 })))
        .unwrap();
    let menu = app
        .token_menu(
            at,
            &atlas_api::TokenAt {
                function: panels.clone(),
                line: call.line,
                token,
            },
        )
        .unwrap();
    assert!(menu
        .items
        .iter()
        .any(|i| i.action == atlas_api::Action::Follow && i.disabled.is_none()));
    assert!(card.followable);
    assert_eq!(card.callee.as_ref().unwrap().image, panels.image);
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
    assert!(app.listing_card(at, &listing_call).unwrap().followable);
    let token = listing.lines[line]
        .line
        .tokens
        .iter()
        .position(|t| matches!(t.subject, Some(atlas_api::Subject::Call { call: 0 })))
        .unwrap();
    let menu = app
        .listing_menu(
            at,
            &atlas_api::TokenAt {
                function: panels.clone(),
                line,
                token,
            },
        )
        .unwrap();
    assert!(menu
        .items
        .iter()
        .any(|i| i.action == atlas_api::Action::Follow && i.disabled.is_none()));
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
    missing(app.token_menu(
        at,
        &atlas_api::TokenAt {
            function: dropped.clone(),
            line: call.line,
            token: 0,
        },
    ));
    missing(app.listing_menu(
        at,
        &atlas_api::TokenAt {
            function: dropped.clone(),
            line,
            token: 0,
        },
    ));
    // Navigation resolves the same retained caller image.
    assert!(app.follow(at, atlas_api::View::C, &call).is_ok());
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
            .filter_map(|c| c.target.as_ref())
            .filter(|target| target.library == id.library)
            .all(|target| target.image == id.image));
        assert!(listing
            .lines
            .iter()
            .flat_map(|l| &l.line.calls)
            .filter_map(|c| c.target.as_ref())
            .filter(|target| target.library == id.library)
            .all(|target| target.image == id.image));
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
        // Public form measurements now resolve in the function image too. Internals have no
        // names/ steps.
        assert_eq!(app.steps(at, id).is_ok(), id == &fixture.export);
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
    let annotations = root.join("annotations/ps4/11.00/libSceTiny_sys.sprx.yaml");
    std::fs::create_dir_all(annotations.parent().unwrap()).unwrap();
    let other_sha = atlas_shared::sha256(&std::fs::read(&alternate).unwrap());
    let measured = atlas_format::layout::read(&root.join("measured/ps4"), tiny::TINY).unwrap();
    let other_path = measured["other_images"]["libSceTiny_sys.sprx"]["source_path"]
        .as_str()
        .unwrap();
    let mut doc = atlas_choices::annotations::empty(tiny::TINY, other_path, &other_sha);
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
}

#[test]
fn identical_bytes_base_first_keeps_image_reads_separate_with_cache_hit_controls() {
    identical_bytes_keep_image_reads_separate(false);
}

#[test]
fn identical_bytes_alternate_first_keeps_image_reads_separate_with_cache_hit_controls() {
    identical_bytes_keep_image_reads_separate(true);
}

fn identical_bytes_keep_image_reads_separate(alternate_first: bool) {
    use atlas_app::{api::App, launch::Inputs};
    use serde_json::json;
    let root = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let built = atlas_testkit::sce::build_cells(&root.join("build")).unwrap();
    let modules = root.join("store/ps4/firmware/1.00/system/common/lib");
    std::fs::create_dir_all(&modules).unwrap();
    let base = modules.join("libSceCells.sprx");
    std::fs::copy(&built, &base).unwrap();
    // The review's collision control: no alternate-byte marker. Image identity alone
    // distinguishes these views; the alternate has no globals measurement.
    let alternate = std::fs::read(&built).unwrap();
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
    let mut alternate_id = base_id.clone();
    alternate_id.image = Some("libSceCells_sys.sprx".into());
    let ids = if alternate_first {
        [&alternate_id, &base_id]
    } else {
        [&base_id, &alternate_id]
    };
    for id in ids {
        let count = app.built().1;
        let c = app.function_c(at, id).unwrap();
        // A first read does real work (the cache-hit assertion's control).
        assert_eq!(app.built().1, count + 1);
        assert_eq!(app.function_c(at, id).unwrap(), c);
        assert_eq!(
            app.built().1,
            count + 1,
            "same image read must hit the cache"
        );
        let c = text(c);
        assert_eq!(
            c.contains("/* → \"vm.budget\" */"),
            id == &base_id,
            "{id:?}: {c}"
        );
    }
    let base_c = text(app.function_c(at, &base_id).unwrap());
    let alternate_c = text(app.function_c(at, &alternate_id).unwrap());
    assert!(!alternate_c.contains("/* →"), "{alternate_c}");
    let reads = |id: &FunctionId| {
        app.summary(at, id)
            .unwrap()
            .sections
            .into_iter()
            .filter(|s| s.kind == atlas_api::SummaryKind::Reads)
            .flat_map(|s| s.entries)
            .collect::<Vec<_>>()
    };
    assert!(!reads(&base_id).is_empty());
    assert!(reads(&alternate_id).is_empty());
    assert_eq!(text(app.function_c(at, &base_id).unwrap()), base_c);
    // Read another function after both images have been opened. A digest-only handle
    // inside the decompiler would have replaced the first image's state with the second's.
    let next = atlas_shared::nid("sceCellsTwice");
    for id in ids {
        let next_id = FunctionId {
            function: next.clone(),
            ..id.clone()
        };
        let count = app.built().1;
        let warm = app.function_c(at, &next_id).unwrap();
        assert_eq!(app.built().1, count + 1);
        let mut inputs = Inputs::new(&root, root.join("store"), Settings::located().unwrap());
        inputs.pinned_pages = false;
        let cold = App::opened(inputs, None, None, "synthetic cold read").unwrap();
        assert_eq!(warm, cold.function_c(cold.revision(), &next_id).unwrap());
        assert_eq!(app.function_c(at, &next_id).unwrap(), warm);
        assert_eq!(app.built().1, count + 1);
    }
}

#[test]
fn wholly_alternate_library_keeps_measured_globals_in_summary_and_c_with_missing_scan_control() {
    use atlas_app::{api::App, launch::Inputs};
    let root = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let base = atlas_testkit::sce::build(&root.join("base-build"), &[]).unwrap();
    let alternate = atlas_testkit::sce::build_cells(&root.join("other-build")).unwrap();
    let modules = root.join("store/ps4/firmware/1.00/system/common/lib");
    std::fs::create_dir_all(&modules).unwrap();
    let base_path = modules.join("libSceTiny.sprx");
    let alternate_path = modules.join("libSceCells_sys.sprx");
    std::fs::copy(base, &base_path).unwrap();
    std::fs::copy(alternate, &alternate_path).unwrap();
    let mut measured = atlas_measure::ingest::ingest(
        &base_path,
        &atlas_measure::ingest::Options {
            library: "libSceCells".into(),
            system_images: vec![alternate_path],
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        measured["other_images"]["libSceCells_sys.sprx"]["task"],
        "ABI-154"
    );
    assert!(measured["globals"]["addresses"]
        .as_array()
        .is_some_and(|a| !a.is_empty()));
    let open = |doc: &serde_json::Value| {
        atlas_format::layout::write(
            &root.join("measured/ps4/libSceCells"),
            doc,
            atlas_format::layout::Family::Library,
            &|_| "0".repeat(64),
            None,
        )
        .unwrap();
        let mut inputs = Inputs::new(&root, root.join("store"), Settings::located().unwrap());
        inputs.pinned_pages = false;
        App::opened(inputs, None, None, "synthetic elsewhere globals").unwrap()
    };
    let app = open(&measured);
    let id = FunctionId::in_image(
        "libSceCells",
        atlas_shared::nid("sceCellsLength"),
        "libSceCells_sys.sprx",
    );
    let text = |app: &App| {
        app.function_c(app.revision(), &id)
            .unwrap()
            .lines
            .iter()
            .map(|l| l.tokens.iter().map(|t| t.text.as_str()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    };
    let globals = |app: &App, id: &FunctionId, kind| {
        app.summary(app.revision(), id)
            .unwrap()
            .sections
            .into_iter()
            .filter(|s| s.kind == kind)
            .flat_map(|s| s.entries)
            .collect::<Vec<_>>()
    };
    let setter = FunctionId::in_image(
        "libSceCells",
        atlas_shared::nid("sceCellsSet"),
        "libSceCells_sys.sprx",
    );
    assert!(!globals(&app, &id, atlas_api::SummaryKind::Reads).is_empty());
    assert!(!globals(&app, &setter, atlas_api::SummaryKind::Writes).is_empty());
    assert!(text(&app).contains("/* → \"vm.budget\" */"));
    missing(app.function_c(app.revision(), &FunctionId::base(&id.library, &id.function)));
    // Removing only the scan removes both the summary entries and stable pointer comments.
    measured.as_object_mut().unwrap().remove("globals");
    let without_scan = open(&measured);
    assert!(globals(&without_scan, &id, atlas_api::SummaryKind::Reads).is_empty());
    assert!(globals(&without_scan, &setter, atlas_api::SummaryKind::Writes).is_empty());
    assert!(!text(&without_scan).contains("/* →"));
}

fn import_navigation(root: &std::path::Path) -> atlas_app::api::App {
    let base = atlas_testkit::sce::build_copy_as(
        &root.join("base"),
        &[
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
            "-DTINY_VERSIONS",
            "-DTINY_VERSIONS_NEWER",
        ],
        &["fnNoArgs", "sceTinyPassesSecond"],
        tiny::TINY,
    )
    .unwrap();
    let alternate = atlas_testkit::sce::build_copy_as(
        &root.join("alternate"),
        &["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"],
        &["fnNoArgs", "fnBumps", "sceTinyTakesPath"],
        tiny::TINY,
    )
    .unwrap();
    tiny::image_reads(root, &base, &alternate, &Settings::located().unwrap()).unwrap();
    let caller = atlas_testkit::sce::build_caller(&root.join("caller")).unwrap();
    tiny::image_import_caller(root, &caller, &Settings::located().unwrap()).unwrap()
}

#[test]
fn c_and_listing_import_jumps_open_the_recorded_image_with_base_and_dropped_image_controls() {
    use atlas_api::{CallAt, Followed, View};
    let root = atlas_testkit::temp::TempDir::new().unwrap();
    let app = import_navigation(&root);
    let at = app.revision();
    let caller = FunctionId::base(tiny::TINY_CALLER, atlas_shared::nid("sceTinyCallerTwo"));
    let c = app.function_c(at, &caller).unwrap();
    let listing = app.listing(at, &caller).unwrap();
    for (name, image) in [
        ("sceTinyTakesPath", Some("libSceTiny_sys.sprx")),
        ("sceTinyPassesSecond", None),
    ] {
        let expected = FunctionId {
            library: tiny::TINY.into(),
            function: atlas_shared::nid(name),
            image: image.map(str::to_string),
        };
        for (view, lines) in [
            (View::C, c.lines.clone()),
            (
                View::Listing,
                listing.lines.iter().map(|l| l.line.clone()).collect(),
            ),
        ] {
            let (line, call) = lines
                .iter()
                .enumerate()
                .find_map(|(line, l)| {
                    l.calls
                        .iter()
                        .enumerate()
                        .find(|(_, c)| c.target.as_ref() == Some(&expected))
                        .map(|(call, _)| (line, call))
                })
                .expect("resolved call target");
            let call = CallAt {
                function: caller.clone(),
                line,
                call,
            };
            let Followed::Place { function, .. } = app.follow(at, view, &call).unwrap() else {
                panic!("function jump")
            };
            assert_eq!(function, expected);
            let opened = app.function_c(at, &function).unwrap();
            assert_eq!(
                opened.image.as_deref(),
                Some(image.unwrap_or("libSceTiny.sprx"))
            );
            let card = if view == View::C {
                app.call_card(at, &call)
            } else {
                app.listing_card(at, &call)
            }
            .unwrap();
            assert!(card.followable);
            assert_eq!(card.callee.as_ref(), Some(&expected));
            if image.is_some() {
                missing(
                    app.function_c(at, &FunctionId::base(&function.library, &function.function)),
                );
            }
        }
    }
    // Removing only alternate records leaves the public base rows unchanged.
    let base_rows: Vec<_> = app
        .function_list(at, &atlas_api::ListQuery::of(tiny::TINY))
        .unwrap()
        .groups
        .into_iter()
        .flat_map(|g| g.rows)
        .filter(|r| r.function.image.is_none())
        .collect();
    assert!(!base_rows.is_empty());
    let mut measured = atlas_format::layout::read(&root.join("measured/ps4"), tiny::TINY).unwrap();
    measured["functions"]
        .as_object_mut()
        .unwrap()
        .retain(|_, r| r["only_in"] != "libSceTiny_sys.sprx");
    atlas_format::layout::write(
        &root.join("measured/ps4").join(tiny::TINY),
        &measured,
        atlas_format::layout::Family::Library,
        &|_| "0".repeat(64),
        None,
    )
    .unwrap();
    let mut inputs =
        atlas_app::launch::Inputs::new(&root, root.join("store"), Settings::located().unwrap());
    inputs.pinned_pages = false;
    let base_only = atlas_app::api::App::opened(inputs, None, None, "base list control").unwrap();
    let rows: Vec<_> = base_only
        .function_list(base_only.revision(), &atlas_api::ListQuery::of(tiny::TINY))
        .unwrap()
        .groups
        .into_iter()
        .flat_map(|g| g.rows)
        .collect();
    assert_eq!(rows, base_rows);
}

#[test]
fn unavailable_imports_keep_identity_and_reason_with_present_binary_and_dropped_image_controls() {
    use atlas_api::{CallAt, Followed, View};
    let root = atlas_testkit::temp::TempDir::new().unwrap();
    let available = import_navigation(&root);
    let caller = FunctionId::base(tiny::TINY_CALLER, atlas_shared::nid("sceTinyCallerTwo"));
    let at = available.revision();
    let c = available.function_c(at, &caller).unwrap();
    let listing = available.listing(at, &caller).unwrap();
    for target in [
        FunctionId::in_image(
            tiny::TINY,
            atlas_shared::nid("sceTinyTakesPath"),
            "libSceTiny_sys.sprx",
        ),
        FunctionId::base(tiny::TINY, atlas_shared::nid("sceTinyPassesSecond")),
    ] {
        assert!(
            available.function_c(at, &target).is_ok(),
            "present binary answers normally"
        );
    }
    let modules = root.join("store/ps4/firmware/11.00/system/common/lib");
    for name in ["libSceTiny_sys.sprx", "libSceTiny.sprx"] {
        std::fs::remove_file(modules.join(name)).unwrap();
    }
    let mut inputs =
        atlas_app::launch::Inputs::new(&root, root.join("store"), Settings::located().unwrap());
    inputs.pinned_pages = false;
    let app = atlas_app::api::App::opened(inputs, None, None, "missing import binaries").unwrap();
    let missing_c = app.function_c(at, &caller).unwrap();
    let missing_listing = app.listing(at, &caller).unwrap();
    for (name, image) in [
        ("sceTinyTakesPath", Some("libSceTiny_sys.sprx")),
        ("sceTinyPassesSecond", None),
    ] {
        let target = FunctionId {
            library: tiny::TINY.into(),
            function: atlas_shared::nid(name),
            image: image.map(str::to_string),
        };
        let binary = image.unwrap_or("libSceTiny.sprx");
        for (view, before, after) in [
            (View::C, c.lines.clone(), missing_c.lines.clone()),
            (
                View::Listing,
                listing.lines.iter().map(|l| l.line.clone()).collect(),
                missing_listing
                    .lines
                    .iter()
                    .map(|l| l.line.clone())
                    .collect(),
            ),
        ] {
            let (line, call) = before
                .iter()
                .enumerate()
                .find_map(|(line, l)| {
                    l.calls
                        .iter()
                        .enumerate()
                        .find(|(_, c)| c.target.as_ref() == Some(&target))
                        .map(|(call, _)| (line, call))
                })
                .unwrap();
            let observed = &after[line].calls[call];
            assert_eq!(observed.target.as_ref(), Some(&target));
            if view == View::C {
                assert!(observed.said.as_ref().unwrap().words.contains(binary));
                assert!(!before[line].calls[call]
                    .said
                    .as_ref()
                    .unwrap()
                    .words
                    .contains("code unavailable:"));
            } else {
                assert!(missing_listing.lines[line]
                    .notes
                    .iter()
                    .any(|n| n.contains("code unavailable:") && n.contains(binary)));
                assert!(!listing.lines[line]
                    .notes
                    .iter()
                    .any(|n| n.contains("code unavailable:")));
            }
            let call = CallAt {
                function: caller.clone(),
                line,
                call,
            };
            let Followed::Place { function, message } = app.follow(at, view, &call).unwrap() else {
                panic!("function destination")
            };
            assert_eq!(function, target);
            assert!(
                message.contains("code unavailable:") && message.contains(binary),
                "{message}"
            );
            let card = if view == View::C {
                app.call_card(at, &call)
            } else {
                app.listing_card(at, &call)
            }
            .unwrap();
            assert_eq!(card.callee, Some(target.clone()));
            assert!(
                card.follow.contains("code unavailable:") && card.follow.contains(binary),
                "{}",
                card.follow
            );
            assert!(card.followable);
            assert!(app.function_c(at, &target).is_err());
            assert!(
                available.function_c(at, &target).is_ok(),
                "present binary control"
            );
            if image.is_some() {
                let mut dropped = observed.clone();
                dropped.target.as_mut().unwrap().image = None;
                assert_ne!(
                    dropped.target,
                    Some(target.clone()),
                    "dropped-image control"
                );
            }
        }
    }
}

#[test]
fn caller_evidence_does_not_own_images_with_other_images_control() {
    use atlas_api::{ListQuery, ListView};
    let root = atlas_testkit::temp::TempDir::new().unwrap();
    let available = import_navigation(&root);
    let query = ListQuery {
        view: ListView::Internal,
        ..ListQuery::of(tiny::TINY)
    };
    let baseline = available
        .function_list(available.revision(), &query)
        .unwrap();
    assert!(baseline.groups.iter().any(|g| !g.rows.is_empty()));
    let mut measured = atlas_format::layout::read(&root.join("measured/ps4"), tiny::TINY).unwrap();
    // This image belongs to a caller, never to the library being listed.
    let foreign = "libSyntheticForeign.sprx";
    measured["caller_relocations"] = serde_json::json!({"images": [{"image": foreign}]});
    for record in measured["functions"].as_object_mut().unwrap().values_mut() {
        record["callers"] = serde_json::json!([{"image": foreign}]);
    }
    let open = |doc: &serde_json::Value| {
        atlas_format::layout::write(
            &root.join("measured/ps4").join(tiny::TINY),
            doc,
            atlas_format::layout::Family::Library,
            &|_| "0".repeat(64),
            None,
        )
        .unwrap();
        let mut inputs =
            atlas_app::launch::Inputs::new(&root, root.join("store"), Settings::located().unwrap());
        inputs.pinned_pages = false;
        atlas_app::api::App::opened(inputs, None, None, "caller evidence image ownership").unwrap()
    };
    let app = open(&measured);
    assert_eq!(
        app.function_list(app.revision(), &query).unwrap().groups,
        baseline.groups
    );
    // The identical name explicitly recorded as this library's image must be scanned.
    measured["other_images"][foreign] = serde_json::json!({"sha256": "0".repeat(64), "source_path": format!("system/common/lib/{foreign}")});
    let control = open(&measured);
    let listed = control.function_list(control.revision(), &query).unwrap();
    assert_eq!(listed.groups, baseline.groups);
    assert_eq!(listed.unavailable_images.len(), 1);
    assert_eq!(listed.unavailable_images[0].image, foreign);
    assert!(listed.unavailable_images[0].reason.contains(foreign));
}

/// atl-107.61: the queue says what is left of a function only a system image exports as its steps
/// do. libc declares one of them, by a page written here: one step in both, and no name to give.
/// The controls: with no list naming it, the same export is a function to name in both; and an
/// export no page declares has steps left either way.
#[test]
fn a_system_images_rows_say_what_their_steps_leave_libcs_own_included() {
    const LIBCS: &str = "getpid";
    const OURS: &str = "fnBumps";
    let root = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let flags = [
        "-DTINY_LIBC",
        "-fasynchronous-unwind-tables",
        "-Wl,--eh-frame-hdr",
    ];
    let mut base_flags = flags.to_vec();
    base_flags.extend(["-DTINY_VERSIONS", "-DTINY_VERSIONS_NEWER"]);
    let base = atlas_testkit::sce::build_copy_as(
        &root.join("base"),
        &base_flags,
        &["fnNoArgs"],
        tiny::TINY,
    )
    .unwrap();
    let alternate = atlas_testkit::sce::build_copy_as(
        &root.join("alternate"),
        &flags,
        &["fnNoArgs", OURS, LIBCS],
        tiny::TINY,
    )
    .unwrap();
    tiny::image_reads(&root, &base, &alternate, &Settings::located().unwrap()).unwrap();
    let pages = root.join("pages");
    std::fs::create_dir_all(pages.join("lib/libc/sys")).unwrap();
    std::fs::write(
        pages.join("lib/libc/sys/getpid.2"),
        ".Dd January 1, 2026\n.Dt GETPID 2\n.Os\n.Sh NAME\n.Nm getpid\n.Nd synthetic\n\
         .Sh SYNOPSIS\n.Ft int\n.Fn getpid void\n",
    )
    .unwrap();
    let external = root.join("external/ps4libdoc");
    std::fs::create_dir_all(&external).unwrap();
    let left = |known: &[&str]| {
        let names: serde_json::Map<_, _> = known
            .iter()
            .map(|n| (atlas_shared::nid(n), serde_json::json!(n)))
            .collect();
        std::fs::write(
            external.join("known-names.json"),
            serde_json::json!({"schema": "ps4-abi-external/1", "source": "written for the test",
                "path": "none", "names": names})
            .to_string(),
        )
        .unwrap();
        let mut inputs =
            atlas_app::launch::Inputs::new(&root, root.join("store"), Settings::located().unwrap());
        inputs.pinned_pages = false;
        inputs.freebsd_pages = vec![(pages.to_path_buf(), "synthetic pages".into())];
        let app = atlas_app::api::App::opened(inputs, None, None, "a system image's rows").unwrap();
        let at = app.revision();
        let list = app
            .function_list(at, &atlas_api::ListQuery::of(tiny::TINY))
            .unwrap();
        let mut said = std::collections::BTreeMap::new();
        for row in list.groups.iter().flat_map(|g| &g.rows) {
            let steps = app.steps(at, &row.function).unwrap().steps;
            let open: Vec<_> = steps
                .iter()
                .filter(|s| s.state != atlas_api::StepState::Done)
                .map(|s| (s.kind.clone(), s.position, s.state))
                .collect();
            let queue: Vec<_> = row
                .left
                .iter()
                .map(|l| (l.kind.clone(), l.position, l.state))
                .collect();
            assert_eq!(queue, open, "{}", row.name);
            let kinds: Vec<String> = steps.into_iter().map(|s| s.kind).collect();
            said.insert(row.function.function.clone(), (kinds, queue.len()));
        }
        assert_eq!(said.len(), 3);
        said
    };
    let (libcs, ours) = (atlas_shared::nid(LIBCS), atlas_shared::nid(OURS));
    let named = left(&[LIBCS]);
    assert_eq!(named[&libcs].0, ["libc"]);
    assert!(named[&ours].1 > 1, "{:?}", named[&ours]);
    let unnamed = left(&[]);
    assert!(unnamed[&libcs].0.contains(&"name".to_string()));
    assert!(unnamed[&libcs].1 > 1, "{:?}", unnamed[&libcs]);
}
