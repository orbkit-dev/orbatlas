// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

use super::*;
use crate::xrefs::FunctionGraph;
fn image(library: &str, platform: &str, firmware: &str) -> LibraryGraph {
    (
        library.into(),
        platform.into(),
        firmware.into(),
        FunctionGraph {
            image: library.into(),
            identities: [
                (1, vec![FunctionId::base(library, "fn_1")]),
                (2, vec![FunctionId::base(library, "nid")]),
            ]
            .into(),
            export_ids: [((library.into(), "nid".into()), 2)].into(),
            nodes: [(1, "fn_1".into()), (2, "nid".into())].into(),
            exports: [2].into(),
            edges: [(2, [1].into())].into(),
            ..Default::default()
        },
    )
}
#[test]
fn reached_unavailable_returns_keep_metadata_with_whole_library_and_restored_binary_controls() {
    use atlas_format::layout::{self, Family};
    let root = atlas_testkit::temp::TempDir::new().unwrap();
    let libraries = vec![crate::tiny::TINY_CALLER.into(), crate::tiny::TINY.into()];
    let modules = root.join("store/ps4/firmware/11.00/system/common/lib");
    std::fs::create_dir_all(&modules).unwrap();
    for (library, module) in [
        (
            crate::tiny::TINY,
            atlas_testkit::sce::build(&root.join("callee"), &[]).unwrap(),
        ),
        (
            crate::tiny::TINY_CALLER,
            atlas_testkit::sce::build_caller(&root.join("caller")).unwrap(),
        ),
    ] {
        let image = modules.join(format!("{library}.sprx"));
        std::fs::copy(module, &image).unwrap();
        let measured = atlas_measure::ingest::ingest(
            &image,
            &atlas_measure::ingest::Options {
                library: library.into(),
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
    }
    let mut inputs = crate::launch::Inputs::new(
        &root,
        root.join("store"),
        crate::settings::Settings::located().unwrap(),
    );
    inputs.pinned_pages = false;
    inputs.review_cache = Some(root.join("reviews"));
    let open = || {
        App::open(
            inputs.clone(),
            None,
            crate::tiny::TINY_CALLER,
            "synthetic unavailable callee return",
        )
        .unwrap()
    };
    let target = FunctionId::base(
        crate::tiny::TINY_CALLER,
        atlas_shared::nid(crate::tiny::SET_CALLER),
    );
    let id = ReviewFunctionId {
        platform: "ps4".into(),
        firmware: "11.00".into(),
        function: FunctionId::base(crate::tiny::TINY, atlas_shared::nid("sceTinyTakesPath")),
    };
    let unrelated = ReviewFunctionId {
        function: FunctionId::base(crate::tiny::TINY, atlas_shared::nid("sceTinyTakesBuffer")),
        ..id.clone()
    };
    let metadata = vec![FunctionReturn {
        pr: "synthetic-callee-pull".into(),
        comment: "Explain the returned path handling".into(),
    }];
    let returned = vec![
        (
            metadata[0].pr.clone(),
            id.clone(),
            metadata[0].comment.clone(),
        ),
        (
            "synthetic-unrelated-pull".into(),
            unrelated.clone(),
            "Unrelated owner comment".into(),
        ),
    ];
    let binary = modules.join(format!("{}.sprx", crate::tiny::TINY));
    let saved = std::fs::read(&binary).unwrap();
    std::fs::remove_file(&binary).unwrap();
    let app = open();
    // Whole-library control: the same unavailable identity already retains the return.
    let whole = app
        .next_function_returned(&libraries, returned.clone())
        .unwrap();
    let expected = whole.not_answerable.iter().find(|f| f.id == id).unwrap();
    assert_eq!(expected.returned, metadata);
    assert!(expected.reason.contains("libSceTiny.sprx"), "{expected:?}");
    assert!(whole.not_answerable.iter().any(|f| f.id == unrelated));
    assert_eq!(whole.counts.returned, 2);
    let selected = app
        .next_function_run(
            &libraries,
            returned.clone(),
            &[],
            Some(std::slice::from_ref(&target)),
        )
        .unwrap();
    assert_eq!(
        selected.not_answerable.iter().find(|f| f.id == id),
        Some(expected)
    );
    assert!(!selected.not_answerable.iter().any(|f| f.id == unrelated));
    assert!(!selected.functions.iter().any(|f| f.id == id));
    assert_eq!(
        selected.counts.returned, 1,
        "unrelated returns are outside the selected count"
    );
    assert!(selected.functions.iter().any(|f| f.id.function == target));
    // Restoring the binary moves the same return to answerable work with its metadata.
    std::fs::write(&binary, saved).unwrap();
    let restored = open()
        .next_function_run(&libraries, returned, &[], Some(&[target]))
        .unwrap();
    assert!(restored.not_answerable.is_empty(), "{restored:?}");
    let item = restored.functions.iter().find(|f| f.id == id).unwrap();
    assert_eq!(item.returned, metadata);
    assert_eq!(
        restored.counts.returned, selected.counts.returned,
        "restoring C moves the return without counting it twice"
    );
    assert!(!restored.functions.iter().any(|f| f.id == unrelated));
}

#[test]
fn foreign_exports_are_hidden_but_shared_exports_keep_their_edges_with_controls() {
    let graph = FunctionGraph {
        image: "shared-module".into(),
        identities: [
            (1, vec![FunctionId::base("b", "foreign")]),
            (2, vec![FunctionId::base("a", "own")]),
            (
                3,
                vec![
                    FunctionId::base("a", "shared"),
                    FunctionId::base("b", "foreign_alias"),
                ],
            ),
        ]
        .into(),
        // The first spelling is deliberately foreign at a shared address too.
        nodes: [
            (1, "foreign".into()),
            (2, "own".into()),
            (3, "foreign_alias".into()),
        ]
        .into(),
        exports: [1, 2, 3].into(),
        export_ids: [
            (("b".into(), "foreign".into()), 1),
            (("a".into(), "own".into()), 2),
            (("b".into(), "foreign_alias".into()), 3),
            (("a".into(), "shared".into()), 3),
        ]
        .into(),
        edges: [(1, [2].into()), (2, [3].into())].into(),
        imports: vec![(3, "b".into(), "foreign".into())],
        ..Default::default()
    };
    let image = ("a".into(), "ps4".into(), "test".into(), graph.clone());
    let groups = queue_groups(vec![image.clone()]);
    assert_eq!(groups.len(), 1);
    assert_eq!(
        groups[0]
            .iter()
            .map(|f| f.id.function.function.as_str())
            .collect::<Vec<_>>(),
        ["own", "shared"]
    );
    assert!(groups[0].iter().all(|f| f.id.function.library == "a"));
    // Control: falsely assigning the foreign export to A changes the answer.
    let mut wrong = image.clone();
    wrong.3.export_ids.insert(("a".into(), "foreign".into()), 1);
    wrong
        .3
        .identities
        .entry(1)
        .or_default()
        .push(FunctionId::base("a", "foreign"));
    assert_ne!(queue_groups(vec![wrong]), groups);
    // Control: removing the shared function's edge breaks the cycle through B's export.
    let mut broken = image.clone();
    broken.3.imports.clear();
    assert_eq!(queue_groups(vec![broken]).len(), 2);
    // Two requested libraries of one module share address vertices, never two copies of C.
    let both = queue_groups(vec![
        image,
        ("b".into(), "ps4".into(), "test".into(), graph),
    ]);
    assert_eq!(both.len(), 1);
    assert_eq!(both[0].len(), 4);
    let pending = next_pending(groups, |_| Err(refused("pending")));
    assert!(pending
        .functions
        .iter()
        .all(|f| f.id.function.function != "foreign"));
}

#[test]
fn returned_cycles_keep_each_members_comments_and_complete_members_with_controls() {
    let mut image = image("a", "ps4", "test");
    image.3.nodes.insert(3, "fn_3".into());
    image
        .3
        .identities
        .insert(3, vec![FunctionId::base("a", "fn_3")]);
    image.3.edges.insert(2, [3].into());
    image.3.edges.insert(3, [2].into());
    let groups = queue_groups(vec![image.clone()]);
    let cycle = groups.iter().find(|g| g.len() == 2).unwrap();
    let returns: BTreeMap<_, _> = cycle
        .iter()
        .enumerate()
        .map(|(i, f)| {
            (
                f.id.clone(),
                vec![FunctionReturn {
                    pr: format!("pull-{i}"),
                    comment: format!("Explain member {i}"),
                }],
            )
        })
        .collect();
    let mut prioritized = groups.clone();
    attach_returns(&mut prioritized, returns.clone()).unwrap();
    let next = next_pending(prioritized, |_| {
        panic!("a returned group needs no completeness proof")
    });
    assert_eq!(next.functions.len(), 2);
    for f in &next.functions {
        assert_eq!(f.returned, returns[&f.id]);
    }
    // Removing the return lookup restores the ordinary leaf ahead of the cycle.
    assert_ne!(
        next,
        next_pending(groups.clone(), |_| Err(refused("pending")))
    );
    // Removing a cycle edge must split the returned group.
    image.3.edges.remove(&3);
    let mut broken = queue_groups(vec![image]);
    attach_returns(&mut broken, returns.clone()).unwrap();
    assert_eq!(
        next_pending(broken, |_| Err(refused("pending")))
            .functions
            .len(),
        1
    );
    // One return still brings the entire SCC, including a complete unreturned member.
    let mut one = groups.clone();
    attach_returns(&mut one, returns.into_iter().take(1).collect()).unwrap();
    assert_eq!(
        next_pending(one, |_| panic!("returned SCC"))
            .functions
            .len(),
        2
    );
    let read = |id: &ReviewFunctionId| {
        Ok(atlas_api::Reading {
            function: id.function.clone(),
            image: "synthetic".into(),
            address: 0,
            items: Vec::new(),
            unlisted_reasons: vec![],
        })
    };
    assert!(next_pending(groups.clone(), read).functions.is_empty());
    let mixed = next_pending(groups, |id| {
        if id.function.function == "nid" {
            Err(refused("pending"))
        } else {
            read(id)
        }
    });
    assert_eq!(mixed.functions.len(), 2);
}

#[test]
fn returns_use_their_own_platform_and_firmware_and_unknown_libraries_refuse_with_controls() {
    use atlas_format::layout::{self, Family};
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let module = atlas_testkit::sce::build_ps5(&dir.join("build"), &[]).unwrap();
    let measured = atlas_measure::ingest::ingest(
        &module,
        &atlas_measure::ingest::Options {
            library: crate::tiny::TINY.into(),
            firmware: Some("7.00".into()),
            source_path: Some("/system/common/lib/libSceTiny.sprx".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let store = dir.join("store");
    let image = atlas_measure::module_cache::Wanted::of(&store, None, &measured)
        .unwrap()
        .path;
    std::fs::create_dir_all(image.parent().unwrap()).unwrap();
    std::fs::copy(&module, &image).unwrap();
    layout::write(
        &dir.join("measured/ps5").join(crate::tiny::TINY),
        &measured,
        Family::Library,
        &|_| "0".repeat(64),
        None,
    )
    .unwrap();
    let caller = atlas_testkit::sce::build_caller_ps5(&dir.join("caller")).unwrap();
    let caller_measurement = atlas_measure::ingest::ingest(
        &caller,
        &atlas_measure::ingest::Options {
            library: crate::tiny::TINY_CALLER.into(),
            firmware: Some("7.00".into()),
            source_path: Some("/system/common/lib/libSceTinyCaller.sprx".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let caller_image = atlas_measure::module_cache::Wanted::of(&store, None, &caller_measurement)
        .unwrap()
        .path;
    std::fs::copy(&caller, caller_image).unwrap();
    layout::write(
        &dir.join("measured/ps5").join(crate::tiny::TINY_CALLER),
        &caller_measurement,
        Family::Library,
        &|_| "0".repeat(64),
        None,
    )
    .unwrap();
    let mut inputs =
        crate::launch::Inputs::new(&dir, &store, crate::settings::Settings::located().unwrap());
    inputs.pinned_pages = false;
    let app = App::opened(inputs.clone(), None, None, "synthetic queue").unwrap();
    let id = ReviewFunctionId {
        platform: "ps5".into(),
        firmware: "7.00".into(),
        function: FunctionId::base(crate::tiny::TINY, atlas_shared::nid("sceTinyTakesBuffer")),
    };
    let returned = vec![(
        "synthetic-pull".into(),
        id.clone(),
        "Explain the pointer".into(),
    )];
    let libraries = vec![crate::tiny::TINY.into()];
    assert!(app.on(crate::tiny::TINY, |_| Ok(())).is_err()); // absent on selected PS4
    let next = app
        .next_function_returned(&libraries, returned.clone())
        .unwrap();
    assert!(next
        .functions
        .iter()
        .any(|f| f.id == id && f.returned[0].comment == "Explain the pointer"));
    // A requested unreturned library must be read at the return's version as well, so
    // cross-library recursion can retain its members even while PS4 is selected.
    let wider = app
        .next_function_returned(
            &[crate::tiny::TINY.into(), crate::tiny::TINY_CALLER.into()],
            returned.clone(),
        )
        .unwrap();
    assert_eq!(wider.functions, next.functions);
    assert_eq!(wider.not_answerable, next.not_answerable);
    assert_eq!(wider.unavailable_images, next.unavailable_images);
    assert_eq!(wider.counts.returned, next.counts.returned);
    assert!(
        wider.counts.total > next.counts.total,
        "control: adding an unreturned library changes the count, preserving returned-first work"
    );
    assert_eq!(app.held.borrow().inputs.platform(), "ps4");
    // Controls: taking away the returned identity, or substituting the viewer's platform,
    // another firmware or a non-exported NID, cannot borrow PS5's valid measurement.
    assert!(app.next_function_returned(&libraries, Vec::new()).is_err());
    for wrong in ["platform", "firmware"] {
        let mut changed = returned.clone();
        match wrong {
            "platform" => changed[0].1.platform = "ps4".into(),
            "firmware" => changed[0].1.firmware = "6.00".into(),
            _ => changed[0].1.function.function = "missing-nid".into(),
        }
        assert!(app.next_function_returned(&libraries, changed).is_err());
    }
    let mut missing = returned.clone();
    missing[0].1.function.function = "missing-nid".into();
    let next = app.next_function_returned(&libraries, missing).unwrap();
    assert!(next
        .not_answerable
        .iter()
        .any(|f| f.id.function.function == "missing-nid"
            && f.reason.contains("missing-nid")
            && f.returned[0].comment == "Explain the pointer"));
    assert!(app
        .next_function_returned(&[crate::tiny::TINY.into(), "unknown".into()], returned)
        .is_err());

    // On the viewer's version, returned work must retain current unsaved caller names.
    // The disk-only context is a control: it cannot see this ordinary name edit.
    inputs.platform = Some("ps5".into());
    let mut current = App::opened(inputs, None, None, "synthetic current return").unwrap();
    let target = FunctionId::base(crate::tiny::TINY, atlas_shared::nid(crate::tiny::TINY_PAGE));
    let returned = vec![(
        "synthetic-pull".into(),
        ReviewFunctionId {
            function: target.clone(),
            ..id
        },
        "Explain this caller".into(),
    )];
    let before = current
        .next_function_returned(&libraries, returned.clone())
        .unwrap();
    current
        .command(atlas_api::Command {
            against: current.revision(),
            edit: atlas_api::Edit::FunctionName {
                function: FunctionId::base(
                    crate::tiny::TINY_CALLER,
                    atlas_shared::nid("sceTinyCallerOne"),
                ),
                name: "sceTinyCallerOne".into(),
            },
        })
        .unwrap();
    let expected = current
        .call_sites(current.revision(), &target)
        .unwrap()
        .caller_summary();
    assert!(expected.groups.iter().flat_map(|g| &g.sites).any(|s| s
        .caller
        .as_ref()
        .is_some_and(|(name, _)| name == "sceTinyCallerOne")));
    let after = current
        .next_function_returned(&libraries, returned)
        .unwrap();
    let summary = |next: &NextFunction| {
        next.functions
            .iter()
            .find(|f| f.id.function == target)
            .unwrap()
            .callers
            .clone()
    };
    assert_eq!(summary(&after), expected);
    assert_ne!(
        summary(&before),
        expected,
        "control: the disk-only caller name is stale"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn library_sets_order_by_address_keep_images_and_join_import_cycles_with_controls() {
    let a = image("a", "ps4", "test");
    let b = image("b", "ps5", "test");
    let groups = queue_groups(vec![b.clone(), a.clone()]);
    assert_eq!(groups, queue_groups(vec![a.clone(), b.clone()]));
    assert_eq!(
        groups
            .iter()
            .map(|g| (
                &*g[0].id.function.library,
                &*g[0].id.platform,
                &*g[0].id.function.function
            ))
            .collect::<Vec<_>>(),
        vec![
            ("a", "ps4", "fn_1"),
            ("b", "ps5", "fn_1"),
            ("a", "ps4", "nid"),
            ("b", "ps5", "nid")
        ]
    );
    assert_ne!(groups, queue_groups(vec![a])); // removing an image changes the set
    let mut a = image("a", "ps4", "test");
    let mut b = image("b", "ps4", "test");
    a.3.imports.push((2, "b".into(), "nid".into()));
    b.3.imports.push((2, "a".into(), "nid".into()));
    assert_eq!(
        queue_groups(vec![a.clone(), b.clone()])
            .last()
            .unwrap()
            .len(),
        2
    );
    b.3.imports.clear();
    assert_eq!(
        queue_groups(vec![a.clone(), b.clone()])
            .last()
            .unwrap()
            .len(),
        1
    );
    b.2 = "other-firmware".into();
    assert!(queue_groups(vec![a, b]).iter().all(|g| g.len() == 1));
}
#[test]
fn complete_readings_skip_and_unavailable_c_reports_its_reason_with_controls() {
    let groups = queue_groups(vec![image("a", "ps4", "test")]);
    let complete = |f: &ReviewFunctionId| {
        Ok(atlas_api::Reading {
            function: f.function.clone(),
            image: "synthetic.sprx".into(),
            address: 1,
            items: Vec::new(),
            unlisted_reasons: vec![],
        })
    };
    assert!(next_pending(groups.clone(), complete).functions.is_empty());
    let open = |f: &ReviewFunctionId| {
        let mut r = complete(f)?;
        if f.function.function == "nid" {
            r.items.push(atlas_api::ReadingItem {
                key: "variable:value".into(),
                label: "value".into(),
                needs: vec![atlas_api::ReadingNeed::Name],
                left_open: None,
                stale: None,
            });
        }
        Ok(r)
    };
    let next = next_pending(groups.clone(), open);
    assert_eq!(next.functions[0].id.function.function, "nid");
    let unread = next_answerable(groups.clone(), |_| Err(refused("synthetic missing C")));
    assert!(unread.functions.is_empty());
    assert_eq!(unread.not_answerable.len(), 2);
    assert!(unread
        .not_answerable
        .iter()
        .all(|f| f.reason.contains("synthetic missing C")));
    // Restoring real reading availability removes the reason and schedules pending work.
    let readable = next_answerable(groups, open);
    assert!(readable.not_answerable.is_empty());
    assert_eq!(readable.functions[0].id.function.function, "nid");
    assert_ne!(unread, readable);
}

#[path = "alternate_images.rs"]
mod alternate_images;

#[path = "image_identity.rs"]
mod image_identity;

#[path = "returned_dependencies.rs"]
mod returned_dependencies;

#[test]
fn alternate_vertices_keep_full_identities_and_cycles_with_controls() {
    let mut base = image("a", "ps4", "test");
    base.3.image = "base".into();
    let alternate = (
        "a".into(),
        "ps4".into(),
        "test".into(),
        FunctionGraph {
            image: "alternate".into(),
            identities: [
                (1, vec![FunctionId::in_image("a", "fn_1", "alternate")]),
                (3, vec![FunctionId::in_image("a", "alt_a", "alternate")]),
                (4, vec![FunctionId::in_image("a", "alt_b", "alternate")]),
            ]
            .into(),
            nodes: [(1, "fn_1".into()), (3, "alt_a".into()), (4, "alt_b".into())].into(),
            exports: [3, 4].into(),
            export_ids: [
                (("a".into(), "alt_a".into()), 3),
                (("a".into(), "alt_b".into()), 4),
            ]
            .into(),
            edges: [(3, [1].into()), (1, [4].into()), (4, [3].into())].into(),
            ..Default::default()
        },
    );
    let groups = queue_groups(vec![base.clone(), alternate.clone()]);
    let count_base = |groups: &Vec<Vec<NextFunctionItem>>| {
        groups
            .iter()
            .flatten()
            .filter(|f| f.id.function.function == "fn_1")
            .count()
    };
    assert_eq!(count_base(&groups), 2);
    assert!(groups
        .iter()
        .flatten()
        .filter(|f| f.id.function.function.starts_with("alt_"))
        .all(|f| f.id.function.image.as_deref() == Some("alternate")));
    // Dropping the image makes the alternate internal collide with the base identity.
    let mut wrong = alternate.clone();
    for id in wrong.3.identities.values_mut().flatten() {
        id.image = None;
    }
    let broken = queue_groups(vec![base.clone(), wrong]);
    assert_ne!(groups, broken);
    base.3.nodes.insert(5, "other".into());
    base.3
        .identities
        .insert(5, vec![FunctionId::base("a", "other")]);
    base.3.exports.insert(5);
    base.3.export_ids.insert(("a".into(), "other".into()), 5);
    base.3.imports.push((2, "a".into(), "alt_a".into()));
    base.3.edges.insert(5, [2].into());
    let mut alternate = alternate;
    alternate.3.imports.push((4, "a".into(), "other".into()));
    assert!(queue_groups(vec![base.clone(), alternate.clone()])
        .iter()
        .any(|g| g.len() == 5));
    alternate.3.imports.clear();
    assert!(queue_groups(vec![base, alternate])
        .iter()
        .all(|g| g.len() < 5));
}

#[test]
fn ordered_targets_restrict_transitive_work_deduplicate_and_keep_cycles_with_controls() {
    let mut image = image("a", "ps4", "test");
    let names = [
        (1, "fn_1"),
        (10, "fn_a"),
        (20, "fn_14"),
        (30, "first"),
        (40, "second"),
    ];
    image.3.nodes = names
        .iter()
        .map(|(at, name)| (*at, (*name).into()))
        .collect();
    image.3.identities = names
        .iter()
        .map(|(at, name)| (*at, vec![FunctionId::base("a", *name)]))
        .collect();
    image.3.exports = [30, 40].into();
    image.3.export_ids = [
        (("a".into(), "first".into()), 30),
        (("a".into(), "second".into()), 40),
    ]
    .into();
    image.3.edges = [(30, [20].into()), (20, [10].into()), (40, [10].into())].into();
    let first = FunctionId::base("a", "first");
    let second = FunctionId::base("a", "second");
    let names = |groups: Vec<Vec<NextFunctionItem>>| {
        groups
            .into_iter()
            .flatten()
            .map(|f| f.id.function.function)
            .collect::<Vec<_>>()
    };
    let selected = |image: LibraryGraph, targets: &[FunctionId]| {
        queue_groups_selected(vec![image], Some(targets))
    };
    assert_eq!(
        names(selected(image.clone(), std::slice::from_ref(&first))),
        ["fn_a", "fn_14", "first"]
    );
    // Control: the library still visits every internal, including the unrelated fn_1.
    assert_eq!(
        names(queue_groups(vec![image.clone()])),
        ["fn_1", "fn_a", "fn_14", "first", "second"]
    );
    assert_eq!(
        names(selected(image.clone(), &[second.clone(), first.clone()])),
        ["fn_a", "fn_14", "second", "first"]
    );
    assert_eq!(
        names(selected(
            image.clone(),
            &[first.clone(), second.clone(), first.clone()]
        )),
        ["fn_a", "fn_14", "first", "second"]
    );
    // Every internal leaf precedes deeper helpers, while independent targets retain set order
    // even when one has a deeper closure. Removing the extra edge removes only that leaf.
    let mut leaves = image.clone();
    leaves.3.nodes.insert(50, "fn_32".into());
    leaves
        .3
        .identities
        .insert(50, vec![FunctionId::base("a", "fn_32")]);
    leaves.3.edges.entry(40).or_default().insert(50);
    assert_eq!(
        names(selected(leaves.clone(), &[first.clone(), second.clone()])),
        ["fn_a", "fn_32", "fn_14", "first", "second"]
    );
    leaves.3.edges.get_mut(&40).unwrap().remove(&50);
    assert_eq!(
        names(selected(leaves, &[first.clone(), second.clone()])),
        ["fn_a", "fn_14", "first", "second"]
    );
    // Removing the call removes the transitive helper, even though its binary still contains it.
    let mut no_call = image.clone();
    no_call.3.edges.remove(&30);
    assert_eq!(
        names(selected(no_call, std::slice::from_ref(&first))),
        ["first"]
    );
    // A target-to-target dependency overrides set order; a recursive target/helper stays together.
    let mut dependent = image.clone();
    dependent.3.edges.entry(40).or_default().insert(30);
    assert_eq!(
        names(selected(dependent, &[second.clone(), first.clone()])),
        ["fn_a", "fn_14", "first", "second"]
    );
    image.3.edges.entry(20).or_default().insert(30);
    let cyclic = selected(image.clone(), &[second, first.clone()]);
    assert_eq!(
        cyclic
            .last()
            .unwrap()
            .iter()
            .map(|f| f.id.function.function.as_str())
            .collect::<Vec<_>>(),
        ["fn_14", "first"]
    );
    image.3.edges.get_mut(&20).unwrap().remove(&30);
    assert!(selected(image, &[first]).iter().all(|g| g.len() == 1));
}

#[test]
fn targeted_imports_follow_project_callees_but_not_other_versions_with_controls() {
    let mut a = image("a", "ps4", "test");
    let b = image("b", "ps4", "test");
    a.3.imports.push((2, "b".into(), "nid".into()));
    let target = [FunctionId::base("a", "nid")];
    let names = |images| {
        queue_groups_selected(images, Some(&target))
            .into_iter()
            .flatten()
            .map(|f| (f.id.function.library, f.id.function.function))
            .collect::<Vec<_>>()
    };
    let expected: Vec<(String, String)> = vec![
        ("a".into(), "fn_1".into()),
        ("b".into(), "fn_1".into()),
        ("b".into(), "nid".into()),
        ("a".into(), "nid".into()),
    ];
    assert_eq!(names(vec![a.clone(), b.clone()]), expected);
    let mut other = b.clone();
    other.2 = "other".into();
    assert_eq!(names(vec![a.clone(), other]).len(), 2);
    a.3.imports.clear();
    assert_eq!(names(vec![a, b]).len(), 2);
}

#[test]
fn returned_contexts_keep_only_return_roots_dependencies_and_cycles_with_controls() {
    let selected = image("a", "ps5", "13.60");
    let selected_contexts = [("a".into(), "ps5".into(), "13.60".into())].into();
    for (platform, firmware) in [("ps5", "12.00"), ("ps4", "11.00")] {
        let mut foreign = image("a", platform, firmware);
        for (at, name) in [
            (3, "second_target"),
            (4, "callee"),
            (5, "cycle"),
            (6, "unrelated"),
        ] {
            foreign.3.nodes.insert(at, name.into());
            foreign
                .3
                .identities
                .insert(at, vec![FunctionId::base("a", name)]);
        }
        foreign.3.edges.insert(2, [4].into());
        foreign.3.edges.insert(4, [1, 5].into());
        foreign.3.edges.insert(5, [4].into());
        foreign.3.imports = vec![
            (4, "missing".into(), "reached".into()),
            (3, "missing".into(), "unrelated".into()),
        ];
        let targets = [
            FunctionId::base("a", "nid"),
            FunctionId::base("a", "second_target"),
        ];
        let images = vec![selected.clone(), foreign];
        let scoped = queue_groups_selected(images.clone(), Some(&targets));
        let id = |name| ReviewFunctionId {
            platform: platform.into(),
            firmware: firmware.into(),
            function: FunctionId::base("a", name),
        };
        let metadata = vec![FunctionReturn {
            pr: "synthetic-return".into(),
            comment: "Recheck this dependency".into(),
        }];
        let mut groups = scoped.clone();
        attach_returns(&mut groups, [(id("callee"), metadata.clone())].into()).unwrap();
        let needed = retain_returned_work(&images, &mut groups, &selected_contexts);
        let foreign_names = |groups: &[Vec<NextFunctionItem>]| {
            groups
                .iter()
                .flatten()
                .filter(|f| f.id.platform == platform && f.id.firmware == firmware)
                .map(|f| f.id.function.function.clone())
                .collect::<std::collections::BTreeSet<_>>()
        };
        assert_eq!(
            foreign_names(&groups),
            ["callee", "cycle", "fn_1"].map(str::to_owned).into()
        );
        let cycle = groups
            .iter()
            .find(|g| g.iter().any(|f| f.id == id("callee")))
            .unwrap();
        assert_eq!(cycle.len(), 2, "the returned callee retains its whole SCC");
        assert_eq!(
            cycle
                .iter()
                .find(|f| f.id == id("callee"))
                .unwrap()
                .returned,
            metadata
        );
        assert!(groups
            .iter()
            .flatten()
            .any(|f| f.id.platform == "ps5" && f.id.firmware == "13.60"));
        assert!(needed.contains(&ReviewFunctionId {
            function: FunctionId::base("missing", "reached"),
            ..id("callee")
        }));
        assert!(!needed.contains(&ReviewFunctionId {
            function: FunctionId::base("missing", "unrelated"),
            ..id("callee")
        }));
        let mut removed = scoped.clone();
        retain_returned_work(&images, &mut removed, &selected_contexts);
        assert!(
            foreign_names(&removed).is_empty(),
            "control: no return, no foreign work"
        );
        let mut caller_returned = scoped.clone();
        attach_returns(&mut caller_returned, [(id("nid"), metadata.clone())].into()).unwrap();
        retain_returned_work(&images, &mut caller_returned, &selected_contexts);
        assert_eq!(foreign_names(&caller_returned), ["callee", "cycle", "fn_1", "nid"].map(str::to_owned).into(),
            "control: returning the caller admits it and its dependencies, but not the other target");
        let mut both = scoped;
        attach_returns(
            &mut both,
            [
                (id("callee"), metadata.clone()),
                (id("second_target"), metadata.clone()),
            ]
            .into(),
        )
        .unwrap();
        let needed = retain_returned_work(&images, &mut both, &selected_contexts);
        assert!(
            foreign_names(&both).contains("second_target"),
            "control: its own return admits the other target"
        );
        assert!(
            needed.contains(&ReviewFunctionId {
                function: FunctionId::base("missing", "unrelated"),
                ..id("callee")
            }),
            "control: the second return admits its missing import too"
        );
    }
}

#[test]
fn counts_bound_unread_work_without_extra_c_and_count_scc_members_with_controls() {
    let mut cycle = image("a", "ps4", "test");
    cycle.3.edges.insert(1, [2].into());
    let groups = queue_groups(vec![cycle, image("b", "ps4", "test")]);
    let first = groups[0].clone();
    let mut reads = Vec::new();
    let answer = next_answerable(groups.clone(), |id| {
        reads.push(id.clone());
        Ok(atlas_api::Reading {
            function: id.function.clone(),
            image: "synthetic.sprx".into(),
            address: 1,
            items: vec![atlas_api::ReadingItem {
                key: "variable:value".into(),
                label: "value".into(),
                needs: vec![atlas_api::ReadingNeed::Name],
                left_open: None,
                stale: None,
            }],
            unlisted_reasons: vec![],
        })
    });
    assert_eq!(answer.functions, first);
    assert_eq!(
        reads,
        first.iter().map(|f| f.id.clone()).collect::<Vec<_>>()
    );
    assert_eq!(answer.counts.total, 4);
    assert_eq!(answer.counts.pending_candidates, 4);
    assert_eq!(
        answer.counts.pending, None,
        "unread C cannot prove an exact count"
    );
    assert_eq!(answer.counts.returned, 0);

    // Control: making every reading eligible exhausts the queue and proves exact zero.
    let complete = next_answerable(groups.clone(), |id| {
        Ok(atlas_api::Reading {
            function: id.function.clone(),
            image: "synthetic.sprx".into(),
            address: 1,
            items: Vec::new(),
            unlisted_reasons: vec![],
        })
    });
    assert!(complete.functions.is_empty());
    assert_eq!(complete.counts.pending, Some(0));
    assert_eq!(complete.counts.pending_candidates, 0);
    assert_eq!(complete.counts.total, 4);

    // Control: unavailable C is counted in total but never as proven pending work.
    let unavailable = next_answerable(groups, |_| Err(refused("synthetic missing C")));
    assert_eq!(unavailable.not_answerable.len(), 4);
    assert_eq!(unavailable.counts, complete.counts);

    // Dropping the selector above counts both libraries. A repeated target still
    // contributes its two-function closure only once, without the unrelated library.
    let target = FunctionId::base("a", "nid");
    let scoped = next_answerable(
        queue_groups_selected(
            vec![image("a", "ps4", "test"), image("b", "ps4", "test")],
            Some(&[target.clone(), target]),
        ),
        |_| Err(refused("synthetic missing C")),
    );
    assert_eq!(scoped.counts.total, 2);
    assert_eq!(scoped.not_answerable.len(), 2);
    assert_eq!(scoped.counts.pending, Some(0));
    assert!(scoped.counts.total < unavailable.counts.total);

    // A settled member of an answered recursion group is not pending. Multiple owner
    // comments still count one returned identity, including when its C is unavailable.
    let mut groups = queue_groups(vec![image("a", "ps4", "test")]);
    let returned = groups[0][0].id.clone();
    attach_returns(
        &mut groups,
        [(
            returned,
            vec![
                FunctionReturn {
                    pr: "synthetic/1".into(),
                    comment: "Recheck".into(),
                },
                FunctionReturn {
                    pr: "synthetic/2".into(),
                    comment: "Explain".into(),
                },
            ],
        )]
        .into(),
    )
    .unwrap();
    let unavailable = next_answerable(groups.clone(), |_| Err(refused("synthetic missing C")));
    assert_eq!(unavailable.counts.returned, 1);
    let mut cycle = vec![groups.into_iter().flatten().collect()];
    let mixed = next_answerable(cycle.clone(), |id| {
        Ok(atlas_api::Reading {
            function: id.function.clone(),
            image: "synthetic.sprx".into(),
            address: 1,
            items: Vec::new(),
            unlisted_reasons: vec![],
        })
    });
    assert_eq!(mixed.functions.len(), 2);
    assert_eq!(mixed.counts.pending_candidates, 0);
    assert_eq!(mixed.counts.pending, Some(0));
    assert_eq!(mixed.counts.returned, 1);
    cycle[0][0].returned.clear();
    let removed = next_answerable(cycle, |id| {
        Ok(atlas_api::Reading {
            function: id.function.clone(),
            image: "synthetic.sprx".into(),
            address: 1,
            items: Vec::new(),
            unlisted_reasons: vec![],
        })
    });
    assert!(removed.functions.is_empty());
    assert_eq!(removed.counts.returned, 0);
}

#[test]
fn justified_callee_advances_to_caller_and_returns_first_with_reason_and_return_controls() {
    let target = [FunctionId::base("a", "nid")];
    for targets in [None, Some(target.as_slice())] {
        let groups = queue_groups_selected(vec![image("a", "ps4", "test")], targets);
        let callee = groups[0][0].id.clone();
        let caller = groups[1][0].id.clone();
        let reading = |id: &ReviewFunctionId, reason: Option<&str>| {
            Ok(atlas_api::Reading {
                function: id.function.clone(),
                image: "synthetic.sprx".into(),
                address: 1,
                items: vec![atlas_api::ReadingItem {
                    key: "variable:value".into(),
                    label: "value".into(),
                    needs: vec![atlas_api::ReadingNeed::Name],
                    left_open: reason.map(str::to_owned),
                    stale: None,
                }],
                unlisted_reasons: vec![],
            })
        };
        for reason in [None, Some(" \n ")] {
            let next = next_answerable(groups.clone(), |id| reading(id, reason));
            assert_eq!(
                next.functions[0].id, callee,
                "unjustified work stays queued"
            );
        }
        let justified = |id: &ReviewFunctionId| {
            reading(id, (id == &callee).then_some("Needs a caller observation"))
        };
        let next = next_answerable(groups.clone(), justified);
        assert_eq!(
            next.functions[0].id, caller,
            "a done callee unblocks its caller"
        );
        let metadata = vec![FunctionReturn {
            pr: "synthetic-owner-pull".into(),
            comment: "Explain this value".into(),
        }];
        let mut returned = groups.clone();
        attach_returns(&mut returned, [(callee.clone(), metadata.clone())].into()).unwrap();
        let next = next_answerable(returned, justified);
        assert_eq!(next.functions[0].id, callee);
        assert_eq!(next.functions[0].returned, metadata);
        assert_eq!(
            next_answerable(groups, justified).functions[0].id,
            caller,
            "control: removing the return restores submission skipping"
        );

        // A pending caller in the same recursion group keeps the justified callee with it.
        let mut cycle = image("a", "ps4", "test");
        cycle.3.edges.insert(1, [2].into());
        let groups = queue_groups_selected(vec![cycle], targets);
        assert_eq!(
            next_answerable(groups.clone(), justified).functions.len(),
            2
        );
        assert!(
            next_answerable(groups, |id| reading(id, Some("Justified")))
                .functions
                .is_empty(),
            "control: every member must satisfy may_submit to skip a group"
        );
    }
}

#[test]
fn targeted_queue_keeps_return_priority_and_skips_complete_readings_with_controls() {
    let target = [FunctionId::base("a", "nid")];
    let groups = queue_groups_selected(vec![image("a", "ps4", "test")], Some(&target));
    let complete = |id: &ReviewFunctionId| {
        Ok(atlas_api::Reading {
            function: id.function.clone(),
            image: "synthetic.sprx".into(),
            address: 1,
            items: Vec::new(),
            unlisted_reasons: vec![],
        })
    };
    assert!(next_pending(groups.clone(), complete).functions.is_empty());
    let pending = |id: &ReviewFunctionId| {
        let mut read = complete(id)?;
        if id.function.function == "nid" {
            read.items.push(atlas_api::ReadingItem {
                key: "variable:value".into(),
                label: "value".into(),
                needs: vec![atlas_api::ReadingNeed::Name],
                left_open: None,
                stale: None,
            });
        }
        Ok(read)
    };
    assert_eq!(
        next_pending(groups.clone(), pending).functions[0]
            .id
            .function,
        target[0]
    );
    let mut returned = groups.clone();
    let id = returned.last().unwrap()[0].id.clone();
    attach_returns(
        &mut returned,
        [(
            id.clone(),
            vec![FunctionReturn {
                pr: "synthetic/42".into(),
                comment: "Recheck this target".into(),
            }],
        )]
        .into(),
    )
    .unwrap();
    let answer = next_pending(returned, complete);
    assert_eq!(answer.functions[0].id, id);
    assert_eq!(
        answer.functions[0].returned[0].comment,
        "Recheck this target"
    );
    assert!(
        next_pending(groups, complete).functions.is_empty(),
        "control: removing the return restores completeness skipping"
    );
}

#[test]
fn targeted_loading_visits_only_reached_libraries_and_reports_missing_inputs_with_controls() {
    let target = [FunctionId::base("a", "nid")];
    let libraries = vec!["a".into(), "b".into(), "unrelated".into()];
    for call in [false, true] {
        let mut a = image("a", "ps4", "test");
        // An import in an unreachable function must not open its library either.
        a.3.nodes.insert(9, "unrelated".into());
        a.3.imports.push((9, "unrelated".into(), "nid".into()));
        if call {
            a.3.imports.push((2, "b".into(), "nid".into()));
        }
        let mut opened = Vec::new();
        let (graphs, needed) =
            load_target_graphs(&libraries, &target, "ps4", "test", |library, _| {
                opened.push(library.to_string());
                match library {
                    "a" => Ok(vec![a.clone()]),
                    "b" => Err(refused("b has no measurement at test")),
                    _ => panic!("unrelated graph was touched"),
                }
            });
        assert_eq!(opened, if call { vec!["a", "b"] } else { vec!["a"] });
        let groups = queue_groups_selected(graphs.clone(), Some(&target));
        let unavailable = take_not_answerable(&graphs, &groups, &mut BTreeMap::new());
        assert_eq!(unavailable.len(), usize::from(call));
        if call {
            assert_eq!(unavailable[0].id.function, FunctionId::base("b", "nid"));
            assert!(unavailable[0].reason.contains("no measurement at test"));
            assert!(needed.contains(&unavailable[0].id.function));
            assert!(!groups.is_empty());
        }
        // Restoring B makes its callee reachable, and removing the call leaves B unopened.
        let (available, _) =
            load_target_graphs(&libraries, &target, "ps4", "test", |library, _| {
                Ok(vec![if library == "a" {
                    a.clone()
                } else {
                    image(library, "ps4", "test")
                }])
            });
        let groups = queue_groups_selected(available.clone(), Some(&target));
        assert_eq!(
            groups
                .iter()
                .flatten()
                .any(|f| f.id.function.library == "b"),
            call
        );
        assert!(take_not_answerable(&available, &groups, &mut BTreeMap::new()).is_empty());
    }
}

#[test]
fn a_later_reached_call_to_an_unavailable_library_keeps_each_identity_with_restored_input_control()
{
    let mut a = image("a", "ps4", "test");
    a.3.imports = vec![
        (2, "b".into(), "first".into()),
        (2, "c".into(), "nid".into()),
    ];
    let mut c = image("c", "ps4", "test");
    c.3.imports.push((2, "b".into(), "later".into()));
    let target = [FunctionId::base("a", "nid")];
    for available in [false, true] {
        let (graphs, _) = load_target_graphs(
            &["a".into(), "b".into(), "c".into()],
            &target,
            "ps4",
            "test",
            |library, _| match library {
                "a" => Ok(vec![a.clone()]),
                "c" => Ok(vec![c.clone()]),
                _ if available => Ok(vec![image("b", "ps4", "test")]),
                _ => Err(refused("b is unavailable at this firmware")),
            },
        );
        let groups = queue_groups_selected(graphs.clone(), Some(&target));
        let missing = take_not_answerable(&graphs, &groups, &mut BTreeMap::new());
        assert_eq!(
            missing
                .iter()
                .map(|f| f.id.function.function.as_str())
                .collect::<Vec<_>>(),
            if available {
                vec![]
            } else {
                vec!["first", "later"]
            }
        );
    }
}

#[test]
fn foreign_exports_do_not_expand_discovery_before_the_recorded_owner_with_scope_control() {
    let mut a = image("a", "ps4", "test");
    a.3.nodes.insert(9, "foreign-b".into());
    a.3.export_ids.insert(("b".into(), "nid".into()), 9);
    a.3.imports = vec![
        (2, "b".into(), "nid".into()),
        (9, "unrelated".into(), "nid".into()),
    ];
    let target = [FunctionId::base("a", "nid")];
    let libraries = vec!["a".into(), "b".into(), "unrelated".into()];
    let mut opened = Vec::new();
    let (graphs, _) = load_target_graphs(&libraries, &target, "ps4", "test", |library, _| {
        opened.push(library.to_string());
        match library {
            "a" => Ok(vec![a.clone()]),
            "b" => Ok(vec![image("b", "ps4", "test")]),
            _ => panic!("a foreign export guessed an unrelated dependency"),
        }
    });
    assert_eq!(opened, ["a", "b"]);
    assert!(queue_groups_selected(graphs, Some(&target))
        .iter()
        .flatten()
        .any(|f| f.id.function.library == "b"));
    // Without knowledge of the project owner, the ordinary whole-library graph can use
    // this foreign export for ordering. That edge is not a resolved project dependency.
    let index = |queue: &QueueGraph| queue.indices[&(9, "ps4".into(), "test".into(), "a".into())];
    let foreign = queue_graph(std::slice::from_ref(&a), None);
    let known = queue_graph(&[a], Some(&libraries));
    let reached = |queue: &QueueGraph| {
        target_groups(&queue.graph, &queue.selectors, &target)
            .into_iter()
            .flat_map(|(_, _, group)| group)
            .collect::<std::collections::BTreeSet<_>>()
    };
    assert!(reached(&foreign).contains(&index(&foreign)));
    assert!(!reached(&known).contains(&index(&known)));
}
