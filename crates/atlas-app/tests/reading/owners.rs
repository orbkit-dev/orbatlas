//! Every schema entry's persisted evidence, with the other image as its control.
use super::*;
use atlas_api::{Atlas, FunctionId};
use atlas_decomp::listing;
use serde_json::json;

fn settings() -> crate::settings::Settings {
    let mut settings = crate::settings::Settings::located().unwrap();
    let (dir, commit, files) = atlas_testkit::sce_symbols::synthetic();
    settings.sce_symbols = atlas_external::sce_symbols::At { dir, commit, files };
    settings
}

fn evidence(app: &crate::api::App, function: &FunctionId) -> Value {
    let listing = app.listing(app.revision(), function).unwrap();
    let line = listing
        .lines
        .iter()
        .find(|line| line.address.is_some())
        .unwrap();
    json!({"kind":"model-reading", "model":"synthetic/entry-reader", "image":listing.image,
        "at":format!("{:#x}", line.address.unwrap()), "insn":instruction_text(
            line.address, line.note_at, line.line.tokens.iter().map(|t| t.text.as_str()))})
}

fn sourced(mut source: Value, parts: &[&str]) -> Value {
    source["for"] = json!(parts);
    json!([source])
}

#[test]
fn cross_library_alternate_callee_quote_saves_and_checks_with_removed_label_control() {
    let root = atlas_testkit::temp::TempDir::new().unwrap();
    let flags = ["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"];
    let base = atlas_testkit::sce::build_copy_as(
        &root.join("base"),
        &flags,
        &["fnNoArgs"],
        crate::tiny::TINY,
    )
    .unwrap();
    let alternate = atlas_testkit::sce::build_copy_as(
        &root.join("alternate"),
        &flags,
        &["fnBumps", "sceTinyStoresPair"],
        crate::tiny::TINY,
    )
    .unwrap();
    let _fixture = crate::tiny::image_reads(&root, &base, &alternate, &settings()).unwrap();
    let measured_root = root.join("measured/ps4");
    let caller = atlas_format::layout::read(&measured_root, crate::tiny::TINY).unwrap();
    let image = Image::read(std::fs::read(&alternate).unwrap()).unwrap();
    let function = atlas_shared::nid("sceTinyStoresPair");
    let lines = listing::list_export(&image, &function, &Default::default()).unwrap();
    let (at, target) = lines
        .iter()
        .find_map(|line| match line.jump {
            Some(listing::Jump::Function { address, .. }) => Some((line.address.unwrap(), address)),
            _ => None,
        })
        .expect("the synthetic caller calls an internal function");
    let naming = Naming {
        image: atlas_image::image::Naming {
            labels: [(target, "alternate_worker".into())].into(),
            ..Default::default()
        },
        ..Default::default()
    };
    let lines = listing::list_export(&image, &function, &naming).unwrap();
    let quote = instruction(lines.iter().find(|line| line.address == Some(at)).unwrap());
    assert!(quote.contains("alternate_worker"), "{quote}");

    // The described API library has no alternate; the source must resolve the caller's
    // complete measurement, not reinterpret its projected alternate as a base image.
    const LIBRARY: &str = "libSyntheticConstants";
    let mut measured = crate::code::measured_image(&caller, "libSceTiny.sprx")
        .unwrap()
        .into_owned();
    measured.as_object_mut().unwrap().remove("other_images");
    measured["library"] = json!(LIBRARY);
    atlas_format::layout::write(
        &measured_root.join(LIBRARY),
        &measured,
        atlas_format::layout::Family::Library,
        &|_| "0".repeat(64),
        None,
    )
    .unwrap();
    let names = root.join("names/libSyntheticConstants.yaml");
    let doc = json!({"schema":atlas_choices::names::SCHEMA, "library":LIBRARY,
        "constants":[{"set":"SyntheticValues", "kind":"enum", "base":"int32_t",
        "values":[{"value":1, "name":"SYNTHETIC_ONE", "sources":sourced(
            json!({"kind":"model-reading", "model":"synthetic/entry-reader",
                "image":"libSceTiny_sys.sprx", "at":format!("{at:#x}"), "insn":quote}),
            &["value", "name"])}]}]});
    let annotations = root.join("annotations/ps4/11.00/libSceTiny_sys.sprx.yaml");
    std::fs::create_dir_all(names.parent().unwrap()).unwrap();
    std::fs::create_dir_all(annotations.parent().unwrap()).unwrap();
    for label_present in [true, false] {
        let mut annotation = json!({"schema":atlas_choices::annotations::SCHEMA,
            "image":{"path":caller["other_images"]["libSceTiny_sys.sprx"]["source_path"],
                "sha256":caller["other_images"]["libSceTiny_sys.sprx"]["sha256"]}});
        if label_present {
            annotation["functions"] = json!([{"address":format!("{target:#x}"),
                "name":"alternate_worker", "sources":[{"for":["name"], "kind":"reading",
                    "image":"libSceTiny_sys.sprx", "at":format!("{target:#x}")}]}]);
        }
        std::fs::write(
            &annotations,
            atlas_choices::annotations::write(annotation.as_object().unwrap(), ""),
        )
        .unwrap();
        std::fs::write(
            &names,
            atlas_choices::names::write(doc.as_object().unwrap(), ""),
        )
        .unwrap();
        let mut session = crate::Session::open(
            crate::NamesPath::new(&names).unwrap(),
            &measured_root.join(LIBRARY),
        )
        .unwrap()
        .with_images(root.join("store"), None)
        .with_annotations(&root.join("annotations"))
        .unwrap();
        let saved = session.resave();
        let result = &saved.iter().find(|(path, _)| path == &names).unwrap().1;
        assert_eq!(result.is_ok(), label_present, "{saved:?}");
        if !label_present {
            assert!(
                result
                    .as_ref()
                    .unwrap_err()
                    .to_string()
                    .contains("reading-instruction-mismatch"),
                "{saved:?}"
            );
        }
        // Check uses the project's working directory for its cross-library symbol context.
        let previous = std::env::current_dir().unwrap();
        std::env::set_current_dir(&root).unwrap();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let exit = crate::commands::check::check(
            &crate::commands::check::Check {
                positional: vec![
                    names.display().to_string(),
                    measured_root.join(LIBRARY).display().to_string(),
                ],
                store: Some(root.join("store")),
                no_corpora: true,
                no_hardware: true,
                ..Default::default()
            },
            &settings(),
            &mut crate::commands::Io {
                out: &mut out,
                err: &mut err,
            },
        );
        std::env::set_current_dir(previous).unwrap();
        let text = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out),
            String::from_utf8_lossy(&err)
        );
        assert_eq!(exit == 0, label_present, "{text}");
        if !label_present {
            assert!(text.contains("reading-instruction-mismatch"), "{text}");
        }
    }
}

