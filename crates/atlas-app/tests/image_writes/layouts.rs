//! Public layout keys have no image; submission must carry it beside them.
use super::*;

#[test]
fn persisted_layout_sources_use_entry_owners_in_save_check_and_review_with_foreign_image_controls()
{
    let (root, mut fixture) = fixture_with_layouts(true);
    let function = FunctionId::in_image(
        tiny::TINY,
        atlas_shared::nid("sceTinyPassesField"),
        "libSceTiny_sys.sprx",
    );
    let key = format!("{}:{}:arg0", function.library, function.function);
    let own = source(&fixture.app, &function);
    let foreign = source(&fixture.app, &fixture.base);
    let measured = atlas_format::layout::read(&root.join("measured/ps4"), tiny::TINY).unwrap();
    assert_eq!(
        measured["structures"][&key]["only_in"],
        "libSceTiny_sys.sprx"
    );
    let manuals = root.join(atlas_external::freebsd_doc::DIR);
    std::fs::create_dir_all(&manuals).unwrap();
    std::fs::copy(
        support::freebsd_man().join(atlas_external::freebsd_doc::FILE),
        manuals.join(atlas_external::freebsd_doc::FILE),
    )
    .unwrap();
    initialize_image_repository(&root);
    git(&root, &["add", "external"]);
    git(
        &root,
        &["commit", "--quiet", "-m", "Synthetic manual inputs"],
    );
    for (part, field) in [("structure", false), ("field", true)] {
        for valid in [true, false] {
            let branch = format!("synthetic-{part}-{valid}");
            git(
                &root,
                &["switch", "--quiet", "-c", &branch, "synthetic-base"],
            );
            let mut cited = json!(if valid { &own } else { &foreign });
            cited["for"] = json!(if field {
                vec!["name", "type"]
            } else {
                vec!["structure"]
            });
            let mut entry = json!({"id":"str_be4232e724ac540f193e3076d4a0ecb7846c08912ac13e50470022ec3ec926c2", "structure":"SyntheticOwnedLayout", "measured": key});
            if field {
                entry["fields"] = atlas_choices::names::read(&tiny::tiny_names()).unwrap()
                    ["structures"][0]["fields"]
                    .clone();
                entry["fields"][1]["sources"] = json!([cited]);
                let mut structure_source = json!(own);
                structure_source["for"] = json!(["structure"]);
                entry["sources"] = json!([structure_source]);
            } else {
                entry["opaque"] = json!(true);
                entry["sources"] = json!([cited]);
            }
            let doc = json!({"schema":atlas_choices::names::SCHEMA, "library":tiny::TINY, "structures":[entry]});
            // Binding a list of measured keys obeys the same ownership rule as a single key.
            for keys in [json!(key), json!([key])] {
                let mut doc = doc.clone();
                doc["structures"][0]["measured"] = keys;
                let (faults, _) =
                    atlas_app::reading::faults(doc.as_object().unwrap(), &[&measured], None);
                assert_eq!(
                    faults.iter().any(|f| f.code == "reading-image-mismatch"),
                    !valid,
                    "{faults:?}"
                );
                // A constant binding to a field inherits the layout's owner too.
                let mut binding_source = json!(if valid { &own } else { &foreign });
                binding_source["for"] = json!(["binding"]);
                doc["structures"][0]
                    .as_object_mut()
                    .unwrap()
                    .remove("sources");
                doc["structures"][0]
                    .as_object_mut()
                    .unwrap()
                    .remove("fields");
                doc["bindings"] = json!([{"set":"SyntheticValues", "structure":"SyntheticOwnedLayout", "field":0, "sources":[binding_source]}]);
                let (faults, _) =
                    atlas_app::reading::faults(doc.as_object().unwrap(), &[&measured], None);
                assert_eq!(
                    faults.iter().any(|f| f.code == "reading-image-mismatch"),
                    !valid,
                    "{faults:?}"
                );
            }
            let path = root.join("names/libSceTiny.yaml");
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let original = atlas_choices::names::write(doc.as_object().unwrap(), "");
            std::fs::write(&path, &original).unwrap();
            let mut session = atlas_app::Session::open(
                atlas_app::NamesPath::new(path.clone()).unwrap(),
                &root.join("measured/ps4/libSceTiny"),
            )
            .unwrap()
            .with_images(root.join("store"), None);
            let saved = session.resave();
            assert_eq!(
                saved.iter().all(|(_, result)| result.is_ok()),
                valid,
                "{saved:?}"
            );
            if !valid {
                assert!(
                    format!("{saved:?}").contains("reading-image-mismatch"),
                    "{saved:?}"
                );
            }
            let (mut out, mut err) = (Vec::new(), Vec::new());
            let exit = atlas_app::commands::check::check(
                &atlas_app::commands::check::Check {
                    positional: vec![
                        path.display().to_string(),
                        root.join("measured/ps4/libSceTiny").display().to_string(),
                    ],
                    store: Some(root.join("store")),
                    no_corpora: true,
                    no_hardware: true,
                    ..Default::default()
                },
                &support::settings(),
                &mut atlas_app::commands::Io {
                    out: &mut out,
                    err: &mut err,
                },
            );
            let text = format!(
                "{}\n{}",
                String::from_utf8_lossy(&out),
                String::from_utf8_lossy(&err)
            );
            assert_eq!(exit, if valid { 0 } else { 1 }, "{text}");
            assert!(!text.contains("reading-not-verified"), "{text}");
            if !valid {
                assert!(text.contains("reading-image-mismatch"), "{text}");
            }
            git(&root, &["add", "names"]);
            git(
                &root,
                &["commit", "--quiet", "-m", "Synthetic layout evidence"],
            );
            git(&root, &["switch", "--quiet", "synthetic-base"]);
            let review = open_review(&mut fixture.app, &branch);
            let checked = review.checks.iter().find(|c| c.check == "check").unwrap();
            assert_eq!(
                checked.outcome,
                if valid { Outcome::Pass } else { Outcome::Fail },
                "{checked:?}"
            );
            if !valid {
                assert!(
                    checked
                        .lines
                        .iter()
                        .any(|l| l.contains("reading-image-mismatch")),
                    "{checked:?}"
                );
            }
        }
    }
}

