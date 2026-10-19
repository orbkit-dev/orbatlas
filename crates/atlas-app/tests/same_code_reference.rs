// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-100.7 (decision-22: the reference held to rules, never to a recording of it): the same code
//! is read from the reference's identity kind for every function each library's file lists in a
//! class, on each platform: each match is an export of the class, never the function itself, and
//! where the function is not the class's first member the first is among them. The control, a
//! planted broken copy: the class file taken away, nothing is matched.

mod support;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use atlas_app::same_code::Read;
use atlas_format::identity::{self as model, ClassList, Identity};

/// Each function of `library`'s file in a class, by its start; with its class and whether it is
/// its first member.
fn listed(root: &Path, library: &str, classes: &ClassList) -> Vec<(u64, u64, bool)> {
    let doc = model::read(&model::library_file(root, library)).unwrap_or_else(|e| panic!("{e}"));
    let file = Identity::of(&doc[model::KIND]).unwrap_or_else(|e| panic!("{e}"));
    file.functions
        .iter()
        .filter_map(|f| {
            let class = f.class?;
            let first = &classes.classes[class as usize].first;
            Some((
                f.start.0,
                class,
                first.image == file.image && first.at == f.start,
            ))
        })
        .collect()
}

/// `library`'s measurement on the platform root `root`, as the app reads it, read once.
fn measured_of(
    root: &Path,
    library: &str,
    docs: &mut BTreeMap<String, Option<Arc<serde_json::Value>>>,
) -> Option<Arc<serde_json::Value>> {
    docs.entry(library.to_string())
        .or_insert_with(|| {
            atlas_generate::generate::measured_for(root, library)
                .ok()
                .map(Arc::new)
        })
        .clone()
}

#[test]
fn the_same_code_is_read_for_every_function_the_reference_lists() {
    let measured = support::root().join("measured");
    let (mut asked, mut opened) = (0, 0);
    for platform in ["ps4", "ps5"] {
        let root = atlas_format::layout::root(&measured, platform);
        let doc = model::read(&model::classes_file(&root)).unwrap_or_else(|e| panic!("{e}"));
        let classes = ClassList::of(&doc[model::KIND]).unwrap_or_else(|e| panic!("{e}"));
        let mut read = Read::default();
        let mut docs = BTreeMap::new();
        for library in atlas_format::layout::libraries(&root) {
            if !model::library_file(&root, &library).is_file() {
                continue;
            }
            for (id, class, first) in listed(&root, &library, &classes) {
                asked += 1;
                let c = &classes.classes[class as usize];
                let members: BTreeSet<(&str, u64)> = c
                    .members()
                    .filter(|(m, _)| !m.nids.is_empty())
                    .map(|(m, _)| (m.image.as_str(), m.at.0))
                    .collect();
                let Some(mut same) = read.same(&root, &library, id) else {
                    // Only the first member, whose class holds no other export, has none.
                    assert!(
                        first && members.len() == 1,
                        "{platform} {library} {id:#x}: none"
                    );
                    continue;
                };
                assert_eq!(c.nid_sets, same.nid_sets);
                // Each link opens a function its library measures at the match's address.
                atlas_app::same_code::opened(&mut same, &mut |l| measured_of(&root, l, &mut docs));
                for m in &same.same {
                    if let Some(o) = &m.opens {
                        let doc = measured_of(&root, &o.library, &mut docs).expect("measured");
                        let at = doc["functions"][o.function.as_str()]["address"]
                            .as_str()
                            .map(str::to_string);
                        assert_eq!(
                            Some(format!("{:#x}", m.address)),
                            at,
                            "{platform} {library} {id:#x}: {o:?} is not measured there"
                        );
                        opened += 1;
                    }
                }
                for m in &same.same {
                    assert!(
                        members.contains(&(m.image.as_str(), m.address)),
                        "{platform} {library} {id:#x}: {} {:#x} is no export of class {class}",
                        m.image,
                        m.address
                    );
                    assert!(!m.nids.is_empty());
                }
                if !first {
                    let f = &c.first;
                    assert!(
                        same.same
                            .iter()
                            .any(|m| m.image == f.image && m.address == f.at.0),
                        "{platform} {library} {id:#x}: the class's first member is not shown"
                    );
                }
            }
        }
    }
    assert!(asked > 0, "the reference lists no function in a class");
    assert!(opened > 0, "no match opens a function");

    // The control: a copy of PS4's root with its class file taken away matches nothing.
    let from = atlas_format::layout::root(&measured, "ps4");
    let to = std::env::temp_dir().join(format!("atlas-app-same-reference-{}", std::process::id()));
    std::fs::remove_dir_all(&to).ok();
    let library = "libkernel";
    let dir = atlas_format::layout::library_dir(&to, library);
    std::fs::create_dir_all(&dir).expect("mkdir");
    for entry in std::fs::read_dir(atlas_format::layout::library_dir(&from, library)).expect("ls") {
        let path = entry.expect("entry").path();
        std::fs::copy(&path, dir.join(path.file_name().expect("a name"))).expect("cp");
    }
    let doc = model::read(&model::classes_file(&from)).unwrap_or_else(|e| panic!("{e}"));
    let classes = ClassList::of(&doc[model::KIND]).unwrap_or_else(|e| panic!("{e}"));
    let (id, _, _) = listed(&to, library, &classes)
        .into_iter()
        .find(|(_, _, first)| !first)
        .expect("a function of libkernel not its class's first");
    let mut read = Read::default();
    assert_eq!(None, read.same(&to, library, id));
    std::fs::remove_dir_all(&to).ok();
}
