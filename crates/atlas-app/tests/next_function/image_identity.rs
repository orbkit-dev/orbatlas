// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Real C and reading queries: no completeness substitute can hide image resolution failures.
use super::*;
use atlas_api::Atlas;
use atlas_format::layout::{self, Family};

const LIBRARY: &str = "libSceTinySys";
const ALTERNATE: &str = "libSceTiny_sys.sprx";

struct Fixture {
    root: atlas_testkit::temp::TempDir,
    measured: serde_json::Value,
}

impl Fixture {
    fn new(case: &str) -> Self {
        Self::build(case, false, false)
    }

    fn with_base_index(case: &str, with_index: bool) -> Self {
        Self::build(case, with_index, false)
    }

    fn build(_case: &str, with_index: bool, base_owned: bool) -> Self {
        let root = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        // The base adds versioned functions, shifting later starts. The base's
        // unwind index is absent, so only its foreign exports are navigable graph vertices.
        let flags = [
            "-DTINY_VERSIONS",
            "-DTINY_VERSIONS_NEWER",
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
        ];
        let base = if base_owned {
            atlas_testkit::sce::build_copy_as(
                &root.join("base-build"),
                &flags,
                &["fnNoArgs", "fnBumps"],
                LIBRARY,
            )
        } else {
            atlas_testkit::sce::build(&root.join("base-build"), &flags)
        }
        .unwrap();
        let alternate = atlas_testkit::sce::build_copy_as(
            &root.join("alternate-build"),
            &["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"],
            &["fnNoArgs", "fnBumps"],
            LIBRARY,
        )
        .unwrap();
        let modules = root.join("store/ps4/firmware/11.00/system/common/lib");
        std::fs::create_dir_all(&modules).unwrap();
        let base_path = modules.join("libSceTiny.sprx");
        let alternate_path = modules.join(ALTERNATE);
        let mut raw = std::fs::read(base).unwrap();
        if !with_index {
            // Synthetic ELF64: remove PT_GNU_EH_FRAME, reproducing an image with no unwind index.
            let phoff = u64::from_le_bytes(raw[32..40].try_into().unwrap()) as usize;
            let size = u16::from_le_bytes(raw[54..56].try_into().unwrap()) as usize;
            let count = u16::from_le_bytes(raw[56..58].try_into().unwrap()) as usize;
            let header = (0..count)
                .map(|i| phoff + i * size)
                .find(|&at| u32::from_le_bytes(raw[at..at + 4].try_into().unwrap()) == 0x6474_e550)
                .expect("synthetic base has an unwind index to remove");
            raw[header..header + 4].copy_from_slice(&0u32.to_le_bytes());
        }
        std::fs::write(&base_path, raw).unwrap();
        std::fs::copy(alternate, &alternate_path).unwrap();
        let measured = atlas_measure::ingest::ingest(
            &base_path,
            &atlas_measure::ingest::Options {
                library: LIBRARY.into(),
                system_images: vec![alternate_path],
                ..Default::default()
            },
        )
        .unwrap();
        let f = Self { root, measured };
        f.write(&f.measured);
        f
    }

    fn write(&self, measured: &serde_json::Value) {
        layout::write(
            &self.root.join("measured/ps4").join(LIBRARY),
            measured,
            Family::Library,
            &|_| "0".repeat(64),
            None,
        )
        .unwrap();
    }

    fn open(&self) -> App {
        let mut inputs = crate::launch::Inputs::new(
            &self.root,
            self.root.join("store"),
            crate::settings::Settings::located().unwrap(),
        );
        inputs.pinned_pages = false;
        inputs.review_cache = Some(self.root.join("reviews"));
        App::open(inputs, None, LIBRARY, "synthetic queue images").unwrap()
    }

    fn graphs(&self, app: &App) -> Vec<LibraryGraph> {
        app.on(LIBRARY, |wb| library_graphs(LIBRARY, wb)).unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.root).unwrap();
    }
}

#[test]
fn alternate_exports_and_internals_are_queued_and_listed_with_dropped_image_controls() {
    use atlas_api::{ListQuery, ListView};
    let fixture = Fixture::new("answerable");
    let app = fixture.open();
    let at = app.revision();
    let graphs = fixture.graphs(&app);
    let alternate = graphs
        .iter()
        .find(|g| {
            g.3.identities
                .values()
                .flatten()
                .any(|id| id.image.as_deref() == Some(ALTERNATE))
        })
        .unwrap();
    let export = FunctionId::in_image(LIBRARY, atlas_shared::nid("fnBumps"), ALTERNATE);
    let internal = alternate
        .3
        .identities
        .values()
        .flatten()
        .find(|id| {
            id.function.starts_with("fn_")
                && app
                    .function_c(at, &FunctionId::base(&id.library, &id.function))
                    .is_err()
        })
        .expect("an alternate-only internal")
        .clone();
    let public = app.function_list(at, &ListQuery::of(LIBRARY)).unwrap();
    let internals = app
        .function_list(
            at,
            &ListQuery {
                view: ListView::Internal,
                ..ListQuery::of(LIBRARY)
            },
        )
        .unwrap();
    for (id, list) in [(&export, &public), (&internal, &internals)] {
        assert!(list
            .groups
            .iter()
            .flat_map(|g| &g.rows)
            .any(|r| r.function == *id));
        let c = app.function_c(at, id).unwrap();
        assert_eq!(c.image.as_deref(), Some(ALTERNATE));
        let reading = app.reading(at, id).unwrap();
        assert_eq!(reading.image, ALTERNATE);
        assert!(app
            .function_c(at, &FunctionId::base(&id.library, &id.function))
            .is_err());
        let next = next_pending(queue_groups(graphs.clone()), |f| {
            if f.function == *id {
                return Err(refused("pending"));
            }
            Ok(atlas_api::Reading {
                function: f.function.clone(),
                image: "synthetic".into(),
                address: 0,
                items: vec![],
                unlisted_reasons: vec![],
            })
        });
        assert!(next.functions.iter().any(|f| f.id.function == *id));
        let returned_id = ReviewFunctionId {
            platform: "ps4".into(),
            firmware: "11.00".into(),
            function: id.clone(),
        };
        let next = app
            .next_function_returned(
                &[LIBRARY.into()],
                vec![(
                    "synthetic-pull".into(),
                    returned_id.clone(),
                    "Explain the image".into(),
                )],
            )
            .unwrap();
        assert!(next.not_answerable.is_empty());
        assert!(next
            .functions
            .iter()
            .any(|f| f.id == returned_id && f.returned[0].comment == "Explain the image"));
        // Control: a list that drops image context cannot identify the measured function.
        let mut broken = list.clone();
        for row in broken.groups.iter_mut().flat_map(|g| &mut g.rows) {
            row.function.image = None;
        }
        assert!(!broken
            .groups
            .iter()
            .flat_map(|g| &g.rows)
            .any(|r| r.function == *id));
    }
    assert!(app.functions().iter().any(|(id, _)| *id == export));
    // Control: removing alternate-only export records leaves every base row unchanged.
    // The alternate image remains recorded, so its internal starts must still be listed.
    let base_rows: Vec<_> = internals
        .groups
        .iter()
        .flat_map(|g| &g.rows)
        .filter(|r| r.function.image.is_none())
        .cloned()
        .collect();
    let mut base_only = fixture.measured.clone();
    base_only["functions"]
        .as_object_mut()
        .unwrap()
        .retain(|_, r| r["only_in"] != ALTERNATE);
    fixture.write(&base_only);
    let base = fixture.open();
    let base_list = base
        .function_list(
            base.revision(),
            &ListQuery {
                view: ListView::Internal,
                ..ListQuery::of(LIBRARY)
            },
        )
        .unwrap();
    assert!(base_list
        .groups
        .iter()
        .flat_map(|g| &g.rows)
        .any(|r| r.function.image.as_deref() == Some(ALTERNATE)));
    assert_eq!(
        base_list
            .groups
            .into_iter()
            .flat_map(|g| g.rows)
            .filter(|r| r.function.image.is_none())
            .collect::<Vec<_>>(),
        base_rows
    );
}

