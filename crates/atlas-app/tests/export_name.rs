// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-75: Sony's export name, read by a rule of `EXPORT_RULES`, says which FreeBSD page to propose,
//! and the page is proposed only where it agrees with the measurement (ps4-abi decision-15).

mod support;

use atlas_app::{NamesPath, Session};
use atlas_shared::nid;
use serde_json::{json, Value};

/// A measured record: `floor`..=`ceiling` integer arguments, the first a pointer, one 32-bit return.
fn record(name: &str, floor: u64, ceiling: u64) -> Value {
    let fact = |v: u64| {
        json!({"value": v, "source": "a test", "assumes": "a test", "method": "a test",
               "task": "ABI-1"})
    };
    json!({"nid": nid(name), "library": "libkernel", "address": "0x10",
           "arity": {"floor": fact(floor), "ceiling": fact(ceiling)},
           "classes": [{"position": 0, "class": "pointer", "method": "a test", "task": "ABI-1"}],
           "variadic": {"value": false, "method": "a test", "task": "ABI-6"},
           "returns": [{"bits": 32, "by": "instruction", "at": "0x11", "ret_at": "0x15",
                        "method": "a test", "task": "ABI-18"}],
           "not_established": {}})
}

/// libkernel with ps4libdoc's names (an external/ps4libdoc written for the tests) and every pinned
/// tree's pages:
/// - scePthreadMutexDestroy is measured as pthread_mutex_destroy's page has it, and forwards to an
///   unexported callee with SCE's errno return (ps4-abi ABI-71);
/// - scePthreadEqual as pthread_equal's page has it, with no conversion and a 32-bit return;
/// - scePthreadMutexUnlock agrees with its page and returns at 64 bits, where the page has `int`;
/// - scePthreadMutexLock with two arguments, where pthread_mutex_lock's page has one;
/// - sceKernelFooBar has a name the rule maps (`foobar`), and no page has it.
fn session(dir: &std::path::Path) -> Session {
    let mut destroy = record("scePthreadMutexDestroy", 1, 1);
    destroy["forwarder"] = json!({"callee": "0x30db0", "callee_nid": null,
        "shape": "errno-return", "returns": "a test", "method": "a test", "assumes": "a test",
        "task": "ABI-71"});
    let mut unlock = record("scePthreadMutexUnlock", 1, 1);
    unlock["returns"][0]["bits"] = json!(64);
    let measured = json!({"schema": "ps4-abi/4", "library": "libkernel",
        "image": {"source_path": "/system/common/lib/libkernel.sprx"},
        "functions": {nid("scePthreadMutexDestroy"): destroy,
                      nid("scePthreadEqual"): record("scePthreadEqual", 2, 2),
                      nid("scePthreadMutexUnlock"): unlock,
                      nid("scePthreadMutexLock"): record("scePthreadMutexLock", 2, 2),
                      nid("sceKernelFooBar"): record("sceKernelFooBar", 1, 1)}});
    let names = format!(
        "schema: \"{}\"\nlibrary: \"libkernel\"\n\nfunctions:\n- function: \"sceKernelFooBar\"\n",
        atlas_choices::names::SCHEMA
    );
    std::fs::create_dir_all(dir.join("names")).expect("mkdir");
    let mut s = Session::from_parts(
        NamesPath::new(dir.join("names/libkernel.yaml")).expect("a names path"),
        measured,
        Some(&names),
    )
    .expect("opens")
    .with_tools(support::tools().clone())
    .with_external(&support::ime::ps4libdoc(
        dir,
        &[
            "scePthreadMutexDestroy",
            "scePthreadEqual",
            "scePthreadMutexUnlock",
            "scePthreadMutexLock",
        ],
    ))
    .expect("external/ps4libdoc reads");
    for tree in support::settings().trees {
        s = s
            .with_freebsd(tree.checkout().expect("HOME"), &tree.label())
            .expect("cargo xtask bootstrap fetched the tree");
    }
    s
}

