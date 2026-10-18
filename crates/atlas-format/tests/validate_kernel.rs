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
        },
        "calls": stage_3_calls(),
        "syscalls": stage_3_syscalls(),
        "strings": stage_3_strings()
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
        &broken(|d| d["extra"] = json!({})),
        "unknown-key",
        "kernel.extra",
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

// --- stage 3 (ATL-88.21, the plan's K3g) ---------------------------------------------------------

fn callee(name: &str) -> Value {
    json!({"name": name, "nid": "EEEEEEEEEEE", "library": "libkernel"})
}

fn stage_3_calls() -> Value {
    json!({
        "method": "m", "assumes": "a", "task": "ATL-88.23",
        "found": [
            {"at": "0x2010", "class": "call", "function": "0x2000", "nids": ["AAAAAAAAAAA"],
             "callee": callee("open"), "paths": 1,
             "arguments": [
                {"position": 0, "reading": "string",
                 "values": [{"string": "/dev/tinydev0", "address": "0x8000", "paths": 1}],
                 "not_established": []},
                {"position": 1, "reading": "integer",
                 "values": [{"value": "0x2", "bits": 32, "paths": 1}],
                 "not_established": []}
             ]},
            {"at": "0x3024", "class": "call", "function": "0x3000", "callee": callee("ioctl"),
             "paths": 2,
             "arguments": [
                {"position": 0, "reading": "from-call",
                 "values": [
                    {"value": "0xffffffff", "bits": 32, "paths": 1},
                    {"from_call": {"at": "0x300d", "nid": "EEEEEEEEEEE", "library": "libkernel",
                                   "name": "open"}, "paths": 1}
                 ],
                 "not_established": []},
                {"position": 1, "reading": "ioctl-command",
                 "values": [{"value": "0xc0084401", "bits": 32,
                             "decoded": {"direction": "in_out", "size": 8, "group": "0x44",
                                         "number": 1},
                             "paths": 2}],
                 "not_established": []}
             ]},
            {"at": "0x3100", "class": "tail", "function": "0x3000", "callee": callee("sysctl"),
             "paths": 3,
             "arguments": [
                {"position": 0, "reading": "int-array",
                 "values": [{"array": [1, 14], "width": 32, "where": "stack", "paths": 1}],
                 "not_established": [
                    {"reason": "load", "about": "0x30f0", "paths": 1},
                    {"reason": "entry-not-stored", "index": 0, "paths": 1}
                 ]},
                {"position": 1, "reading": "integer",
                 "values": [{"value": "0x2", "bits": 32, "paths": 3}],
                 "not_established": []}
             ]},
            {"at": "0x3200", "class": "indirect", "function": "0x3000",
             "callee": callee("sceKernelCreateSema"), "paths": 1,
             "arguments": [
                {"position": 0, "reading": "any", "values": [],
                 "not_established": [{"reason": "entry", "paths": 1}]},
                {"position": 1, "reading": "any",
                 "values": [{"string": "TinySema", "address": "0x8010", "paths": 1}],
                 "not_established": []},
                {"position": 2, "reading": "any",
                 "values": [{"value": "0x1", "bits": 64, "paths": 1}], "not_established": []},
                {"position": 3, "reading": "any",
                 "values": [{"address": "0x8020", "paths": 1}], "not_established": []},
                {"position": 4, "reading": "any",
                 "values": [{"from_call": {"at": "0x31f0", "target": "0x5000"}, "paths": 1}],
                 "not_established": []},
                {"position": 5, "reading": "any",
                 "values": [{"from_call": {"at": "0x31f8", "indirect": true}, "paths": 1}],
                 "not_established": []}
             ]}
        ],
        "not_read": [
            {"at": "0x4100", "function": "0x4000", "nids": ["AAAAAAAAAAA"], "callee": callee("open"),
             "reason": "too-many-states", "limit": 512},
            {"at": "0x4200", "function": "0x41f0", "callee": callee("open"), "reason": "indirect-jump",
             "about": "0x41f0"},
            {"at": "0x4300", "callee": callee("open"), "reason": "no-function"}
        ]
    })
}