#[test]
fn unavailable_alternate_reports_binary_reason_and_return_with_restored_binary_control() {
    let fixture = Fixture::new("missing-binary");
    let app = fixture.open();
    let id = ReviewFunctionId {
        platform: "ps4".into(),
        firmware: "11.00".into(),
        function: FunctionId::in_image(LIBRARY, atlas_shared::nid("fnBumps"), ALTERNATE),
    };
    let graphs = fixture.graphs(&app);
    let internal = graphs
        .iter()
        .flat_map(|g| g.3.identities.values().flatten())
        .find(|f| f.image.as_deref() == Some(ALTERNATE) && f.function.starts_with("fn_"))
        .unwrap()
        .clone();
    let internal = ReviewFunctionId {
        function: internal,
        ..id.clone()
    };
    let returned = [id.clone(), internal.clone()]
        .into_iter()
        .map(|id| {
            (
                "synthetic-pull".into(),
                id,
                "Explain unavailable code".into(),
            )
        })
        .collect::<Vec<_>>();
    let available = app
        .next_function_returned(&[LIBRARY.into()], returned.clone())
        .unwrap();
    assert!(available
        .functions
        .iter()
        .any(|f| f.id == id || f.id == internal));
    let path = fixture
        .root
        .join("store/ps4/firmware/11.00/system/common/lib")
        .join(ALTERNATE);
    std::fs::remove_file(path).unwrap();
    let unavailable = fixture
        .open()
        .next_function_returned(&[LIBRARY.into()], returned)
        .unwrap();
    assert!(!unavailable.functions.iter().any(|f| f.id == id));
    for id in [&id, &internal] {
        let why = unavailable
            .not_answerable
            .iter()
            .find(|f| f.id == *id)
            .unwrap();
        assert_eq!(why.returned[0].comment, "Explain unavailable code");
        assert!(why.reason.contains(ALTERNATE), "{}", why.reason);
        assert!(!why.reason.contains("not yet supported"));
    }
    assert!(available.not_answerable.is_empty());
}

#[test]
fn returned_explicit_base_identity_is_retained_with_implicit_base_control() {
    let fixture = Fixture::build("explicit-base", true, true);
    let app = fixture.open();
    let function = FunctionId::in_image(LIBRARY, atlas_shared::nid("fnNoArgs"), "libSceTiny.sprx");
    let id = ReviewFunctionId {
        platform: "ps4".into(),
        firmware: "11.00".into(),
        function: function.clone(),
    };
    let next = app
        .next_function_returned(
            &[LIBRARY.into()],
            vec![(
                "synthetic-pull".into(),
                id.clone(),
                "Check explicit base".into(),
            )],
        )
        .unwrap();
    assert!(next.not_answerable.is_empty());
    assert!(next
        .functions
        .iter()
        .any(|f| f.id == id && f.returned[0].comment == "Check explicit base"));
    let base = FunctionId::base(&function.library, &function.function);
    assert_ne!(base, function);
    assert_eq!(
        app.function_c(app.revision(), &base).unwrap().image,
        app.function_c(app.revision(), &function).unwrap().image
    );
    let ordinary = next_pending(queue_groups(fixture.graphs(&app)), |_| {
        Err(refused("pending"))
    });
    assert!(!ordinary.functions.iter().any(|f| f.id == id));
}

#[test]
fn colliding_internal_addresses_keep_separate_images_with_dropped_identity_control() {
    let fixture = Fixture::with_base_index("collision", true);
    let app = fixture.open();
    let graphs = fixture.graphs(&app);
    let ids: Vec<_> = queue_groups(graphs.clone())
        .into_iter()
        .flatten()
        .map(|f| f.id.function)
        .collect();
    let alternate = ids
        .iter()
        .find(|id| {
            id.image.is_some()
                && id.function.starts_with("fn_")
                && ids.contains(&FunctionId::base(&id.library, &id.function))
        })
        .expect("shared internal address");
    let base = FunctionId::base(&alternate.library, &alternate.function);
    assert_ne!(alternate, &base);
    assert_eq!(
        app.function_c(app.revision(), alternate)
            .unwrap()
            .image
            .as_deref(),
        Some(ALTERNATE)
    );
    assert_eq!(
        app.function_c(app.revision(), &base)
            .unwrap()
            .image
            .as_deref(),
        Some("libSceTiny.sprx")
    );
    let mut broken = graphs;
    for (_, _, _, graph) in &mut broken {
        for id in graph.identities.values_mut().flatten() {
            id.image = None;
        }
    }
    assert_ne!(queue_groups(broken), queue_groups(fixture.graphs(&app)));
}

