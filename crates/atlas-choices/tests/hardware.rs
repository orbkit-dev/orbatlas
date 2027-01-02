// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A console's run against the image's measurement (ps4-abi decision-9): a write below the pointer is
//! its own contradiction, never counted from 0 (ATL-7.10).

mod support;

use atlas_choices::measured::{
    hardware_contradictions, hardware_overlay, ANOTHER_PLATFORM, BELOW_THE_POINTER, HARDWARE_CODE,
};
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

/// A run of one platform is laid over no image of the other, both ways, and is said to be of the
/// other (atl-107.120). The controls are the pairs of one platform, whose number is taken, with the
/// file it is from.
#[test]
fn a_run_is_laid_over_an_image_of_its_own_platform_alone() {
    for image in ["ps4", "ps5"] {
        for run in ["ps4", "ps5"] {
            let mut measured = measured(0);
            measured["image"] = json!({"platform": image});
            let mut hardware = hardware();
            hardware["runs"] = json!({"synth": {"firmware": "0.00"}});
            if run != "ps4" {
                hardware["runs"]["synth"]["platform"] = run.into();
            }
            hardware["structures"]["S"]["size"]["runs"] = json!(["synth"]);
            let found = hardware_contradictions(&measured, &hardware);
            let codes: Vec<&str> = found.iter().map(|(_, code, _)| *code).collect();
            let laid = hardware_overlay(Some(&measured), Some(&hardware));
            let size = &laid["structures"]["S"]["write_extent"];
            if image == run {
                assert_eq!(codes, [""; 0]);
                assert_eq!(size["bytes"], 16);
                let file = format!("measured/{run}/hardware/libSceTest.json");
                let console = size["console"].as_str().expect("its file");
                assert!(console.starts_with(&file), "{console}");
            } else {
                assert_eq!(codes, [ANOTHER_PLATFORM]);
                assert!(found[0].2.contains(&run.to_uppercase()), "{found:?}");
                assert!(size.is_null(), "{laid}");
            }
        }
    }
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