#[test]
fn alternate_public_layout_edits_submit_through_api_and_mcp_with_dropped_image_controls() {
    for wire in [false, true] {
        let (_root, mut fixture) = fixture_with_layouts(true);
        let function = FunctionId::in_image(
            tiny::TINY,
            atlas_shared::nid("sceTinyPassesField"),
            "libSceTiny_sys.sprx",
        );
        let key = format!("{}:{}:arg0", function.library, function.function);
        let source = source(&fixture.app, &function);
        let mut edits = open_choices(&fixture.app, &function);
        edits.extend([
            Edit::FunctionName {
                function: function.clone(),
                name: "sceTinyPassesField".into(),
            },
            Edit::Returns {
                function: function.clone(),
                ty: "int32_t".into(),
                source: source.clone(),
                also: vec![],
            },
            Edit::Structure {
                layout: key.clone(),
                name: "SceSyntheticAlternateObject".into(),
                source: source.clone(),
            },
            Edit::Field {
                layout: key,
                index: 0,
                part: Part::Name,
                text: "synthetic_field".into(),
                source,
            },
        ]);
        let submission = SubmitFunction {
            against: fixture.app.revision(),
            function,
            model: MODEL.into(),
            batch: Edit::Batch { edits },
        };
        if wire {
            let refused = mcp::submit_tests::submitted(&mut fixture.app, &drop_images(&submission));
            assert_eq!(refused["isError"], true, "{refused}");
            let accepted = mcp::submit_tests::submitted(&mut fixture.app, &submission);
            assert_eq!(accepted["isError"], false, "{accepted}");
        } else {
            assert!(fixture
                .app
                .submit_function(drop_images(&submission))
                .is_err());
            fixture.app.submit_function(submission).unwrap();
        }
    }
}

fn open_choices(app: &App, function: &FunctionId) -> Vec<Edit> {
    let source = source(app, function);
    let mut edits = reading_reasons(app, function);
    edits.extend(
        app.steps(app.revision(), function)
            .unwrap()
            .steps
            .into_iter()
            .filter(|s| s.form && s.state != StepState::Done && s.kind != "ready")
            .map(|s| Edit::ReadingOpen {
                function: function.clone(),
                item: words::step_key(&s),
                reason: Some("synthetic pending choice".into()),
                source: source.clone(),
            }),
    );
    edits
}

