// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A valid set of identity records (decision-31, layout (e)): one platform's class file and the
//! records of the three images its one class spans. The control of every refusal of
//! tests/validate_identity.rs and the input of tests/identity.rs. Every NID, name, address and
//! digest is invented.

#![allow(dead_code)]

use serde_json::{json, Value};

/// libSceTiny.sprx's record: the class's first member (an export), a copy of it identical to it,
/// and two functions that only jump.
pub fn valid() -> Value {
    json!({
        "image": "libSceTiny.sprx",
        "sha256": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
        "method": "m", "assumes": "a", "task": "ATL-100.5",
        "counts": {
            "functions": 10, "read": 9, "invalid": 1, "short": 4,
            "short_by_length": {"0-7": 2, "8-15": 1, "16-31": 1, "32-63": 0, "64-127": 0,
                                "128-255": 0, "256-1023": 0, "1024-": 0},
            "no_extent_exports": 0, "listed": 4
        },
        "functions": [
            {"start": "0x6150", "end": "0x6338", "instructions": 131,
             "exported": ["AAAAAAAAAAA"], "class": 0},
            {"start": "0x6360", "end": "0x6548", "instructions": 131, "exported": [], "class": 0},
            {
                "start": "0x13c70", "end": "0x13c75", "instructions": 1,
                "exported": ["BBBBBBBBBBB"], "jump_only": {"function": "0x31b40"}
            },
            {
                "start": "0x14000", "end": "0x14006", "instructions": 1,
                "exported": ["DDDDDDDDDDD", "GGGGGGGGGGG"],
                "jump_only": {"import": {"nid": "EEEEEEEEEEE", "library": "libc"}}
            }
        ]
    })
}

/// A record of `image` with one function at `start` of the class, at `level` with `differs`.
fn one(image: &str, start: &str, end: &str, exported: Value, level: &str, differs: Value) -> Value {
    json!({
        "image": image,
        "sha256": "1123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
        "method": "m", "assumes": "a", "task": "ATL-100.5",
        "counts": {
            "functions": 1, "read": 1, "invalid": 0, "short": 0,
            "short_by_length": {"0-7": 0, "8-15": 0, "16-31": 0, "32-63": 0, "64-127": 0,
                                "128-255": 0, "256-1023": 0, "1024-": 0},
            "no_extent_exports": 0, "listed": 1
        },
        "functions": [
            {"start": start, "end": end, "instructions": 131, "exported": exported, "class": 0,
             "level": level, "differs": differs}
        ]
    })
}

/// libSceOther.sprx's record: an unexported copy at the same references, its data and its call
/// not shown the same.
pub fn other() -> Value {
    one(
        "libSceOther.sprx",
        "0x2000",
        "0x21e8",
        json!([]),
        "same-references",
        json!([{"offset": "0x10", "here": {"data": "0x9000"}, "there": {"data": "0x4000"}},
               {"offset": "0x5c", "here": {"function": "0x7000"},
                "there": {"function": "0x7100"}}]),
    )
}

/// libSceUpper.sprx's record: an export of other NIDs with the same instructions, an import named
/// differently.
pub fn third() -> Value {
    one(
        "libSceUpper.sprx",
        "0x3000",
        "0x31e8",
        json!(["CCCCCCCCCCC"]),
        "same-instructions",
        json!([{"offset": "0x20",
                "here": {"import": {"nid": "FFFFFFFFFFF", "library": "libc"}},
                "there": {"import": {"nid": "EEEEEEEEEEE", "library": "libc"}}}]),
    )
}

/// The class file's record: the one class, its first member libSceTiny's export.
pub fn classes() -> Value {
    json!({
        "platform": "ps4", "firmware": "11.00",
        "method": "m", "assumes": "a", "task": "ATL-100.5",
        "counts": {"images": 3, "classes": 1, "members": 4},
        "classes": [
            {
                "id": 0,
                "first": {"image": "libSceTiny.sprx", "at": "0x6150", "nids": ["AAAAAAAAAAA"]},
                "identical": [{"image": "libSceTiny.sprx", "at": "0x6360"}],
                "same-references": [{"image": "libSceOther.sprx", "at": "0x2000"}],
                "same-instructions": [
                    {"image": "libSceUpper.sprx", "at": "0x3000", "nids": ["CCCCCCCCCCC"]}
                ],
                "nid_sets": 2
            }
        ]
    })
}

/// The class file read back.
pub fn classes_doc(record: Value) -> Value {
    json!({"schema": atlas_format::identity::CLASSES_SCHEMA, "platform": "ps4",
           "identity": record})
}

/// An image's file read back.
pub fn image_doc(record: Value) -> Value {
    let image = record["image"].clone();
    json!({"schema": atlas_format::identity::SCHEMA, "image": image, "identity": record})
}

/// The three images' files read back, by where each is.
pub fn files() -> Vec<(String, Value)> {
    [valid(), other(), third()]
        .into_iter()
        .map(|r| {
            let at = format!("images/{}/identity.json", r["image"].as_str().unwrap());
            (at, image_doc(r))
        })
        .collect()
}
