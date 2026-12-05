// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

use super::*;

#[test]
fn alternate_image_exports_remain_measured_graph_vertices_with_eligibility_controls() {
    use atlas_format::layout::{self, Family};
    const ALTERNATE: &str = "libSceTiny_sys.sprx";
    let dir = std::env::temp_dir().join(format!("atlas-queue-images-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let base = atlas_testkit::sce::build_exporting(
        &dir.join("base-build"),
        &["-DTINY_VERSIONS"],
        &["sceTinyGrows"],
    )
    .unwrap();
    for (case, library) in [("elsewhere", "libSceTinySys"), ("mixed", "libSceTiny")] {
        let root = dir.join(case);
        let alternate = atlas_testkit::sce::build_exporting_as(
            &root.join("build"),
            &["-DTINY_VERSIONS", "-DTINY_VERSIONS_NEWER"],
            &["sceTinyGrows", "sceTinyAddedLater"],
            library,
        )
        .unwrap();
        let store = root.join("store");
        let modules = store.join("ps4/firmware/11.00/system/common/lib");
        std::fs::create_dir_all(&modules).unwrap();
        let base_path = modules.join("libSceTiny.sprx");
        let alternate_path = modules.join(ALTERNATE);
        std::fs::copy(&base, &base_path).unwrap();
        std::fs::copy(&alternate, &alternate_path).unwrap();
        let measured = atlas_measure::ingest::ingest(
            &base_path,
            &atlas_measure::ingest::Options {
                library: library.into(),
                system_images: vec![alternate_path],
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
        let mut inputs = crate::launch::Inputs::new(
            &root,
            &store,
            crate::settings::Settings::located().unwrap(),
        );
        inputs.pinned_pages = false;
        let app = App::opened(inputs, None, None, "synthetic alternate images").unwrap();
        let graphs = app.on(library, |wb| library_graphs(library, wb)).unwrap();
        let base_digest = atlas_shared::sha256(&std::fs::read(&base).unwrap());
        let alternate_digest = atlas_shared::sha256(&std::fs::read(&alternate).unwrap());
        assert_eq!(graphs.len(), 2);
        for (nid, record) in measured["functions"].as_object().unwrap() {
            let expected = if record["only_in"] == ALTERNATE {
                &alternate_digest
            } else {
                &base_digest
            };
            let owners: Vec<_> = graphs
                .iter()
                .filter(|(_, _, _, g)| g.export_ids.contains_key(&(library.into(), nid.clone())))
                .collect();
            assert_eq!(
                owners.len(),
                1,
                "{case}: each export has exactly its measured image"
            );
            assert_eq!(&owners[0].3.image, expected);
            assert_eq!(
                owners[0].3.export_ids[&(library.into(), nid.clone())],
                atlas_format::conventions::address(record["address"].as_str().unwrap()).unwrap()
            );
            let id = ReviewFunctionId {
                platform: "ps4".into(),
                firmware: "11.00".into(),
                function: FunctionId {
                    library: library.into(),
                    function: nid.clone(),
                },
            };
            // Let the ordinary scheduler pass all other work, so it must reach this export.
            let pending = |f: &ReviewFunctionId| {
                if *f == id {
                    Err(refused("synthetic pending export"))
                } else {
                    Ok(atlas_api::Reading {
                        function: f.function.clone(),
                        image: "synthetic.sprx".into(),
                        address: 0,
                        items: Vec::new(),
                    })
                }
            };
            let next = next_pending(queue_groups(graphs.clone()), pending);
            let is_alternate = expected == &alternate_digest;
            assert_eq!(
                next.functions.iter().any(|f| f.id == id),
                !is_alternate,
                "{case}: {nid}"
            );
            let returned = vec![(
                "synthetic-pull".into(),
                id.clone(),
                "Explain this export".into(),
            )];
            let next = app
                .next_function_returned(&[library.into()], returned)
                .unwrap();
            let reported: Vec<_> = if is_alternate {
                next.not_answerable
                    .iter()
                    .map(|f| (&f.id, &f.returned))
                    .collect()
            } else {
                next.functions
                    .iter()
                    .map(|f| (&f.id, &f.returned))
                    .collect()
            };
            assert!(reported.iter().any(|(function, returned)| {
                **function == id
                    && **returned
                        == vec![FunctionReturn {
                            pr: "synthetic-pull".into(),
                            comment: "Explain this export".into(),
                        }]
            }));
            if expected == &alternate_digest {
                // Control: reproduce the base-only scan. Ordinary work loses this export,
                // and attaching its return refuses instead of finding its recursion group.
                let base_only: Vec<_> = graphs
                    .iter()
                    .filter(|(_, _, _, g)| g.image == base_digest)
                    .cloned()
                    .collect();
                let mut broken = queue_groups(base_only);
                assert!(next_pending(broken.clone(), pending).functions.is_empty());
                assert!(attach_returns(
                    &mut broken,
                    [(
                        id,
                        vec![FunctionReturn {
                            pr: "synthetic-pull".into(),
                            comment: "Explain this export".into(),
                        }]
                    )]
                    .into(),
                )
                .is_err());
            }
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}