#[test]
fn selection_counts_follow_submission_undo_and_return_with_controls() {
    use atlas_api::{Command, Edit, NextFunctionCounts, Source, StepState, SubmitFunction};
    let fixture = Fixture::build("selection-counts", true, true);
    std::fs::create_dir_all(fixture.root.join("sets")).unwrap();
    for directory in ["system", "system_ex"] {
        std::fs::create_dir_all(fixture.root.join("external/ps4libdoc").join(directory)).unwrap();
    }
    std::fs::write(
        fixture.root.join("external/ps4libdoc/known-names.json"),
        "{\"names\":{}}",
    )
    .unwrap();
    std::fs::write(
        fixture.root.join("sets/counts.list"),
        format!(
            "schema {}\n{LIBRARY}:fnBumps  synthetic binary export\n",
            atlas_choices::sets::SCHEMA,
        ),
    )
    .unwrap();
    let function = FunctionId::base(LIBRARY, atlas_shared::nid("fnBumps"));
    let libraries = vec![LIBRARY.into()];
    for selection in [
        NextFunctionSelection::Libraries(libraries.clone()),
        NextFunctionSelection::Set("counts".into()),
        NextFunctionSelection::Functions(vec![function.clone()]),
    ] {
        let mut app = fixture.open();
        // The run cursor isolates one known pending function while still exercising each
        // real selector and its graph. Attempting it too controls the selection's total.
        let attempted: Vec<_> = queue_groups(fixture.graphs(&app))
            .into_iter()
            .flatten()
            .map(|f| f.id)
            .filter(|id| id.function != function)
            .collect();
        let query = |app: &App| app.next_function_selection(&selection, &attempted).unwrap();
        let before = query(&app);
        assert_eq!(before.functions.len(), 1, "{selection:?}: {before:?}");
        assert_eq!(
            before.counts,
            NextFunctionCounts {
                pending: Some(1),
                pending_candidates: 1,
                returned: 0,
                total: 1,
            }
        );
        let all_attempted: Vec<_> = attempted
            .iter()
            .cloned()
            .chain(std::iter::once(before.functions[0].id.clone()))
            .collect();
        assert_eq!(
            app.next_function_selection(&selection, &all_attempted)
                .unwrap()
                .counts,
            NextFunctionCounts::default(),
            "control: attempting the last identity removes it from counts"
        );
        let listing = app.listing(app.revision(), &function).unwrap();
        let line = listing
            .lines
            .iter()
            .find(|line| line.address.is_some())
            .unwrap();
        let source = Source::ModelReading {
            model: "synthetic/model".into(),
            image: listing.image.clone().unwrap(),
            at: format!("{:#x}", line.address.unwrap()),
            insn: crate::reading::instruction_text(
                line.address,
                line.note_at,
                line.line.tokens.iter().map(|t| t.text.as_str()),
            ),
        };
        let mut keys: Vec<_> = app
            .reading(app.revision(), &function)
            .unwrap()
            .items
            .into_iter()
            .filter(|i| !i.settled())
            .map(|i| i.key)
            .collect();
        keys.extend(
            app.steps(app.revision(), &function)
                .unwrap()
                .steps
                .into_iter()
                .filter(|s| {
                    s.form
                        && s.state != StepState::Done
                        && s.state != StepState::Waiting
                        && s.kind != "ready"
                })
                .map(|s| atlas_api::words::step_key(&s)),
        );
        let edits = keys
            .into_iter()
            .map(|item| Edit::ReadingOpen {
                function: function.clone(),
                item,
                reason: Some("Needs synthetic caller evidence".into()),
                source: source.clone(),
            })
            .collect();
        app.submit_function(SubmitFunction {
            against: app.revision(),
            function: function.clone(),
            model: "synthetic/model".into(),
            batch: Edit::Batch { edits },
        })
        .unwrap();
        assert!(app.reading(app.revision(), &function).unwrap().may_submit());
        let done = query(&app);
        assert!(done.functions.is_empty());
        assert_eq!(done.counts.pending, Some(0));
        assert_eq!(
            done.counts.pending_candidates + 1,
            before.counts.pending_candidates
        );
        assert_eq!(done.counts.total, before.counts.total);

        app.command(Command {
            against: app.revision(),
            edit: Edit::Undo,
        })
        .unwrap();
        assert_eq!(
            query(&app),
            before,
            "control: taking away the submission restores pending work"
        );
        app.command(Command {
            against: app.revision(),
            edit: Edit::Redo,
        })
        .unwrap();
        assert_eq!(query(&app), done);

        // Inject the review reader's synthetic return at its ordinary queue boundary.
        let id = before.functions[0].id.clone();
        let targets = match &selection {
            NextFunctionSelection::Libraries(_) => None,
            _ => Some(std::slice::from_ref(&function)),
        };
        let returned = app
            .next_function_run(
                &libraries,
                vec![
                    (
                        "synthetic/pull-1".into(),
                        id.clone(),
                        "Explain the counter".into(),
                    ),
                    (
                        "synthetic/pull-2".into(),
                        id.clone(),
                        "Recheck the counter".into(),
                    ),
                ],
                &attempted,
                targets,
            )
            .unwrap();
        assert_eq!(returned.functions[0].id, id);
        assert_eq!(returned.counts.returned, done.counts.returned + 1);
        assert_eq!(returned.counts.pending, Some(0));
        assert_eq!(returned.counts.pending_candidates, 0);
        assert_eq!(returned.counts.total, done.counts.total);
        assert_eq!(
            app.next_function_run(&libraries, vec![], &attempted, targets)
                .unwrap(),
            done,
            "control: removing the returns restores zero remaining work"
        );
    }
}

