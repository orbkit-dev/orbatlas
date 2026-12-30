// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Which measured ceilings bound the registers an import takes (atl-107.87): one record that proves
//! its ceiling, and beside it every way a record does not, each a copy with one thing changed, so
//! the record as it is is the control of each. That the ingest writes a ceiling these rules take is
//! atlas-app's tests/regenerate_kinds.rs. Every value is invented.

use atlas_measure::reach::ceiling::{Ceilings, ASSUMES, METHOD, STACK_CHK_FAIL};
use serde_json::{json, Value};

const LIBRARY: &str = "libSceOther";
const NID: &str = "AAAAAAAAAAA";
const CALLEE: &str = "BBBBBBBBBBB";

fn ceiling(value: u64) -> Value {
    json!({"value": value, "method": METHOD, "assumes": ASSUMES, "task": "ABI-7",
           "source": "1 call site(s)", "callers": ["libSceCaller.sprx:fn_10:0x20"]})
}

fn document() -> Value {
    json!({
        "library": LIBRARY,
        "image": {"firmware": "11.00"},
        "methods": {METHOD: "how", ASSUMES: "that"},
        "functions": {
            NID: {"address": "0x100", "arity": {"ceiling": ceiling(2)}, "variadic": {"value": false}},
            CALLEE: {"address": "0x200", "variadic": {"value": false}},
        },
    })
}

/// The ceiling of [`NID`] in the document `edit` left.
fn of(edit: impl Fn(&mut Value)) -> Option<u8> {
    let mut doc = document();
    edit(&mut doc);
    let mut ceilings = Ceilings::default();
    ceilings.add(LIBRARY, &doc, "11.00");
    ceilings.of(Some(LIBRARY), NID)
}

/// The same, one key of [`NID`]'s record set to `value`.
fn with(key: &str, value: Value) -> Option<u8> {
    of(|doc| doc["functions"][NID][key] = value.clone())
}

/// The same, one key of its ceiling.
fn basis(key: &str, value: Value) -> Option<u8> {
    of(|doc| doc["functions"][NID]["arity"]["ceiling"][key] = value.clone())
}

#[test]
fn only_a_measured_proof_is_a_ceiling() {
    assert_eq!(of(|_| ()), Some(2));
    // The basis: its method and its assumption, each by the text its file's table holds.
    let other = "0123456789ab";
    for key in ["method", "assumes"] {
        assert_eq!(basis(key, json!(other)), None, "{key}");
        assert_eq!(basis(key, Value::Null), None, "{key}");
    }
    assert_eq!(of(|d| d["methods"] = json!({ METHOD: "how" })), None);
    // A document with no table holds the texts, and these are not the ingest's.
    assert_eq!(of(|d| d["methods"] = Value::Null), None);
    // Seen at no caller, taken over from another function, or no bound at all.
    assert_eq!(basis("callers", json!([])), None);
    assert_eq!(
        basis("via", json!("forwarder: the ceiling of another")),
        None
    );
    assert_eq!(basis("value", json!(0)), Some(0));
    assert_eq!(basis("value", json!(5)), Some(5));
    assert_eq!(basis("value", json!(6)), None);
    assert_eq!(with("arity", json!({})), None);
}

#[test]
fn a_record_that_contradicts_its_ceiling_gives_none() {
    let floor = |value: u64| {
        let floor = json!({"value": value});
        with("arity", json!({"ceiling": ceiling(2), "floor": floor}))
    };
    assert_eq!((floor(2), floor(3)), (Some(2), None));
    for key in ["ceiling", "errno_wrapper", "forwarder"] {
        let said = |text: &str| with("not_established", json!({ key: text }));
        assert_eq!(said("⚠ contradiction: a floor above it"), None, "{key}");
        assert_eq!(said("nothing more"), Some(2), "{key}");
    }
    // By its caller's SDK it works in two ways, and only the newest one's callers are counted.
    assert_eq!(with("sdk_gates", json!({"differs": ["arity"]})), None);
    assert_eq!(with("sdk_gates", json!({"differs": []})), Some(2));
    assert_eq!(with("sdk_arms", json!({"arms": []})), None);
    // Another image's function.
    assert_eq!(with("only_in", json!("libSceOther_sys.sprx")), None);
}