#[test]
fn sonys_export_name_proposes_freebsds_page_where_it_agrees() {
    let dir = std::env::temp_dir().join(format!("ps4-abi-export-name-{}", std::process::id()));
    let mut s = session(&dir);
    let destroy = nid("scePthreadMutexDestroy");

    // Every pinned tree proposes pthread_mutex_destroy(3), matched by the export name.
    let proposals = s.freebsd_proposals(&destroy);
    assert!(!proposals.is_empty());
    for (label, proposal) in &proposals {
        let (proto, source) = proposal.as_ref().expect("agrees");
        assert_eq!("pthread_mutex_destroy", proto.name, "{label}");
        assert_eq!("share/man/man3/pthread_mutex_destroy.3", proto.page);
        assert!(
            source.contains(
                "matched by Sony's export name scePthreadMutexDestroy → pthread_mutex_destroy"
            ),
            "{source}"
        );
    }
    let suggested = s.suggestions(&destroy, 0);
    assert!(
        suggested.iter().any(|x| x.name == "mutex"),
        "{:?}",
        suggested.iter().map(|x| &x.name).collect::<Vec<_>>()
    );

    // F: the page's parameters, and int32_t backed by the measured errno return, not the page's int.
    let from = s.accept_freebsd_whole(&destroy).expect("copied");
    assert!(from.starts_with("pthread_mutex_destroy"), "{from}");
    let i = s.function_entry(&destroy).expect("named from ps4libdoc");
    let entry = &s.names()["functions"][i];
    assert_eq!("scePthreadMutexDestroy", entry["function"]);
    assert_eq!("int32_t", entry["returns"]);
    assert_eq!("mutex", entry["params"][0]["name"]);
    assert_eq!("pthread_mutex_t *", entry["params"][0]["type"]);
    let note = entry["params"][0]["sources"][0]["note"]
        .as_str()
        .unwrap_or("");
    assert!(
        note.contains("scePthreadXxxYyy → pthread_xxx_yyy"),
        "{note}"
    );
    assert_eq!("measurement", entry["sources"][0]["kind"]);
    let fact = entry["sources"][0]["fact"].as_str().unwrap_or("");
    assert!(fact.contains("errno-return"), "{fact}");

    // The control for int32_t: scePthreadEqual converts nothing, so F takes the page's own `int`,
    // whose 32 bits agree with the return measured.
    let equal = nid("scePthreadEqual");
    let whole = s.freebsd_whole(&equal).expect("copied");
    assert_eq!("int", whole.returns.0);
    assert_eq!("freebsd", whole.returns.1["kind"]);
    assert_eq!("pthread_t", whole.params[0].1);

    // A width mismatch: pthread_mutex_unlock's page agrees, and its `int` is narrower than the
    // 64-bit return measured, so the parameters are proposed and nothing is copied whole.
    let unlock = nid("scePthreadMutexUnlock");
    assert!(s.freebsd_proposal(&unlock).is_some());
    let refused = s.accept_freebsd_whole(&unlock).expect_err("not copied");
    assert!(refused.0.contains("a 64-bit write"), "{}", refused.0);

    // The control: the same rule finds pthread_mutex_lock's page, and it has one argument where
    // two were measured, so the disagreement is shown and nothing is proposed.
    let lock = nid("scePthreadMutexLock");
    let lock_proposals = s.freebsd_proposals(&lock);
    assert!(!lock_proposals.is_empty());
    for (_, p) in &lock_proposals {
        let wrong = p.as_ref().expect_err("disagrees");
        assert!(
            wrong[0].contains("below the measured floor of 2"),
            "{wrong:?}"
        );
    }
    assert!(s.accept_freebsd_whole(&lock).is_err());

    // The control: a name the rule maps and no page has proposes nothing.
    assert!(s.freebsd_proposals(&nid("sceKernelFooBar")).is_empty());
    std::fs::remove_dir_all(&dir).ok();
}
