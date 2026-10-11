// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `F`: a whole prototype copied from FreeBSD where it agrees with the measurement, each part with its
//! source (ps4-abi decision-15, decision-18).

mod support;

use atlas_app::{NamesPath, Session};
use atlas_shared::nid;
use serde_json::json;

/// A thin wrapper over `syscall` (ps4-abi ABI-5) with an integer floor of `floor`, returning by one write
/// of `bits` bits.
fn wrapper(name: &str, syscall: u64, floor: u64, bits: u64) -> serde_json::Value {
    json!({"nid": nid(name), "library": "libkernel", "address": "0x10",
           "arity": {"floor": {"value": floor, "source": "a test", "assumes": "a test",
                               "method": "a test", "task": "ABI-1"}},
           "wrapper": {"value": true, "syscall": syscall},
           "returns": [{"by": "instruction", "bits": bits, "at": "0x11", "ret_at": "0x15",
                        "method": "a test", "task": "ABI-18"}],
           "not_established": {}})
}

/// A libkernel measured with two thin wrappers over syscall 73 (ps4-abi ABI-5), one named for it.
fn session(dir: &std::path::Path) -> Session {
    session_of(
        dir,
        &[
            wrapper("sceKernelMunmap", 73, 2, 32),
            wrapper("sceKernelFooBar", 73, 2, 32),
        ],
        &["sceKernelMunmap", "sceKernelFooBar"],
    )
}

/// A libkernel measured with `records`, `named` in its names file, and the first pinned tree's
/// syscalls.master.
fn session_of(dir: &std::path::Path, records: &[serde_json::Value], named: &[&str]) -> Session {
    let functions: serde_json::Map<String, serde_json::Value> = records
        .iter()
        .map(|r| (r["nid"].as_str().expect("a nid").to_string(), r.clone()))
        .collect();
    let measured = json!({"schema": "ps4-abi/4", "library": "libkernel", "functions": functions});
    let mut names = format!(
        "schema: \"{}\"\nlibrary: \"libkernel\"\n\nfunctions:\n",
        atlas_choices::names::SCHEMA
    );
    for name in named {
        names.push_str(&format!("- function: \"{name}\"\n"));
    }
    std::fs::create_dir_all(dir.join("names")).expect("mkdir");
    let tree = support::settings().trees.remove(0);
    let master = tree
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
    .with_syscalls(&master, tree.short())
    .expect("cargo xtask bootstrap fetched the tree")
}

/// sceKernelMunmap takes munmap's whole prototype from syscalls.master, each part citing its line.
/// The control: sceKernelFooBar has the same shape over the same number, and its name is not the
/// syscall's, so nothing is copied — Sony reused syscall numbers.
#[test]
fn a_thin_wrapper_named_for_its_syscall_takes_the_whole_prototype() {
    let dir = std::env::temp_dir().join(format!("ps4-abi-whole-{}", std::process::id()));
    let mut s = session(&dir);
    let munmap = nid("sceKernelMunmap");
    let from = s.accept_freebsd_whole(&munmap).expect("copied");
    assert!(from.contains("syscall 73"), "{from}");
    let i = s.function_entry(&munmap).expect("an entry");
    let entry = &s.names()["functions"][i];
    assert_eq!("int", entry["returns"]);
    assert_eq!(
        json!([{"name": "addr", "type": "void *"}, {"name": "len", "type": "size_t"}]),
        json!(entry["params"]
            .as_array()
            .expect("params")
            .iter()
            .map(|p| json!({"name": p["name"], "type": p["type"]}))
            .collect::<Vec<_>>())
    );
    let at = &entry["params"][0]["sources"][0]["at"];
    assert!(
        at.as_str()
            .is_some_and(|a| a.starts_with("sys/kern/syscalls.master:")),
        "{at}"
    );
    assert!(
        !s.faults()
            .iter()
            .any(|f| f.at.starts_with("functions.sceKernelMunmap")),
        "{:?}",
        s.faults()
    );
    let refused = s
        .accept_freebsd_whole(&nid("sceKernelFooBar"))
        .expect_err("not copied");
    assert!(refused.0.contains("reused"), "{}", refused.0);
    std::fs::remove_dir_all(&dir).ok();
}

