// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ABI-165: a constant set bound to what a function returns, and to a libc function's parameter by
//! the name its page gives it, reaches Ghidra's C as an enum: `return SCE_TINY_ERROR`, and
//! `open(path,O_RDONLY)`, flags OR'd; an ioctl call's command is decoded by FreeBSD's
//! sys/sys/ioccom.h as a comment. Each with its control: the same names unbound read the numbers,
//! and the same constant passed to another import is not decoded. ps4-abi check refuses a binding
//! to nothing. ⚠ A missing decomp, toolchain or pinned tree is a failure, never a skip.

mod support;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use atlas_app::code::Code;
use atlas_app::workbench::Workbench;
use atlas_app::{NamesPath, Session};
use atlas_choices::names::nid;
use serde_json::json;

fn root() -> PathBuf {
    support::root().to_path_buf()
}

const PAGES: &[&str] = &["lib/libc/sys/open.2", "lib/libc/sys/ioctl.2"];

fn reading() -> serde_json::Value {
    json!([{"for": ["binding"], "kind": "reading", "image": "libSceLibcCalls.sprx", "at": "0x0"}])
}

/// The names file: sceLibcCallsStatus declared, two sets, and with `bound` their bindings.
fn names(bound: bool) -> String {
    let named = json!([{"for": ["value", "name"], "kind": "reading",
                        "image": "libSceLibcCalls.sprx", "at": "0x0"}]);
    let typed = json!([{"for": ["name", "type"], "kind": "reading",
                        "image": "libSceLibcCalls.sprx", "at": "0x0"}]);
    let mut doc = json!({
        "schema": atlas_choices::names::SCHEMA,
        "library": "libSceLibcCalls",
        "functions": [{
            "function": "sceLibcCallsStatus",
            "returns": "int32_t",
            "params": [{"name": "x", "type": "int32_t", "sources": typed}],
            "sources": [{"for": ["returns"], "kind": "reading",
                         "image": "libSceLibcCalls.sprx", "at": "0x0"}],
        }],
        "constants": [
            {"set": "oflags", "kind": "flags", "values": [
                {"value": 0, "name": "O_RDONLY", "sources": named},
                {"value": 1, "name": "O_WRONLY", "sources": named},
                {"value": 512, "name": "O_CREAT", "sources": named},
            ]},
            {"set": "tiny_status", "kind": "enum", "values": [
                {"value": -0x7e83ffea_i64, "name": "SCE_TINY_ERROR", "sources": named},
                {"value": 22, "name": "TINY_EINVAL", "sources": named},
            ]},
        ],
    });
    if bound {
        doc["bindings"] = json!([
            {"set": "oflags", "function": "open", "param": "flags", "sources": reading()},
            {"set": "tiny_status", "function": "sceLibcCallsStatus", "returns": true,
             "sources": reading()},
        ]);
    }
    atlas_choices::names::write(doc.as_object().expect("an object"), "")
}

/// libc_calls.c's module importing from libSceLibcInternal, measured, with the names file and the
/// pinned pages of open and ioctl.
fn wb(dir: &Path, bound: bool) -> Workbench {
    let _ = std::fs::remove_dir_all(dir);
    let module = support::sce_module::build_libc_calls(&dir.join("build"), "libSceLibcInternal")
        .expect("libc_calls.c builds");
    let cache = dir.join("ps4/firmware");
    let placed = cache.join("1.00/system/common/lib/libSceLibcCalls.sprx");
    std::fs::create_dir_all(placed.parent().expect("a parent")).expect("mkdir");
    std::fs::copy(&module, &placed).expect("placed");
    let options = atlas_measure::ingest::Options {
        library: "libSceLibcCalls".into(),
        ..Default::default()
    };
    let measured = atlas_measure::ingest::ingest(&placed, &options).expect("ingests");
    let pins = root().join("pins.toml");
    let trees = support::pins::read_freebsd(&pins).expect("the trees");
    let pages = dir.join("freebsd");
    for page in PAGES {
        let from = trees[0].checkout().expect("a tree").join(page);
        let text = std::fs::read_to_string(&from)
            .unwrap_or_else(|e| panic!("{}: {e}: run `cargo xtask bootstrap`", from.display()));
        let to = pages.join(page);
        std::fs::create_dir_all(to.parent().expect("a parent")).expect("mkdir");
        std::fs::write(to, text).expect("write");
    }
    std::fs::create_dir_all(dir.join("names")).expect("mkdir");
    let path = NamesPath::new(dir.join("names/libSceLibcCalls.yaml")).expect("a names path");
    let text = names(bound);
    let session = Session::from_parts(path, measured, Some(&text))
        .expect("opens")
        .with_freebsd(&pages, &trees[0].label())
        .expect("the pages")
        .with_freebsd_headers(trees, support::pins::llvm_bin(&pins).expect("LLVM"));
    let known: BTreeMap<String, String> = ["open", "ioctl"]
        .iter()
        .map(|n| (nid(n), n.to_string()))
        .collect();
    let code = Code::open(&cache, session.measured())
        .with_names(known)
        .with_ghidra(support::pins::ghidra(&pins).expect("the [ghidra] pin"));
    Workbench::new(session).with_code(code)
}