fn stage_3_syscalls() -> Value {
    json!({
        "method": "m", "assumes": "a", "task": "ATL-88.24",
        "found": [
            {"at": "0x5010", "function": "0x5000", "paths": 2,
             "values": [{"nr": 4, "paths": 1}],
             "not_established": [{"reason": "load", "about": "0x5008", "paths": 1}]},
            {"at": "0x5110", "function": "0x5100", "paths": 1, "values": [],
             "not_established": [{"reason": "not-a-number", "about": "0x5104", "paths": 1}]}
        ],
        "not_read": [{"at": "0x6010", "function": "0x6000", "reason": "unreached"}]
    })
}

fn stage_3_strings() -> Value {
    json!({
        "method": "m", "assumes": "a", "task": "ATL-88.25",
        "prefixes": ["/dev/"],
        "found": [
            {"address": "0x8000", "text": "/dev/tinydev0",
             "refs": [{"at": "0x2004", "kind": "code"}, {"at": "0x9010", "kind": "data"}]},
            {"address": "0x8040", "text": "/dev/tinydev1", "refs": []}
        ]
    })
}

/// The arguments of the site `site`, position `position`.
fn argument(d: &mut Value, site: usize, position: usize) -> &mut Value {
    &mut d["calls"]["found"][site]["arguments"][position]
}

#[test]
fn a_valid_record_with_every_stage_3_section_has_no_fault() {
    assert_eq!(check_kernel(&valid()), Vec::<Fault>::new());
    // Empty sections are valid: an image that calls no watched function and holds no string.
    let empty = broken(|d| {
        for (s, keys) in [
            ("calls", &["found", "not_read"][..]),
            ("syscalls", &["found", "not_read"]),
            ("strings", &["found"]),
        ] {
            for k in keys {
                d[s][k] = json!([]);
            }
        }
    });
    assert_eq!(check_kernel(&empty), Vec::<Fault>::new());
    // Each section is required: no record lacks one.
    for s in ["calls", "syscalls", "strings"] {
        refused(
            &broken(|d| {
                d.as_object_mut().unwrap().remove(s);
            }),
            "missing-key",
            &format!("kernel.{s}"),
        );
        refused(
            &broken(|d| {
                d[s].as_object_mut().unwrap().remove("assumes");
            }),
            "missing-assumes",
            &format!("{s}.assumes"),
        );
    }
}

#[test]
fn a_site_class_outside_the_list_is_refused() {
    refused(
        &broken(|d| d["calls"]["found"][0]["class"] = json!("ref")),
        "bad-class",
        "calls.found[0].class",
    );
    for class in atlas_format::validate::SITE_CLASSES {
        let ok = broken(|d| d["calls"]["found"][0]["class"] = json!(class));
        assert_eq!(check_kernel(&ok), Vec::<Fault>::new(), "{class}");
    }
}

#[test]
fn a_callee_not_in_the_table_is_refused() {
    refused(
        &broken(|d| d["calls"]["found"][0]["callee"]["name"] = json!("read")),
        "bad-callee",
        "calls.found[0].callee.name",
    );
    refused(
        &broken(|d| d["calls"]["not_read"][2]["callee"]["name"] = json!("read")),
        "bad-callee",
        "calls.not_read[2].callee.name",
    );
    refused(
        &broken(|d| argument(d, 1, 0)["values"][1]["from_call"]["name"] = json!("read")),
        "bad-value",
        "from_call.name",
    );
    // The control: every name of the table is one.
    for name in atlas_format::validate::WATCHED_NAMES {
        let ok = broken(|d| d["calls"]["found"][0]["callee"]["name"] = json!(name));
        assert_eq!(check_kernel(&ok), Vec::<Fault>::new(), "{name}");
    }
}