/// ps4-abi ABI-75: the syscalls.master path is held to the measured stack arguments and return width.
/// sceKernelMmap over syscall 477, whose code reads a seventh argument on the stack, is refused
/// mmap's six parameters. The controls: without the stack measurement and with a 64-bit return it
/// takes `caddr_t mmap(...)` whole; with a 32-bit return the width disagrees with `caddr_t` and
/// nothing is copied.
#[test]
fn the_syscall_path_is_held_to_stack_arguments_and_return_width() {
    let dir = std::env::temp_dir().join(format!("ps4-abi-mmap-{}", std::process::id()));
    let mmap = nid("sceKernelMmap");
    let stack = |v: u64| {
        json!({"value": v, "source": "a test", "assumes": "a test", "method": "a test",
               "task": "ABI-1", "callers": []})
    };
    let mut seven = wrapper("sceKernelMmap", 477, 6, 64);
    seven["stack_arity"] = json!({"floor": stack(1), "ceiling": stack(1)});
    let s = session_of(&dir, &[seven], &["sceKernelMmap"]);
    let refused = s.freebsd_whole(&mmap).expect_err("a seventh argument");
    assert!(
        refused.0.contains("below the measured stack floor of 1"),
        "{}",
        refused.0
    );

    let s = session_of(
        &dir,
        &[wrapper("sceKernelMmap", 477, 6, 64)],
        &["sceKernelMmap"],
    );
    let whole = s.freebsd_whole(&mmap).expect("copied");
    assert_eq!("caddr_t", whole.returns.0);
    assert_eq!(6, whole.params.len());

    let s = session_of(
        &dir,
        &[wrapper("sceKernelMmap", 477, 6, 32)],
        &["sceKernelMmap"],
    );
    let refused = s.freebsd_whole(&mmap).expect_err("a 32-bit return");
    assert!(refused.0.contains("`caddr_t`"), "{}", refused.0);
    std::fs::remove_dir_all(&dir).ok();
}

/// A libkernel measured with scePthreadExit, whose record is `extra` over an arity of exactly
/// `arity`, and pthread_exit; names from an external/ps4libdoc written for the
/// tests and FreeBSD 11's manual pages.
fn forwarding_session(dir: &std::path::Path, arity: u64, extra: serde_json::Value) -> Session {
    let bound = |v: u64| {
        json!({"value": v, "source": "a test", "assumes": "a test", "method": "a test",
               "task": "ABI-1", "callers": []})
    };
    let mut exit = json!({"nid": nid("scePthreadExit"), "library": "libkernel",
        "address": "0x13940", "arity": {"floor": bound(arity), "ceiling": bound(arity)},
        "not_established": {}});
    for (k, v) in extra.as_object().expect("an object") {
        exit[k] = v.clone();
    }
    let measured = json!({"schema": "ps4-abi/4", "library": "libkernel",
        "image": {"source_path": "/system/common/lib/libkernel.sprx"},
        "functions": {
            nid("scePthreadExit"): exit,
            nid("pthread_exit"): {"nid": nid("pthread_exit"), "library": "libkernel",
                "address": "0x7770", "not_established": {"arity": "a test"}}}});
    let names = format!(
        "schema: \"{}\"\nlibrary: \"libkernel\"\n\nfunctions: []\n",
        atlas_choices::names::SCHEMA
    );
    std::fs::create_dir_all(dir.join("names")).expect("mkdir");
    let tree = support::settings()
        .trees
        .into_iter()
        .find(|t| t.commit.starts_with("5ed7eb0d97ba"))
        .expect("pins.toml pins the FreeBSD 11 tree");
    Session::from_parts(
        NamesPath::new(dir.join("names/libkernel.yaml")).expect("a names path"),
        measured,
        Some(&names),
    )
    .expect("opens")
    .with_tools(support::tools().clone())
    .with_external(&support::ime::ps4libdoc(
        dir,
        &["scePthreadExit", "pthread_exit"],
    ))
    .expect("ps4libdoc")
    .with_freebsd(tree.checkout().expect("HOME"), &tree.label())
    .expect("cargo xtask bootstrap fetched the tree")
}