#[test]
fn alternate_bind_structure_submits_through_api_and_mcp_with_dropped_image_controls() {
    for wire in [false, true] {
        let (root, fixture) = fixture_with_layouts(true);
        let function = FunctionId::in_image(
            tiny::TINY,
            atlas_shared::nid("sceTinyPassesField"),
            "libSceTiny_sys.sprx",
        );
        let key = format!("{}:{}:arg0", function.library, function.function);
        let other_key = format!(
            "{}:{}:arg0",
            function.library,
            atlas_shared::nid("sceTinyPassesFieldComputed")
        );
        let source = source(&fixture.app, &function);
        let at = match &source {
            Source::ModelReading { at, .. } => at.clone(),
            _ => unreachable!(),
        };
        let measured_root = root.join("measured/ps4");
        let mut measured = atlas_format::layout::read(&measured_root, tiny::TINY).unwrap();
        assert!(measured["structures"][&key].is_object());
        assert!(measured["structures"][&other_key].is_object());
        measured["structures"][&key]["shared_objects"] = json!({"with":[{
            "key":other_key, "sites":1, "call_sites":[{
                "caller": format!("libSceTiny_sys.sprx:fn_100:{at}"),
                "other": format!("libSceTiny_sys.sprx:fn_100:{at}"), "region":"stack"
            }]
        }], "method":"synthetic shared-object measurement", "task":"ABI-48"});
        atlas_format::layout::write(
            &measured_root.join(tiny::TINY),
            &measured,
            atlas_format::layout::Family::Library,
            &atlas_format::layout::unmeasured,
            None,
        )
        .unwrap();
        let mut candidate_source = json!(source);
        candidate_source["for"] = json!(["structure"]);
        let names = json!({"schema":atlas_choices::names::SCHEMA, "library":tiny::TINY,
            "structures":[{"id":"str_2f23fd349ef09915592312983cdcbf6ec65afab9feb93012c4ca9d5c88a87d02", "structure":"SceSyntheticCandidate", "measured":other_key, "opaque":true,
                "sources":[candidate_source]}]});
        std::fs::create_dir_all(root.join("names")).unwrap();
        std::fs::write(
            root.join("names/libSceTiny.yaml"),
            atlas_choices::names::write(names.as_object().unwrap(), ""),
        )
        .unwrap();
        let mut inputs =
            atlas_app::launch::Inputs::new(&root, root.join("store"), support::settings());
        inputs.pinned_pages = false;
        let mut app = App::opened(inputs, None, None, "synthetic alternate binding").unwrap();
        let mut edits = open_choices(&app, &function);
        edits.extend([
            Edit::FunctionName {
                function: function.clone(),
                name: "sceTinyPassesField".into(),
            },
            Edit::Returns {
                function: function.clone(),
                ty: "int32_t".into(),
                source,
                also: vec![],
            },
            Edit::BindStructure {
                layout: key.clone(),
                rank: 1,
            },
        ]);
        let submission = SubmitFunction {
            against: app.revision(),
            function: function.clone(),
            model: MODEL.into(),
            batch: Edit::Batch { edits },
        };
        if wire {
            let refused = mcp::submit_tests::submitted(&mut app, &drop_images(&submission));
            assert_eq!(refused["isError"], true, "{refused}");
            let accepted = mcp::submit_tests::submitted(&mut app, &submission);
            assert_eq!(
                accepted["isError"], false,
                "{}",
                accepted["structuredContent"]
            );
        } else {
            assert!(app.submit_function(drop_images(&submission)).is_err());
            app.submit_function(submission).unwrap();
        }
        // Bound in names/, not an annotation-only acceptance or a no-op.
        if !wire {
            app.command(Command {
                against: app.revision(),
                edit: Edit::Save { confirmed: vec![] },
            })
            .unwrap();
        }
        let report = app
            .history(app.revision())
            .unwrap()
            .last_save
            .unwrap_or_default();
        assert!(report.refused.is_empty(), "{report:?}");
        let saved = std::fs::read_to_string(root.join("names/libSceTiny.yaml")).unwrap();
        let saved = atlas_choices::names::read(&saved).unwrap();
        assert!(
            atlas_choices::names::bound_keys(&saved["structures"][0]).contains(&key.as_str()),
            "{saved:?}"
        );
    }
}