#[test]
fn model_edit_of_base_function_completes_reading_and_advances_queue_with_other_image_control() {
    use atlas_api::{Command, Edit, Source};
    let fixture = Fixture::build("base-model-edit", false, true);
    let mut app = fixture.open();
    let function = FunctionId::base(LIBRARY, atlas_shared::nid("fnBumps"));
    let libraries = [LIBRARY.into()];
    let attempted: Vec<_> = queue_groups(fixture.graphs(&app))
        .into_iter()
        .flatten()
        .map(|f| f.id)
        .filter(|id| id.function != function)
        .collect();
    let before = app.reading(app.revision(), &function).unwrap();
    assert!(!before.complete(), "{before:?}");
    assert_eq!(before.image, "libSceTiny.sprx");
    assert_eq!(
        app.next_function_after(app.revision(), &libraries, &attempted)
            .unwrap()
            .functions[0]
            .id
            .function,
        function
    );
    let listing = app.listing(app.revision(), &function).unwrap();
    let line = listing
        .lines
        .iter()
        .find(|line| line.address.is_some())
        .unwrap();
    let source = Source::ModelReading {
        model: "synthetic/model".into(),
        image: listing.image.clone().unwrap(),
        at: format!("{:#x}", line.address.unwrap()),
        insn: crate::reading::instruction_text(
            line.address,
            line.note_at,
            line.line.tokens.iter().map(|t| t.text.as_str()),
        ),
    };
    let global = before
        .items
        .iter()
        .find(|i| i.key.starts_with("global:"))
        .unwrap();
    let address = u64::from_str_radix(global.key.trim_start_matches("global:0x"), 16).unwrap();
    let edit = |source| Edit::GlobalVariable {
        function: function.clone(),
        at: address,
        size: 4,
        name: "synthetic_counter".into(),
        ty: Some("uint32_t".into()),
        source,
        structure: None,
    };
    // An alternate-image citation cannot validate a base-image edit.
    let mut wrong = source.clone();
    if let Source::ModelReading { image, .. } = &mut wrong {
        *image = ALTERNATE.into();
    }
    assert!(app
        .command(Command {
            against: app.revision(),
            edit: edit(wrong)
        })
        .is_err());
    assert_eq!(app.reading(app.revision(), &function).unwrap(), before);
    app.command(Command {
        against: app.revision(),
        edit: edit(source),
    })
    .unwrap();
    assert!(app.reading(app.revision(), &function).unwrap().complete());
    assert!(app
        .next_function_after(app.revision(), &libraries, &attempted)
        .unwrap()
        .functions
        .is_empty());
    app.command(Command {
        against: app.revision(),
        edit: Edit::Save { confirmed: vec![] },
    })
    .unwrap();
    let saved = fixture.open();
    assert!(saved
        .reading(saved.revision(), &function)
        .unwrap()
        .complete());
    assert!(saved
        .next_function_after(saved.revision(), &libraries, &attempted)
        .unwrap()
        .functions
        .is_empty());

    // Control: put the same choices only in another image's annotation file. The base
    // reading stays pending, so the queue must answer it again.
    let path = fixture
        .root
        .join(format!("annotations/ps4/11.00/{LIBRARY}.yaml"));
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("synthetic/model") && text.contains("model-reading"));
    let mut other = atlas_choices::annotations::read(&text).unwrap();
    other["image"]["sha256"] = fixture.measured["other_images"][ALTERNATE]["sha256"].clone();
    other["image"]["path"] = fixture.measured["other_images"][ALTERNATE]["source_path"].clone();
    std::fs::remove_file(&path).unwrap();
    std::fs::write(
        path.with_file_name("libSceTiny_sys.yaml"),
        atlas_choices::annotations::write(&other, ""),
    )
    .unwrap();
    let broken = fixture.open();
    assert!(!broken
        .reading(broken.revision(), &function)
        .unwrap()
        .complete());
    assert_eq!(
        broken
            .next_function_after(broken.revision(), &libraries, &attempted)
            .unwrap()
            .functions[0]
            .id
            .function,
        function
    );
}

#[test]
fn submission_without_image_refuses_alternate_owned_measurement_with_base_control() {
    use atlas_api::{Edit, SubmitFunction, SubmitRefusal};
    let mut fixture = Fixture::build("submit-image", true, true);
    let function = FunctionId::base(LIBRARY, atlas_shared::nid("fnNoArgs"));
    let base = fixture.measured.clone();
    fixture.measured["functions"][&function.function]["only_in"] = serde_json::json!(ALTERNATE);
    fixture.write(&fixture.measured);
    let ask = |app: &App| SubmitFunction {
        against: app.revision(),
        function: function.clone(),
        model: "synthetic/model".into(),
        batch: Edit::Batch {
            edits: vec![Edit::FunctionName {
                function: function.clone(),
                name: "fnNoArgs".into(),
            }],
        },
    };
    let mut app = fixture.open();
    let at = app.revision();
    let Err(SubmitRefusal::Request { why }) = app.submit_function(ask(&app)) else {
        panic!("alternate image must refuse its identity");
    };
    assert!(matches!(why, atlas_api::Refusal::NotFound { .. }));
    assert_eq!(app.revision(), at);
    // Control: the same export in the base image reaches the completeness gate.
    fixture.write(&base);
    let mut app = fixture.open();
    assert!(matches!(
        app.submit_function(ask(&app)),
        Err(SubmitRefusal::Items { .. })
    ));
}

#[test]
fn returned_internal_in_shared_export_image_is_queued_with_dropped_scan_control() {
    let fixture = Fixture::build("shared-return", true, true);
    assert!(fixture.measured["functions"]
        .as_object()
        .unwrap()
        .values()
        .all(|r| r["only_in"].is_null()));
    let app = fixture.open();
    let graphs = fixture.graphs(&app);
    let function = graphs
        .iter()
        .flat_map(|g| g.3.identities.values().flatten())
        .find(|f| f.image.as_deref() == Some(ALTERNATE) && f.function.starts_with("fn_"))
        .expect("shared-export image internals must be scanned")
        .clone();
    let id = ReviewFunctionId {
        platform: "ps4".into(),
        firmware: "11.00".into(),
        function: function.clone(),
    };
    assert!(app.function_c(app.revision(), &function).is_ok());
    let next = app
        .next_function_returned(
            &[LIBRARY.into()],
            vec![(
                "synthetic-pull".into(),
                id.clone(),
                "Correct shared-image internal".into(),
            )],
        )
        .unwrap();
    assert!(next.not_answerable.is_empty(), "{next:?}");
    assert!(next
        .functions
        .iter()
        .any(|f| f.id == id && f.returned[0].comment == "Correct shared-image internal"));
    // The identical function still opens, but removing its scanned image must report unavailable.
    let mut broken = graphs;
    let key = app
        .on(LIBRARY, |wb| {
            let shown = wb.shown_function(&function).unwrap();
            Ok(crate::code::graph_image_key(
                shown.measured(&wb.session).unwrap(),
            ))
        })
        .unwrap();
    broken.retain(|g| g.3.image != key);
    app.on(LIBRARY, |wb| {
        retain_returned_starts(wb, &mut broken, std::slice::from_ref(&function));
        Ok(())
    })
    .unwrap();
    let groups = queue_groups(broken.clone());
    let mut returns = BTreeMap::new();
    let unavailable = take_not_answerable(&broken, &groups, &mut returns);
    assert!(unavailable
        .iter()
        .any(|f| f.id == id && f.reason.contains("no start in its image call graph")));
}

#[test]
fn image_scan_set_uses_typed_owners_and_queue_entries_with_removal_controls() {
    let mut measured = serde_json::json!({
        "schema": "orbatlas/1", "library": "libSynthetic", "module": "libSynthetic",
        "image": {"source_path": "system/common/lib/base.sprx"},
        "other_images": {"shared.sprx": {"sha256": "synthetic"}},
        "functions": {"synthetic-nid": {"only_in": "export.sprx",
            "callers": [{"image": "foreign.sprx", "only_in": "also-foreign.sprx"}]}},
        "structures": {"synthetic-structure": {"from": {"function_nid": "synthetic-nid", "arg": 0},
            "only_in": "structure.sprx"}},
        "caller_relocations": {"images": [{"image": "foreign.sprx"}]},
        "globals": {"image": "evidence.sprx"}
    });
    let images = |doc: &serde_json::Value| {
        crate::code::function_images(doc, std::iter::empty::<&str>()).unwrap()
    };
    let set =
        crate::code::function_images(&measured, ["returned.sprx", "unavailable.sprx"]).unwrap();
    assert_eq!(
        set,
        [
            "base.sprx",
            "shared.sprx",
            "export.sprx",
            "structure.sprx",
            "returned.sprx",
            "unavailable.sprx"
        ]
        .map(str::to_string)
        .into()
    );
    assert!(!images(&measured).contains("returned.sprx"));
    for (field, name) in [
        ("other_images", "shared.sprx"),
        ("functions", "export.sprx"),
        ("structures", "structure.sprx"),
    ] {
        let value = measured.as_object_mut().unwrap().remove(field).unwrap();
        // The typed document requires the functions and structures maps, even when empty.
        if field != "other_images" {
            measured[field] = serde_json::json!({});
        }
        assert!(!images(&measured).contains(name), "removed {field}");
        measured[field] = value;
    }
}

