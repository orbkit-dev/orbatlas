// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The identity record (decision-31, ATL-100.3): a valid record, and each rule broken one way at a
//! time, refused with its code. The valid record is the control of every refusal. Every NID, name,
//! address and digest is invented.

use atlas_format::validate::{check_identity, Fault};
use identity_record::valid;
use serde_json::{json, Value};

mod identity_record;

/// The record is refused for `code` at a path holding `at`.
#[track_caller]
fn refused(doc: &Value, code: &str, at: &str) {
    let faults = check_identity(doc);
    assert!(
        faults.iter().any(|f| f.code == code && f.at.contains(at)),
        "expected {code} at {at}, got {faults:#?}"
    );
}

fn broken(edit: impl FnOnce(&mut Value)) -> Value {
    let mut doc = valid();
    edit(&mut doc);
    doc
}

fn same(doc: &mut Value, i: usize) -> &mut Value {
    &mut doc["functions"][0]["same"][i]
}

#[test]
fn a_valid_record_has_no_fault() {
    assert_eq!(check_identity(&valid()), Vec::<Fault>::new());
    // An image with nothing listed is valid.
    let empty = broken(|d| {
        d["functions"] = json!([]);
        d["counts"]["listed"] = json!(0);
    });
    assert_eq!(check_identity(&empty), Vec::<Fault>::new());
}

#[test]
fn an_unknown_key_is_refused() {
    refused(
        &broken(|d| d["extra"] = json!(1)),
        "unknown-key",
        "identity.extra",
    );
    refused(
        &broken(|d| d["functions"][0]["name"] = json!("x")),
        "unknown-key",
        "functions[0].name",
    );
    refused(
        &broken(|d| same(d, 0)["score"] = json!(1)),
        "unknown-key",
        "same[0].score",
    );
    refused(
        &broken(|d| d["counts"]["shape"] = json!(1)),
        "unknown-key",
        "counts.shape",
    );
    refused(
        &broken(|d| d["counts"]["short_by_length"]["2-3"] = json!(0)),
        "unknown-key",
        "short_by_length.2-3",
    );
}

#[test]
fn a_record_without_its_method_is_refused() {
    refused(
        &broken(|d| {
            d.as_object_mut().unwrap().remove("method");
        }),
        "missing-method",
        "identity.method",
    );
    refused(
        &broken(|d| {
            d.as_object_mut().unwrap().remove("assumes");
        }),
        "missing-assumes",
        "identity.assumes",
    );
}

/// No body's digest reaches the record (decision-31 Q1). The control: the image's sha256, the one
/// value of 64 hex digits the record holds, passes (the valid record).
#[test]
fn a_fingerprint_is_refused() {
    let shape = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";
    refused(
        &broken(|d| d["functions"][0]["shape"] = json!(shape)),
        "fingerprint",
        "functions[0].shape",
    );
    refused(
        &broken(|d| same(d, 1)["image"] = json!(shape)),
        "fingerprint",
        "same[1].image",
    );
    refused(
        &broken(|d| d["task"] = json!(shape)),
        "fingerprint",
        "identity.task",
    );
    // A sha256 of another shape is its own fault, not a fingerprint.
    refused(
        &broken(|d| d["sha256"] = json!("0123")),
        "bad-format",
        "identity.sha256",
    );
}

#[test]
fn lists_out_of_order_are_refused() {
    refused(
        &broken(|d| d["functions"][1]["start"] = json!("0x6360")),
        "bad-order",
        "functions[1]",
    );
    refused(
        &broken(|d| d["functions"][2]["exported"] = json!(["GGGGGGGGGGG", "DDDDDDDDDDD"])),
        "bad-order",
        "functions[2].exported",
    );
    // same: by level, then image, then address.
    refused(
        &broken(|d| {
            let s = d["functions"][0]["same"].as_array_mut().unwrap();
            s.swap(0, 1);
        }),
        "bad-order",
        "same[1]",
    );
    refused(
        &broken(|d| {
            let s = d["functions"][0]["same"].as_array_mut().unwrap();
            let mut twin = s[0].clone();
            twin["at"] = json!("0x6100");
            s.insert(1, twin);
        }),
        "bad-order",
        "same[1]",
    );
    refused(
        &broken(|d| {
            same(d, 0)["nids"] = json!([{"nid": "ZZZZZZZZZZZ", "library": "libSceTiny"},
                                        {"nid": "AAAAAAAAAAA", "library": "libSceTiny"}]);
        }),
        "bad-order",
        "same[0].nids[1]",
    );
    refused(
        &broken(|d| {
            let s = same(d, 1)["differs"].as_array_mut().unwrap();
            s.swap(0, 1);
        }),
        "bad-order",
        "same[1].differs[1]",
    );
    // The control: two members of one level and image ascend by address.
    let ordered = broken(|d| {
        let s = d["functions"][0]["same"].as_array_mut().unwrap();
        let mut twin = s[0].clone();
        twin["at"] = json!("0x6200");
        s.insert(1, twin);
    });
    assert_eq!(check_identity(&ordered), Vec::<Fault>::new());
}

