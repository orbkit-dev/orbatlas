// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A libkernel WRITTEN FOR THE TESTS (decision-22: a test about one entry reads no entry of
//! orbdata's): a measurement of four exports, each record made here with invented addresses,
//! callers and sha256, and a names file declaring them, so what a test asserts of an errno-wrapper,
//! a thin wrapper, an errno conversion or a struct tag is known by construction. The FreeBSD the
//! pages are matched to is the pinned trees' alone ([`pinned_docs`]), its descriptions transposed
//! from them, never orbdata's external/freebsd-man.
//!
//! - sceKernelUnlink: an errno-wrapper over syscall 10 (unlink), one pointer.
//! - sceKernelMunmap: an errno-wrapper over syscall 73 (munmap), a pointer and an integer.
//! - sceKernelStat: an errno-wrapper over syscall 188 (stat), two pointers, its second `struct
//!   stat *` in the names file.
//! - sceKernelUsleep: no wrapper; converts errno itself (ps4-abi ABI-130), one 64-bit integer; no
//!   names entry, so it is declared from its measurement alone (ps4-abi decision-14).
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde_json::{json, Map, Value};

/// The pinned FreeBSD 11's commit, which the names file's sources cite.
pub const FREEBSD: &str = "5ed7eb0d97ba4436218e810f61bd059acba984c2";

/// The four exports, each with its syscall (none for usleep), arity and classes.
pub const EXPORTS: &[(&str, Option<u64>, &[&str])] = &[
    ("sceKernelUnlink", Some(10), &["pointer"]),
    ("sceKernelMunmap", Some(73), &["pointer", "int"]),
    ("sceKernelStat", Some(188), &["pointer", "pointer"]),
    ("sceKernelUsleep", None, &["int"]),
];

/// The NID of `name`.
pub fn nid(name: &str) -> String {
    atlas_shared::nid(name)
}

fn bound(value: usize, task: &str) -> Value {
    json!({"value": value, "callers": ["some.sprx:fn_10:0x20"], "source": "one call site",
           "assumes": "the caller was compiled against the prototype",
           "method": "written for a test", "task": task})
}

/// The record of export `i` of [`EXPORTS`], at an invented address.
fn record(i: usize) -> Value {
    let (name, nr, classes) = EXPORTS[i];
    let address = 0x1000 + 0x100 * i as u64;
    let at = |off: u64| format!("{:#x}", address + off);
    let arity = classes.len();
    let mut floor = json!({"value": arity, "source": format!("the callee itself at {}", at(0)),
                           "assumes": "one path", "method": "written for a test", "task": "ABI-1"});
    let mut r = json!({
        "nid": nid(name),
        "library": "libkernel",
        "address": at(0),
        "float_arity": {"ceiling": bound(0, "ABI-38")},
        "stack_arity": {"ceiling": bound(0, "ABI-31")},
        "variadic": {"value": false, "method": "written for a test", "task": "ABI-6"},
        "classes": classes.iter().enumerate().map(|(p, c)| json!({"position": p, "class": c,
            "method": "written for a test", "task": "ABI-1"})).collect::<Vec<_>>(),
        "widths": (0..classes.len()).map(|p| json!({"position": p, "bits": 64,
            "method": "written for a test", "task": "ABI-1"})).collect::<Vec<_>>(),
        "return_use": {"reads": {"32": 3}, "widest_read": 32, "address": 0, "sites": 3,
                       "source": "3 call sites", "task": "ABI-28"},
        "not_established": {},
        "assumptions": {"import_call_returns": "placeholder", "ceiling_from_first_call": false},
    });
    if let Some(nr) = nr {
        let freebsd = &name["sceKernel".len()..].to_lowercase();
        floor["kernel_table"] = json!({"own_floor": null, "method": "written for a test",
            "assumes": "written for a test", "task": "ABI-89",
            "syscalls": [{"nr": nr, "kernel_arity": arity,
                          "arguments": (0..arity).collect::<Vec<_>>(),
                          "freebsd_name": freebsd, "corroborated_by": nid(freebsd)}]});
        r["syscalls"] = json!([{"nr": nr, "at": at(0x20), "kernel_arity": arity,
                                "method": "written for a test", "task": "ABI-5"}]);
        r["wrapper"] = json!({"value": true, "syscall": nr, "one_syscall": true, "passthrough": true,
                              "floor_equals_arity": true, "failing": [],
                              "method": "written for a test",
                              "assumes": "that this syscall number on the PS4 is FreeBSD's \
                                          syscall of that number, an agreement of shape, not \
                                          behaviour",
                              "task": "ABI-5"});
        r["errno_wrapper"] = json!({"callee": at(0x20), "callee_nid": nid(&format!("_{freebsd}")),
            "errno_function": "0x2000", "errno_function_nid": "BBBBBBBBBBB",
            "error": "0x80020000 | errno", "success": "the callee's result",
            "method": "written for a test", "assumes": "written for a test", "task": "ABI-43"});
        r["returns"] = json!([{"by": "callee", "call_at": at(0x4), "import_value": false,
                               "ret_at": at(0xe), "task": "ABI-18", "thread_value": false}]);
    } else {
        r["errno_conversion"] = json!({"call": at(0x20), "convert": at(0x28), "read": at(0x24),
            "ret": at(0x40), "errno_function": "0x2000", "errno_function_nid": "BBBBBBBBBBB",
            "error": "0x80020000 | errno", "method": "written for a test",
            "assumes": "written for a test", "task": "ABI-130"});
        r["returns"] = json!([{"by": "instruction", "bits": 32, "import_value": false,
                               "at": at(0x3c), "ret_at": at(0x40), "task": "ABI-18"}]);
    }
    r["arity"] = json!({"floor": floor, "ceiling": bound(arity, "ABI-7")});
    r
}

