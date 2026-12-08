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