#[test]
fn an_extent_that_ends_before_it_starts_is_refused() {
    refused(
        &broken(|d| d["functions"][1]["end"] = json!("0x13c70")),
        "bad-value",
        "functions[1].end",
    );
    refused(
        &broken(|d| d["functions"][1]["start"] = json!("0X13C70")),
        "bad-format",
        "functions[1].start",
    );
}

/// A function under the floor is counted, never matched. The control: a function of exactly the
/// floor, 16 bytes and 4 instructions, is listed.
#[test]
fn a_match_under_the_floor_is_refused() {
    refused(
        &broken(|d| d["functions"][0]["end"] = json!("0x636f")),
        "below-floor",
        "functions[0]",
    );
    refused(
        &broken(|d| d["functions"][0]["instructions"] = json!(3)),
        "below-floor",
        "functions[0]",
    );
    let at_floor = broken(|d| {
        d["functions"][0]["end"] = json!("0x6370");
        d["functions"][0]["instructions"] = json!(4);
        // Every offset inside the 16 bytes.
        same(d, 1)["differs"] = json!([{"offset": "0x5", "here": {"data": "0x9000"},
                                        "there": {"data": "0x4000"}}]);
        same(d, 2)["differs"][0]["offset"] = json!("0xa");
    });
    assert_eq!(check_identity(&at_floor), Vec::<Fault>::new());
    // A jump-only function is listed whatever its length.
    assert!(check_identity(&valid()).is_empty());
}

#[test]
fn a_function_with_nothing_to_say_is_refused() {
    refused(
        &broken(|d| {
            d["functions"][1]
                .as_object_mut()
                .unwrap()
                .remove("jump_only");
        }),
        "bad-value",
        "functions[1]",
    );
}

/// A jump goes to code. The control: to a function, an export and an import (the valid record has
/// two; an export here).
#[test]
fn a_jump_to_data_is_refused() {
    refused(
        &broken(|d| d["functions"][1]["jump_only"] = json!({"data": "0x9000"})),
        "bad-value",
        "functions[1].jump_only",
    );
    refused(
        &broken(|d| d["functions"][1]["jump_only"] = json!({"string": "0x9000"})),
        "bad-value",
        "functions[1].jump_only",
    );
    let to_export = broken(|d| {
        d["functions"][1]["jump_only"] =
            json!({"export": {"nids": ["HHHHHHHHHHH"], "address": "0x31b40"}});
    });
    assert_eq!(check_identity(&to_export), Vec::<Fault>::new());
}

#[test]
fn a_target_of_another_shape_is_refused() {
    refused(
        &broken(|d| d["functions"][1]["jump_only"] = json!({"function": "0x1", "data": "0x2"})),
        "bad-type",
        "functions[1].jump_only",
    );
    refused(
        &broken(|d| d["functions"][1]["jump_only"] = json!({"global": "0x1"})),
        "unknown-key",
        "jump_only.global",
    );
    refused(
        &broken(|d| d["functions"][1]["jump_only"] = json!({"function": 4096})),
        "bad-type",
        "jump_only.function",
    );
    refused(
        &broken(|d| {
            d["functions"][1]["jump_only"] = json!({"export": {"nids": [], "address": "0x1"}});
        }),
        "empty-array",
        "jump_only.export.nids",
    );
    refused(
        &broken(|d| d["functions"][2]["jump_only"]["import"]["slot"] = json!("0x10")),
        "unknown-key",
        "import.slot",
    );
}

#[test]
fn a_function_the_same_as_itself_is_refused() {
    refused(
        &broken(|d| same(d, 0)["at"] = json!("0x6360")),
        "bad-value",
        "same[0]",
    );
    // The control: the same address in another image is another function.
    let elsewhere = broken(|d| same(d, 1)["at"] = json!("0x6360"));
    assert_eq!(check_identity(&elsewhere), Vec::<Fault>::new());
}