/// Every image loop uses the same three availability cases. The present case controls both
/// removal cases; removing the base instead controls against silently preferring that image.
#[test]
fn image_loops_keep_readable_rows_with_both_present_and_each_binary_removed_controls() {
    use atlas_api::{ListQuery, ListView};
    const BASE: &str = "libSceTiny.sprx";
    let fixture = Fixture::build("partial-availability", true, true);
    let mut measured = fixture.measured.clone();
    // Both binaries export this NID; give its measurement to the alternate so public lists
    // have an owned row from each image as well as internal starts from each binary.
    measured["functions"][atlas_shared::nid("fnBumps")]["only_in"] = ALTERNATE.into();
    fixture.write(&measured);
    std::fs::create_dir_all(fixture.root.join("sets")).unwrap();
    for directory in ["system", "system_ex"] {
        std::fs::create_dir_all(fixture.root.join("external/ps4libdoc").join(directory)).unwrap();
    }
    std::fs::write(
        fixture.root.join("external/ps4libdoc/known-names.json"),
        "{\"names\":{}}",
    )
    .unwrap();
    std::fs::write(
        fixture.root.join("sets/images.list"),
        format!(
            "schema {}\n{LIBRARY}:fnNoArgs  synthetic binary exports\n{LIBRARY}:fnBumps  synthetic binary exports\n",
            atlas_choices::sets::SCHEMA,
        ),
    )
    .unwrap();
    let modules = fixture
        .root
        .join("store/ps4/firmware/11.00/system/common/lib");
    let binaries = [BASE, ALTERNATE].map(|name| std::fs::read(modules.join(name)).unwrap());
    let ids = |list: atlas_api::FunctionList| {
        list.groups
            .into_iter()
            .flat_map(|g| g.rows)
            .map(|r| r.function)
            .collect::<std::collections::BTreeSet<_>>()
    };
    let internals = ListQuery {
        view: ListView::Internal,
        ..ListQuery::of(LIBRARY)
    };
    let app = fixture.open();
    let public = ids(app
        .function_list(app.revision(), &ListQuery::of(LIBRARY))
        .unwrap());
    let internal = ids(app.function_list(app.revision(), &internals).unwrap());
    let graph_ids = |graphs: &[LibraryGraph]| {
        graphs
            .iter()
            .flat_map(|g| g.3.identities.values().flatten().cloned())
            .collect::<std::collections::BTreeSet<_>>()
    };
    let all_graphs = graph_ids(&fixture.graphs(&app));
    for rows in [&public, &internal, &all_graphs] {
        assert!(rows.iter().any(|id| id.image.is_none()));
        assert!(rows.iter().any(|id| id.image.as_deref() == Some(ALTERNATE)));
    }
    let diagnostics =
        |items: &[atlas_api::UnavailableImage], removed: Option<&str>, surface: &str| {
            assert_eq!(
                items.len(),
                usize::from(removed.is_some()),
                "{surface}: {items:?}"
            );
            if let Some(name) = removed {
                assert_eq!(items[0].library, LIBRARY, "{surface}");
                assert_eq!(items[0].platform, "ps4", "{surface}");
                assert_eq!(items[0].firmware, "11.00", "{surface}");
                assert_eq!(items[0].image, name, "{surface}");
                assert!(items[0].reason.contains(name), "{surface}: {items:?}");
                assert!(
                    (items[0].reason.contains("No ") || items[0].reason.contains("not found")),
                    "{surface}: {items:?}"
                );
            }
        };
    let mut pending = std::collections::BTreeSet::new();
    for removed in [None, Some(ALTERNATE), Some(BASE)] {
        for (name, raw) in [BASE, ALTERNATE].into_iter().zip(&binaries) {
            std::fs::write(modules.join(name), raw).unwrap();
        }
        if let Some(name) = removed {
            std::fs::remove_file(modules.join(name)).unwrap();
        }
        let app = fixture.open(); // Availability is cached in an opened workbench.
        let readable = |rows: &std::collections::BTreeSet<FunctionId>| {
            rows.iter()
                .filter(|id| Some(id.image.as_deref().unwrap_or(BASE)) != removed)
                .cloned()
                .collect::<std::collections::BTreeSet<_>>()
        };
        for (query, expected) in [
            (ListQuery::of(LIBRARY), public.clone()),
            (
                ListQuery {
                    set: Some("images".into()),
                    ..ListQuery::of(LIBRARY)
                },
                public.clone(),
            ),
            (internals.clone(), readable(&internal)),
        ] {
            let list = app.function_list(app.revision(), &query).unwrap();
            diagnostics(&list.unavailable_images, removed, "function_list");
            // Public measurements need no binary and remain visible, including unavailable rows.
            assert_eq!(
                ids(list),
                expected,
                "list {:?}, removed {removed:?}",
                query.view
            );
        }
        let graphs = fixture.graphs(&app);
        diagnostics(
            &graphs
                .iter()
                .flat_map(|g| g.3.unavailable_images.clone())
                .collect::<Vec<_>>(),
            removed,
            "function_graphs",
        );
        assert_eq!(
            graph_ids(&graphs),
            readable(&all_graphs),
            "graphs: {removed:?}"
        );
        let scan: std::collections::BTreeSet<_> = queue_groups(graphs)
            .into_iter()
            .flatten()
            .map(|f| f.id.function)
            .collect();
        assert_eq!(
            scan,
            readable(&all_graphs),
            "next_function scan: {removed:?}"
        );
        let mut attempted = Vec::new();
        loop {
            let next = if attempted.is_empty() {
                app.next_function(app.revision(), &[LIBRARY.into()])
            } else {
                app.next_function_after(app.revision(), &[LIBRARY.into()], &attempted)
            }
            .unwrap();
            diagnostics(&next.unavailable_images, removed, "next_function/after");
            if next.functions.is_empty() {
                break;
            }
            for f in next.functions {
                assert!(!attempted.contains(&f.id), "cursor must advance");
                attempted.push(f.id);
            }
            assert!(attempted.len() <= all_graphs.len());
        }
        let queued: std::collections::BTreeSet<_> =
            attempted.into_iter().map(|id| id.function).collect();
        if removed.is_none() {
            // Completeness skips work independently of image availability (fnNoArgs is done).
            assert!(queued.iter().any(|id| id.image.is_none()));
            assert!(queued
                .iter()
                .any(|id| id.image.as_deref() == Some(ALTERNATE)));
            pending = queued.clone();
        }
        assert_eq!(queued, readable(&pending), "queue: {removed:?}");
    }
    // Base-only control: no alternate enumeration or diagnostic; the base's original rows.
    std::fs::write(modules.join(BASE), &binaries[0]).unwrap();
    measured.as_object_mut().unwrap().remove("other_images");
    measured["functions"]
        .as_object_mut()
        .unwrap()
        .remove(&atlas_shared::nid("fnBumps"));
    fixture.write(&measured);
    let app = fixture.open();
    let list = app.function_list(app.revision(), &internals).unwrap();
    assert!(list.unavailable_images.is_empty());
    assert_eq!(
        ids(list),
        internal
            .into_iter()
            .filter(|id| id.image.is_none())
            .collect()
    );
}