/// atl-107.93: the number of a value is read in the image that its source names, by the submission
/// and by check. The base has other code at the address. The control cites an instruction of the
/// same function that names no number.
#[test]
fn a_number_is_read_in_the_alternate_image_with_base_code_controls() {
    let (root, mut fixture) = fixture_with_layouts(true);
    let app = &mut fixture.app;
    let function = FunctionId::in_image(
        tiny::TINY,
        atlas_shared::nid("sceTinyPassesField"),
        "libSceTiny_sys.sprx",
    );
    let (first, one) = (source(app, &function), source_of_one(app, &function));
    let Source::ModelReading { image, at, .. } = &one else {
        panic!("{one:?}");
    };
    assert_eq!(image, "libSceTiny_sys.sprx");
    let at = u64::from_str_radix(at.trim_start_matches("0x"), 16).unwrap();
    let code = |file: &str| {
        let modules = root.join("store/ps4/firmware/11.00/system/common/lib");
        let raw = std::fs::read(modules.join(file)).unwrap();
        let image = atlas_image::image::Image::read(raw).unwrap();
        image.bytes_from(at).unwrap()[..5].to_vec()
    };
    let makes_one = [0xb8, 1, 0, 0, 0]; // mov eax, 1
    assert_eq!(code(image), makes_one);
    assert_ne!(code("libSceTiny.sprx"), makes_one);

    let mut whole = open_choices(app, &function);
    whole.retain(|e| !matches!(e, Edit::ReadingOpen { item, .. } if !item.starts_with("step:")));
    whole.push(Edit::FunctionName {
        function: function.clone(),
        name: "sceTinyPassesField".into(),
    });
    whole.push(Edit::Arity {
        function: function.clone(),
        arity: 1,
        source: first.clone(),
        also: vec![],
    });
    for (part, text) in [(Part::Name, "object"), (Part::Type, "void *")] {
        whole.push(Edit::Param {
            function: function.clone(),
            index: 0,
            part,
            text: text.into(),
            source: first.clone(),
            also: vec![],
        });
    }
    let mut submit = |cited: &Source| {
        let mut edits = whole.clone();
        edits.push(Edit::ConstantOwn {
            library: tiny::TINY.into(),
            set: "SceTinyMode".into(),
            kind: SetKind::Enum,
            base: "int32_t".into(),
            note: None,
            rows: vec![ValueRow {
                value: "1".into(),
                name: "SCE_TINY_MODE_ONE".into(),
                source: Some(cited.clone()),
                name_source: None,
                note: None,
            }],
            of: Some(OwnFor::Returns {
                function: function.clone(),
            }),
            bind: None,
            source: Some(one.clone()),
        });
        let asked = |edits: Vec<Edit>, app: &App| SubmitFunction {
            against: app.revision(),
            function: function.clone(),
            model: MODEL.into(),
            batch: Edit::Batch { edits },
        };
        let preview = app.preview_submit_function(asked(edits.clone(), app));
        let left = preview.unwrap().reading.items.into_iter();
        edits.extend(left.filter(|i| !i.settled()).map(|i| Edit::ReadingOpen {
            function: function.clone(),
            item: i.key,
            reason: Some("synthetic pending choice".into()),
            source: first.clone(),
        }));
        app.submit_function(asked(edits, app))
    };
    let Err(SubmitRefusal::Items { items }) = submit(&first) else {
        panic!("the first instruction names no number");
    };
    assert!(
        items
            .iter()
            .any(|i| i.why.contains("does not show this number")),
        "{items:#?}"
    );
    submit(&one).unwrap();
    app.command(Command {
        against: app.revision(),
        edit: Edit::Save { confirmed: vec![] },
    })
    .unwrap();
    let path = root.join("names/libSceTiny.yaml");
    let pending = || {
        let text = std::fs::read_to_string(&path).unwrap();
        let doc = atlas_choices::names::read(&text).unwrap();
        let measured = atlas_format::layout::read(&root.join("measured/ps4"), tiny::TINY).unwrap();
        let store = root.join("store");
        let (faults, pending) = atlas_app::reading::faults(&doc, &[&measured], Some(&store));
        assert!(faults.is_empty(), "{faults:?}");
        pending.iter().any(|f| f.code == "number-not-shown")
    };
    assert!(!pending());
    let mut doc = atlas_choices::names::read(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let Source::ModelReading { at, insn, .. } = &first else {
        panic!("{first:?}");
    };
    let cited = &mut doc["constants"][0]["values"][0]["sources"][0];
    cited["at"] = json!(at);
    cited["insn"] = json!(insn);
    std::fs::write(&path, atlas_choices::names::write(&doc, "")).unwrap();
    assert!(pending());
}

/// Exercise every wire variant through the gate, including policy refusals. The explicit
/// catalog is compared with Edit::FAMILIES, so adding a variant requires extending this test.
#[test]
fn every_edit_variant_keeps_the_alternate_submission_context_with_dropped_image_controls() {
    let (_root, mut fixture) = fixture_with_layouts(true);
    let app = &mut fixture.app;
    let function = FunctionId::in_image(
        tiny::TINY,
        atlas_shared::nid("sceTinyPassesField"),
        "libSceTiny_sys.sprx",
    );
    let layout = format!("{}:{}:arg0", function.library, function.function);
    let source = source(app, &function);
    let one = source_of_one(app, &function);
    let local = local_id(app, &function);
    let address = app.function_c(app.revision(), &function).unwrap().address;
    let mut baseline = open_choices(app, &function);
    baseline.extend([
        Edit::FunctionName {
            function: function.clone(),
            name: "sceTinyPassesField".into(),
        },
        Edit::Returns {
            function: function.clone(),
            ty: "int32_t".into(),
            source: source.clone(),
            also: vec![],
        },
        Edit::Structure {
            layout: layout.clone(),
            name: "SceSyntheticVariantObject".into(),
            source: source.clone(),
        },
    ]);
    // These are deliberate operation inputs, rather than a recording of the implementation.
    let cases = [
        (
            "batch",
            json!({"edits":[{"edit":"note", "function":function, "text":"variant note"}]}),
        ),
        (
            "reading_open",
            json!({"item":"step:doc", "reason":"variant reason"}),
        ),
        ("function_name", json!({"name":"sceTinyPassesField"})),
        (
            "param",
            json!({"index":0,"part":"name","text":"synthetic_object", "also":["0.type"]}),
        ),
        ("returns", json!({"ty":"int32_t"})),
        (
            "doc",
            json!({"param":null,"text":"Synthetic variant documentation."}),
        ),
        ("returns_doc", json!({"text":"Synthetic variant result."})),
        (
            "error",
            json!({"code":"0x80000001","text":"Synthetic variant error."}),
        ),
        (
            "error_name",
            json!({"code":"0x80000001","name":"SYNTHETIC_ERROR","returned":source}),
        ),
        (
            "freebsd_page",
            json!({"page":{"name":"stat","section":"2"}}),
        ),
        ("arity", json!({"arity":1})),
        ("variadic", json!({})),
        ("no_arguments", json!({})),
        ("carry", json!({"section":"description","carried":true})),
        (
            "paragraph",
            json!({"section":"description","paragraph":"synthetic-absent","ticked":true}),
        ),
        ("structure", json!({"name":"SceSyntheticVariantObject"})),
        (
            "field",
            json!({"index":0,"part":"name","text":"variant_field"}),
        ),
        ("split", json!({"at":1})),
        ("merge", json!({"index":0})),
        (
            "local",
            json!({"local":local,"name":"variant_local","ty":"int32_t"}),
        ),
        (
            "value",
            json!({"storage":local.storage,"name":"variant_value"}),
        ),
        ("split_local", json!({"parts":[]})),
        (
            "image_structure",
            json!({"id":"str_f1b0a0620d32e7a48160c6ebe2fd17f042311286db7ae021e3c8b6cc83915c11", "name":"SyntheticUnusedType","size":8}),
        ),
        (
            "label",
            json!({"address":address,"name":"synthetic_export_label"}),
        ),
        ("global", json!({"at":0,"size":8,"name":"SyntheticGlobal"})),
        (
            "global_scalar",
            json!({"at":0,"size":8,"part":"name","text":"variant_global"}),
        ),
        (
            "global_variable",
            json!({"at":0,"size":8,"name":"variant_global"}),
        ),
        (
            "global_instance",
            json!({"at":0,"structure":"SyntheticUnusedType","name":"variant_instance","count":1}),
        ),
        (
            "global_field",
            json!({"at":0,"offset":0,"size":4,"part":"name","text":"variant_field"}),
        ),
        (
            "restructure",
            json!({"structure":"SyntheticUnusedType","change":{"change":"kind","union":true}}),
        ),
        (
            "object",
            json!({"nid":"synthetic-absent","name":"variant_object"}),
        ),
        (
            "constant_value",
            json!({"set":"SyntheticSet","value":1,"name":"SYNTHETIC_VALUE"}),
        ),
        ("constant_new", json!({"set":"SyntheticSet","kind":"enum"})),
        ("constant_kind", json!({"set":"SyntheticSet","kind":"enum"})),
        (
            "constant_base",
            json!({"set":"SyntheticSet","base":"int32_t"}),
        ),
        ("constant_from", json!({"set":"SyntheticSet","from":null})),
        (
            "constant_remove_value",
            json!({"set":"SyntheticSet","value":1}),
        ),
        (
            "constant_bind",
            json!({"set":"SyntheticSet","target":{"target":"returns","function":function}}),
        ),
        (
            "constant_unbind",
            json!({"set":"SyntheticSet","target":{"target":"returns","function":function}}),
        ),
        ("constant_remove", json!({"set":"SyntheticSet"})),
        (
            "constant_rename",
            json!({"set":"SyntheticSet","to":"SyntheticRenamed"}),
        ),
        (
            "constant_make",
            json!({"set":"SceSyntheticMade","kind":"enum","base":"int32_t","from":null,
                "values":[{"value":1,"name":"SCE_SYNTHETIC_MADE"}], "source":one,
                "bind":{"target":"returns","function":function}}),
        ),
        (
            "constant_own",
            json!({"set":"SceSyntheticOwn","kind":"enum","base":"int32_t",
                "rows":[{"value":"1","name":"SCE_SYNTHETIC_OWN","source":one}],
                "of":{"of":"returns","function":function}}),
        ),
        (
            "see_also",
            json!({"page":"synthetic_absent(3)","listed":true}),
        ),
        ("ready", json!({"ready":true})),
        ("note", json!({"text":"variant note"})),
        ("take_suggestion", json!({"index":0,"rank":999})),
        ("accept_flow", json!({"index":0})),
        ("bind_structure", json!({"rank":999})),
        ("add_field", json!({})),
        ("opaque", json!({"opaque":true})),
        ("structure_size", json!({"size":16})),
        ("structure_ready", json!({"ready":true})),
        ("structure_unsure", json!({"unsure":true})),
        ("remove_field", json!({"index":0})),
        ("take_freebsd", json!({})),
        (
            "merge_ranges",
            json!({"start":0,"middle":8,"end":16,"name":"SyntheticRange"}),
        ),
        (
            "move_to_structures",
            json!({"layout":format!("{}:{}:ret",function.library,function.function)}),
        ),
        ("take", json!({"from":"ps5"})),
        ("take_there", json!({"to":"ps5"})),
        ("save", json!({"confirmed":[]})),
        ("undo", json!({})),
        ("redo", json!({})),
        ("discard", json!({})),
    ];
    let covered: std::collections::BTreeSet<_> = cases.iter().map(|(family, _)| *family).collect();
    assert_eq!(covered, Edit::FAMILIES.into_iter().collect());
    // Control: a missing variant cannot pass the coverage check.
    let mut incomplete = covered.clone();
    incomplete.remove("field");
    assert_ne!(incomplete, Edit::FAMILIES.into_iter().collect());
    for (family, fields) in cases {
        let mut value = json!({"edit":family,"function":function,"library":function.library,"layout":layout,"source":source});
        value
            .as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        let edit: Edit = serde_json::from_value(value).unwrap_or_else(|e| panic!("{family}: {e}"));
        assert_eq!(edit.family(), family);
        let mut edits = baseline.clone();
        let makes_set = matches!(family, "constant_make" | "constant_own");
        if makes_set {
            // The set reaches the C only through a whole declaration.
            edits.push(Edit::Arity {
                function: function.clone(),
                arity: 1,
                source: source.clone(),
                also: vec![],
            });
        }
        if family == "arity" || makes_set {
            // Arity declares the written list. Keep this identity test's input savable,
            // rather than relying on an open reason to excuse a missing parameter.
            for (part, text) in [
                (Part::Name, "synthetic_object"),
                (Part::Type, "struct SceSyntheticVariantObject *"),
            ] {
                edits.push(Edit::Param {
                    function: function.clone(),
                    index: 0,
                    part,
                    text: text.into(),
                    source: source.clone(),
                    also: vec![],
                });
            }
        }
        edits.push(edit);
        if family == "remove_field" {
            // Removing the final field must explicitly leave an opaque structure.
            edits.push(Edit::Opaque {
                layout: layout.clone(),
                opaque: true,
            });
        }
        if expected_refusal(family).is_none() {
            // Reasons belong to the resulting C, after the variant changes names or types.
            edits.retain(
                |e| !matches!(e, Edit::ReadingOpen { item, .. } if !item.starts_with("step:")),
            );
            let preview = app
                .preview_submit_function(SubmitFunction {
                    against: app.revision(),
                    function: function.clone(),
                    model: MODEL.into(),
                    batch: Edit::Batch {
                        edits: edits.clone(),
                    },
                })
                .unwrap();
            edits.extend(
                preview
                    .reading
                    .items
                    .into_iter()
                    .filter(|i| !i.settled())
                    .map(|i| Edit::ReadingOpen {
                        function: function.clone(),
                        item: i.key,
                        reason: Some("synthetic pending choice".into()),
                        source: source.clone(),
                    }),
            );
        }
        let submission = SubmitFunction {
            against: app.revision(),
            function: function.clone(),
            model: MODEL.into(),
            batch: Edit::Batch { edits },
        };
        let at = app.revision();
        let dropped = app.submit_function(drop_images(&submission));
        assert!(
            matches!(
                dropped,
                Err(SubmitRefusal::Request {
                    why: Refusal::NotFound { .. }
                })
            ),
            "{family}: {dropped:?}"
        );
        assert_eq!(app.revision(), at);
        let answer = app.submit_function(submission);
        match expected_refusal(family) {
            None => {
                answer.unwrap_or_else(|e| panic!("{family}: {e:?}"));
                if makes_set {
                    let c = app.function_c(app.revision(), &function).unwrap();
                    let tokens = c.lines.iter().flat_map(|l| &l.tokens);
                    let c: String = tokens.map(|t| t.text.as_str()).collect();
                    let set = match family {
                        "constant_make" => "SceSyntheticMade",
                        _ => "SceSyntheticOwn",
                    };
                    assert!(
                        c.contains(&format!("{set} sceTinyPassesField(")),
                        "{family}: {c}"
                    );
                }
                app.command(Command {
                    against: app.revision(),
                    edit: Edit::Undo,
                })
                .unwrap();
            }
            Some(why) => {
                let Err(SubmitRefusal::Items { items }) = answer else {
                    panic!("{family}: {answer:?}")
                };
                assert!(
                    items.iter().any(|i| i.why.contains(why)),
                    "{family}: {items:?}"
                );
                assert!(
                    !items
                        .iter()
                        .any(|i| i.why.contains("alternate image not yet supported")
                            || i.why.contains("measures no function")
                            || (i.why.contains("one submission changes only")
                                && why != "one submission changes only")),
                    "{family}: {items:?}"
                );
                assert_eq!(app.revision(), at);
            }
        }
    }
}

/// Valid function/layout operations must succeed. Invalid targets and inputs deliberately
/// reach the ordinary editor's semantic refusal; library/history/copy edits reach policy.
fn expected_refusal(family: &str) -> Option<&'static str> {
    Some(match family {
        "batch" | "reading_open" | "function_name" | "param" | "returns" | "doc"
        | "returns_doc" | "error" | "arity" | "structure" | "field" | "local" | "value"
        | "note" | "opaque" | "structure_unsure" | "remove_field" | "constant_make"
        | "constant_own" => return None,
        "error_name" => "say how you know the errors",
        "freebsd_page" | "paragraph" | "see_also" => "cannot be checked",
        "variadic" => "nothing measured says this function is variadic",
        "no_arguments" => "count of arguments is not settled at 0",
        "carry" => "carry-unmatched",
        "split" => "no split at",
        "merge" => "none after it",
        "split_local" => "a split of nothing",
        "image_structure" => "not referenced by function",
        "label" => "a label names an unexported function",
        "global" | "global_scalar" | "global_variable" => "no-access-in-range",
        "global_instance" => "unknown-structure",
        "global_field" => "no structure at",
        "restructure" => "no structure of this file",
        "object" => "bad-object",
        // Values reach the editor: the set they name is not there.
        "constant_value" | "constant_remove_value" => "no set SyntheticSet",
        "constant_new" | "constant_kind" | "constant_base" | "constant_from" | "constant_bind"
        | "constant_unbind" | "constant_remove" | "constant_rename" => {
            "Any other change of a set is the owner's"
        }
        "take" | "save" | "undo" | "redo" | "discard" => "one submission changes only",
        "ready" | "structure_ready" | "take_there" => "a model never sets ready",
        "take_suggestion" => "no suggestion 999",
        "accept_flow" => "no flow proposes a name",
        // The size reaches the rule of the cited length: no code was read of this layout.
        "structure_size" => "the size cites",
        "bind_structure" => "no named structure 999",
        "add_field" => "no source backs the type",
        "take_freebsd" => "no FreeBSD prototype",
        "merge_ranges" => "not two adjacent candidate ranges",
        "move_to_structures" => "has no layout",
        other => panic!("new edit family needs alternate-image expectations: {other}"),
    })
}