/// ps4-abi ABI-71: scePthreadExit is `call pthread_exit; ud2`, so F copies pthread_exit(3) whole, its
/// `void` return included, and the list tag names the callee. The controls: without the forwarder
/// record nothing says what it returns (`void` is backed by call-ud2: it never returns), and a
/// measured arity the page contradicts proposes nothing.
#[test]
fn a_forwarder_takes_its_callees_whole_prototype() {
    let dir = std::env::temp_dir().join(format!("ps4-abi-forwarder-{}", std::process::id()));
    let exit = nid("scePthreadExit");
    let forwarder = json!({"forwarder": {"callee": "0x7770", "callee_nid": nid("pthread_exit"),
        "shape": "call-ud2", "returns": "nothing: ud2 follows the call", "method": "a test",
        "assumes": "a test", "task": "ABI-71"}});

    let mut s = forwarding_session(&dir, 1, forwarder.clone());
    assert_eq!(Some("[F → pthread_exit]".to_string()), s.origin(&exit));
    let from = s.accept_freebsd_whole(&exit).expect("copied");
    assert!(from.contains("pthread_exit.3"), "{from}");
    let i = s.function_entry(&exit).expect("an entry");
    let entry = &s.names()["functions"][i];
    assert_eq!("scePthreadExit", entry["function"]);
    assert_eq!("void", entry["returns"]);
    assert_eq!("value_ptr", entry["params"][0]["name"]);
    assert_eq!("void *", entry["params"][0]["type"]);
    assert!(
        !s.faults()
            .iter()
            .any(|f| f.at.starts_with("functions.scePthreadExit")),
        "{:?}",
        s.faults()
    );

    // Without it, Sony's export name still finds the page (ps4-abi ABI-75), and nothing measured says
    // what the function returns.
    let s = forwarding_session(&dir, 1, json!({}));
    let refused = s.freebsd_whole(&exit).expect_err("no return measured");
    assert!(
        refused.0.contains("no return was measured"),
        "{}",
        refused.0
    );
    assert_eq!(Some("[FreeBSD]".to_string()), s.origin(&exit));

    let s = forwarding_session(&dir, 2, forwarder.clone());
    let refused = s
        .freebsd_whole(&exit)
        .expect_err("the page takes one argument");
    assert!(refused.0.contains("agrees"), "{}", refused.0);

    // The errno-return shape converts the callee's result: F returns int32_t, like the template,
    // with the page's parameters. The control is the call-ud2 record above, which returns `void`.
    let mut converting = forwarder;
    converting["forwarder"]["shape"] = json!("errno-return");
    let s = forwarding_session(&dir, 1, converting);
    let whole = s.freebsd_whole(&exit).expect("copied");
    assert_eq!("int32_t", whole.returns.0);
    assert_eq!("measurement", whole.returns.1["kind"]);
    assert_eq!("void *", whole.params[0].1);
    std::fs::remove_dir_all(&dir).ok();
}

/// ps4-abi ABI-97, option D: `F` offers munmap's list over a floor alone as pending, saying what it waits
/// for, and once copied the entry is pending exactly as `ps4-abi check` reports it — not a
/// contradiction. The control: the same record with every bound measured offers it plain, and the
/// copied entry waits for nothing.
#[test]
fn f_offers_a_list_the_measurement_does_not_fix_as_pending() {
    let bound = |v: u64| {
        json!({"value": v, "callers": ["a.sprx:fn_0:0x0"], "source": "a test", "assumes": "a test",
               "method": "a test", "task": "ABI-97"})
    };
    let mut exact = wrapper("sceKernelMunmap", 73, 2, 32);
    exact["arity"]["ceiling"] = bound(2);
    exact["float_arity"] = json!({"ceiling": bound(0)});
    exact["stack_arity"] = json!({"ceiling": bound(0)});
    exact["variadic"] = json!({"value": false, "method": "a test", "task": "ABI-6"});
    let munmap = nid("sceKernelMunmap");
    for (record, waits) in [
        (wrapper("sceKernelMunmap", 73, 2, 32), true),
        (exact, false),
    ] {
        let dir = std::env::temp_dir().join(format!(
            "ps4-abi-whole-pending-{waits}-{}",
            std::process::id()
        ));
        let mut s = session_of(&dir, &[record], &["sceKernelMunmap"]);
        let offer = s
            .function_evidence(&munmap)
            .into_iter()
            .find(|l| l.starts_with("F copies"))
            .expect("F offers the prototype");
        assert_eq!(
            waits,
            offer.contains("— pending, waiting for exact arity:")
                && offer.contains("no integer ceiling"),
            "{offer}"
        );
        // The rule every offer is marked by, the FreeBSD page proposals' among them.
        assert_eq!(
            waits,
            !s.pending_for(&munmap, &["void *", "size_t"]).is_empty()
        );
        s.accept_freebsd_whole(&munmap).expect("copied");
        assert!(s.faults().is_empty(), "{:?}", s.faults());
        assert_eq!(
            waits,
            !s.pending(&munmap).is_empty(),
            "{:?}",
            s.pending(&munmap)
        );
        let report = atlas_choices::names::report_all(
            s.names(),
            Some(s.measured()),
            None,
            &[],
            support::tools().headers(),
            &atlas_generate::progress::Checklist {
                families: &support::tools().families(),
            },
        );
        assert_eq!(waits, !report.pending.is_empty(), "{report:?}");
        std::fs::remove_dir_all(&dir).ok();
    }
}
