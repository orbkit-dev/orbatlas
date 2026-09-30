// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! decision-8: the validator moved to atlas-format, and what it holds a file to that the writer's
//! hashed modules also define is written twice until the digest batch (ATL-7.7) drops the writer's
//! copies. Each copy is held equal to atlas-format's here, the functions over inputs that reach
//! every branch. The control: a planted difference is found.

use atlas_format::schema;
use atlas_measure::{ceilings, corpus, gates, ingest, wrappers};
use atlas_shared::ioccom::Direction;
use serde_json::json;

/// The names of the pairs that differ.
fn differing(pairs: &[(&'static str, String, String)]) -> Vec<&'static str> {
    pairs
        .iter()
        .filter(|(_, ours, theirs)| ours != theirs)
        .map(|(name, _, _)| *name)
        .collect()
}

fn pairs() -> Vec<(&'static str, String, String)> {
    let ids = ["npxs", "cusa-00001", "", "CUSA", "a_b", "x-1"];
    let directions = [
        Direction::Void,
        Direction::Out,
        Direction::In,
        Direction::InOut,
    ];
    let arms = [
        json!({"floor": 1, "syscalls": [], "end": "ret"}),
        json!({"floor": 2, "syscalls": [], "end": null}),
        json!({"floor": null, "syscalls": [1], "end": "ret"}),
    ];
    let facts = ["floor", "syscalls", "stub_calls", "end"];
    let names = ["sys_read", "__sys_x", "_", "open", "sys___getcwd"];
    vec![
        (
            "measured schema",
            ingest::SCHEMA.into(),
            schema::MEASURED.into(),
        ),
        (
            "callers schema",
            corpus::SCHEMA.into(),
            schema::CALLERS.into(),
        ),
        (
            "retail decision",
            corpus::RETAIL_DECISION.into(),
            schema::RETAIL_DECISION.into(),
        ),
        (
            "errno function",
            wrappers::ERRNO_FUNCTION.into(),
            schema::ERRNO_FUNCTION.into(),
        ),
        (
            "usage window",
            ceilings::USAGE_WINDOW.to_string(),
            schema::USAGE_WINDOW.to_string(),
        ),
        (
            "corpus ids",
            format!("{:?}", ids.map(corpus::valid_id)),
            format!("{:?}", ids.map(schema::valid_corpus_id)),
        ),
        (
            "directions",
            format!("{:?}", directions.map(ingest::direction_name)),
            format!("{:?}", directions.map(schema::direction_name)),
        ),
        (
            "arms that differ",
            format!("{:?}", gates::arms_differ(&arms, &facts)),
            format!("{:?}", schema::arms_differ(&arms, &facts)),
        ),
        (
            "export names",
            format!("{:?}", names.map(atlas_external::freebsd::export_names)),
            format!("{:?}", names.map(schema::syscall_export_names)),
        ),
    ]
}

#[test]
fn the_writers_copies_are_atlas_formats() {
    assert_eq!(differing(&pairs()), Vec::<&str>::new());
    // The inputs reach the branches: two arms differ in some facts and not in others.
    assert_eq!(
        schema::arms_differ(
            &[
                json!({"floor": 1, "end": "ret"}),
                json!({"floor": 2, "end": "ret"})
            ],
            &["floor", "end"]
        ),
        ["floor"]
    );
}

/// The control: a copy that drifted is named.
#[test]
fn control_a_drifted_copy_is_found() {
    let mut planted = pairs();
    planted[4].1 = (ceilings::USAGE_WINDOW + 1).to_string();
    assert_eq!(differing(&planted), ["usage window"]);
}