#[test]
fn paths_that_do_not_sum_are_refused() {
    refused(
        &broken(|d| d["calls"]["found"][1]["paths"] = json!(3)),
        "bad-paths",
        "calls.found[1].arguments[0]",
    );
    refused(
        &broken(|d| argument(d, 2, 0)["not_established"][0]["paths"] = json!(2)),
        "bad-paths",
        "calls.found[2].arguments[0]",
    );
    refused(
        &broken(|d| d["syscalls"]["found"][0]["values"][0]["paths"] = json!(2)),
        "bad-paths",
        "syscalls.found[0]",
    );
    // More paths than the enumeration read are counted (decision-30): a site of 2^60 paths whose
    // values and reasons sum to them is valid. The control: one path fewer at the site.
    let many = 1u64 << 60;
    let counted = |site: u64| {
        broken(|d| {
            d["calls"]["found"][0]["paths"] = json!(site);
            for p in 0..2 {
                argument(d, 0, p)["values"][0]["paths"] = json!(many);
            }
        })
    };
    assert_eq!(check_kernel(&counted(many)), Vec::<Fault>::new());
    refused(
        &counted(many - 1),
        "bad-paths",
        "calls.found[0].arguments[0]",
    );
    refused(
        &broken(|d| argument(d, 0, 0)["values"][0]["paths"] = json!(0)),
        "bad-value",
        "values[0].paths",
    );
}

#[test]
fn a_position_out_of_order_or_above_5_is_refused() {
    refused(
        &broken(|d| argument(d, 0, 1)["position"] = json!(0)),
        "bad-position",
        "calls.found[0].arguments[1].position",
    );
    refused(
        &broken(|d| argument(d, 3, 5)["position"] = json!(6)),
        "bad-position",
        "calls.found[3].arguments[5].position",
    );
    refused(
        &broken(|d| d["calls"]["found"][0]["arguments"] = json!([])),
        "empty-array",
        "calls.found[0].arguments",
    );
}

#[test]
fn a_functions_nids_out_of_order_are_refused() {
    refused(
        &broken(|d| d["calls"]["found"][0]["nids"] = json!(["ZZZZZZZZZZZ", "AAAAAAAAAAA"])),
        "bad-order",
        "calls.found[0].nids",
    );
    refused(
        &broken(|d| d["syscalls"]["found"][0]["nids"] = json!([])),
        "empty-array",
        "syscalls.found[0].nids",
    );
}

#[test]
fn a_reading_outside_the_list_is_refused() {
    refused(
        &broken(|d| argument(d, 0, 1)["reading"] = json!("pointer")),
        "bad-reading",
        "arguments[1].reading",
    );
}

#[test]
fn a_value_of_another_reading_is_refused() {
    // An integer where a string is read.
    refused(
        &broken(|d| {
            argument(d, 0, 0)["values"][0] = json!({"value": "0x2", "bits": 32, "paths": 1})
        }),
        "bad-value",
        "arguments[0].values[0]",
    );
    // A string where an integer is read.
    refused(
        &broken(|d| {
            argument(d, 0, 1)["values"][0] =
                json!({"string": "/dev/tinydev0", "address": "0x8000", "paths": 1})
        }),
        "bad-value",
        "arguments[1].values[0]",
    );
    // `decoded` beside an integer of an integer reading.
    refused(
        &broken(|d| {
            argument(d, 0, 1)["values"][0]["decoded"] =
                json!({"direction": "void", "size": 0, "group": "0x0", "number": 2})
        }),
        "unknown-key",
        "values[0].decoded",
    );
    // A command decoded otherwise than ioccom.h's rule decodes it, or not decoded where it does.
    refused(
        &broken(|d| argument(d, 1, 1)["values"][0]["decoded"]["size"] = json!(4)),
        "contradiction",
        "values[0].decoded",
    );
    refused(
        &broken(|d| {
            argument(d, 1, 1)["values"][0]
                .as_object_mut()
                .unwrap()
                .remove("decoded");
        }),
        "missing-key",
        "values[0].decoded",
    );
    // An array on the stack naming an address, a from_call of no form.
    refused(
        &broken(|d| argument(d, 2, 0)["values"][0]["address"] = json!("0x8000")),
        "bad-value",
        "values[0].address",
    );
    refused(
        &broken(|d| argument(d, 3, 5)["values"][0]["from_call"]["indirect"] = json!(false)),
        "bad-value",
        "from_call.indirect",
    );
    // A string that is no printable text.
    refused(
        &broken(|d| argument(d, 0, 0)["values"][0]["string"] = json!("/dev/\ttiny")),
        "bad-value",
        "values[0].string",
    );
    // Values out of order, or twice.
    refused(
        &broken(|d| {
            let v = argument(d, 1, 0)["values"].as_array_mut().unwrap();
            v.swap(0, 1);
        }),
        "bad-order",
        "arguments[0].values[1]",
    );
    refused(
        &broken(|d| {
            let n = &mut argument(d, 2, 0)["not_established"];
            n[1] = n[0].clone();
        }),
        "bad-order",
        "not_established[1]",
    );
}

