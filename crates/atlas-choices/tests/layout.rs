// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi decision-20, ABI-61: a structure from the pinned FreeBSD trees' headers, laid out for amd64 by the
//! pinned clang (atlas-external's tests hold that reading), proposed only where a measured layout
//! agrees with it. ⚠ The pinned trees and LLVM are required: a missing one fails, never skips.

mod support;

use atlas_choices::layout::{disagreements, fields};
use atlas_external::freebsd_layout::{read, Layout};
use atlas_external::Tree;
use serde_json::{json, Value};

use atlas_testkit::pins::trees;
use support::{bin, check};

fn stat(tree: &Tree) -> Layout {
    read(tree, &bin(), "struct stat *").unwrap_or_else(|e| panic!("{}: {e}", tree.label()))
}

fn record(extent: u64, accesses: &[(u64, u64)]) -> Value {
    json!({"from": {"function_nid": "x", "arg": 1},
           "write_extent": {"bytes": extent, "method": "a test", "assumes": "a test", "task": "ABI-1"},
           "accesses": accesses.iter().map(|(o, w)| json!({"offset": o, "width": w,
               "access": "write", "zero": false})).collect::<Vec<_>>()})
}

/// AC2: accesses each inside one member, and an extent within the structure, agree. Each control
/// plants one disagreement: an access across st_dev's end, an access past the structure, an extent
/// past it, an extent that ends inside a member, and no extent at all.
#[test]
fn a_layout_is_held_to_every_access_and_to_the_extent() {
    let layout = stat(&trees::<atlas_external::Tree>().remove(0));
    let size = layout.size;
    let dev = &layout.members[0];
    let agreeing = record(size, &[(0, dev.size), (72, 8), (24, 16)]);
    assert_eq!(Vec::<String>::new(), disagreements(&layout, &agreeing));

    let straddling = record(size, &[(0, dev.size + 2)]);
    let why = disagreements(&layout, &straddling);
    assert!(
        why.iter()
            .any(|w| w.contains("straddles the end of st_dev")),
        "{why:?}"
    );
    let past = record(size, &[(size - 4, 8)]);
    assert!(disagreements(&layout, &past)
        .iter()
        .any(|w| w.contains("runs past")));
    let longer = record(size + 8, &[(0, 4)]);
    assert!(disagreements(&layout, &longer)
        .iter()
        .any(|w| w.contains("is past struct stat")));
    let inside = record(76, &[(0, 4)]);
    assert!(disagreements(&layout, &inside)
        .iter()
        .any(|w| w.contains("ends inside st_size")));
    let none = json!({"accesses": []});
    assert!(!disagreements(&layout, &none).is_empty());
}

