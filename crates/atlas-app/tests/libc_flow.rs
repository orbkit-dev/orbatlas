// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ABI-163: an argument that reaches, whole, a parameter of an import from libc's own library
//! (libSceLibcInternal), which nothing measures, is proposed that parameter's name and type from
//! the pinned page, as an argument-flow source whose chain names the page and line; nothing is
//! written until a person takes it. A libc function linked into the module itself (memmove) is
//! proposed from its page too, and an argument reaching ioctl's third parameter is proposed a
//! pointer to the size its command encodes. The controls: an argument that arrives narrowed, one
//! that reaches a position the page does not have, an _IO command, and the same import from
//! another library propose nothing. ⚠ A missing toolchain or pinned FreeBSD tree is a failure,
//! never a skip.

mod support;

use std::path::{Path, PathBuf};

use atlas_app::{NamesPath, Origin, Session, Suggestion};
use atlas_choices::names::nid;

fn root() -> PathBuf {
    support::root().to_path_buf()
}

const PAGES: &[&str] = &["lib/libc/string/memcpy.3", "lib/libc/string/memmove.3"];

/// libc_caller.c's module importing memcpy from `from`, measured, with ps4libdoc naming memcpy,
/// memmove and ioctl, the pinned tree's memcpy and memmove pages, and its syscalls.master.
fn session(dir: &Path, from: &str) -> Session {
    let _ = std::fs::remove_dir_all(dir);
    let module = support::sce_module::build_libc_caller(&dir.join("build"), from)
        .expect("libc_caller.c builds");
    let placed = dir.join("ps4/firmware/1.00/system/common/lib/libSceLibcCaller.sprx");
    std::fs::create_dir_all(placed.parent().expect("a parent")).expect("mkdir");
    std::fs::copy(&module, &placed).expect("placed");
    let options = atlas_measure::ingest::Options {
        library: "libSceLibcCaller".into(),
        ..Default::default()
    };
    let measured = atlas_measure::ingest::ingest(&placed, &options).expect("ingests");
    let trees = support::pins::read_freebsd(&root().join("pins.toml")).expect("the trees");
    let tree = trees[0].checkout().expect("a tree");
    let pages = dir.join("freebsd");
    std::fs::create_dir_all(pages.join("lib/libc/string")).expect("mkdir");
    for page in PAGES {
        let from = tree.join(page);
        let text = std::fs::read_to_string(&from)
            .unwrap_or_else(|e| panic!("{}: {e}: run `cargo xtask bootstrap`", from.display()));
        std::fs::write(pages.join(page), text).expect("write");
    }
    let external = dir.join("external/ps4libdoc");
    std::fs::create_dir_all(&external).expect("mkdir");
    let known = serde_json::json!({"names": {
        nid("memcpy"): "memcpy", nid("memmove"): "memmove", nid("ioctl"): "ioctl"}});
    std::fs::write(external.join("known-names.json"), known.to_string()).expect("write");
    std::fs::create_dir_all(dir.join("names")).expect("mkdir");
    let path = NamesPath::new(dir.join("names/libSceLibcCaller.yaml")).expect("a names path");
    Session::from_parts(path, measured, None)
        .expect("opens")
        .with_external(&external)
        .expect("external/")
        .with_freebsd(&pages, &trees[0].label())
        .expect("the pages")
        .with_syscalls(&tree.join("sys/kern/syscalls.master"), trees[0].short())
        .expect("syscalls.master")
}

/// The suggestions for argument `position` of `function` that `origin` backs.
fn by(s: &Session, function: &str, position: usize, origin: Origin) -> Vec<Suggestion> {
    s.suggestions(&nid(function), position)
        .into_iter()
        .filter(|x| x.origins().contains(&origin))
        .collect()
}

fn unchecked(s: &Session, function: &str, position: usize) -> Vec<Suggestion> {
    by(s, function, position, Origin::FlowPageUnchecked)
}