#[test]
fn an_unavailable_shared_export_image_is_reported_without_owned_exports_control() {
    let fixture = Fixture::build("no-owned-exports", true, true);
    let app = fixture.open();
    assert!(fixture
        .graphs(&app)
        .iter()
        .all(|g| g.3.unavailable_images.is_empty()));
    assert!(fixture.measured["functions"]
        .as_object()
        .unwrap()
        .values()
        .all(|r| r["only_in"].is_null()));
    std::fs::remove_file(
        fixture
            .root
            .join("store/ps4/firmware/11.00/system/common/lib")
            .join(ALTERNATE),
    )
    .unwrap();
    let app = fixture.open();
    let graphs = fixture.graphs(&app);
    let unavailable = graphs
        .iter()
        .find(|g| !g.3.unavailable_images.is_empty())
        .unwrap();
    assert!(
        unavailable.3.unavailable.is_empty(),
        "no owned exports to attach an error to"
    );
    let next = app
        .next_function(app.revision(), &[LIBRARY.into()])
        .unwrap();
    assert_eq!(next.unavailable_images, unavailable.3.unavailable_images);
    assert!(!next.functions.is_empty(), "base work remains answerable");
}

#[test]
fn explicit_base_targets_attach_to_the_reading_vertex_with_unattached_controls() {
    let fixture = Fixture::build("explicit-base", true, true);
    let app = fixture.open();
    let graphs = fixture.graphs(&app);
    let export = FunctionId::in_image(LIBRARY, atlas_shared::nid("fnBumps"), "libSceTiny.sprx");
    let internal = graphs
        .iter()
        .flat_map(|g| g.3.identities.values().flatten())
        .find(|id| id.image.is_none() && id.function.starts_with("fn_"))
        .expect("base internal");
    let internal = FunctionId::in_image(LIBRARY, &internal.function, "libSceTiny.sprx");
    for target in [export, internal] {
        app.function_c(app.revision(), &target).unwrap();
        assert!(
            queue_groups_selected(graphs.clone(), Some(std::slice::from_ref(&target))).is_empty(),
            "control: the unattached explicit spelling cannot select a base vertex"
        );
        let mut attached = graphs.clone();
        app.on(LIBRARY, |wb| {
            retain_target_starts(wb, &mut attached, std::slice::from_ref(&target));
            Ok(())
        })
        .unwrap();
        let groups = queue_groups_selected(attached, Some(std::slice::from_ref(&target)));
        assert_eq!(
            groups
                .iter()
                .flatten()
                .filter(|f| f.id.function.library == target.library
                    && f.id.function.function == target.function)
                .count(),
            1
        );
        let implicit = FunctionId::base(LIBRARY, &target.function);
        let base = app
            .next_function_selected(
                app.revision(),
                &NextFunctionSelection::Functions(vec![implicit.clone()]),
                &[],
            )
            .unwrap();
        let explicit = app
            .next_function_selected(
                app.revision(),
                &NextFunctionSelection::Functions(vec![target.clone()]),
                &[],
            )
            .unwrap();
        let functions = |answer: &NextFunction| {
            answer
                .functions
                .iter()
                .map(|f| &f.id.function.function)
                .cloned()
                .collect::<Vec<_>>()
        };
        assert_eq!(functions(&explicit), functions(&base));
        assert!(explicit.not_answerable.is_empty(), "{explicit:?}");
        let both = app
            .next_function_selected(
                app.revision(),
                &NextFunctionSelection::Functions(vec![implicit, target]),
                &[],
            )
            .unwrap();
        assert_eq!(functions(&both), functions(&base));
        assert!(both.not_answerable.is_empty(), "{both:?}");
    }
    let target = FunctionId::in_image(LIBRARY, atlas_shared::nid("fnBumps"), ALTERNATE);
    app.function_c(app.revision(), &target).unwrap();
    let mut attached = graphs;
    app.on(LIBRARY, |wb| {
        retain_target_starts(wb, &mut attached, std::slice::from_ref(&target));
        Ok(())
    })
    .unwrap();
    assert!(
        queue_groups_selected(attached, Some(std::slice::from_ref(&target)))
            .iter()
            .flatten()
            .any(|f| f.id.function == target),
        "a readable shared export in another image is targetable too"
    );
}