/// The fields cover the extent exactly, each member with a `freebsd` source at its line, and
/// `ps4-abi check` accepts them over the layout they agree with. A member every byte of which an
/// access reached takes a type; one no access reached keeps its name over bytes. The control: the
/// same fields over an extent 8 bytes longer are refused by check.
#[test]
fn the_proposed_fields_pass_check_over_the_layout_they_agree_with() {
    let layout = stat(&trees::<atlas_external::Tree>().remove(0));
    let accesses = [(0, 4), (72, 8)];
    let doc = |extent: u64, proposed: Vec<Value>| {
        let measured = json!({"library": "libkernel", "functions": {},
            "structures": {"libkernel:x:arg1": record(extent, &accesses)}});
        let names = json!({"schema": atlas_choices::names::SCHEMA, "library": "libkernel",
            "functions": [],
            "structures": [{"id":"str_659406a5571f618c76ff4d9eb424693487e126e7b9d048c5d49d002e5ef700ad", "structure": "SceKernelStat", "measured": "libkernel:x:arg1",
                "fields": proposed,
                "sources": [{"for": ["structure"], "kind": "reading", "image": "libkernel.sprx",
                             "at": "0x10"}]}]});
        check(names.as_object().expect("an object"), &measured)
    };
    let proposed = fields(&layout, &record(layout.size, &accesses));
    assert_eq!(layout.members.len(), proposed.len());
    assert_eq!(
        json!([{"for": ["name", "type"], "kind": "freebsd", "commit": layout.commit,
                "at": format!("sys/sys/stat.h:{}", layout.members[0].line)}]),
        proposed[0]["sources"]
    );
    let typed = |name: &str| {
        proposed
            .iter()
            .find(|f| f["name"] == name)
            .map(|f| f["type"].clone())
    };
    assert_eq!(Some(json!("uint32_t")), typed("st_dev"));
    assert_eq!(Some(json!("int64_t")), typed("st_size"));
    assert_eq!(Some(json!("uint8_t[8]")), typed("st_blocks"));
    assert_eq!(
        Vec::<atlas_choices::names::Fault>::new(),
        doc(layout.size, proposed.clone())
    );
    assert!(!doc(layout.size + 8, proposed).is_empty());

    // Over a shorter extent that ends where a member ends, the members past it are left out.
    let short = fields(&layout, &record(24, &[(0, 4)]));
    let end = short.last().map_or(0, |f| {
        f["offset"].as_u64().unwrap_or(0)
            + atlas_shared::types::type_size(
                f["type"].as_str().unwrap_or(""),
                &std::collections::BTreeMap::<String, u64>::new(),
            )
            .unwrap_or(0)
    });
    assert_eq!(24, end);
}

/// ps4-abi decision-21's amendment: a store of zero wider than 8 bytes is a clear and may cross members.
/// struct timespec with one 16-byte clear proposes tv_sec and tv_nsec, and check accepts them. The
/// control: the same 16 bytes stored non-zero straddle tv_sec's end, and nothing is proposed.
#[test]
fn a_wide_clear_may_cross_the_members_of_a_proposed_structure() {
    for tree in trees::<atlas_external::Tree>() {
        let layout = read(&tree, &bin(), "struct timespec *").expect("struct timespec");
        assert_eq!(
            vec![("tv_sec", 0), ("tv_nsec", 8)],
            layout
                .members
                .iter()
                .map(|m| (m.name.as_str(), m.offset))
                .collect::<Vec<_>>()
        );
        let with = |zero: bool| {
            json!({"from": {"function_nid": "x", "arg": 1},
                   "write_extent": {"bytes": 16, "method": "a test", "assumes": "a test", "task": "ABI-1"},
                   "accesses": [{"offset": 0, "width": 16, "access": "write", "zero": zero}]})
        };
        let clear = with(true);
        assert_eq!(Vec::<String>::new(), disagreements(&layout, &clear));
        let proposed = fields(&layout, &clear);
        assert_eq!(
            vec![("tv_sec", "int64_t"), ("tv_nsec", "int64_t")],
            proposed
                .iter()
                .map(|f| (
                    f["name"].as_str().unwrap_or(""),
                    f["type"].as_str().unwrap_or("")
                ))
                .collect::<Vec<_>>()
        );
        let measured = json!({"library": "libkernel", "functions": {},
            "structures": {"libkernel:x:arg1": clear}});
        let names = json!({"schema": atlas_choices::names::SCHEMA, "library": "libkernel",
            "functions": [],
            "structures": [{"id":"str_314214f5eae885a095b065950897d7d5a21be3c9255dd894d03e670e33d49c85", "structure": "SceKernelTimespec", "measured": "libkernel:x:arg1",
                "fields": proposed,
                "sources": [{"for": ["structure"], "kind": "reading", "image": "libkernel.sprx",
                             "at": "0x10"}]}]});
        assert_eq!(
            Vec::<atlas_choices::names::Fault>::new(),
            check(names.as_object().expect("an object"), &measured)
        );

        let stored = disagreements(&layout, &with(false));
        assert!(
            stored
                .iter()
                .any(|w| w.contains("straddles the end of tv_sec")),
            "{stored:?}"
        );
    }
}