#[test]
fn an_integer_wider_than_its_bits_is_refused() {
    refused(
        &broken(|d| {
            argument(d, 0, 1)["values"][0] = json!({"value": "0x100", "bits": 8, "paths": 1})
        }),
        "bad-value",
        "values[0].value",
    );
    refused(
        &broken(|d| argument(d, 0, 1)["values"][0]["bits"] = json!(12)),
        "bad-value",
        "values[0].bits",
    );
    refused(
        &broken(|d| argument(d, 0, 1)["values"][0]["value"] = json!("0x02")),
        "bad-value",
        "values[0].value",
    );
    refused(
        &broken(|d| argument(d, 1, 1)["values"][0]["bits"] = json!(64)),
        "bad-value",
        "values[0].bits",
    );
    refused(
        &broken(|d| argument(d, 2, 0)["values"][0]["array"] = json!([1, 0x1_0000_0000u64])),
        "bad-value",
        "values[0].array[1]",
    );
    // The control: the widest value of its bits is one.
    let top = broken(|d| argument(d, 0, 1)["values"][0]["value"] = json!("0xffffffff"));
    assert_eq!(check_kernel(&top), Vec::<Fault>::new());
}

#[test]
fn a_reason_outside_the_codes_is_refused() {
    let reason = |d: &mut Value, v: Value| argument(d, 3, 0)["not_established"][0] = v;
    refused(
        &broken(|d| reason(d, json!({"reason": "guess", "paths": 1}))),
        "bad-reason",
        "not_established[0].reason",
    );
    // A syscall's own reason is no position's.
    refused(
        &broken(|d| reason(d, json!({"reason": "not-a-number", "paths": 1}))),
        "bad-reason",
        "not_established[0].reason",
    );
    refused(
        &broken(|d| {
            d["syscalls"]["found"][0]["not_established"][0] =
                json!({"reason": "writable", "about": "0x8000", "paths": 1})
        }),
        "bad-reason",
        "syscalls.found[0].not_established[0].reason",
    );
    // `about` exactly where the code has one.
    refused(
        &broken(|d| reason(d, json!({"reason": "load", "paths": 1}))),
        "bad-reason",
        "not_established[0].about",
    );
    refused(
        &broken(|d| reason(d, json!({"reason": "entry", "about": "0x10", "paths": 1}))),
        "bad-reason",
        "not_established[0].about",
    );
    refused(
        &broken(|d| reason(d, json!({"reason": "count-too-large", "paths": 1}))),
        "bad-reason",
        "not_established[0].count",
    );
    // The control: every code of a position, written as it is written, is one.
    for code in atlas_format::validate::REASONS
        .iter()
        .filter(|c| **c != "not-a-number" && **c != "entry-not-stored")
    {
        let mut e = json!({"reason": code, "paths": 1});
        match *code {
            "entry" | "null" | "not-a-pointer" | "count-not-constant" => {}
            "count-too-large" => e["count"] = json!(33),
            _ => e["about"] = json!("0x2008"),
        }
        let ok = broken(|d| reason(d, e));
        assert_eq!(check_kernel(&ok), Vec::<Fault>::new(), "{code}");
    }
}

