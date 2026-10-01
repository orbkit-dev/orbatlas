// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi decision-20, ABI-61: a measured layout's fields proposed from the structure FreeBSD's prototype
//! says the argument points to, and accepted with their `freebsd` sources. ⚠ The pinned trees and
//! LLVM are required: a missing one fails, never skips.

mod support;

use atlas_app::{NamesPath, Session, Sourced};
use atlas_shared::nid;
use serde_json::{json, Value};

const AGREES: &str = "libkernel:agrees:arg1";
const STRADDLES: &str = "libkernel:straddles:arg1";

fn layout(accesses: &[(u64, u64)]) -> Value {
    let fstat = nid("sceKernelFstat");
    json!({"from": {"function_nid": fstat, "arg": 1},
           "write_extent": {"bytes": 120, "method": "a test", "assumes": "a test", "task": "ABI-1"},
           "accesses": accesses.iter().map(|(o, w)| json!({"offset": o, "width": w,
               "access": "write", "zero": false, "evidence": "a test", "at": "0x10"}))
               .collect::<Vec<_>>()})
}

const RMTP_CLEARED: &str = "libkernel:rmtp-cleared:arg1";
const RMTP_STORED: &str = "libkernel:rmtp-stored:arg1";

/// sceKernelNanosleep's `rmtp`, 16 bytes written by one 16-byte store: of zero, or of something else.
fn rmtp(zero: bool) -> Value {
    json!({"from": {"function_nid": nid("sceKernelNanosleep"), "arg": 1},
           "write_extent": {"bytes": 16, "method": "a test", "assumes": "a test", "task": "ABI-1"},
           "accesses": [{"offset": 0, "width": 16, "access": "write", "zero": zero,
                         "evidence": "a test", "at": "0x10"}]})
}

/// sceKernelFstat measured as a thin wrapper over syscall 189 (ps4-abi ABI-5), whose second argument is
/// measured twice: once agreeing with struct stat, once with a 4-byte store across st_dev's end.
fn session(dir: &std::path::Path) -> Session {
    let fstat = nid("sceKernelFstat");
    let nanosleep = nid("sceKernelNanosleep");
    let wrapper = |nid: &str, syscall: u64| {
        json!({"nid": nid, "library": "libkernel", "address": "0x10",
            "arity": {"floor": {"value": 2, "source": "a test", "assumes": "a test",
                                "method": "a test", "task": "ABI-1"}},
            "wrapper": {"value": true, "syscall": syscall}, "not_established": {}})
    };
    let measured = json!({"schema": "ps4-abi/4", "library": "libkernel",
        "functions": {fstat.clone(): wrapper(&fstat, 189),
                      nanosleep.clone(): wrapper(&nanosleep, 240)},
        "structures": {AGREES: layout(&[(0, 4), (72, 8), (24, 16)]),
                       STRADDLES: layout(&[(0, 4), (2, 4)]),
                       RMTP_CLEARED: rmtp(true), RMTP_STORED: rmtp(false)}});
    let names = format!(
        "schema: \"{}\"\nlibrary: \"libkernel\"\n\nfunctions:\n- function: \"sceKernelFstat\"\n\
         - function: \"sceKernelNanosleep\"\n",
        atlas_choices::names::SCHEMA
    );
    std::fs::create_dir_all(dir.join("names")).expect("mkdir");
    let trees = support::settings().trees;
    let master = trees[0]
        .checkout()
        .expect("HOME")
        .join("sys/kern/syscalls.master");
    Session::from_parts(
        NamesPath::new(dir.join("names/libkernel.yaml")).expect("a names path"),
        measured,
        Some(&names),
    )
    .expect("opens")
    .with_tools(support::tools().clone())
    .with_syscalls(&master, trees[0].short())
    .expect("cargo xtask bootstrap fetched the tree")
    .with_freebsd_headers(trees, support::settings().bin)
}

fn name(s: &mut Session, key: &str) {
    s.name_structure(key, "SceKernelStat").expect("named");
    s.type_source(
        key,
        Sourced::Structure,
        &["structure"],
        "reading libkernel.sprx 0x10",
    )
    .expect("sourced");
}