/// The C of `function`, as text.
fn c(wb: &mut Workbench, function: &str) -> String {
    let n = nid(function);
    let i = wb
        .session
        .functions()
        .iter()
        .position(|r| r.nid == n)
        .expect("listed");
    wb.select(i);
    let p = wb.decompile_shown().expect("the C");
    p.lines
        .iter()
        .map(|l| l.text())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a_set_bound_to_a_return_and_to_a_libc_parameter_names_the_constants() {
    let tmp = std::env::temp_dir();
    let dir = tmp.join(format!("ps4-abi-bound-sets-{}", std::process::id()));
    let mut w = wb(&dir, true);
    let open = c(&mut w, "sceLibcCallsOpen");
    assert!(
        open.contains("open(path,O_RDONLY)") || open.contains(",O_RDONLY)"),
        "{open}"
    );
    let or = c(&mut w, "sceLibcCallsOpenOr");
    assert!(or.contains("O_WRONLY") && or.contains("O_CREAT"), "{or}");
    let status = c(&mut w, "sceLibcCallsStatus");
    assert!(
        status.contains("SCE_TINY_ERROR") && status.contains("tiny_status sceLibcCallsStatus"),
        "{status}"
    );
    let ioctl = c(&mut w, "sceLibcCallsIoctl");
    let decoded: Vec<&str> = ioctl
        .lines()
        .filter(|l| l.contains("_IOR('S', 2, 68)"))
        .collect();
    assert_eq!(1, decoded.len(), "{ioctl}");
    assert!(decoded[0].contains("ioctl("), "{ioctl}");
    // The control: the same constant passed to another import is not decoded.
    assert!(
        ioctl
            .lines()
            .any(|l| l.contains("0x40445302") && !l.contains("ioctl(") && !l.contains("_IOR")),
        "{ioctl}"
    );
    std::fs::remove_dir_all(&dir).ok();

    // The control: unbound, the numbers stay.
    let dir = tmp.join(format!("ps4-abi-bound-sets-unbound-{}", std::process::id()));
    let mut w = wb(&dir, false);
    let open = c(&mut w, "sceLibcCallsOpen");
    assert!(!open.contains("O_RDONLY"), "{open}");
    let status = c(&mut w, "sceLibcCallsStatus");
    assert!(!status.contains("SCE_TINY_ERROR"), "{status}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_binding_to_a_return_or_a_libc_parameter_that_does_not_exist_is_refused() {
    let doc = |bindings: serde_json::Value| {
        let mut d =
            serde_json::Value::Object(atlas_choices::names::read(&names(false)).expect("reads"));
        d["bindings"] = bindings;
        d.as_object().expect("an object").clone()
    };
    let page = |f: &str| {
        (f == "open").then(|| vec![Some("path".to_string()), Some("flags".to_string()), None])
    };
    let refused = |d: &serde_json::Map<String, serde_json::Value>| -> Vec<String> {
        atlas_choices::constant_sets::check(
            d,
            atlas_app::settings::pinned_families(),
            &|_| false,
            &page,
        )
        .into_iter()
        .map(|(at, code, why)| format!("{at}: {code}: {why}"))
        .collect()
    };
    let good = doc(json!([
        {"set": "oflags", "function": "open", "param": "flags", "sources": reading()},
        {"set": "tiny_status", "function": "sceLibcCallsStatus", "returns": true,
         "sources": reading()},
        {"set": "tiny_status", "function": "open", "returns": true, "sources": reading()},
    ]));
    assert_eq!(Vec::<String>::new(), refused(&good));
    for bad in [
        json!({"set": "oflags", "function": "open", "param": "mode", "sources": reading()}),
        json!({"set": "oflags", "function": "sceLibcCallsNone", "param": "flags",
               "sources": reading()}),
        json!({"set": "tiny_status", "function": "sceLibcCallsNone", "returns": true,
               "sources": reading()}),
    ] {
        let found = refused(&doc(json!([bad])));
        assert!(
            found.iter().any(|f| f.contains("binding-to-nothing")),
            "{bad}: {found:?}"
        );
    }
}

/// The ioctl decoding's constants are the pinned tree's sys/sys/ioccom.h.
#[test]
fn the_ioctl_rule_is_the_pinned_headers() {
    let trees = support::pins::read_freebsd(&root().join("pins.toml")).expect("the trees");
    let header = trees[0]
        .checkout()
        .expect("a tree")
        .join(atlas_shared::ioccom::HEADER);
    let text = std::fs::read_to_string(&header)
        .unwrap_or_else(|e| panic!("{}: {e}: run `cargo xtask bootstrap`", header.display()));
    assert_eq!(None, atlas_shared::ioccom::disagreement(&text));
    assert_eq!(
        Some("IOC_IN"),
        atlas_shared::ioccom::disagreement(&text.replace("0x80000000", "0x80000008"))
    );
}