#[test]
fn an_index_outside_an_int_array_is_refused() {
    refused(
        &broken(|d| {
            argument(d, 3, 0)["not_established"][0] =
                json!({"reason": "entry", "index": 0, "paths": 1})
        }),
        "bad-index",
        "not_established[0].index",
    );
    refused(
        &broken(|d| {
            argument(d, 2, 0)["not_established"][1]
                .as_object_mut()
                .unwrap()
                .remove("index");
        }),
        "bad-index",
        "not_established[1].index",
    );
}

#[test]
fn a_too_many_states_without_its_limit_is_refused() {
    refused(
        &broken(|d| {
            d["calls"]["not_read"][0]
                .as_object_mut()
                .unwrap()
                .remove("limit");
        }),
        "bad-reason",
        "calls.not_read[0].limit",
    );
    refused(
        &broken(|d| d["calls"]["not_read"][2]["limit"] = json!(64)),
        "bad-reason",
        "calls.not_read[2].limit",
    );
    // too-many-states names the scan's limit; too-many-paths (a count past u64) its own.
    refused(
        &broken(|d| d["calls"]["not_read"][0]["limit"] = json!(64)),
        "bad-reason",
        "calls.not_read[0].limit",
    );
    let past = broken(|d| {
        d["calls"]["not_read"][0]["reason"] = json!("too-many-paths");
        d["calls"]["not_read"][0]["limit"] = json!(u64::MAX);
    });
    assert_eq!(check_kernel(&past), Vec::<Fault>::new());
    refused(
        &broken(|d| {
            d["calls"]["not_read"][0]["reason"] = json!("too-many-paths");
            d["calls"]["not_read"][0]
                .as_object_mut()
                .unwrap()
                .remove("limit");
        }),
        "bad-reason",
        "calls.not_read[0].limit",
    );
    refused(
        &broken(|d| {
            d["calls"]["not_read"][1]
                .as_object_mut()
                .unwrap()
                .remove("about");
        }),
        "bad-reason",
        "calls.not_read[1].about",
    );
    refused(
        &broken(|d| d["calls"]["not_read"][2]["reason"] = json!("too-long")),
        "bad-value",
        "calls.not_read[2].reason",
    );
}

#[test]
fn a_site_both_read_and_not_read_is_refused() {
    refused(
        &broken(|d| d["calls"]["not_read"][0]["at"] = json!("0x3024")),
        "bad-twice",
        "calls.not_read[0]",
    );
    refused(
        &broken(|d| d["syscalls"]["not_read"][0]["at"] = json!("0x5110")),
        "bad-twice",
        "syscalls.not_read[0]",
    );
    refused(
        &broken(|d| d["calls"]["found"][1]["at"] = json!("0x2010")),
        "bad-order",
        "calls.found[1]",
    );
}

#[test]
fn a_syscall_number_of_0x80000000_is_refused() {
    refused(
        &broken(|d| d["syscalls"]["found"][0]["values"][0]["nr"] = json!(0x8000_0000u64)),
        "bad-syscall-number",
        "syscalls.found[0].values[0].nr",
    );
    let top = broken(|d| d["syscalls"]["found"][0]["values"][0]["nr"] = json!(0x7fff_ffffu64));
    assert_eq!(check_kernel(&top), Vec::<Fault>::new());
}