#[test]
fn every_entry_kind_saves_and_checks_in_its_owner_with_foreign_image_controls() {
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
        &["fnNoArgs"],
        crate::tiny::TINY,
    )
    .unwrap();
    let alternate = atlas_testkit::sce::build_copy_as(
        &root.join("alternate"),
        &flags,
        &["fnBumps", "fnNoArgs", "sceTinyPassesField", "gTinyCounter"],
        crate::tiny::TINY,
    )
    .unwrap();
    let fixture = crate::tiny::image_reads(&root, &base, &alternate, &settings()).unwrap();
    let function = FunctionId::in_image(
        crate::tiny::TINY,
        atlas_shared::nid("sceTinyPassesField"),
        "libSceTiny_sys.sprx",
    );
    let key = format!("{}:{}:arg0", function.library, function.function);
    let own = evidence(&fixture.app, &function);
    let internal = evidence(&fixture.app, &fixture.internal);
    let foreign = evidence(&fixture.app, &fixture.base);
    let address = fixture
        .app
        .function_c(fixture.app.revision(), &fixture.internal)
        .unwrap()
        .address;
    let measured_root = root.join("measured/ps4");
    let mut measured = atlas_format::layout::read(&measured_root, crate::tiny::TINY).unwrap();
    // The global case needs an actual alternate access scan, rather than borrowing the base's.
    let alternate_measured = atlas_measure::ingest::ingest(
        &root.join("store/ps4/firmware/11.00/system/common/lib/libSceTiny_sys.sprx"),
        &atlas_measure::ingest::Options {
            library: crate::tiny::TINY.into(),
            ..Default::default()
        },
    )
    .unwrap();
    measured["globals"] = alternate_measured["globals"].clone();
    measured["globals"]["only_in"] = json!("libSceTiny_sys.sprx");
    atlas_format::layout::write(
        &measured_root.join(crate::tiny::TINY),
        &measured,
        atlas_format::layout::Family::Library,
        &|_| "0".repeat(64),
        None,
    )
    .unwrap();
    let global_address =
        &alternate_measured["objects"][atlas_shared::nid("gTinyCounter")]["address"];
    assert!(global_address.is_string());
    let alt_image = &measured["other_images"]["libSceTiny_sys.sprx"];
    let names_path = root.join("names/libSceTiny.yaml");
    let ann_path = root.join("annotations/ps4/11.00/libSceTiny_sys.sprx.yaml");
    std::fs::create_dir_all(names_path.parent().unwrap()).unwrap();
    std::fs::create_dir_all(ann_path.parent().unwrap()).unwrap();
    let names = || json!({"schema":atlas_choices::names::SCHEMA, "library":crate::tiny::TINY});
    let annotation = || {
        json!({"schema":atlas_choices::annotations::SCHEMA,
        "image":{"path":alt_image["source_path"], "sha256":alt_image["sha256"]}})
    };
    let structure = || {
        let mut entry = json!({"id":"str_d48ab350c28e2eeb2fe4c403668c5c162be402dbff6e418052cf0d60270e8c31", "structure":"SyntheticLayout", "measured":key,
            "fields":atlas_choices::names::read(&crate::tiny::tiny_names()).unwrap()["structures"][0]["fields"],
            "sources":sourced(own.clone(), &["structure"])});
        entry["fields"][1]["sources"] = sourced(own.clone(), &["name", "type"]);
        entry
    };
    let constants = || {
        json!([{"set":"SyntheticValues", "kind":"enum", "base":"int32_t",
        "values":[{"value":1, "name":"SYNTHETIC_ONE", "sources":sourced(own.clone(), &["value", "name"])}], "sources":sourced(own.clone(), &["kind", "base"])}])
    };
    // The fixture match is exhaustive too: adding a kind requires a success and its control.
    for &kind in EntryKind::ALL {
        for control in [false, true] {
            let image_entry = matches!(
                kind,
                EntryKind::InternalFunction
                    | EntryKind::Local
                    | EntryKind::Global
                    | EntryKind::ImageStructure
                    | EntryKind::ImageField
                    | EntryKind::ReadingOpen
            );
            let source = if control {
                &foreign
            } else if image_entry {
                &internal
            } else {
                &own
            };
            let mut doc = if image_entry { annotation() } else { names() };
            match kind {
                EntryKind::Function => {
                    doc["functions"] = json!([{"function":"sceTinyPassesField", "doc":"Synthetic documentation", "sources":sourced(source.clone(), &["doc"])}])
                }
                EntryKind::Parameter => {
                    doc["functions"] = json!([{"function":"sceTinyPassesField", "params":[{"name":"request", "type":"void *", "sources":sourced(source.clone(), &["name", "type"])}]}])
                }
                EntryKind::Arity => {
                    doc["functions"] = json!([{"function":"sceTinyPassesField", "arity":{"value":1, "sources":sourced(source.clone(), &["arity"])}}])
                }
                EntryKind::Error => {
                    doc["functions"] = json!([{"function":"sceTinyPassesField", "errors":[{"code":"0x8abc1234", "text":"Synthetic failure", "name":"SYNTHETIC_FAILURE", "sources":sourced(source.clone(), &["name", "code"])}]}])
                }
                EntryKind::Object => {
                    doc["objects"] = json!([{"nid":atlas_shared::nid("gTinyCounter"), "name":"synthetic_counter", "sources":sourced(source.clone(), &["name"])}])
                }
                EntryKind::Structure => {
                    let mut e = structure();
                    e["sources"] = sourced(source.clone(), &["structure"]);
                    doc["structures"] = json!([e]);
                }
                EntryKind::Field => {
                    let mut e = structure();
                    e["fields"][1]["sources"] = sourced(source.clone(), &["name", "type"]);
                    doc["structures"] = json!([e]);
                }
                EntryKind::ConstantSet => {
                    doc["constants"] = constants();
                    doc["constants"][0]["sources"] = sourced(source.clone(), &["kind", "base"]);
                }
                EntryKind::ConstantValue => {
                    doc["constants"] = constants();
                    doc["constants"][0]["values"] = json!([{"value":1, "name":"SYNTHETIC_ONE", "sources":sourced(source.clone(), &["value", "name"])}]);
                }
                EntryKind::Binding => {
                    doc["constants"] = constants();
                    doc["structures"] = json!([structure()]);
                    doc["bindings"] = json!([{"set":"SyntheticValues", "structure":"SyntheticLayout", "field":4, "sources":sourced(source.clone(), &["binding"])}]);
                }
                EntryKind::LegacyLabel => {
                    doc["labels"] = json!([{"address":format!("{address:#x}"), "name":"synthetic_worker", "sources":sourced(source.clone(), &["name"])}])
                }
                EntryKind::InternalFunction => {
                    doc["functions"] = json!([{"address":format!("{address:#x}"), "name":"synthetic_worker", "sources":sourced(source.clone(), &["name"])}])
                }
                EntryKind::Local => {
                    doc["locals"] = json!([{"function":format!("{address:#x}"), "stack":"-0x8", "name":"synthetic_local", "sources":sourced(source.clone(), &["name"])}])
                }
                EntryKind::Global => {
                    doc["globals"] = json!([{"at":global_address, "size":4, "name":"synthetic_global", "sources":sourced(source.clone(), &["name"])}])
                }
                EntryKind::ImageStructure => {
                    doc["structures"] = json!([{"id":"str_d04b216ae497ff1d6836285c68ccde0cc47416645091ece8e7718a64254d4daa", "name":"SyntheticState", "size":4, "sources":sourced(source.clone(), &["structure"])}])
                }
                EntryKind::ImageField => {
                    doc["structures"] = json!([{"id":"str_d04b216ae497ff1d6836285c68ccde0cc47416645091ece8e7718a64254d4daa", "name":"SyntheticState", "size":4, "sources":sourced(internal.clone(), &["structure"]), "fields":[{"offset":0, "size":4, "name":"value", "type":"int32_t", "sources":sourced(source.clone(), &["name", "type"])}]}])
                }
                EntryKind::ReadingOpen => {
                    doc["reading_open"] = json!([{"function":format!("{address:#x}"), "item":"function:synthetic", "reason":"Synthetic follow-up", "sources":sourced(source.clone(), &["reason"])}])
                }
            }
            if !image_entry {
                for function in doc
                    .get_mut("functions")
                    .and_then(Value::as_array_mut)
                    .into_iter()
                    .flatten()
                {
                    function["returns"] = json!("int32_t");
                    if function.get("params").is_none() {
                        function["params"] = json!([{"name":"request", "type":"void *", "sources":sourced(own.clone(), &["name", "type"])}]);
                    }
                    let mut sources = function["sources"].as_array().cloned().unwrap_or_default();
                    sources.extend(
                        sourced(own.clone(), &["returns"])
                            .as_array()
                            .unwrap()
                            .iter()
                            .cloned(),
                    );
                    function["sources"] = json!(sources);
                }
            }
            let observed = matches!(kind, EntryKind::ConstantSet | EntryKind::ConstantValue);
            let legacy = matches!(kind, EntryKind::LegacyLabel);
            let accepted = !legacy && (!control || observed);
            let path = if image_entry { &ann_path } else { &names_path };
            let write_names = |doc: &Value| {
                std::fs::write(
                    &names_path,
                    atlas_choices::names::write(doc.as_object().unwrap(), ""),
                )
                .unwrap()
            };
            if image_entry {
                write_names(&names());
                std::fs::write(
                    path,
                    atlas_choices::annotations::write(doc.as_object().unwrap(), ""),
                )
                .unwrap();
            } else {
                let _ = std::fs::remove_file(&ann_path);
                write_names(&doc);
            }
            let mut session = crate::Session::open(
                crate::NamesPath::new(names_path.clone()).unwrap(),
                &measured_root.join(crate::tiny::TINY),
            )
            .unwrap()
            .with_images(root.join("store"), None)
            .with_annotations(&root.join("annotations"))
            .unwrap();
            if image_entry {
                let alternate =
                    crate::code::measured_image(&measured, "libSceTiny_sys.sprx").unwrap();
                assert_eq!(
                    session.open_edit_annotations(&alternate).unwrap().as_ref(),
                    Some(&ann_path)
                );
            }
            let saved = session.resave();
            let result = saved.iter().find(|(p, _)| p == path).unwrap_or_else(|| {
                panic!("{kind:?}, control={control}: entry not saved: {saved:?}")
            });
            assert_eq!(
                result.1.is_ok(),
                accepted,
                "{kind:?}, control={control}: {saved:?}"
            );
            // What a review says of the library beside its conflicts: a line for the set.
            let numbers = session.numbers_not_shown(path);
            let sets = usize::from(doc.get("constants").is_some());
            assert_eq!(numbers.len(), sets, "{kind:?}: {numbers:?}");
            let (mut out, mut err) = (Vec::new(), Vec::new());
            let exit = crate::commands::check::check(
                &crate::commands::check::Check {
                    positional: vec![
                        path.display().to_string(),
                        measured_root.join(crate::tiny::TINY).display().to_string(),
                    ],
                    store: Some(root.join("store")),
                    no_corpora: true,
                    no_hardware: true,
                    ..Default::default()
                },
                &settings(),
                &mut crate::commands::Io {
                    out: &mut out,
                    err: &mut err,
                },
            );
            let text = format!(
                "{}\n{}",
                String::from_utf8_lossy(&out),
                String::from_utf8_lossy(&err)
            );
            assert_eq!(exit == 0, accepted, "{kind:?}, control={control}: {text}");
            if control && !observed && !legacy {
                assert!(text.contains("reading-image-mismatch"), "{kind:?}: {text}");
            }
            if !legacy {
                assert!(!text.contains("reading-not-verified"), "{kind:?}: {text}");
            }
            if observed {
                // Call-site facts may cite either image, but an invented quotation cannot pass.
                let mut damaged = doc.clone();
                let sources = if matches!(kind, EntryKind::ConstantValue) {
                    &mut damaged["constants"][0]["values"][0]["sources"]
                } else {
                    &mut damaged["constants"][0]["sources"]
                };
                sources[0]["insn"] = json!("synthetic instruction never printed");
                let (faults, pending) = faults(
                    damaged.as_object().unwrap(),
                    &[&measured],
                    Some(&root.join("store")),
                );
                // The set's value cites an instruction that names no number.
                let numbers = pending.iter().all(|f| f.code == "number-not-shown");
                assert!(numbers, "{pending:?}");
                assert!(
                    faults
                        .iter()
                        .any(|f| f.code == "reading-instruction-mismatch"),
                    "{faults:?}"
                );
            }
        }
    }
    // Bindings have distinct targets in the schema. Function and field targets are bound;
    // type and libc targets describe uses, which may be observed in either measured image.
    for (target, observed) in [
        (json!({"function":"sceTinyPassesField", "param":0}), false),
        (
            json!({"function":"sceTinyPassesField", "returns":true}),
            false,
        ),
        (json!({"structure":"SyntheticLayout", "field":4}), false),
        (json!({"type":"int32_t"}), true),
        (json!({"function":"open", "param":"flags"}), true),
        (json!({"function":"open", "returns":true}), true),
    ] {
        for control in [false, true] {
            let mut doc = names();
            doc["functions"] = json!([{"function":"sceTinyPassesField"}]);
            doc["structures"] = json!([structure()]);
            let mut binding = target.clone();
            binding["set"] = json!("SyntheticValues");
            binding["sources"] = sourced(
                if control {
                    foreign.clone()
                } else {
                    own.clone()
                },
                &["binding"],
            );
            doc["bindings"] = json!([binding]);
            let (faults, pending) = faults(
                doc.as_object().unwrap(),
                &[&measured],
                Some(&root.join("store")),
            );
            assert!(pending.is_empty(), "{target}: {pending:?}");
            assert_eq!(
                faults.iter().any(|f| f.code == "reading-image-mismatch"),
                control && !observed,
                "{target}: {faults:?}"
            );
            if !control || observed {
                assert!(faults.is_empty(), "{target}: {faults:?}");
            }
        }
    }

    // A caller can belong to a different measured library, not just other_images of this one.
    let mut caller = crate::code::measured_image(&measured, "libSceTiny.sprx")
        .unwrap()
        .into_owned();
    caller["library"] = json!("libSyntheticCaller");
    caller["image"]["name"] = json!("libSyntheticCaller.sprx");
    caller["image"]["source_path"] = json!("/system/common/lib/libSyntheticCaller.sprx");
    std::fs::copy(
        &base,
        root.join("store/ps4/firmware/11.00/system/common/lib/libSyntheticCaller.sprx"),
    )
    .unwrap();
    atlas_format::layout::write(
        &measured_root.join("libSyntheticCaller"),
        &caller,
        atlas_format::layout::Family::Library,
        &|_| "0".repeat(64),
        None,
    )
    .unwrap();
    let mut doc = names();
    doc["constants"] = constants();
    let mut observation = foreign.clone();
    observation["image"] = json!("libSyntheticCaller.sprx");
    doc["constants"][0]["values"] = json!([{"value":1, "name":"SYNTHETIC_ONE", "sources":sourced(observation, &["value", "name"])}]);
    for damaged in [false, true] {
        let mut doc = doc.clone();
        if damaged {
            doc["constants"][0]["values"][0]["sources"][0]["insn"] =
                json!("not a printed instruction");
        }
        let (faults, pending) = faults_at(
            doc.as_object().unwrap(),
            &[&measured],
            Some(&root.join("store")),
            Some(&root),
        );
        // The instruction that the row quotes names no number.
        let codes: Vec<_> = pending.iter().map(|f| f.code).collect();
        let values: &[&str] = if damaged { &[] } else { &["number-not-shown"] };
        assert_eq!(codes, values, "{pending:?}");
        assert_eq!(faults.is_empty(), !damaged, "{faults:?}");
        if damaged {
            assert_eq!(faults[0].code, "reading-instruction-mismatch");
        }
    }

    // The reported regression starts at Edit::Object, so exercise its editor and Save too.
    let _ = std::fs::remove_file(&ann_path);
    std::fs::write(
        &names_path,
        atlas_choices::names::write(names().as_object().unwrap(), ""),
    )
    .unwrap();
    let mut inputs = crate::launch::Inputs::new(&root, root.join("store"), settings());
    inputs.pinned_pages = false;
    let mut app = crate::api::App::opened(inputs, None, None, "Synthetic object edit").unwrap();
    let edit = |source: &Value| atlas_api::Edit::Object {
        function: function.clone(),
        nid: atlas_shared::nid("gTinyCounter"),
        library: None,
        name: "synthetic_counter".into(),
        ty: None,
        structure: None,
        source: serde_json::from_value(source.clone()).unwrap(),
    };
    let refused = app.command(atlas_api::Command {
        against: app.revision(),
        edit: edit(&foreign),
    });
    assert!(refused.is_err(), "{refused:?}");
    app.command(atlas_api::Command {
        against: app.revision(),
        edit: edit(&own),
    })
    .unwrap();
    app.command(atlas_api::Command {
        against: app.revision(),
        edit: atlas_api::Edit::Save { confirmed: vec![] },
    })
    .unwrap();
    let saved = atlas_choices::names::read(&std::fs::read_to_string(&names_path).unwrap()).unwrap();
    assert_eq!(saved["objects"][0]["name"], "synthetic_counter");
}
