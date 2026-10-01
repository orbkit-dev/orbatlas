// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A console's run against the image's measurement (ps4-abi decision-9): a write below the pointer is
//! its own contradiction, never counted from 0 (ATL-7.10).

mod support;

use atlas_choices::measured::{hardware_contradictions, BELOW_THE_POINTER, HARDWARE_CODE};
use serde_json::{json, Map, Value};

/// A measurement of one structure, `S`, written once at `offset` for 4 bytes at 0x1234.
fn measured(offset: i64) -> Value {
    json!({
        "library": "libSceTest",
        "functions": {},
        "structures": {"S": {
            "from": {"function_nid": "AAAAAAAAAAA", "arg": 0},
            "accesses": [{"access": "write", "offset": offset, "width": 4, "at": "0x1234"}],
            "holes": [],
        }},
    })
}

/// A console's run that sized `S` at 16 bytes.
fn hardware() -> Value {
    json!({
        "library": "libSceTest",
        "runs": {},
        "structures": {"S": {
            "from": {"function_nid": "AAAAAAAAAAA", "arg": 0},
            "size": {"bytes": 16, "runs": []},
        }},
    })
}

#[test]
fn a_write_below_the_pointer_is_its_own_contradiction_naming_the_access() {
    let found = hardware_contradictions(&measured(-8), &hardware());
    assert_eq!(found.len(), 1, "{found:?}");
    let (key, code, why) = &found[0];
    assert_eq!((key.as_str(), *code), ("S", BELOW_THE_POINTER));
    for part in ["offset -8", "0x1234", "4 bytes", "below the pointer"] {
        assert!(why.contains(part), "{part:?} not in {why:?}");
    }
}

/// The control: the same write at a non-negative offset inside what the console wrote is no
/// contradiction, and one past it is the other code, not this one.
#[test]
fn control_a_non_negative_offset_is_not_reported_below_the_pointer() {
    assert_eq!(hardware_contradictions(&measured(0), &hardware()), vec![]);
    assert_eq!(hardware_contradictions(&measured(12), &hardware()), vec![]);
    let past = hardware_contradictions(&measured(14), &hardware());
    assert_eq!(past.len(), 1, "{past:?}");
    assert_eq!(past[0].1, HARDWARE_CODE);
}

/// The checker reports it under its code, at the structure's key.
#[test]
fn the_checker_reports_a_write_below_the_pointer_with_its_code() {
    let names: Map<String, Value> = json!({
        "schema": atlas_choices::names::SCHEMA,
        "library": "libSceTest",
        "functions": [],
        "structures": [],
    })
    .as_object()
    .cloned()
    .expect("an object");
    let codes = |offset: i64| -> Vec<(String, &'static str)> {
        support::report(&names, Some(&measured(offset)), Some(&hardware()), &[])
            .faults
            .into_iter()
            .map(|f| (f.at, f.code))
            .collect()
    };
    assert!(
        codes(-8).contains(&("measured.S".into(), BELOW_THE_POINTER)),
        "{:?}",
        codes(-8)
    );
    assert!(
        !codes(0).iter().any(|(_, c)| *c == BELOW_THE_POINTER),
        "{:?}",
        codes(0)
    );
}
