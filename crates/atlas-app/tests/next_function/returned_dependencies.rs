// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A return discovers imports at its own version, independently of the selected closure.
use super::*;
use atlas_format::layout::{self, Family};

#[test]
fn returned_firmware_discovers_unique_dependencies_with_return_call_and_binary_controls() {
    let root = atlas_testkit::temp::TempDir::new().unwrap();
    let caller = crate::tiny::TINY_CALLER;
    let callee = crate::tiny::TINY;
    let target = FunctionId::base(caller, atlas_shared::nid(crate::tiny::SET_CALLER));
    let dependency = FunctionId::base(callee, atlas_shared::nid("sceTinyTakesPath"));
    let older = atlas_testkit::sce::build_caller_ps5(&root.join("caller")).unwrap();
    let newer = root.join("without-call.prx");
    let mut raw = std::fs::read(&older).unwrap();
    let image = atlas_image::image::Image::read(raw.clone()).unwrap();
    let start = image.export_address(&target.function).unwrap();
    let calls: Vec<_> = image
        .decode(start, 100)
        .unwrap()
        .into_iter()
        .filter(|insn| insn.is_call_near())
        .collect();
    assert_eq!(
        calls.len(),
        1,
        "the synthetic target calls only Tiny's path export"
    );
    // The selected firmware has the same export, with its one call replaced by xor eax,eax
    // and padding. No measurement or graph fact is invented: ingest reads these bytes.
    let call = &calls[0];
    let offset = file_offset(&raw, call.ip());
    raw[offset..offset + call.len()].fill(0x90);
    raw[offset..offset + 2].copy_from_slice(&[0x31, 0xc0]);
    std::fs::write(&newer, raw).unwrap();
    let tiny = atlas_testkit::sce::build_ps5(&root.join("callee"), &[]).unwrap();
    for (library, firmware, module) in [
        (caller, "13.60", &newer),
        (caller, "12.00", &older),
        (callee, "13.60", &tiny),
        (callee, "12.00", &tiny),
    ] {
        let source = format!("/system/common/lib/{library}.sprx");
        let measured = atlas_measure::ingest::ingest(
            module,
            &atlas_measure::ingest::Options {
                library: library.into(),
                firmware: Some(firmware.into()),
                source_path: Some(source.clone()),
                ..Default::default()
            },
        )
        .unwrap();
        let binary = root.join(format!("store/ps5/firmware/{firmware}{source}"));
        std::fs::create_dir_all(binary.parent().unwrap()).unwrap();
        std::fs::copy(module, binary).unwrap();
        let directory = if firmware == "12.00" {
            root.join("measured/ps5/firmware/12.00")
        } else {
            root.join("measured/ps5")
        };
        layout::write(
            &directory.join(library),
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
    let open = || App::open(inputs.clone(), None, caller, "synthetic returned imports").unwrap();
    let id = |function| ReviewFunctionId {
        platform: "ps5".into(),
        firmware: "12.00".into(),
        function,
    };
    let root_id = id(target.clone());
    let dependency_id = id(dependency);
    let returned = vec![(
        "synthetic-owner-pull".into(),
        root_id.clone(),
        "Explain the earlier call".into(),
    )];
    let libraries = vec![caller.into(), callee.into()];
    let query = |app: &App, returns, attempted: &[ReviewFunctionId], scope: &[String]| {
        app.next_function_run(
            scope,
            returns,
            attempted,
            Some(std::slice::from_ref(&target)),
        )
        .unwrap()
    };
    let app = open();
    let ordinary = query(&app, vec![], &[], &libraries);
    assert!(!ordinary.functions.is_empty());
    assert!(ordinary.functions.iter().all(|f| f.id.firmware == "13.60"));
    assert!(ordinary.not_answerable.is_empty(), "{ordinary:?}");
    let next = query(&app, returned.clone(), &[], &libraries);
    let item = next.functions.iter().find(|f| f.id == root_id).unwrap();
    assert_eq!(item.returned[0].comment, "Explain the earlier call");
    assert_eq!(item.returned[0].pr, "synthetic-owner-pull");
    // Once the returned component is attempted, its dependency remains as foreign work.
    let after = query(
        &app,
        returned.clone(),
        std::slice::from_ref(&root_id),
        &libraries,
    );
    assert!(
        after.functions.iter().any(|f| f.id == dependency_id),
        "{after:?}"
    );
    assert!(after.not_answerable.is_empty(), "{after:?}");
    // The member's own metadata attaches even though its library was not reached at 13.60.
    let mut both = returned.clone();
    both.push((
        "synthetic-dependency-pull".into(),
        dependency_id.clone(),
        "Explain this dependency".into(),
    ));
    let attached = query(
        &app,
        both.clone(),
        std::slice::from_ref(&root_id),
        &libraries,
    );
    assert_eq!(
        attached
            .functions
            .iter()
            .find(|f| f.id == dependency_id)
            .unwrap()
            .returned[0]
            .comment,
        "Explain this dependency"
    );
    assert_eq!(
        query(&app, both[1..].to_vec(), &[], &libraries),
        ordinary,
        "an otherwise out-of-scope dependency return cannot introduce foreign work alone"
    );
    // Restricting discovery to the selected closure reproduces the review finding.
    let restricted = query(
        &app,
        returned.clone(),
        std::slice::from_ref(&root_id),
        &[caller.into()],
    );
    assert!(!restricted.functions.iter().any(|f| f.id == dependency_id));
    // Removing the return removes every foreign function, leaving the selected closure intact.
    assert_eq!(query(&app, vec![], &[], &libraries), ordinary);
    let measurement = root.join("measured/ps5/firmware/12.00").join(callee);
    let held = root.join("held-callee-measurement");
    std::fs::rename(&measurement, &held).unwrap();
    let unmeasured = query(&open(), returned.clone(), &[], &libraries);
    let unavailable = unmeasured
        .not_answerable
        .iter()
        .find(|f| f.id == dependency_id)
        .unwrap();
    assert!(
        unavailable.reason.contains("not measured at"),
        "{unavailable:?}"
    );
    assert_eq!(
        query(&open(), vec![], &[], &libraries),
        ordinary,
        "the selected measurement cannot substitute for the foreign dependency"
    );
    std::fs::rename(held, measurement).unwrap();
    let binary = root.join(format!(
        "store/ps5/firmware/12.00/system/common/lib/{callee}.sprx"
    ));
    let saved = std::fs::read(&binary).unwrap();
    std::fs::remove_file(&binary).unwrap();
    let missing = query(&open(), both, &[], &libraries);
    let unavailable = missing
        .not_answerable
        .iter()
        .find(|f| f.id == dependency_id)
        .unwrap();
    assert!(
        unavailable.reason.contains(&format!("{callee}.sprx")),
        "{unavailable:?}"
    );
    assert_eq!(unavailable.returned[0].comment, "Explain this dependency");
    assert!(missing
        .unavailable_images
        .iter()
        .any(|i| i.library == callee && i.firmware == "12.00"));
    assert_eq!(
        query(&open(), vec![], &[], &libraries),
        ordinary,
        "an unavailable foreign binary cannot change the selected closure"
    );
    std::fs::write(binary, saved).unwrap();
    assert_eq!(
        query(
            &open(),
            returned,
            std::slice::from_ref(&root_id),
            &libraries
        ),
        after
    );
}

fn file_offset(raw: &[u8], address: u64) -> usize {
    let word = |at: usize| u64::from_le_bytes(raw[at..at + 8].try_into().unwrap());
    let phoff = word(32) as usize;
    let size = u16::from_le_bytes(raw[54..56].try_into().unwrap()) as usize;
    let count = u16::from_le_bytes(raw[56..58].try_into().unwrap()) as usize;
    (0..count)
        .find_map(|i| {
            let p = phoff + i * size;
            let (offset, start, size) = (word(p + 8), word(p + 16), word(p + 32));
            (start <= address && address < start + size)
                .then(|| (offset + address - start) as usize)
        })
        .expect("a file-backed synthetic segment")
}

#[test]
fn returned_root_discovery_keeps_cross_library_sccs_with_edge_and_scope_controls() {
    let target = FunctionId::base("a", "nid");
    let returned = FunctionId::base("a", "returned_callee");
    let mut selected = image("a", "ps5", "13.60");
    selected.3.nodes.insert(4, "returned_callee".into());
    selected.3.identities.insert(4, vec![returned.clone()]);
    let contexts = [("a".into(), "ps5".into(), "13.60".into())].into();
    for cycle in [false, true] {
        let mut a = image("a", "ps5", "12.00");
        a.3.nodes.insert(4, "returned_callee".into());
        a.3.identities.insert(4, vec![returned.clone()]);
        a.3.export_ids
            .insert(("a".into(), "returned_callee".into()), 4);
        a.3.edges.insert(2, [4].into());
        a.3.imports.push((4, "b".into(), "nid".into()));
        let mut b = image("b", "ps5", "12.00");
        if cycle {
            b.3.imports.push((2, "a".into(), "returned_callee".into()));
        }
        let mut opened = Vec::new();
        let (mut foreign, _) = load_target_graphs(
            &["a".into(), "b".into()],
            std::slice::from_ref(&returned),
            "ps5",
            "12.00",
            |library, _| {
                opened.push(library.to_string());
                Ok(vec![if library == "a" { a.clone() } else { b.clone() }])
            },
        );
        assert_eq!(opened, ["a", "b"]);
        foreign.push(selected.clone());
        let roots = [(("ps5".into(), "12.00".into()), vec![returned.clone()])].into();
        let mut groups =
            queue_groups_rooted(foreign.clone(), Some(std::slice::from_ref(&target)), &roots);
        let returned_id = ReviewFunctionId {
            platform: "ps5".into(),
            firmware: "12.00".into(),
            function: returned.clone(),
        };
        attach_returns(
            &mut groups,
            [(
                returned_id.clone(),
                vec![FunctionReturn {
                    pr: "synthetic-cycle-pull".into(),
                    comment: "Recheck recursion".into(),
                }],
            )]
            .into(),
        )
        .unwrap();
        retain_returned_work(&foreign, &mut groups, &contexts);
        let group = groups
            .iter()
            .find(|g| g.iter().any(|f| f.id == returned_id))
            .unwrap();
        assert_eq!(group.len(), if cycle { 2 } else { 1 });
        assert_eq!(group.iter().any(|f| f.id.function.library == "b"), cycle);
        assert!(groups
            .iter()
            .flatten()
            .any(|f| f.id.function.library == "b"));
        assert!(
            groups.iter().flatten().all(|f| {
                (f.id.firmware != "13.60" || f.id.function != returned)
                    && (f.id.firmware != "12.00" || f.id.function != target)
            }),
            "a return cannot introduce the selected copy or its foreign caller"
        );
        let mut removed =
            queue_groups_rooted(foreign.clone(), Some(std::slice::from_ref(&target)), &roots);
        retain_returned_work(&foreign, &mut removed, &contexts);
        assert!(removed.iter().flatten().all(|f| f.id.firmware == "13.60"));
    }
}
