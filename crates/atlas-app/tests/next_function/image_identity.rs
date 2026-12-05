// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Real C and reading queries: no completeness substitute can hide image resolution failures.
use super::*;
use atlas_api::Atlas;
use atlas_format::layout::{self, Family};

const LIBRARY: &str = "libSceTinySys";
const ALTERNATE: &str = "libSceTiny_sys.sprx";

struct Fixture {
    root: std::path::PathBuf,
    measured: serde_json::Value,
}

impl Fixture {
    fn new(case: &str) -> Self {
        Self::build(case, false, false)
    }

    fn with_base_index(case: &str, with_index: bool) -> Self {
        Self::build(case, with_index, false)
    }

    fn build(case: &str, with_index: bool, base_owned: bool) -> Self {
        let root = std::env::temp_dir().join(format!("atlas-queue-{case}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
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
        App::opened(inputs, None, None, "synthetic queue images").unwrap()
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

fn function(name: &str) -> FunctionId {
    FunctionId {
        library: LIBRARY.into(),
        function: atlas_shared::nid(name),
    }
}

#[test]
fn alternate_exports_are_graph_only_and_never_read_for_completeness_with_control() {
    let fixture = Fixture::new("export-image");
    let app = fixture.open();
    let next = app
        .next_function(app.revision(), &[LIBRARY.into()])
        .unwrap();
    assert!(next.functions.is_empty());
    // Even pending alternate exports cannot stall exhaustion. No completeness query is made.
    let graphs = fixture.graphs(&app);
    assert!(next_pending(queue_groups(graphs.clone()), |_| panic!(
        "graph-only reading"
    ))
    .functions
    .is_empty());
    app.on(LIBRARY, |wb| {
        for record in fixture.measured["functions"].as_object().unwrap().values() {
            let at =
                atlas_format::conventions::address(record["address"].as_str().unwrap()).unwrap();
            assert!(wb
                .code
                .as_ref()
                .unwrap()
                .decompiled(&wb.session, at)
                .is_none());
        }
        Ok(())
    })
    .unwrap();
    // Control: restoring alternate eligibility asks the real API to read base-image C and
    // leaves this work pending. This is the old queue stall.
    let mut broken = graphs;
    for (_, _, _, graph) in &mut broken {
        graph.graph_only = false;
    }
    let broken = next_pending(queue_groups(broken), |f| {
        app.reading(app.revision(), &f.function)
    });
    assert!(!broken.functions.is_empty());
}

#[test]
fn returned_alternate_exports_and_internals_are_reported_with_comments_and_list_control() {
    let fixture = Fixture::new("returned-unanswerable");
    let app = fixture.open();
    let graphs = fixture.graphs(&app);
    let alternate = graphs.iter().find(|g| g.3.graph_only).unwrap();
    let internal = alternate
        .3
        .nodes
        .iter()
        .find(|(at, _)| !alternate.3.exports.contains(at))
        .unwrap()
        .1;
    for function in [
        function("fnBumps"),
        FunctionId {
            library: LIBRARY.into(),
            function: internal.clone(),
        },
    ] {
        let id = ReviewFunctionId {
            platform: "ps4".into(),
            firmware: "11.00".into(),
            function,
        };
        let next = app
            .next_function_returned(
                &[LIBRARY.into()],
                vec![(
                    "synthetic-pull".into(),
                    id.clone(),
                    "Explain this returned function".into(),
                )],
            )
            .unwrap();
        assert!(next.functions.is_empty());
        let preserved = |next: &NextFunction| {
            next.not_answerable.iter().any(|f| {
                f.id == id
                    && f.returned
                        == vec![FunctionReturn {
                            pr: "synthetic-pull".into(),
                            comment: "Explain this returned function".into(),
                        }]
                    && f.reason.contains("image identity")
                    && f.reason.contains("base image")
            })
        };
        assert!(preserved(&next));
        // Control: dropping the list silently loses the owner's returned work.
        let mut broken = next;
        broken.not_answerable.clear();
        assert!(!preserved(&broken));
    }
}

#[test]
fn alternate_internal_collision_never_reads_base_c_with_eligibility_control() {
    let fixture = Fixture::new("internal-collision");
    let app = fixture.open();
    let graphs = fixture.graphs(&app);
    let base = graphs.iter().find(|g| !g.3.graph_only).unwrap();
    let alternate = graphs.iter().find(|g| g.3.graph_only).unwrap();
    let base_names =
        atlas_testkit::sce::functions(&fixture.root.join("base-build/tiny.so")).unwrap();
    let alternate_names =
        atlas_testkit::sce::functions(&fixture.root.join("alternate-build/tiny.so")).unwrap();
    let collision = alternate
        .3
        .nodes
        .keys()
        .find(|at| {
            !alternate.3.exports.contains(at)
                && base.3.nodes.contains_key(at)
                && base_names.iter().any(|(name, address)| {
                    address == *at
                        && alternate_names
                            .iter()
                            .any(|(other, other_address)| other_address == *at && other != name)
                })
        })
        .copied()
        .unwrap_or_else(|| {
            panic!(
                "expected a collision: base {:?}, alternate {:?}",
                base.3.nodes, alternate.3.nodes
            )
        });
    assert_ne!(base.3.nodes[&collision], alternate.3.nodes[&collision]);
    let id = FunctionId {
        library: LIBRARY.into(),
        function: format!("fn_{collision:x}"),
    };
    // The real API cannot open this internal in the alternate image.
    assert!(app.function_c(app.revision(), &id).is_err());
    let next = app
        .next_function(app.revision(), &[LIBRARY.into()])
        .unwrap();
    assert!(next.functions.iter().all(|f| f.id.function != id));
    // The queue never decompiled the base collision for alternate work.
    app.on(LIBRARY, |wb| {
        let code = wb.code.as_ref().unwrap();
        assert!(code.decompiled(&wb.session, collision).is_none());
        Ok(())
    })
    .unwrap();

    // Control: restore the old eligibility on the same scanned graph. Use the actual reading
    // API: the unopenable fn_ identity is now pending and precedes the valid export.
    let mut broken = graphs;
    for (_, _, _, graph) in &mut broken {
        graph.graph_only = false;
    }
    let broken = next_pending(queue_groups(broken), |f| {
        app.reading(app.revision(), &f.function)
    });
    assert_ne!(broken, next);
    assert!(broken
        .functions
        .iter()
        .all(|f| f.id.function.function.starts_with("fn_")));
}

#[test]
fn graph_only_pending_internals_do_not_stall_exhaustion_with_eligibility_control() {
    let mut fixture = Fixture::new("internal-exhaustion");
    // Keep only the export with complete real C. The other exports remain graph vertices.
    fixture.measured["functions"]
        .as_object_mut()
        .unwrap()
        .retain(|nid, _| *nid == function("fnNoArgs").function);
    fixture.write(&fixture.measured);
    let app = fixture.open();
    assert!(app
        .next_function(app.revision(), &[LIBRARY.into()])
        .unwrap()
        .functions
        .is_empty());
    let mut broken = fixture.graphs(&app);
    assert!(broken
        .iter()
        .any(|g| g.3.graph_only && g.3.nodes.keys().any(|a| !g.3.exports.contains(a))));
    // Control: make the alternate internals answerable again. Their real reading refuses,
    // so the old queue stalls despite the export being complete.
    for (_, _, _, graph) in &mut broken {
        graph.graph_only = false;
    }
    let broken = next_pending(queue_groups(broken), |f| {
        app.reading(app.revision(), &f.function)
    });
    assert!(!broken.functions.is_empty());
    assert!(broken
        .functions
        .iter()
        .all(|f| f.id.function.function.starts_with("fn_")));
}

#[test]
fn base_internal_at_an_alternate_internal_address_keeps_its_identity_with_control() {
    let fixture = Fixture::with_base_index("base-internal-collision", true);
    let app = fixture.open();
    let graphs = fixture.graphs(&app);
    let base = graphs.iter().find(|g| !g.3.graph_only).unwrap();
    let alternate = graphs.iter().find(|g| g.3.graph_only).unwrap();
    let base_names =
        atlas_testkit::sce::functions(&fixture.root.join("base-build/tiny.so")).unwrap();
    let alternate_names =
        atlas_testkit::sce::functions(&fixture.root.join("alternate-build/tiny.so")).unwrap();
    let address = base
        .3
        .nodes
        .keys()
        .find(|at| {
            !base.3.exports.contains(at)
                && alternate.3.nodes.contains_key(at)
                && !alternate.3.exports.contains(at)
                && base_names.iter().any(|(name, address)| {
                    address == *at
                        && alternate_names
                            .iter()
                            .any(|(other, other_address)| other_address == *at && other != name)
                })
        })
        .copied()
        .expect("different internals share an address in the two synthetic builds");
    let id = FunctionId {
        library: LIBRARY.into(),
        function: format!("fn_{address:x}"),
    };
    let count = |groups: Vec<Vec<NextFunctionItem>>| {
        groups
            .iter()
            .flatten()
            .filter(|f| f.id.function == id)
            .count()
    };
    assert_eq!(count(queue_groups(graphs.clone())), 1);
    let c = app.function_c(app.revision(), &id).unwrap();
    assert_eq!(c.address, address);
    assert_eq!(c.image.as_deref(), Some("libSceTiny.sprx"));
    assert_eq!(
        app.reading(app.revision(), &id).unwrap().image,
        "libSceTiny.sprx"
    );
    let next = app
        .next_function(app.revision(), &[LIBRARY.into()])
        .unwrap();
    assert!(!next.functions.is_empty());
    for f in next.functions {
        let c = app.function_c(app.revision(), &f.id.function).unwrap();
        assert_eq!(c.image.as_deref(), Some("libSceTiny.sprx"));
        assert!(base.3.nodes.contains_key(&c.address));
    }
    // Control: restoring alternate internal identities schedules the same base fn_ identity
    // twice. Its real reading above is base C, so it cannot stand for the alternate vertex.
    let mut broken = graphs;
    for (_, _, _, graph) in &mut broken {
        graph.graph_only = false;
    }
    assert_eq!(count(queue_groups(broken)), 2);
}

#[test]
fn model_edit_of_base_function_completes_reading_and_advances_queue_with_other_image_control() {
    use atlas_api::{Command, Edit, Source};
    let fixture = Fixture::build("base-model-edit", false, true);
    let mut app = fixture.open();
    let function = function("fnBumps");
    let libraries = [LIBRARY.into()];
    let before = app.reading(app.revision(), &function).unwrap();
    assert!(!before.complete(), "{before:?}");
    assert_eq!(before.image, "libSceTiny.sprx");
    assert_eq!(
        app.next_function(app.revision(), &libraries)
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
        .next_function(app.revision(), &libraries)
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
        .next_function(saved.revision(), &libraries)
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
            .next_function(broken.revision(), &libraries)
            .unwrap()
            .functions[0]
            .id
            .function,
        function
    );
}

#[test]
fn submission_refuses_alternate_image_identity_before_editing_with_base_control() {
    use atlas_api::{Edit, SubmitFunction, SubmitRefusal};
    let mut fixture = Fixture::build("submit-image", true, true);
    let function = function("fnNoArgs");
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
    assert!(why.to_string().contains("image identity"));
    assert_eq!(app.revision(), at);
    // Control: the same export in the base image reaches the completeness gate.
    fixture.write(&base);
    let mut app = fixture.open();
    assert!(matches!(
        app.submit_function(ask(&app)),
        Err(SubmitRefusal::Items { .. })
    ));
}