#[test]
fn explicit_base_targets_keep_other_firmware_returns_with_unattached_and_removed_controls() {
    let root = atlas_testkit::temp::TempDir::new().unwrap();
    let library = crate::tiny::TINY;
    let image = "libSceTiny.sprx";
    let module = atlas_testkit::sce::build_ps5(
        &root.join("build"),
        &["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"],
    )
    .unwrap();
    let ps4 = atlas_testkit::sce::build(
        &root.join("build-ps4"),
        &["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"],
    )
    .unwrap();
    for (platform, firmware, module) in [
        ("ps5", "13.60", &module),
        ("ps5", "12.00", &module),
        ("ps4", "11.00", &ps4),
    ] {
        let measured = atlas_measure::ingest::ingest(
            module,
            &atlas_measure::ingest::Options {
                library: library.into(),
                firmware: Some(firmware.into()),
                source_path: Some(format!("/system/common/lib/{image}")),
                ..Default::default()
            },
        )
        .unwrap();
        let binary = root.join(format!(
            "store/{platform}/firmware/{firmware}/system/common/lib/{image}"
        ));
        std::fs::create_dir_all(binary.parent().unwrap()).unwrap();
        std::fs::copy(module, binary).unwrap();
        let directory = if firmware != "12.00" {
            root.join("measured").join(platform).join(library)
        } else {
            root.join("measured/ps5/firmware")
                .join(firmware)
                .join(library)
        };
        layout::write(
            &directory,
            &measured,
            Family::Library,
            &|_| "0".repeat(64),
            None,
        )
        .unwrap();
    }
    let mut inputs = crate::launch::Inputs::new(
        &root,
        root.join("store"),
        crate::settings::Settings::located().unwrap(),
    );
    inputs.platform = Some("ps5".into());
    inputs.firmware = Some("13.60".into());
    inputs.pinned_pages = false;
    inputs.review_cache = Some(root.join("reviews"));
    let app = App::open(inputs.clone(), None, library, "synthetic returned firmware").unwrap();
    let implicit = FunctionId::base(library, atlas_shared::nid("sceTinyTakesBuffer"));
    let explicit = FunctionId::in_image(library, &implicit.function, image);
    let libraries = [library.into()];
    for function in [&implicit, &explicit] {
        let id = ReviewFunctionId {
            platform: "ps5".into(),
            firmware: "12.00".into(),
            function: function.clone(),
        };
        let returned = vec![(
            "synthetic-pull".into(),
            id.clone(),
            "Explain the earlier firmware".into(),
        )];
        let base = app
            .next_function_run(
                &libraries,
                returned.clone(),
                &[],
                Some(std::slice::from_ref(&implicit)),
            )
            .unwrap();
        let selected = app
            .next_function_run(
                &libraries,
                returned,
                &[],
                Some(std::slice::from_ref(&explicit)),
            )
            .unwrap();
        assert_eq!(selected, base);
        assert!(selected.not_answerable.is_empty(), "{selected:?}");
        let item = selected.functions.iter().find(|f| f.id == id).unwrap();
        assert_eq!(
            item.returned,
            [FunctionReturn {
                pr: "synthetic-pull".into(),
                comment: "Explain the earlier firmware".into(),
            }]
        );
        assert!(selected.functions.iter().all(|f| f.id.firmware == "12.00"));
        let ordinary = app
            .next_function_run(
                &libraries,
                vec![],
                &[],
                Some(std::slice::from_ref(&explicit)),
            )
            .unwrap();
        assert!(
            ordinary.functions.iter().all(|f| f.id.firmware == "13.60"),
            "control: removing the return restores selected-session work"
        );
        for (platform, firmware) in [("ps5", "12.00"), ("ps4", "11.00")] {
            let unrelated = vec![(
                "synthetic-unrelated-pull".into(),
                ReviewFunctionId {
                    platform: platform.into(),
                    firmware: firmware.into(),
                    function: FunctionId::base(library, atlas_shared::nid("sceTinyTakesPath")),
                },
                "An unrelated return must not introduce earlier-firmware work".into(),
            )];
            let mut attempted = Vec::new();
            loop {
                let selected = app
                    .next_function_run(
                        &libraries,
                        unrelated.clone(),
                        &attempted,
                        Some(std::slice::from_ref(&explicit)),
                    )
                    .unwrap();
                assert!(
                    selected
                        .functions
                        .iter()
                        .all(|f| f.id.platform == "ps5" && f.id.firmware == "13.60"),
                    "an unrelated return cannot queue the target at its firmware: {selected:?}"
                );
                assert!(selected.not_answerable.is_empty(), "{selected:?}");
                if selected.functions.is_empty() {
                    break;
                }
                attempted.extend(selected.functions.into_iter().map(|f| f.id));
            }
            assert!(
                !attempted.is_empty(),
                "control: the selected-session target still contributes work"
            );
            let binary = root.join(format!(
                "store/{platform}/firmware/{firmware}/system/common/lib/{image}"
            ));
            let saved = std::fs::read(&binary).unwrap();
            std::fs::remove_file(&binary).unwrap();
            let unavailable = app
                .next_function_run(
                    &libraries,
                    unrelated.clone(),
                    &[],
                    Some(std::slice::from_ref(&explicit)),
                )
                .unwrap();
            assert!(
                unavailable.not_answerable.is_empty(),
                "foreign target copies cannot become unavailable work either: {unavailable:?}"
            );
            assert!(unavailable
                .functions
                .iter()
                .all(|f| f.id.platform == "ps5" && f.id.firmware == "13.60"));
            let whole = app
                .next_function_returned(&libraries, unrelated.clone())
                .unwrap();
            assert!(
                whole
                    .not_answerable
                    .iter()
                    .any(|f| f.id == unrelated[0].1 && !f.returned.is_empty()),
                "control: the whole-library queue retains the unavailable return: {whole:?}"
            );
            std::fs::write(&binary, saved).unwrap();
        }
    }
    inputs.firmware = Some("12.00".into());
    let returned_context = App::open(inputs, None, library, "synthetic return control").unwrap();
    let mut graphs = returned_context
        .on(library, |wb| library_graphs(library, wb))
        .unwrap();
    assert!(
        queue_groups_selected(graphs.clone(), Some(std::slice::from_ref(&explicit))).is_empty(),
        "control: an unattached explicit spelling cannot select the returned graph"
    );
    returned_context
        .on(library, |wb| {
            retain_target_starts(wb, &mut graphs, std::slice::from_ref(&explicit));
            Ok(())
        })
        .unwrap();
    assert!(queue_groups_selected(graphs, Some(&[explicit]))
        .iter()
        .flatten()
        .any(|f| { f.id.firmware == "12.00" && f.id.function == implicit }));
}

#[test]
fn foreign_target_return_cannot_hide_selected_unavailability_with_restored_measurement_control() {
    let fixture = Fixture::new("foreign return with missing selected target");
    let target = FunctionId::in_image(LIBRARY, atlas_shared::nid("fnBumps"), ALTERNATE);
    let other = fixture
        .root
        .join("measured/ps4/firmware/10.00")
        .join(LIBRARY);
    let mut earlier = fixture.measured.clone();
    earlier["image"]["firmware"] = serde_json::json!("10.00");
    // Both firmware measurements deliberately use the same synthetic binary.
    let modules = fixture.root.join("store/ps4/firmware");
    let earlier_modules = modules.join("10.00/system/common/lib");
    std::fs::create_dir_all(&earlier_modules).unwrap();
    for image in ["libSceTiny.sprx", ALTERNATE] {
        std::fs::copy(
            modules.join("11.00/system/common/lib").join(image),
            earlier_modules.join(image),
        )
        .unwrap();
    }
    layout::write(&other, &earlier, Family::Library, &|_| "0".repeat(64), None).unwrap();
    let id = ReviewFunctionId {
        platform: "ps4".into(),
        firmware: "10.00".into(),
        function: target.clone(),
    };
    let returned = vec![(
        "synthetic-pull".into(),
        id.clone(),
        "Recheck this target".into(),
    )];
    let mut missing = fixture.measured.clone();
    missing["functions"]
        .as_object_mut()
        .unwrap()
        .remove(&target.function);
    fixture.write(&missing);
    let query = || {
        fixture
            .open()
            .next_function_run(
                &[LIBRARY.into()],
                returned.clone(),
                &[],
                Some(std::slice::from_ref(&target)),
            )
            .unwrap()
    };
    let absent = query();
    assert!(
        absent
            .not_answerable
            .iter()
            .any(|f| f.id.firmware == "11.00" && f.id.function == target),
        "{absent:?}"
    );
    assert!(absent.functions.iter().any(|f| f.id == id), "{absent:?}");
    fixture.write(&fixture.measured);
    let restored = query();
    assert!(
        !restored
            .not_answerable
            .iter()
            .any(|f| f.id.firmware == "11.00" && f.id.function == target),
        "control: restoring the selected measurement removes its diagnostic: {restored:?}"
    );
}