#[test]
fn a_string_without_its_prefix_is_refused() {
    refused(
        &broken(|d| d["strings"]["found"][1]["text"] = json!("/proc/tiny")),
        "bad-prefix",
        "strings.found[1].text",
    );
    refused(
        &broken(|d| d["strings"]["prefixes"] = json!([])),
        "empty-array",
        "strings.prefixes",
    );
    refused(
        &broken(|d| d["strings"]["found"][1]["address"] = json!("0x8000")),
        "bad-order",
        "strings.found[1]",
    );
    // The control: the same text under a prefix that lists it.
    let ok = broken(|d| {
        d["strings"]["prefixes"] = json!(["/dev/", "/proc/"]);
        d["strings"]["found"][1]["text"] = json!("/proc/tiny");
    });
    assert_eq!(check_kernel(&ok), Vec::<Fault>::new());
}

#[test]
fn a_ref_kind_outside_code_and_data_is_refused() {
    refused(
        &broken(|d| d["strings"]["found"][0]["refs"][0]["kind"] = json!("lea")),
        "bad-kind",
        "strings.found[0].refs[0].kind",
    );
    refused(
        &broken(|d| d["strings"]["found"][0]["refs"][1]["at"] = json!("0x2004")),
        "bad-order",
        "strings.found[0].refs[1]",
    );
}

/// An image's record is held by the same rules: the same planted break refused there too.
#[test]
fn an_image_record_is_held_to_the_same_rules() {
    use atlas_format::validate::check_image;
    let image = |kernel: Value| {
        json!({"schema": atlas_format::image_kernel::SCHEMA, "image": "libSceTiny.sprx",
               "kernel": kernel})
    };
    assert_eq!(check_image(&image(valid())), Vec::<Fault>::new());
    let faults = check_image(&image(broken(|d| {
        d["calls"]["found"][0]["class"] = json!("ref")
    })));
    assert!(
        faults
            .iter()
            .any(|f| f.code == "bad-class" && f.at == "kernel.calls.found[0].class"),
        "{faults:#?}"
    );
}

/// The order the stage 3 lists are written in: numbers and hex by value, `paths` set aside.
#[test]
fn the_order_reads_hex_and_numbers_by_value() {
    use atlas_format::validate::order;
    use std::cmp::Ordering;
    assert_eq!(order(&json!("0x9"), &json!("0x10")), Ordering::Less);
    assert_eq!(order(&json!(9), &json!(10)), Ordering::Less);
    assert_eq!(
        order(&json!({"nr": 4, "paths": 9}), &json!({"nr": 4, "paths": 1})),
        Ordering::Equal
    );
    // The control: text that is no hex is read by its bytes.
    assert_eq!(order(&json!("b"), &json!("ab")), Ordering::Greater);
}

/// ATL-97: a site not read names the function holding it, and its exports' NIDs, unless no
/// function holds it.
#[test]
fn a_site_not_read_names_its_function_unless_none_holds_it() {
    refused(
        &broken(|d| {
            d["calls"]["not_read"][1]
                .as_object_mut()
                .unwrap()
                .remove("function");
        }),
        "bad-reason",
        "calls.not_read[1].function",
    );
    refused(
        &broken(|d| {
            d["syscalls"]["not_read"][0]
                .as_object_mut()
                .unwrap()
                .remove("function");
        }),
        "bad-reason",
        "syscalls.not_read[0].function",
    );
    refused(
        &broken(|d| d["calls"]["not_read"][2]["function"] = json!("0x4300")),
        "bad-reason",
        "calls.not_read[2].function",
    );
    refused(
        &broken(|d| d["calls"]["not_read"][2]["nids"] = json!(["AAAAAAAAAAA"])),
        "bad-reason",
        "calls.not_read[2].nids",
    );
    refused(
        &broken(|d| d["calls"]["not_read"][0]["function"] = json!("4000")),
        "bad-format",
        "calls.not_read[0].function",
    );
    // The control: the record as written, a function on every site one holds.
    assert_eq!(check_kernel(&valid()), Vec::<Fault>::new());
}