/// The one suggestion `origin` backs: its name, type and the chain its source holds.
fn one(
    s: &Session,
    function: &str,
    position: usize,
    origin: Origin,
) -> (String, Option<String>, String) {
    let found = by(s, function, position, origin);
    assert_eq!(1, found.len(), "{function} {position}: {found:#?}");
    let b = found[0]
        .backing
        .iter()
        .find(|b| b.origin == origin)
        .expect("backed");
    assert_eq!("argument-flow", b.source["kind"], "{:?}", b.source);
    let chain = b.source["chain"].as_str().unwrap_or("").to_string();
    (found[0].name.clone(), found[0].ty.clone(), chain)
}

#[test]
fn a_whole_flow_into_libcs_memcpy_proposes_its_pages_names_and_types() {
    let tmp = std::env::temp_dir();
    let dir = tmp.join(format!("ps4-abi-libc-flow-{}", std::process::id()));
    let s = session(&dir, "libSceLibcInternal");
    let u = Origin::FlowPageUnchecked;
    let (name, ty, chain) = one(&s, "sceLibcCallerCopy", 0, u);
    assert_eq!(("dst", Some("void *")), (name.as_str(), ty.as_deref()));
    assert!(
        chain.contains("memcpy.3:46")
            && chain.contains("not checked against a measurement")
            && chain.contains("parameter 0 of memcpy"),
        "{chain}"
    );
    let (name, ty, _) = one(&s, "sceLibcCallerCopy", 2, u);
    assert_eq!(("len", Some("size_t")), (name.as_str(), ty.as_deref()));
    // In another register, the value still arrives whole: argument 0 is memcpy's src, and the chain
    // names both positions.
    let (name, ty, chain) = one(&s, "sceLibcCallerSwap", 0, u);
    assert_eq!(
        ("src", Some("const void *")),
        (name.as_str(), ty.as_deref())
    );
    assert!(
        chain.contains("argument 0 of") && chain.contains("parameter 1 of memcpy"),
        "{chain}"
    );
    // Nothing is written until a person takes it.
    assert!(!s.is_dirty());

    // The controls: narrowed on the way, and a position the page does not have; each a measured
    // edge into memcpy that proposes nothing.
    let edge = |function: &str, position: u64| {
        s.measured()["functions"][nid(function)]["flows"]["edges"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|e| e["position"] == position && e["nid"] == nid("memcpy"))
            .cloned()
            .unwrap_or_else(|| panic!("{function} {position} reaches memcpy"))
    };
    assert!(edge("sceLibcCallerNarrow", 2)["bits"].as_u64() < Some(64));
    assert_eq!(3, edge("sceLibcCallerExtra", 3)["callee_position"]);
    assert!(unchecked(&s, "sceLibcCallerNarrow", 2).is_empty());
    assert!(!unchecked(&s, "sceLibcCallerNarrow", 0).is_empty());
    assert!(unchecked(&s, "sceLibcCallerExtra", 3).is_empty());
    assert!(!unchecked(&s, "sceLibcCallerExtra", 2).is_empty());

    // A libc function linked into the module itself: its page, checked against its measurement.
    let (name, ty, chain) = one(&s, "sceLibcCallerMove", 1, Origin::FlowPage);
    assert_eq!(
        ("src", Some("const void *")),
        (name.as_str(), ty.as_deref())
    );
    assert!(
        chain.contains("parameter 1 of memmove") && chain.contains("memmove.3"),
        "{chain}"
    );

    // ioctl's third argument: a pointer to the 68 bytes _IOR('S', 2, 68) says the kernel writes.
    let (name, ty, chain) = one(&s, "sceLibcCallerIoctl", 1, Origin::FlowIoctl);
    assert_eq!(("data", Some("void *")), (name.as_str(), ty.as_deref()));
    assert!(
        chain.contains("_IOR('S', 2, 68)")
            && chain.contains("68 byte(s)")
            && chain.contains("the kernel writes"),
        "{chain}"
    );
    // The control: _IO('t', 13) encodes no size, and proposes nothing.
    assert!(by(&s, "sceLibcCallerIoctlVoid", 1, Origin::FlowIoctl).is_empty());
    std::fs::remove_dir_all(&dir).ok();

    // The control: the same import from another library proposes nothing.
    let dir = tmp.join(format!("ps4-abi-libc-flow-other-{}", std::process::id()));
    let s = session(&dir, "libSceNotLibc");
    assert!(unchecked(&s, "sceLibcCallerCopy", 0).is_empty());
    std::fs::remove_dir_all(&dir).ok();
}