#[test]
fn targeted_work_ignores_an_unrelated_firmware_and_refuses_bad_explicit_ids_with_controls() {
    let root = atlas_testkit::temp::TempDir::new().unwrap();
    let library = crate::tiny::TINY;
    for (name, firmware, module) in [
        (
            library,
            "13.60",
            atlas_testkit::sce::build_ps5(
                &root.join("base"),
                &["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"],
            )
            .unwrap(),
        ),
        (
            crate::tiny::TINY_CALLER,
            "12.00",
            atlas_testkit::sce::build_caller_ps5(&root.join("caller")).unwrap(),
        ),
    ] {
        let source = format!("/system/common/lib/{name}.sprx");
        let measured = atlas_measure::ingest::ingest(
            &module,
            &atlas_measure::ingest::Options {
                library: name.into(),
                firmware: Some(firmware.into()),
                source_path: Some(source.clone()),
                ..Default::default()
            },
        )
        .unwrap();
        let image = root.join(format!("store/ps5/firmware/{firmware}{}", source));
        std::fs::create_dir_all(image.parent().unwrap()).unwrap();
        std::fs::copy(module, image).unwrap();
        layout::write(
            &root.join("measured/ps5").join(name),
            &measured,
            Family::Library,
            &|_| "0".repeat(64),
            None,
        )
        .unwrap();
    }
    let mut inputs = crate::launch::Inputs::new(
        &root,
        root.join("store"),
        crate::settings::Settings::located().unwrap(),
    );
    inputs.platform = Some("ps5".into());
    inputs.firmware = Some("13.60".into());
    inputs.pinned_pages = false;
    inputs.review_cache = Some(root.join("reviews"));
    let app = App::open(inputs.clone(), None, library, "synthetic selected firmware").unwrap();
    let target = FunctionId::base(library, atlas_shared::nid("sceTinyTakesBuffer"));
    let query = NextFunctionSelection::Functions(vec![target.clone()]);
    assert!(
        app.next_function(app.revision(), &[crate::tiny::TINY_CALLER.into()])
            .is_err(),
        "control: the unrelated library really is unavailable at the selected firmware"
    );
    let next = app
        .next_function_selected(app.revision(), &query, &[])
        .unwrap();
    assert!(!next.functions.is_empty());
    assert!(next.not_answerable.is_empty());
    assert!(next.unavailable_images.is_empty());
    for bad in [
        FunctionId::base(library, "fn_not_hex"),
        FunctionId::base(library, "fn_ffffffff"),
        FunctionId::base(library, "unknown_nid"),
        FunctionId::base("libSceAbsent", &target.function),
        FunctionId::in_image(library, &target.function, "absent.sprx"),
    ] {
        let why = app
            .next_function_selected(
                app.revision(),
                &NextFunctionSelection::Functions(vec![target.clone(), bad.clone()]),
                &[],
            )
            .unwrap_err()
            .to_string();
        assert!(why.contains("functions[2]"), "{why}");
        assert!(
            why.contains(&bad.library) && why.contains(&bad.function),
            "{why}"
        );
        assert!(!why.contains("target is not exported"), "{why}");
    }
    assert!(
        !app.next_function_selected(app.revision(), &query, &[])
            .unwrap()
            .functions
            .is_empty(),
        "control: removing the invalid entry allows the valid target"
    );
    // Reverse the selection: Caller is measured at 12.00 and calls Tiny, which is only
    // measured at 13.60. The reached library is unavailable rather than aborting the queue.
    inputs.firmware = Some("12.00".into());
    let app = App::open(
        inputs.clone(),
        None,
        crate::tiny::TINY_CALLER,
        "synthetic missing callee firmware",
    )
    .unwrap();
    let target = FunctionId::base(
        crate::tiny::TINY_CALLER,
        atlas_shared::nid(crate::tiny::SET_CALLER),
    );
    let next = app
        .next_function_selected(
            app.revision(),
            &NextFunctionSelection::Functions(vec![target.clone()]),
            &[],
        )
        .unwrap();
    assert!(!next.functions.is_empty(), "{next:?}");
    assert!(
        next.not_answerable
            .iter()
            .any(|f| f.id.function.library == library
                && f.id.platform == "ps5"
                && f.id.firmware == "12.00"
                && f.reason.contains("not measured at")),
        "{next:?}"
    );
    // The dependency remains part of the project when only PS4 measures it. A PS5
    // call must retain an unavailable PS5 identity, never open the PS4 graph as work.
    let module = atlas_testkit::sce::build(&root.join("ps4-only"), &[]).unwrap();
    let measured = atlas_measure::ingest::ingest(
        &module,
        &atlas_measure::ingest::Options {
            library: library.into(),
            firmware: Some("11.00".into()),
            source_path: Some("/system/common/lib/libSceTiny.sprx".into()),
            ..Default::default()
        },
    )
    .unwrap();
    layout::write(
        &root.join("measured/ps4").join(library),
        &measured,
        Family::Library,
        &|_| "0".repeat(64),
        None,
    )
    .unwrap();
    std::fs::rename(
        root.join("measured/ps5").join(library),
        root.join("held-ps5-measurement"),
    )
    .unwrap();
    let app = App::open(
        inputs,
        None,
        crate::tiny::TINY_CALLER,
        "synthetic missing callee platform",
    )
    .unwrap();
    let next = app
        .next_function_selected(
            app.revision(),
            &NextFunctionSelection::Functions(vec![target]),
            &[],
        )
        .unwrap();
    assert!(!next.functions.is_empty(), "{next:?}");
    assert!(
        next.not_answerable
            .iter()
            .any(|f| f.id.function.library == library
                && f.id.platform == "ps5"
                && f.id.firmware == "12.00"),
        "{next:?}"
    );
    assert!(next.functions.iter().all(|f| f.id.platform == "ps5"));
}