/// AC2, AC3: the layout that agrees gets struct stat's fields from syscalls.master's `struct stat *`,
/// each with a `freebsd` source at its line in sys/sys/stat.h, and check accepts them. The control:
/// the layout with a store across st_dev's end gets nothing, and accepting it changes nothing.
#[test]
fn a_structure_is_proposed_where_every_access_agrees_and_accepted_with_its_sources() {
    let dir = std::env::temp_dir().join(format!("ps4-abi-layout-{}", std::process::id()));
    let mut s = session(&dir);

    let proposals = s.freebsd_layout_proposals(AGREES).expect("proposals");
    assert_eq!(2, proposals.len(), "one per pinned tree");
    let (found, fields) = s.freebsd_layout_proposal(AGREES).expect("agrees");
    assert_eq!(
        ("stat", "sys/sys/stat.h"),
        (found.tag.as_str(), found.header.as_str())
    );
    assert_eq!(Some("st_dev"), fields[0]["name"].as_str());

    let refused = s
        .accept_freebsd_layout(AGREES)
        .expect_err("a layout with no name is not written");
    assert!(
        refused.0.contains("name the structure first"),
        "{}",
        refused.0
    );
    name(&mut s, AGREES);
    let what = s.accept_freebsd_layout(AGREES).expect("accepted");
    assert!(what.contains("struct stat (sys/sys/stat.h:"), "{what}");
    let i = s.structure_entry(AGREES).expect("an entry");
    let entry = &s.names()["structures"][i];
    assert_eq!(json!(fields), entry["fields"]);
    let first = &entry["fields"][0];
    assert_eq!(json!("uint32_t"), first["type"]);
    assert_eq!("freebsd", first["sources"][0]["kind"]);
    assert_eq!(json!(found.commit), first["sources"][0]["commit"]);
    let faults: Vec<_> = s
        .faults()
        .into_iter()
        .filter(|f| f.at.starts_with("structures."))
        .collect();
    assert!(faults.is_empty(), "{faults:?}");
    // And it survives the file's own format.
    let back = atlas_choices::names::read(&s.render()).expect("reads back");
    assert_eq!(entry["fields"], back["structures"][0]["fields"]);

    let why = s
        .freebsd_layout_proposal(STRADDLES)
        .expect_err("a store across st_dev's end");
    assert!(
        matches!(&why, atlas_app::LayoutRefusal::Disagrees(w)
            if w.iter().any(|w| w.contains("straddles the end of st_dev"))),
        "{why}"
    );
    let before = s.names().clone();
    s.name_structure(STRADDLES, "SceKernelStat2")
        .expect("named");
    let after_naming = s.names().clone();
    assert!(s.accept_freebsd_layout(STRADDLES).is_err());
    assert_eq!(after_naming, *s.names());
    assert_ne!(before, after_naming);
    std::fs::remove_dir_all(&dir).ok();
}

/// ps4-abi decision-21's amendment, ps4-abi ABI-69 AC2: sceKernelNanosleep's `rmtp` with one 16-byte clear gets
/// struct timespec's tv_sec and tv_nsec from syscalls.master's `struct timespec *`, and check
/// accepts them, though no access began at tv_nsec. The control: a 16-byte store of something else
/// straddles tv_sec's end, and nothing is proposed.
#[test]
fn a_wide_clear_across_timespec_is_proposed_and_accepted() {
    let dir = std::env::temp_dir().join(format!("ps4-abi-layout-clear-{}", std::process::id()));
    let mut s = session(&dir);

    let (found, fields) = s.freebsd_layout_proposal(RMTP_CLEARED).expect("agrees");
    assert_eq!("timespec", found.tag);
    let names: Vec<&str> = fields.iter().filter_map(|f| f["name"].as_str()).collect();
    assert_eq!(vec!["tv_sec", "tv_nsec"], names);
    s.name_structure(RMTP_CLEARED, "SceKernelTimespec")
        .expect("named");
    s.type_source(
        RMTP_CLEARED,
        Sourced::Structure,
        &["structure"],
        "reading libkernel.sprx 0x10",
    )
    .expect("sourced");
    let what = s.accept_freebsd_layout(RMTP_CLEARED).expect("accepted");
    assert!(what.contains("struct timespec"), "{what}");
    let faults: Vec<_> = s
        .faults()
        .into_iter()
        .filter(|f| f.at.starts_with("structures."))
        .collect();
    assert!(faults.is_empty(), "{faults:?}");

    let why = s
        .freebsd_layout_proposal(RMTP_STORED)
        .expect_err("a non-zero store across tv_sec's end");
    assert!(
        matches!(&why, atlas_app::LayoutRefusal::Disagrees(w)
            if w.iter().any(|w| w.contains("straddles the end of tv_sec"))),
        "{why}"
    );
    std::fs::remove_dir_all(&dir).ok();
}