/// A caller of a variadic function sets the registers of what it passes, and no more.
#[test]
fn a_function_that_may_be_variadic_has_no_ceiling() {
    assert_eq!(with("variadic", json!({"value": true})), None);
    assert_eq!(with("variadic", Value::Null), None);
    // Nor one that passes its registers on to such a function.
    for key in ["errno_wrapper", "forwarder"] {
        let to = |variadic: bool| {
            of(|doc| {
                doc["functions"][NID][key] = json!({"callee": "0x200", "callee_nid": CALLEE});
                doc["functions"][CALLEE]["variadic"]["value"] = json!(variadic);
            })
        };
        assert_eq!((to(true), to(false)), (None, Some(2)), "{key}");
        // Assumed of one with no record here, because no export is it.
        let unknown = json!({"callee": "0x200", "callee_nid": null});
        assert_eq!(with(key, unknown), Some(2), "{key}");
    }
}

/// A system call's stub has no prologue that would show it variadic (`ioctl` is one): it is held to
/// what the kernel reads, where that is known.
#[test]
fn a_system_calls_stub_is_held_to_what_the_kernel_reads() {
    let call = |at: &str, reads: Value| json!([{"nr": 54, "at": at, "kernel_arity": reads}]);
    let stub = |at: &str, reads: Value| with("syscalls", call(at, reads));
    assert_eq!(stub("0x10a", json!(2)), Some(2));
    assert_eq!(stub("0x10a", json!(3)), None);
    assert_eq!(stub("0x10a", Value::Null), None);
    // One made further on is not its own code's first.
    assert_eq!(stub("0x40a", json!(3)), Some(2));
    assert_eq!(stub("0x40a", Value::Null), Some(2));
    // The stub it passes its registers on to.
    for key in ["errno_wrapper", "forwarder"] {
        let to = |callee: &str| {
            of(|doc| {
                doc["functions"][NID][key] = json!({"callee": callee, "callee_nid": CALLEE});
                doc["functions"][NID]["syscalls"] = call("0x20a", Value::Null);
            })
        };
        assert_eq!((to("0x200"), to("0x300")), (None, Some(2)), "{key}");
    }
}

/// `__stack_chk_fail` takes nothing by the platform's ABI, with a measured ceiling or without one.
/// The control: the same record under another NID keeps what was measured, and none gives none.
#[test]
fn only_the_stack_check_s_failure_takes_nothing_by_the_abi() {
    assert_eq!(STACK_CHK_FAIL, atlas_shared::nid("__stack_chk_fail"));
    let mut doc = document();
    doc["functions"][NID]["arity"]["ceiling"]["value"] = json!(4);
    doc["functions"][STACK_CHK_FAIL] = doc["functions"][NID].clone();
    let mut measured = Ceilings::default();
    measured.add(LIBRARY, &doc, "11.00");
    for (ceilings, other) in [(measured, Some(4)), (Ceilings::default(), None)] {
        assert_eq!(ceilings.of(Some(LIBRARY), STACK_CHK_FAIL), Some(0));
        assert_eq!(ceilings.of(Some(LIBRARY), NID), other);
        // Of an import whose library is not named nothing is known.
        assert_eq!(ceilings.of(None, STACK_CHK_FAIL), None);
    }
}

#[test]
fn a_ceiling_is_of_one_library_at_one_firmware() {
    let mut ceilings = Ceilings::default();
    ceilings.add(LIBRARY, &document(), "11.00");
    assert_eq!(ceilings.of(Some(LIBRARY), NID), Some(2));
    assert_eq!(ceilings.of(Some(LIBRARY), CALLEE), None);
    assert_eq!(ceilings.of(Some("libSceThird"), NID), None);
    assert_eq!(ceilings.of(None, NID), None);
    let mut ceilings = Ceilings::default();
    ceilings.add(LIBRARY, &document(), "9.00");
    assert_eq!(ceilings, Ceilings::default());
}