/// The measurement: [`EXPORTS`]' records, of an image whose sha256 is invented.
pub fn measured() -> Value {
    let functions: Map<String, Value> = (0..EXPORTS.len())
        .map(|i| (nid(EXPORTS[i].0), record(i)))
        .collect();
    json!({
        "schema": "orbatlas/1",
        "library": "libkernel",
        "module": "libkernel",
        "image": {"firmware": "11.00", "name": "libkernel.sprx", "sha256": "1".repeat(64),
                  "source_path": "/system/common/lib/libkernel.sprx"},
        "tools": [{"name": "atlas-generate/tests/kernel", "note": "written by hand for the tests",
                   "revision": format!("sha256:{}", "0".repeat(64))}],
        "pins": [{"name": "freebsd/sys/kern/syscalls.master", "revision": "5ed7eb0d97ba",
                  "note": "the pinned FreeBSD 11's table the wrapper verdicts compare with"}],
        "functions": functions,
    })
}

/// A source citing syscalls.master of the pinned FreeBSD 11 at `line`.
fn freebsd(parts: &[&str], line: u32) -> Value {
    json!({"for": parts, "kind": "freebsd", "commit": FREEBSD,
           "at": format!("sys/kern/syscalls.master:{line}")})
}

fn param(name: &str, ty: &str, line: u32) -> Value {
    json!({"name": name, "type": ty, "sources": [freebsd(&["name", "type"], line)]})
}

fn entry(function: &str, returns: &str, params: Vec<Value>, line: u32) -> Value {
    json!({"function": function, "returns": returns, "params": params,
           "sources": [freebsd(&["returns"], line)]})
}

/// The names file: every errno-wrapper declared, each part sourced by syscalls.master,
/// sceKernelStat's second parameter a `struct stat *`; sceKernelUsleep left to its measurement.
pub fn names() -> Map<String, Value> {
    let functions = json!([
        entry(
            "sceKernelUnlink",
            "int",
            vec![param("path", "const char *", 78)],
            78
        ),
        entry(
            "sceKernelMunmap",
            "int",
            vec![param("addr", "void *", 159), param("len", "size_t", 159)],
            159
        ),
        entry(
            "sceKernelStat",
            "int",
            vec![
                param("path", "const char *", 366),
                param("sb", "struct stat *", 366)
            ],
            366
        ),
    ]);
    let mut doc = Map::new();
    doc.insert("schema".into(), json!(atlas_choices::names::SCHEMA));
    doc.insert("library".into(), json!("libkernel"));
    doc.insert("functions".into(), functions);
    doc.insert("structures".into(), json!([]));
    doc
}

/// What ps4libdoc would name, by NID: [`names_known`].
pub fn known() -> BTreeMap<String, String> {
    names_known().into_iter().map(|n| (nid(&n), n)).collect()
}

