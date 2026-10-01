// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-72: a value still in its own register at a call proposes the callee's name below the
//! function's floor or below its callers' ceiling, and the chain says which.

use atlas_app::{NamesPath, Session};
use atlas_shared::nid;
use serde_json::{json, Value};

mod support;

/// Two unmoved edges, positions 0 and 1, to parameters 0 and 1 of `pthread_exit`.
fn edges() -> Value {
    let edge = |i: u64| {
        json!({"position": i, "to": "internal", "callee_position": i, "at": "0x14",
               "moved": false, "bits": 64, "nids": [nid("pthread_exit")], "target": "0x100"})
    };
    json!({"edges": [edge(0), edge(1)], "method": "a test", "assumes": "a test", "task": "ABI-53"})
}

/// A forwarder with the given arity, whose run passed its registers untouched to `pthread_exit`.
fn forwarder(name: &str, arity: Value) -> Value {
    let mut record = json!({"nid": nid(name), "library": "libkernel", "address": "0x10",
                            "flows": edges(), "not_established": {}});
    if arity != json!({}) {
        record["arity"] = arity;
    }
    record
}

/// A libkernel whose `pthread_exit` has both parameters named with a source, and three
/// forwarders: one with only a callers' ceiling of 1, one with only a floor of 1, one with neither.
fn session(dir: &std::path::Path) -> Session {
    let bound = |value: u64| {
        json!({"value": value, "source": "a test", "assumes": "a test", "method": "a test",
               "task": "ABI-1"})
    };
    let mut ceiling = bound(1);
    ceiling["callers"] = json!(["0x1", "0x2", "0x3", "0x4", "0x5", "0x6", "0x7"]);
    let callee = json!({"nid": nid("pthread_exit"), "library": "libkernel", "address": "0x100",
                        "arity": {"floor": bound(2)}, "not_established": {}});
    let measured = json!({"schema": "ps4-abi/4", "library": "libkernel", "functions": {
        nid("pthread_exit"): callee,
        nid("scePthreadExit"): forwarder("scePthreadExit", json!({"ceiling": ceiling})),
        nid("sceKernelFloored"): forwarder("sceKernelFloored", json!({"floor": bound(1)})),
        nid("sceKernelNeither"): forwarder("sceKernelNeither", json!({})),
    }});
    let names = format!(
        "schema: \"{}\"\nlibrary: \"libkernel\"\n\nfunctions:\n- function: \"pthread_exit\"\n  \
         params:\n  - {{\"name\": \"value_ptr\", \"sources\": [{{\"for\": [\"name\"], \"kind\": \
         \"reading\", \"image\": \"libkernel.sprx\", \"at\": \"0x100\"}}]}}\n  - {{\"name\": \
         \"second\", \"sources\": [{{\"for\": [\"name\"], \"kind\": \"reading\", \"image\": \
         \"libkernel.sprx\", \"at\": \"0x104\"}}]}}\n",
        atlas_choices::names::SCHEMA
    );
    std::fs::create_dir_all(dir.join("names")).expect("mkdir");
    Session::from_parts(
        NamesPath::new(dir.join("names/libkernel.yaml")).expect("a names path"),
        measured,
        Some(&names),
    )
    .expect("opens")
    .with_tools(support::tools().clone())
}

/// The chain of the single proposal at `position` of `name`, which must be `expected`.
fn chain(s: &Session, name: &str, position: usize, expected: &str) -> String {
    let proposals = s.flow_proposals(&nid(name), position);
    assert_eq!(1, proposals.len(), "{name} {position}: {proposals:?}");
    assert_eq!(expected, proposals[0].0);
    proposals[0].1["chain"]
        .as_str()
        .expect("a chain")
        .to_string()
}

/// scePthreadExit has no floor, and its callers' ceiling of 1 makes position 0 an argument: its
/// unmoved value proposes `value_ptr`, and the chain names the ceiling. The controls: position 1 is
/// beyond the ceiling, and nothing is proposed although the callee names its parameter 1;
/// sceKernelNeither, with neither floor nor ceiling, is proposed nothing at either position; and
/// sceKernelFloored's position 0 is an argument by its floor, which its chain names instead.
#[test]
fn an_unmoved_value_below_the_callers_ceiling_proposes_and_says_so() {
    let dir = std::env::temp_dir().join(format!("ps4-abi-unmoved-{}", std::process::id()));
    let s = session(&dir);

    let by_ceiling = chain(&s, "scePthreadExit", 0, "value_ptr");
    assert!(
        by_ceiling.contains("unmoved, an argument because it is below the callers' ceiling 1 (7")
            && !by_ceiling.contains("floor"),
        "{by_ceiling}"
    );
    assert!(s.flow_proposals(&nid("scePthreadExit"), 1).is_empty());

    for position in 0..2 {
        assert!(s
            .flow_proposals(&nid("sceKernelNeither"), position)
            .is_empty());
    }

    let by_floor = chain(&s, "sceKernelFloored", 0, "value_ptr");
    assert!(
        by_floor.contains("unmoved, an argument because it is below the measured floor 1")
            && !by_floor.contains("ceiling"),
        "{by_floor}"
    );
    assert!(s.flow_proposals(&nid("sceKernelFloored"), 1).is_empty());
    std::fs::remove_dir_all(&dir).ok();
}
