// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A valid identity record (decision-31): the control of every refusal of tests/validate_identity.rs
//! and the input of tests/identity.rs. Every NID, name, address and digest is invented.

use serde_json::{json, Value};

pub fn valid() -> Value {
    json!({
        "image": "libSceTiny.sprx",
        "sha256": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
        "method": "m", "assumes": "a", "task": "ATL-100.5",
        "counts": {
            "functions": 10, "read": 9, "invalid": 1, "short": 4,
            "short_by_length": {"0-7": 2, "8-15": 1, "16-31": 1, "32-63": 0, "64-127": 0,
                                "128-255": 0, "256-1023": 0, "1024-": 0},
            "no_extent_exports": 0, "listed": 3
        },
        "functions": [
            {
                "start": "0x6360", "end": "0x6548", "instructions": 131, "exported": [],
                "same": [
                    {"image": "libSceTiny.sprx", "at": "0x6150",
                     "nids": [{"nid": "AAAAAAAAAAA", "library": "libSceTiny"}],
                     "level": "identical", "differs": []},
                    {"image": "libSceOther.sprx", "at": "0x2000", "nids": [],
                     "level": "same-references",
                     "differs": [{"offset": "0x10", "here": {"data": "0x9000"},
                                  "there": {"data": "0x4000"}},
                                 {"offset": "0x5c", "here": {"function": "0x7000"},
                                  "there": {"function": "0x7100"}}]},
                    {"image": "libSceThird.sprx", "at": "0x3000",
                     "nids": [{"nid": "CCCCCCCCCCC", "library": "libSceThird"}],
                     "level": "same-instructions",
                     "differs": [{"offset": "0x20",
                                  "here": {"import": {"nid": "EEEEEEEEEEE", "library": "libc"}},
                                  "there": {"import": {"nid": "FFFFFFFFFFF", "library": "libc"}}}]}
                ],
                "classes": 2
            },
            {
                "start": "0x13c70", "end": "0x13c75", "instructions": 1,
                "exported": ["BBBBBBBBBBB"], "jump_only": {"function": "0x31b40"}, "same": []
            },
            {
                "start": "0x14000", "end": "0x14006", "instructions": 1,
                "exported": ["DDDDDDDDDDD", "GGGGGGGGGGG"],
                "jump_only": {"import": {"nid": "EEEEEEEEEEE", "library": "libc"}}, "same": []
            }
        ]
    })
}
