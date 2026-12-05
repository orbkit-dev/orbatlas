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
        Self::with_base_index(case, false)
    }

    fn with_base_index(case: &str, with_index: bool) -> Self {
        let root = std::env::temp_dir().join(format!("atlas-queue-{case}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        // The base adds versioned functions, shifting later starts. The base's
        // unwind index is absent, so only its foreign exports are navigable graph vertices.
        let base = atlas_testkit::sce::build(
            &root.join("base-build"),
            &[
                "-DTINY_VERSIONS",
                "-DTINY_VERSIONS_NEWER",
                "-fasynchronous-unwind-tables",
                "-Wl,--eh-frame-hdr",
            ],
        )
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
fn alternate_export_code_and_completeness_use_its_own_image_with_resolution_control() {
    let fixture = Fixture::new("export-image");
    let app = fixture.open();
    let at = app.revision();
    let complete = function("fnNoArgs");
    let pending = function("fnBumps");
    assert_eq!(
        fixture.measured["functions"][&complete.function]["only_in"],
        ALTERNATE
    );
    let c = app.function_c(at, &complete).unwrap();
    assert_eq!(c.image.as_deref(), Some(ALTERNATE));
    let listing = app.listing(at, &complete).unwrap();
    assert_eq!(listing.image.as_deref(), Some(ALTERNATE));
    assert!(listing
        .lines
        .iter()
        .any(|line| line.address == Some(c.address)));
    let reading = app.reading(at, &complete).unwrap();
    assert_eq!(reading.image, ALTERNATE);
    assert_eq!(reading.address, c.address);
    assert!(reading.complete(), "{reading:?}");
    let reading = app.reading(at, &pending).unwrap();
    assert_eq!(reading.image, ALTERNATE);
    assert!(!reading.complete(), "{reading:?}");
    let next = app.next_function(at, &[LIBRARY.into()]).unwrap();
    assert_eq!(next.functions.len(), 1);
    assert_eq!(next.functions[0].id.function, pending);
    assert_eq!(
        app.function_c(at, &pending).unwrap().image.as_deref(),
        Some(ALTERNATE)
    );

    // Control: take only_in resolution away. Both real APIs now read the base image;
    // the complete tiny export no longer has the reading proven above.
    let mut broken = fixture.measured.clone();
    broken["functions"][&complete.function]
        .as_object_mut()
        .unwrap()
        .remove("only_in");
    fixture.write(&broken);
    let broken = fixture.open();
    assert!(!broken
        .function_c(broken.revision(), &complete)
        .is_ok_and(|c| c.image.as_deref() == Some(ALTERNATE)));
    let expected = app.reading(at, &complete).unwrap();
    assert!(!broken
        .reading(broken.revision(), &complete)
        .is_ok_and(|r| r == expected));
}

#[test]
fn alternate_internal_collision_never_reads_base_c_with_eligibility_control() {
    let fixture = Fixture::new("internal-collision");
    let app = fixture.open();
    let graphs = fixture.graphs(&app);
    let base = graphs.iter().find(|g| !g.3.graph_only_internals).unwrap();
    let alternate = graphs.iter().find(|g| g.3.graph_only_internals).unwrap();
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
    // The queue only decompiled the two alternate exports, never the base collision.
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
        graph.graph_only_internals = false;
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
        .reading(app.revision(), &function("fnNoArgs"))
        .unwrap()
        .complete());
    assert!(app
        .next_function(app.revision(), &[LIBRARY.into()])
        .unwrap()
        .functions
        .is_empty());
    let mut broken = fixture.graphs(&app);
    assert!(broken
        .iter()
        .any(|g| g.3.graph_only_internals && g.3.nodes.keys().any(|a| !g.3.exports.contains(a))));
    // Control: make the alternate internals answerable again. Their real reading refuses,
    // so the old queue stalls despite the export being complete.
    for (_, _, _, graph) in &mut broken {
        graph.graph_only_internals = false;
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
    let base = graphs.iter().find(|g| !g.3.graph_only_internals).unwrap();
    let alternate = graphs.iter().find(|g| g.3.graph_only_internals).unwrap();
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
        graph.graph_only_internals = false;
    }
    assert_eq!(count(queue_groups(broken)), 2);
}
