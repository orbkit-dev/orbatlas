// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The kernel record of a library's measurement (ATL-88.9, the plan's K2a; decision-26's `kernel`
//! kind): a valid record, and each rule broken one way at a time, refused with its code. The valid
//! record is the control of every refusal. Every value is invented.

use std::path::PathBuf;

use atlas_format::validate::{check_kernel, check_value, Fault};
use serde_json::{json, Value};

fn valid() -> Value {
    json!({
        "image": "libSceTiny.sprx",
        "sha256": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
        "stubs": {
            "method": "m", "assumes": "a", "task": "ATL-88.10",
            "found": [
                {"address": "0x1230", "nids": ["BBBBBBBBBBB"], "nr": 54},
                {"address": "0x1250", "nr": 4}
            ]
        },
        "stub_calls": {
            "method": "m", "assumes": "a", "task": "ATL-88.10",
            "functions": [
                {"function": "0x2000", "nids": ["AAAAAAAAAAA"],
                 "calls": [{"at": "0x2014", "stub": "0x1230", "nr": 54,
                            "unchanged": ["rdi", "rsi"]}]}
            ],
            "not_read": [{"function": "0x3000", "reason": "backward-branch"}]
        },
        "imports": {
            "method": "m", "assumes": "a", "task": "ATL-88.11",
            "found": [
                {"nid": "EEEEEEEEEEE", "call": 0, "tail": 0, "indirect": 0, "ref": 1},
                {"nid": "CCCCCCCCCCC", "library": "libkernel", "module": "libkernel",
                 "call": 12, "tail": 0, "indirect": 1, "ref": 0},
                {"nid": "DDDDDDDDDDD", "library": "libkernel", "module": "libkernel",
                 "call": 0, "tail": 0, "indirect": 0, "ref": 0}
            ]
        }
    })
}

