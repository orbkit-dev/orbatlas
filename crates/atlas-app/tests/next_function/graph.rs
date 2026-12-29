// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

use super::*;
fn graph(edges: &[(u64, u64)], exports: &[u64]) -> FunctionGraph {
    FunctionGraph {
        exports: exports.iter().copied().collect(),
        nodes: (1..=4)
            .map(|a| {
                (
                    a,
                    if exports.contains(&a) {
                        format!("nid{a}")
                    } else {
                        format!("fn_{a:x}")
                    },
                )
            })
            .collect(),
        edges: edges.iter().fold(BTreeMap::new(), |mut m, &(a, b)| {
            m.entry(a).or_default().insert(b);
            m
        }),
        ..Default::default()
    }
}
#[test]
fn scanned_starts_exclude_import_stubs_with_a_planted_stub_control() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let path = atlas_testkit::sce::build_caller(&dir).unwrap();
    let raw = std::fs::read(path).unwrap();
    let elf = atlas_image::sce::unwrap_self(raw).unwrap();
    let image = std::sync::Arc::new(atlas_image::image::Image::read(elf.clone()).unwrap());
    let mut graph = FunctionGraph::read(
        &elf,
        &image,
        &crate::reading::Evidence::read(&elf, &image).unwrap(),
    )
    .unwrap();
    let stub = *image
        .plt()
        .keys()
        .next()
        .expect("synthetic caller has imports");
    let only_functions = |graph: &FunctionGraph| {
        graph
            .nodes
            .keys()
            .all(|a| image.exports().contains_key(a) || image.unexported(*a).is_some())
    };
    assert!(only_functions(&graph));
    assert!(!graph.nodes.contains_key(&stub));
    graph.nodes.insert(stub, format!("fn_{stub:x}"));
    assert!(!only_functions(&graph));
}

/// ATL-107.66: the queue's edges and the callers' list hold a conditional jump to another
/// function's start, never one inside a function, into the middle of one, or back to its own start.
#[test]
fn a_conditional_jump_to_a_start_is_an_edge_with_and_without_unwind_bounds() {
    use atlas_image::callsites::Class;
    let own = "sceTinyConditionalTail";
    for plain in [false, true] {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let (flags, also): (&[&str], &[&str]) = if plain {
            (
                &[
                    "-DTINY_CONDITIONAL_TAIL",
                    "-DTINY_CONDITIONAL_PLAIN",
                    "-fno-asynchronous-unwind-tables",
                    "-fno-unwind-tables",
                ],
                &[own, "sceTinyConditionalCallee"],
            )
        } else {
            (
                &[
                    "-DTINY_CONDITIONAL_TAIL",
                    "-fasynchronous-unwind-tables",
                    "-Wl,--eh-frame-hdr",
                ],
                &[own],
            )
        };
        let path = atlas_testkit::sce::build_exporting(&dir, flags, also).unwrap();
        let elf = atlas_image::sce::unwrap_self(std::fs::read(path).unwrap()).unwrap();
        let image = std::sync::Arc::new(atlas_image::image::Image::read(elf.clone()).unwrap());
        let evidence = crate::reading::Evidence::read(&elf, &image).unwrap();
        assert_eq!(evidence.functions.is_empty(), plain);
        let start = image.export_address(&atlas_shared::nid(own)).unwrap();
        let from_own: Vec<_> = evidence
            .calls
            .iter()
            .filter(|c| (start..start + 0x20).contains(&c.at))
            .collect();
        let [site] = from_own[..] else {
            panic!("one jump leaves for a start: {from_own:?}")
        };
        assert_eq!(site.class, Class::Tail);
        assert!(evidence.sites_to(site.target).any(|s| s == site));
        assert_eq!(evidence.sites_to(start).count(), 0);
        let mut graph = FunctionGraph::read(&elf, &image, &evidence).unwrap();
        if plain {
            assert_eq!(graph.direct_callers[&site.target], 1);
            assert_eq!(graph.direct_callers[&start], 0);
            continue;
        }
        assert_eq!(graph.edges[&start], BTreeSet::from([site.target]));
        // As an export of its own the callee is ordered by the edge alone.
        graph.exports.insert(site.target);
        let depth = |g: &FunctionGraph, at: u64| {
            let groups = g.groups();
            groups.iter().find(|(_, _, g)| g.contains(&at)).unwrap().1
        };
        assert!(depth(&graph, site.target) < depth(&graph, start));
        // Control: without the edge neither waits for the other.
        graph.edges.remove(&start);
        assert_eq!(depth(&graph, site.target), depth(&graph, start));
    }
}

