// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-111: the session judges a names document as `ps4-abi check` and `ps4-abi progress` do: over the
//! image's measurement with every caller corpus and the console's run, not over a measurement with
//! them already laid in and none of them in hand. Read-only: the repository's libkernel files are
//! opened and nothing is saved.

mod support;

use std::collections::BTreeMap;
use std::path::PathBuf;

use atlas_app::{NamesPath, Session};
use atlas_choices::names;
use atlas_generate::progress;
use atlas_shared::nid;
use serde_json::Value;

fn root() -> PathBuf {
    support::root().to_path_buf()
}

/// The groups of every row, by kind and key, as `ps4-abi progress` computes them for `names`.
fn cli_groups(
    names: &serde_json::Map<String, Value>,
) -> BTreeMap<(atlas_choices::names::Kind, String), progress::Group> {
    let measured_dir = root().join("measured");
    let measured: Value = serde_json::from_str(
        &std::fs::read_to_string(measured_dir.join("libkernel.json")).expect("measured"),
    )
    .expect("JSON");
    let corpora =
        atlas_generate::inputs::read_corpora(&measured_dir, "libkernel").expect("corpora");
    let hardware = progress::hardware(&measured_dir, "libkernel").expect("hardware");
    assert!(hardware.is_some(), "libkernel has a console run");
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
fn cli_report(names: &serde_json::Map<String, Value>) -> names::Report {
    let measured_dir = root().join("measured");
    let measured: Value = serde_json::from_str(
        &std::fs::read_to_string(measured_dir.join("libkernel.json")).expect("measured"),
    )
    .expect("JSON");
    let corpora =
        atlas_generate::inputs::read_corpora(&measured_dir, "libkernel").expect("corpora");
    let hardware = progress::hardware(&measured_dir, "libkernel").expect("hardware");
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

#[test]
fn the_session_groups_and_refuses_as_the_cli_does() {
    let path = NamesPath::new(root().join("names/libkernel.yaml")).expect("a names path");
    let mut session = Session::open(path, &root().join("measured/libkernel.json"))
        .expect("opens")
        .with_tools(support::tools().clone());
    // An entry marked ready: something for check and the groups to judge.
    session
        .toggle_function_flag(&nid("sceKernelStat"), "ready")
        .expect("marked");
    let judge = |session: &Session| {
        let faults = session.faults();
        let session_groups: BTreeMap<(atlas_choices::names::Kind, String), progress::Group> =
            session
                .progress(&faults)
                .entries
                .into_iter()
                .map(|e| ((e.row.kind, e.row.key), e.group))
                .collect();
        (faults, session_groups)
    };
    let (faults, session_groups) = judge(&session);
    assert_eq!(cli_report(session.names()).faults, faults);
    assert_eq!(cli_groups(session.names()), session_groups);
    assert_eq!(
        Some(&progress::Group::Ready),
        session_groups.get(&(atlas_choices::names::Kind::Function, nid("sceKernelStat")))
    );
}
