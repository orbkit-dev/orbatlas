// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-139: what the workbench computes is plain data a JSON route can return as it is: a row's
//! marks, the findings, the parameters, the layouts, the grid and the fields. The control:
//! a value's JSON holds what the value holds, so the check is not vacuous.

mod support;

use atlas_app::workbench::Workbench;
use atlas_app::{NamesPath, Session};
use atlas_shared::nid;

/// Over a project of the test's own: the synthetic names document and the libSceIme measured for
/// the tests (support::ime, decision-22).
#[test]
fn every_view_serialises_to_json_with_what_it_holds() {
    let root = std::env::temp_dir().join(format!("atlas-app-serialise-{}", std::process::id()));
    std::fs::remove_dir_all(&root).ok();
    support::ime::project(&root);
    let path = NamesPath::new(root.join("names/libSceIme.yaml")).expect("a names path");
    let session = Session::open(path, &root.join("measured/libSceIme.json"))
        .expect("opens")
        .with_tools(support::tools().clone())
        .with_external(&root.join("external/ps4libdoc"))
        .expect("external/ps4libdoc reads");
    let wb = Workbench::new(session);
    let panel = nid("sceImeGetPanelSize");
    let i = wb
        .marks()
        .rows
        .iter()
        .position(|r| r.nid == panel)
        .expect("measured");
    let json = |v: serde_json::Result<serde_json::Value>| v.expect("serialises");

    let row = json(serde_json::to_value(&wb.marks().rows[i]));
    assert_eq!(panel, row["nid"]);
    assert!(row["group"].is_string(), "{row}");
    let findings = json(serde_json::to_value(wb.findings(&panel)));
    assert_eq!("arity", findings[0]["label"]);
    let (head, params) = wb.parameters(&panel);
    assert_eq!(
        "sceImeGetPanelSize",
        json(serde_json::to_value(&head))["name"]
    );
    assert!(json(serde_json::to_value(&params))[0]["measure"].is_string());

    let key = "libSceIme:WmYDzdC4EHI:arg0";
    assert!(
        wb.session.structures().iter().any(|r| r.key == key),
        "the layout"
    );
    let layouts = json(serde_json::to_value(&*wb.layouts()));
    assert!(layouts["rows"].as_array().is_some_and(|r| !r.is_empty()));
    let grid = json(serde_json::to_value(wb.layout_grid(key)));
    assert_eq!(0, grid[0]["base"]);
    let m = wb.layout_model(key).expect("a model");
    let fields = atlas_app::layouts::field_rows(&wb.session, &wb.marks().faults, &m);
    assert_eq!(
        fields[0].name.as_str(),
        json(serde_json::to_value(&fields))[0]["name"]
    );
    let findings = json(serde_json::to_value(wb.layout_findings(key)));
    assert!(findings.as_array().is_some_and(|f| !f.is_empty()));

    // ps4-abi ABI-136.4: the declaration part by part, each named or typed part with what it rests on, as
    // the bar marks it; punctuation rests on nothing.
    let declared = wb.session.declaration(&panel).expect("declares");
    let parts = json(serde_json::to_value(&declared))["parts"].clone();
    let parts = parts.as_array().expect("parts");
    assert_eq!(declared.parts.len(), parts.len());
    for (part, j) in declared.parts.iter().zip(parts) {
        assert_eq!(part.text, j["text"]);
        match part.status {
            Some(s) => {
                assert_eq!(s.word(), j["status"]["word"], "{j}");
                assert_eq!(s.mark().to_string(), j["status"]["mark"], "{j}");
            }
            None => assert!(j["status"].is_null(), "{j}"),
        }
    }
    assert!(parts.iter().any(|p| p["status"].is_null()));
    assert!(parts.iter().any(|p| p["status"]["word"] == "sourced"));
    std::fs::remove_dir_all(&root).ok();
}