#[test]
fn scanned_exports_keep_their_library_with_an_owner_removal_control() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let path = atlas_testkit::sce::build_caller(&dir).unwrap();
    let elf = atlas_image::sce::unwrap_self(std::fs::read(path).unwrap()).unwrap();
    let image = std::sync::Arc::new(atlas_image::image::Image::read(elf.clone()).unwrap());
    let mut graph = FunctionGraph::read(
        &elf,
        &image,
        &crate::reading::Evidence::read(&elf, &image).unwrap(),
    )
    .unwrap();
    let key = (
        "libSceTinyCaller".to_string(),
        atlas_shared::nid("sceTinyCallerRetries"),
    );
    let address = image.export_address(&key.1).unwrap();
    let owns_export = |g: &FunctionGraph| g.export_ids.get(&key) == Some(&address);
    assert!(owns_export(&graph));
    // A NID with its library stripped or replaced cannot identify this export.
    graph.export_ids.remove(&key);
    graph
        .export_ids
        .insert(("foreign".into(), key.1.clone()), address);
    assert!(!owns_export(&graph));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn leaves_before_callers_and_address_order_with_edge_removal_control() {
    let expected = vec![vec![2], vec![4], vec![3], vec![1]];
    assert_eq!(
        graph(&[(1, 3), (3, 4)], &[])
            .groups()
            .into_iter()
            .map(|(_, _, g)| g)
            .collect::<Vec<_>>(),
        expected
    );
    assert_ne!(
        graph(&[], &[])
            .groups()
            .into_iter()
            .map(|(_, _, g)| g)
            .collect::<Vec<_>>(),
        expected
    );
    assert_ne!(
        graph(&[(1, 3)], &[])
            .groups()
            .into_iter()
            .map(|(_, _, g)| g)
            .collect::<Vec<_>>(),
        expected
    );
    assert_eq!(
        graph(&[(3, 4), (1, 3)], &[])
            .groups()
            .into_iter()
            .map(|(_, _, g)| g)
            .collect::<Vec<_>>(),
        expected
    );
}
#[test]
fn mutual_recursion_is_one_group_with_broken_cycle_control() {
    let expected = vec![vec![1, 2], vec![3], vec![4]];
    assert_eq!(
        graph(&[(1, 2), (2, 1)], &[])
            .groups()
            .into_iter()
            .map(|(_, _, g)| g)
            .collect::<Vec<_>>(),
        expected
    );
    assert_ne!(
        graph(&[(1, 2)], &[])
            .groups()
            .into_iter()
            .map(|(_, _, g)| g)
            .collect::<Vec<_>>(),
        expected
    );
    assert_eq!(
        graph(&[(1, 1)], &[])
            .groups()
            .into_iter()
            .map(|(_, _, g)| g)
            .collect::<Vec<_>>(),
        graph(&[], &[])
            .groups()
            .into_iter()
            .map(|(_, _, g)| g)
            .collect::<Vec<_>>()
    );
}
#[test]
fn a_mixed_cycle_stays_together_in_the_export_phase_with_classification_control() {
    let groups = |exports: &[u64]| {
        graph(&[(1, 2), (2, 1)], exports)
            .groups()
            .into_iter()
            .map(|(_, _, g)| g)
            .collect::<Vec<_>>()
    };
    let expected = vec![vec![3], vec![4], vec![1, 2]];
    assert_eq!(groups(&[1]), expected);
    assert_ne!(groups(&[]), expected);
}

#[test]
fn exports_last_even_when_their_addresses_sort_first_with_export_control() {
    let expected = vec![vec![3], vec![4], vec![2], vec![1]];
    assert_eq!(
        graph(&[(1, 2)], &[1, 2])
            .groups()
            .into_iter()
            .map(|(_, _, g)| g)
            .collect::<Vec<_>>(),
        expected
    );
    assert_ne!(
        graph(&[(1, 2)], &[])
            .groups()
            .into_iter()
            .map(|(_, _, g)| g)
            .collect::<Vec<_>>(),
        expected
    );
}