#[test]
fn standalone_layout_commands_and_source_forms_use_measured_image_with_base_source_controls() {
    let (_root, mut fixture) = fixture_with_layouts(true);
    let function = FunctionId::in_image(
        tiny::TINY,
        atlas_shared::nid("sceTinyPassesField"),
        "libSceTiny_sys.sprx",
    );
    let key = format!("{}:{}:arg0", function.library, function.function);
    let app = &mut fixture.app;
    let own = source(app, &function);
    let base = source(app, &fixture.base);
    assert_eq!(
        app.layout(app.revision(), &key)
            .unwrap()
            .of
            .unwrap()
            .function,
        function
    );
    for of in [
        FormFor::Structure {
            layout: key.clone(),
        },
        FormFor::Field {
            layout: key.clone(),
            index: 0,
            part: Part::Name,
        },
        FormFor::Field {
            layout: key.clone(),
            index: 0,
            part: Part::Type,
        },
    ] {
        app.source_form(app.revision(), &of).unwrap();
        let check = |source: &Source| {
            app.check_source(
                app.revision(),
                &CheckAsk {
                    of: of.clone(),
                    pick: source.pick(),
                    also: vec![],
                },
            )
            .unwrap()
        };
        assert!(check(&base).refused.is_some());
        assert!(check(&own).refused.is_none(), "{:?}", check(&own));
    }
    let command = |source| Command {
        against: app.revision(),
        edit: Edit::Structure {
            layout: key.clone(),
            name: "SyntheticStandalone".into(),
            source,
        },
    };
    let wrong = command(base);
    let correct = command(own);
    let at = app.revision();
    assert!(app.command(wrong).is_err());
    assert_eq!(app.revision(), at);
    app.command(correct).unwrap();
    assert_eq!(
        app.layout(app.revision(), &key).unwrap().name.as_deref(),
        Some("SyntheticStandalone")
    );
}