/// Every name ps4libdoc would know: each export, and the syscall stub each errno-wrapper calls,
/// FreeBSD's name with its leading underscore (`_unlink`), as libkernel exports them.
fn names_known() -> Vec<String> {
    let mut out: Vec<String> = EXPORTS.iter().map(|(n, _, _)| n.to_string()).collect();
    for (n, nr, _) in EXPORTS {
        if nr.is_some() {
            out.push(format!("_{}", n["sceKernel".len()..].to_lowercase()));
        }
    }
    out
}

/// FreeBSD's descriptions from the pinned trees alone, transposed now (what `atlas-cli
/// external-freebsd-man` writes from them), loaded once.
pub fn pinned_docs() -> &'static atlas_external::freebsd_doc::Docs {
    static DOCS: OnceLock<atlas_external::freebsd_doc::Docs> = OnceLock::new();
    DOCS.get_or_init(|| {
        let trees = atlas_testkit::pins::trees::<atlas_external::Tree>();
        let descriptions = atlas_external::freebsd_doc::pinned_descriptions(&trees)
            .unwrap_or_else(|e| panic!("{e}"));
        let mut docs = atlas_external::freebsd_doc::Docs::of(
            &trees,
            &descriptions,
            std::path::Path::new("descriptions.tsv"),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        docs.errnos = Some(std::sync::Arc::new(
            trees[0].errnos().expect("the pinned errno.h"),
        ));
        docs
    })
}

/// libkernel's header from [`measured`] and `names`, with [`pinned_docs`] when `with_docs`.
pub fn header(
    measured: &Value,
    names: &Map<String, Value>,
    with_docs: bool,
    headers: &dyn atlas_choices::names::HeaderMembers,
) -> String {
    atlas_generate::generate::header_text_with(&atlas_generate::generate::Header {
        library: "libkernel",
        measured,
        names_doc: names,
        names_path: "names/libkernel.yaml",
        measured_path: "measured/libkernel.json",
        known: &known(),
        docs: with_docs.then(pinned_docs),
        headers,
        stamp: &atlas_generate::generate::NO_STAMP,
    })
    .expect("the synthetic libkernel generates")
}

/// The synthetic libkernel laid out as a data repository under `dir`: measured/libkernel.json,
/// names/libkernel.yaml, external/ps4libdoc's module table for its image naming every name of
/// [`names_known`] (each listed from 1.05 to 9.00, an invented range), and external/freebsd-man as
/// `atlas-cli external-freebsd-man` transposes it from the pinned trees.
pub fn write_project(dir: &std::path::Path) {
    let measured = measured();
    for sub in ["measured", "names"] {
        std::fs::create_dir_all(dir.join(sub)).expect("mkdir");
    }
    std::fs::write(dir.join("measured/libkernel.json"), measured.to_string()).expect("write");
    std::fs::write(
        dir.join("names/libkernel.yaml"),
        atlas_choices::names::write(&names(), ""),
    )
    .expect("write");
    let source = measured["image"]["source_path"]
        .as_str()
        .expect("a source path");
    let table = dir.join(format!(
        "external/ps4libdoc/{}.json",
        source.trim_start_matches('/')
    ));
    std::fs::create_dir_all(table.parent().expect("a parent")).expect("mkdir");
    let symbols: Vec<Value> = names_known()
        .iter()
        .map(|n| json!([nid(n), "1.05-9.00", n]))
        .collect();
    std::fs::write(
        table,
        json!({"libraries": [{"library": "libkernel", "export": true, "symbols": symbols}]})
            .to_string(),
    )
    .expect("write");
    let man = dir.join(atlas_external::freebsd_doc::DIR);
    std::fs::create_dir_all(&man).expect("mkdir");
    for (name, text) in transposed() {
        std::fs::write(man.join(name), text).expect("write");
    }
}

/// external/freebsd-man's files as the pinned trees give them, once.
fn transposed() -> &'static BTreeMap<String, String> {
    static FILES: OnceLock<BTreeMap<String, String>> = OnceLock::new();
    FILES.get_or_init(|| {
        let trees = atlas_testkit::pins::trees::<atlas_external::Tree>();
        atlas_external::freebsd_doc::transpose(&trees).unwrap_or_else(|e| panic!("{e}"))
    })
}

/// [`write_project`] once per test binary, in the temporary directory. ⚠ Read only.
pub fn project() -> &'static std::path::Path {
    static DIR: OnceLock<std::path::PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!(
            "atlas-generate-synthetic-kernel-{}",
            std::process::id()
        ));
        std::fs::remove_dir_all(&dir).ok();
        write_project(&dir);
        dir
    })
}