#[test]
fn a_level_and_its_differences_that_disagree_are_refused() {
    refused(
        &broken(|d| same(d, 0)["level"] = json!("similar")),
        "bad-value",
        "same[0].level",
    );
    // identical differs nowhere.
    refused(
        &broken(|d| same(d, 0)["differs"] = same(&mut valid(), 1)["differs"].clone()),
        "contradiction",
        "same[0].differs",
    );
    // Below identical, what keeps it there is listed.
    refused(
        &broken(|d| same(d, 1)["differs"] = json!([])),
        "contradiction",
        "same[1].differs",
    );
    refused(
        &broken(|d| same(d, 2)["differs"] = json!([])),
        "contradiction",
        "same[2].differs",
    );
    // same-references: no import or export differs.
    refused(
        &broken(|d| {
            same(d, 1)["differs"][1]["here"] = json!({"import": {"nid": "EEEEEEEEEEE"}});
        }),
        "contradiction",
        "same[1].differs",
    );
    // same-instructions: an import or an export differs.
    refused(
        &broken(|d| {
            same(d, 2)["differs"] = json!([{"offset": "0x20", "here": {"data": "0x1"},
                                            "there": {"data": "0x2"}}]);
        }),
        "contradiction",
        "same[2].differs",
    );
    // The control: an export of other NIDs differs at same-instructions.
    let export = broken(|d| {
        same(d, 2)["differs"] = json!([{"offset": "0x20",
            "here": {"export": {"nids": ["AAAAAAAAAAA"], "address": "0x10"}},
            "there": {"export": {"nids": ["CCCCCCCCCCC"], "address": "0x10"}}}]);
    });
    assert_eq!(check_identity(&export), Vec::<Fault>::new());
}

/// A position whose two sides name the same import, or exports of the same NIDs, is no difference.
/// The control: the valid record's imports of two NIDs.
#[test]
fn a_difference_that_names_the_same_is_refused() {
    refused(
        &broken(|d| {
            same(d, 2)["differs"][0]["there"] = same(&mut valid(), 2)["differs"][0]["here"].clone();
        }),
        "contradiction",
        "same[2].differs[0]",
    );
    refused(
        &broken(|d| {
            same(d, 2)["differs"] = json!([{"offset": "0x20",
                "here": {"export": {"nids": ["AAAAAAAAAAA"], "address": "0x10"}},
                "there": {"export": {"nids": ["AAAAAAAAAAA"], "address": "0x80"}}}]);
        }),
        "contradiction",
        "same[2].differs[0]",
    );
    // An import of the same NID from another library is another import.
    let other_library = broken(|d| {
        same(d, 2)["differs"][0]["there"] =
            json!({"import": {"nid": "EEEEEEEEEEE", "library": "libSceLibcInternal"}});
    });
    assert_eq!(check_identity(&other_library), Vec::<Fault>::new());
}

#[test]
fn an_offset_outside_the_function_is_refused() {
    refused(
        &broken(|d| same(d, 2)["differs"][0]["offset"] = json!("0x1e8")),
        "bad-value",
        "same[2].differs[0].offset",
    );
    // The control: the last byte.
    let last = broken(|d| same(d, 2)["differs"][0]["offset"] = json!("0x1e7"));
    assert_eq!(check_identity(&last), Vec::<Fault>::new());
}

/// `classes` is how many distinct NID sets `same` names, by NID alone. The control: the valid
/// record's two (an unexported member names none).
#[test]
fn classes_that_disagree_with_same_are_refused() {
    refused(
        &broken(|d| d["functions"][0]["classes"] = json!(1)),
        "contradiction",
        "functions[0].classes",
    );
    refused(
        &broken(|d| {
            d["functions"][0].as_object_mut().unwrap().remove("classes");
        }),
        "missing-key",
        "functions[0].classes",
    );
    refused(
        &broken(|d| d["functions"][1]["classes"] = json!(0)),
        "unknown-key",
        "functions[1].classes",
    );
    // One name of two libraries is one class.
    let one = broken(|d| {
        same(d, 2)["nids"] = json!([{"nid": "AAAAAAAAAAA", "library": "libSceThird"}]);
        d["functions"][0]["classes"] = json!(1);
    });
    assert_eq!(check_identity(&one), Vec::<Fault>::new());
}

#[test]
fn counts_that_disagree_are_refused() {
    refused(
        &broken(|d| d["counts"]["read"] = json!(8)),
        "contradiction",
        "identity.counts",
    );
    refused(
        &broken(|d| {
            d["counts"]["short"] = json!(10);
            d["counts"]["short_by_length"]["0-7"] = json!(8);
        }),
        "contradiction",
        "counts.short",
    );
    refused(
        &broken(|d| d["counts"]["short_by_length"]["8-15"] = json!(2)),
        "contradiction",
        "counts.short_by_length",
    );
    refused(
        &broken(|d| {
            d["counts"]["short_by_length"]
                .as_object_mut()
                .unwrap()
                .remove("1024-");
        }),
        "missing-key",
        "short_by_length.1024-",
    );
    refused(
        &broken(|d| d["counts"]["listed"] = json!(2)),
        "contradiction",
        "counts.listed",
    );
    refused(
        &broken(|d| d["counts"]["invalid"] = json!(-1)),
        "bad-value",
        "counts.invalid",
    );
}
