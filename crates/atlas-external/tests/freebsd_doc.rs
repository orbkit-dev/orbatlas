// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi decision-24: FreeBSD's one-line descriptions, transposed into external/freebsd-man, and the
//! matching that decides which function gets one (ps4-abi ABI-45).

mod support;

use atlas_external::freebsd_doc::{stale, transpose, tree_descriptions, COLUMNS, FILE};
use atlas_external::freebsd_man::freebsd_name;
use serde_json::json;
use support::Scratch;

/// ⚠ What the transposition writes is held to a directory byte for byte, as `--check` holds
/// external/freebsd-man. The control: a copy with one description changed is reported, and only
/// that file.
#[test]
fn a_directory_is_stale_where_it_is_not_what_the_transposition_writes() {
    let files = transpose(&atlas_testkit::pins::trees::<atlas_external::Tree>())
        .expect("every pinned tree is fetched");
    let scratch = Scratch::new("doc-stale");
    for (name, text) in &files {
        std::fs::write(scratch.0.join(name), text).expect("write");
    }
    assert_eq!(Vec::<String>::new(), stale(&scratch.0, &files));
    let path = scratch.0.join(FILE);
    let text = std::fs::read_to_string(&path).expect("read");
    let changed = text.replacen("\tremove a mapping\t", "\tremove a mapping, quickly\t", 1);
    assert_ne!(text, changed, "munmap(2)'s line is there to change");
    std::fs::write(&path, changed).expect("write");
    let found = stale(&scratch.0, &files);
    assert_eq!(1, found.len(), "{found:?}");
    assert!(found[0].contains(FILE), "{found:?}");
}

/// Every pinned tree gives lines, in pins.toml's order, each naming its tree's commit.
#[test]
fn every_pinned_tree_is_transposed_in_order() {
    let trees = atlas_testkit::pins::trees::<atlas_external::Tree>();
    let files = transpose(&trees).expect("every pinned tree is fetched");
    let text = &files[FILE];
    assert_eq!(Some(COLUMNS), text.lines().next());
    let mut order: Vec<&str> = Vec::new();
    for line in text.lines().skip(1) {
        let commit = line.rsplit('\t').next().expect("a commit");
        if order.last() != Some(&commit) {
            order.push(commit);
        }
    }
    let pinned: Vec<&str> = trees.iter().map(|t| t.commit.as_str()).collect();
    assert_eq!(pinned, order);
}

/// A tree built for this test, whose answer is known by construction: the page named for the
/// function is the one taken, a page without `.Nd` gives no line, and the text is one line.
#[test]
fn a_tree_gives_the_nd_of_the_page_named_for_each_function() {
    let scratch = Scratch::new("doc-tree");
    let dir = scratch.0.join("lib/libc/sys");
    std::fs::create_dir_all(&dir).expect("mkdir");
    let page = |nd: Option<&str>, names: &[&str]| {
        let mut s = String::from(".Dd today\n.Dt T 2\n.Sh NAME\n.Nm x\n");
        if let Some(nd) = nd {
            s.push_str(&format!(".Nd {nd}\n"));
        }
        s.push_str(".Sh SYNOPSIS\n");
        for n in names {
            s.push_str(&format!(".Ft int\n.Fn {n} \"int fd\"\n"));
        }
        s
    };
    std::fs::write(
        dir.join("aaa.2"),
        page(Some("lists close too"), &["close", "aaa"]),
    )
    .expect("w");
    std::fs::write(
        dir.join("close.2"),
        page(Some("delete a descriptor"), &["close"]),
    )
    .expect("w");
    std::fs::write(dir.join("quiet.2"), page(None, &["quiet"])).expect("w");
    let found = tree_descriptions(&scratch.0, "c0ffee").expect("scans");
    let by: std::collections::BTreeMap<&str, (&str, &str, &str)> = found
        .iter()
        .map(|d| {
            (
                d.name.as_str(),
                (d.text.as_str(), d.page.as_str(), d.section.as_str()),
            )
        })
        .collect();
    assert_eq!(
        Some(&("delete a descriptor", "lib/libc/sys/close.2", "2")),
        by.get("close")
    );
    assert_eq!(
        Some(&("lists close too", "lib/libc/sys/aaa.2", "2")),
        by.get("aaa")
    );
    assert_eq!(None, by.get("quiet"), "no .Nd, no line");
    assert!(found.iter().all(|d| d.commit == "c0ffee"));
}

/// One matching for the TUI and the generator (ps4-abi decision-24): the function's own name, an errno
/// wrapper's callee, a forwarder's callee, then a rule of the export name — each only where a page
/// exists. The control: with no page, nothing matches.
#[test]
fn a_function_is_matched_by_its_name_its_callee_or_a_rule() {
    let pages = ["munmap", "pthread_mutex_destroy", "fstat"];
    let has_page = |n: &str| pages.contains(&n);
    let names = |n: &str| match n {
        "a" => Some("sceKernelMunmap".to_string()),
        "b" => Some("_fstat".to_string()),
        "c" => Some("scePthreadMutexDestroy".to_string()),
        "d" => Some("munmap".to_string()),
        _ => None,
    };
    let plain = json!({});
    let matched = |nid: &str, record: &serde_json::Value, written: Option<&str>| {
        freebsd_name(nid, record, written, &names, &has_page)
    };
    assert_eq!(
        Some("munmap".to_string()),
        matched("d", &plain, None).map(|m| m.0)
    );
    let (name, how) = matched("x", &json!({"errno_wrapper": {"callee_nid": "b"}}), None)
        .expect("the wrapper's callee");
    assert_eq!("fstat", name);
    assert!(how.contains("errno-wrapper"), "{how}");
    let (name, how) =
        matched("x", &json!({"forwarder": {"callee_nid": "d"}}), None).expect("a forwarder");
    assert_eq!("munmap", name);
    assert!(how.contains("forwarder"), "{how}");
    let (name, how) = matched("c", &plain, None).expect("the rule");
    assert_eq!("pthread_mutex_destroy", name);
    assert!(how.contains("scePthreadXxxYyy"), "{how}");
    let (name, _) = matched("zz", &plain, Some("sceKernelMunmap")).expect("a written name's rule");
    assert_eq!("munmap", name);
    // The control: the same functions with no page match nothing.
    let none = |_: &str| false;
    for nid in ["a", "b", "c", "d"] {
        assert_eq!(None, freebsd_name(nid, &plain, None, &names, &none));
    }
}
