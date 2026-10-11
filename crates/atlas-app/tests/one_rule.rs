// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-111: the session judges a names document as `ps4-abi check` and `ps4-abi progress` do: over the
//! image's measurement with every caller corpus and the console's run, not over a measurement with
//! them already laid in and none of them in hand. A rule over every names file of the reference at
//! its HEAD (decision-22), read only: each is opened and nothing is saved.

mod support;

use std::collections::BTreeMap;
use std::path::PathBuf;

use atlas_app::{NamesPath, Session};
use atlas_choices::names;
use atlas_generate::progress;
use serde_json::Value;

fn root() -> PathBuf {
    support::root().to_path_buf()
}

/// `library`'s measurement, its corpora and its console run, as the CLI reads them.
fn inputs(library: &str) -> (Value, Vec<Value>, Option<Value>) {
    let measured_dir = root().join("measured");
    let measured: Value = serde_json::from_str(
        &std::fs::read_to_string(measured_dir.join(format!("{library}.json"))).expect("measured"),
    )
    .expect("JSON");
    let corpora = atlas_generate::inputs::read_corpora(&measured_dir, library).expect("corpora");
    let hardware = progress::hardware(&measured_dir, library).expect("hardware");
    (measured, corpora, hardware)
}

/// The groups of every row, by kind and key, as `ps4-abi progress` computes them for `names`.
fn cli_groups(
    library: &str,
    names: &serde_json::Map<String, Value>,
) -> BTreeMap<(atlas_choices::names::Kind, String), progress::Group> {
    let (measured, corpora, hardware) = inputs(library);
    progress::library(&progress::Inputs {
        measured: &measured,
        corpora: &corpora,
        hardware: hardware.as_ref(),
        names,
        known: &BTreeMap::new(),
        pages: &[],
        headers: support::tools().headers(),
        others: &atlas_generate::flows::Nothing,
    })
    .entries
    .into_iter()
    .map(|e| ((e.row.kind, e.row.key), e.group))
    .collect()
}

/// The CLI's report of `names`: the image's measurement, its corpora and its console run.
fn cli_report(library: &str, names: &serde_json::Map<String, Value>) -> names::Report {
    let (measured, corpora, hardware) = inputs(library);
    names::report_all(
        names,
        Some(&measured),
        hardware.as_ref(),
        &corpora,
        support::tools().headers(),
        &progress::Checklist {
            families: &support::tools().families(),
        },
    )
}

/// Over every names file of the reference, as it is and with its first function entry marked ready
/// (something more for check and the groups to judge), the session's faults and groups are the
/// CLI's. The control: the session's groups of one file are not another file's.
#[test]
fn the_session_groups_and_refuses_as_the_cli_does() {
    let libraries: Vec<String> = atlas_generate::generate::libraries(&root().join("names"))
        .into_iter()
        .filter(|l| root().join(format!("measured/{l}.json")).is_file())
        .collect();
    assert!(!libraries.is_empty(), "no names file is measured");
    let mut all = Vec::new();
    for library in &libraries {
        let path =
            NamesPath::new(root().join(format!("names/{library}.yaml"))).expect("a names path");
        let mut session = Session::open(path, &root().join(format!("measured/{library}.json")))
            .expect("opens")
            .with_tools(support::tools().clone());
        let judge = |session: &Session| {
            let faults = session.faults();
            let groups: BTreeMap<(atlas_choices::names::Kind, String), progress::Group> = session
                .progress(&faults)
                .entries
                .into_iter()
                .map(|e| ((e.row.kind, e.row.key), e.group))
                .collect();
            (faults, groups)
        };
        let (faults, groups) = judge(&session);
        assert_eq!(
            cli_report(library, session.names()).faults,
            faults,
            "{library}"
        );
        assert_eq!(cli_groups(library, session.names()), groups, "{library}");
        let first = session.names()["functions"]
            .as_array()
            .and_then(|f| f.first())
            .and_then(|e| e["function"].as_str())
            .map(atlas_shared::nid);
        if let Some(first) = first {
            session
                .toggle_function_flag(&first, "ready")
                .expect("marked");
            let (faults, groups) = judge(&session);
            assert_eq!(
                cli_report(library, session.names()).faults,
                faults,
                "{library}"
            );
            assert_eq!(cli_groups(library, session.names()), groups, "{library}");
        }
        all.push(groups);
    }
    if all.len() > 1 {
        assert_ne!(all[0], all[1], "the control: two files' groups differ");
    }
}