/// The record is refused for `code` at a path holding `at`.
#[track_caller]
fn refused(doc: &Value, code: &str, at: &str) {
    let faults = check_kernel(doc);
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

#[test]
fn a_valid_file_has_no_fault() {
    assert_eq!(check_kernel(&valid()), Vec::<Fault>::new());
    // Empty lists are valid: an image with no stub and no import.
    let empty = broken(|d| {
        d["stubs"]["found"] = json!([]);
        d["stub_calls"]["functions"] = json!([]);
        d["stub_calls"]["not_read"] = json!([]);
        d["imports"]["found"] = json!([]);
    });
    assert_eq!(check_kernel(&empty), Vec::<Fault>::new());
}

#[test]
fn an_unknown_key_is_refused() {
    refused(
        &broken(|d| d["calls"] = json!({})),
        "unknown-key",
        "kernel.calls",
    );
    refused(
        &broken(|d| d["stubs"]["found"][0]["name"] = json!("x")),
        "unknown-key",
        "stubs.found[0].name",
    );
}

#[test]
fn a_section_without_its_method_is_refused() {
    refused(
        &broken(|d| {
            d["imports"].as_object_mut().unwrap().remove("method");
        }),
        "missing-method",
        "imports.method",
    );
    refused(
        &broken(|d| {
            d.as_object_mut().unwrap().remove("stub_calls");
        }),
        "missing-key",
        "kernel.stub_calls",
    );
}

#[test]
fn a_stub_number_of_0x80000000_or_more_is_refused() {
    refused(
        &broken(|d| d["stubs"]["found"][1]["nr"] = json!(0x8000_0000u64)),
        "bad-syscall-number",
        "stubs.found[1].nr",
    );
    refused(
        &broken(|d| d["stub_calls"]["functions"][0]["calls"][0]["nr"] = json!(0x8000_0001u64)),
        "bad-syscall-number",
        "calls[0].nr",
    );
    // The control: the highest number below the limit is one.
    let top = broken(|d| d["stubs"]["found"][1]["nr"] = json!(0x7fff_ffffu64));
    assert_eq!(check_kernel(&top), Vec::<Fault>::new());
}

#[test]
fn stubs_out_of_order_are_refused() {
    refused(
        &broken(|d| d["stubs"]["found"][1]["address"] = json!("0x1230")),
        "bad-order",
        "stubs.found[1]",
    );
    refused(
        &broken(|d| d["stubs"]["found"][0]["nids"] = json!(["ZZZZZZZZZZZ", "BBBBBBBBBBB"])),
        "bad-order",
        "stubs.found[0].nids",
    );
    refused(
        &broken(|d| d["stubs"]["found"][0]["nids"] = json!([])),
        "empty-array",
        "stubs.found[0].nids",
    );
    refused(
        &broken(|d| d["stubs"]["found"][0]["address"] = json!("0X1230")),
        "bad-format",
        "stubs.found[0].address",
    );
}

#[test]
fn an_unchanged_register_out_of_order_is_refused() {
    let call =
        |d: &mut Value, v: Value| d["stub_calls"]["functions"][0]["calls"][0]["unchanged"] = v;
    refused(
        &broken(|d| call(d, json!(["rsi", "rdi"]))),
        "bad-order",
        "unchanged[1]",
    );
    refused(
        &broken(|d| call(d, json!(["rdi", "rdi"]))),
        "bad-order",
        "unchanged[1]",
    );
    refused(
        &broken(|d| call(d, json!(["r10"]))),
        "bad-value",
        "unchanged[0]",
    );
    refused(
        &broken(|d| d["stub_calls"]["functions"][0]["calls"] = json!([])),
        "empty-array",
        "functions[0].calls",
    );
}

#[test]
fn a_function_both_read_and_not_read_is_refused() {
    refused(
        &broken(|d| d["stub_calls"]["not_read"][0]["function"] = json!("0x2000")),
        "bad-twice",
        "not_read[0]",
    );
}

#[test]
fn a_not_read_reason_outside_the_list_is_refused() {
    refused(
        &broken(|d| d["stub_calls"]["not_read"][0]["reason"] = json!("too-long")),
        "bad-value",
        "not_read[0].reason",
    );
    for reason in atlas_format::validate::NOT_READ {
        let ok = broken(|d| d["stub_calls"]["not_read"][0]["reason"] = json!(reason));
        assert_eq!(check_kernel(&ok), Vec::<Fault>::new(), "{reason}");
    }
}

#[test]
fn an_import_count_below_zero_is_refused() {
    refused(
        &broken(|d| d["imports"]["found"][0]["tail"] = json!(-1)),
        "bad-value",
        "imports.found[0].tail",
    );
    refused(
        &broken(|d| {
            d["imports"]["found"][0]
                .as_object_mut()
                .unwrap()
                .remove("ref");
        }),
        "missing-key",
        "imports.found[0].ref",
    );
}

#[test]
fn imports_out_of_order_are_refused() {
    refused(
        &broken(|d| d["imports"]["found"][2]["nid"] = json!("CCCCCCCCCCC")),
        "bad-order",
        "imports.found[2]",
    );
    refused(
        &broken(|d| d["imports"]["found"][1]["library"] = json!("libzzz")),
        "bad-order",
        "imports.found[2]",
    );
}

/// A measured document carries the record as its top-level `kernel`, held to these rules by the
/// measured validator. The control: the same document without the record, and with it unbroken,
/// is valid.
#[test]
fn check_value_holds_a_documents_kernel_record() {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/measured-schema-example.json");
    let mut doc: Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("the example")).expect("JSON");
    assert_eq!(check_value(&doc, false), Vec::<Fault>::new());
    doc["kernel"] = valid();
    assert_eq!(check_value(&doc, false), Vec::<Fault>::new());
    doc["kernel"]["stubs"]["found"][0]["nr"] = json!(0x9000_0000u64);
    let faults = check_value(&doc, false);
    assert!(
        faults
            .iter()
            .any(|f| f.code == "bad-syscall-number" && f.at == "kernel.stubs.found[0].nr"),
        "{faults:#?}"
    );
}