#[test]
fn save_faults_retain_the_entries_measured_image_with_base_and_dropped_image_controls() {
    let (_root, mut fixture) = fixture_with_layouts(true);
    let alternate = FunctionId::in_image(
        tiny::TINY,
        atlas_shared::nid("sceTinyPassesField"),
        "libSceTiny_sys.sprx",
    );
    let base = FunctionId::base(tiny::TINY, atlas_shared::nid("sceTinyAddedLater"));
    let app = &mut fixture.app;
    let mut dropped = alternate.clone();
    dropped.image = None;
    assert!(matches!(
        app.command(Command {
            against: app.revision(),
            edit: Edit::FunctionName {
                function: dropped,
                name: "sceTinyPassesField".into()
            }
        }),
        Err(Refusal::NotFound { .. })
    ));
    for (function, name) in [
        (&alternate, "sceTinyPassesField"),
        (&base, "sceTinyAddedLater"),
    ] {
        app.command(Command {
            against: app.revision(),
            edit: Edit::FunctionName {
                function: function.clone(),
                name: name.into(),
            },
        })
        .unwrap();
    }
    app.command(Command {
        against: app.revision(),
        edit: Edit::Save { confirmed: vec![] },
    })
    .unwrap();
    let report = app.history(app.revision()).unwrap().last_save.unwrap();
    let faults: Vec<_> = report
        .refused
        .iter()
        .flat_map(|f| &f.faults)
        .filter(|f| f.code == "missing-returns")
        .collect();
    for function in [&alternate, &base] {
        assert!(
            faults.iter().any(|f| f.function.as_ref() == Some(function)),
            "{report:?}"
        );
    }
    assert!(faults
        .iter()
        .filter_map(|f| f.function.as_ref())
        .any(|f| f.image.is_some()));
    assert!(faults
        .iter()
        .filter_map(|f| f.function.as_ref())
        .any(|f| f.image.is_none()));
}
