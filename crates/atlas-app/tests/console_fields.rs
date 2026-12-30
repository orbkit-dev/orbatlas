// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What a console's run shows of a structure (atl-107.94), where a person works with it: a layout
//! named and divided from it in a session, its header, `check`, and the words each view says it
//! with. Every measurement is written for the tests; each check's control is the same run with
//! what it rests on taken away.

mod support;

use std::path::Path;

use atlas_app::workbench::Workbench;
use atlas_app::{layouts, NamesPath, Part, Session, Sourced};
use atlas_shared::nid;
use serde_json::{json, Value};

/// sceImeClose's argument, which no image run measured.
fn closed() -> String {
    format!("libSceIme:{}:arg0", nid("sceImeClose"))
}

/// The project of [`support::ime`] with no structure named, and a console's run of sceImeClose
/// that wrote `[8, 0x18)`, after `input` where there is one.
fn session(dir: &Path, input: Option<Value>) -> Session {
    support::ime::project(dir);
    let mut size = json!({"bytes": 0x18, "method": "console, two fills: a test",
                          "assumes": "a test", "task": "atl-107.94", "runs": ["run-a"]});
    if let Some(input) = input {
        size["input"] = input;
    }
    let hardware = json!({
        "schema": "ps4-abi-hw/1", "library": "libSceIme",
        "runs": {"run-a": {"harness": {"commit": "abc"}, "firmware": "11.00"}},
        "structures": {closed(): {"from": {"function_nid": nid("sceImeClose"), "arg": 0},
                                  "size": size, "written": [[8, 0x18]]}},
    });
    let measured = dir.join("measured/ps4");
    std::fs::create_dir_all(measured.join("hardware")).expect("a directory");
    std::fs::write(
        measured.join("hardware/libSceIme.json"),
        hardware.to_string(),
    )
    .expect("written");
    let names = dir.join("names/libSceIme.yaml");
    let text = std::fs::read_to_string(&names).expect("the names file");
    let mut doc = atlas_choices::names::read(&text).expect("reads");
    doc["structures"] = json!([]);
    std::fs::write(&names, atlas_choices::names::write(&doc, "")).expect("written");
    let names = NamesPath::new(names).expect("a names path");
    let mut s = Session::open(names, &measured.join("libSceIme"))
        .expect("opens")
        .with_tools(support::tools().clone());
    s.name_structure(&closed(), "SceImeClosed").expect("named");
    s
}

/// Field `i` named and typed, with its source.
fn field(wb: &mut Workbench, i: usize, name: &str, ty: &str) {
    let s = &mut wb.session;
    s.set_field(&closed(), i, Part::Name, name).expect("named");
    s.set_field(&closed(), i, Part::Type, ty).expect("typed");
    let source = "reading libSceIme.sprx 0x920";
    s.type_source(&closed(), Sourced::Field(i), &["name", "type"], source)
        .expect("sourced");
}

/// The codes of what is refused of the fields.
fn codes(s: &Session) -> Vec<&'static str> {
    let faults = s.faults().into_iter();
    let of = faults.filter(|f| f.at.contains("fields"));
    of.map(|f| f.code).collect()
}

/// An input the caller sets at the start is a field of the structure, whose bytes the size counts.
#[test]
fn an_input_the_caller_sets_is_a_field_at_the_start() {
    let input = || json!({"bytes": 8, "after": "cleared"});
    let said = "the console wrote 0x8 to 0x18, and the caller sets the 8 byte(s) before. The call \
                set them to 0";
    let laid = |input| {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let mut wb = Workbench::new(session(&dir, input));
        wb.split(&closed(), 8).expect("splits");
        field(&mut wb, 0, "size", "uint64_t");
        (dir, wb)
    };
    let (_dir, wb) = laid(Some(input()));
    assert_eq!(Vec::<&str>::new(), codes(&wb.session));
    let block = wb.structure_block(&closed()).join("\n");
    assert!(block.contains("sizeof(SceImeClosed) == 24"), "{block}");
    let words = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
    let evidence = atlas_generate::generate::structure_evidence(
        &wb.session.names()["structures"][0],
        wb.session.measured(),
        "names/libSceIme.yaml",
        &atlas_shared::types::Sizes::default(),
    );
    let evidence = words(&evidence.expect("evidence").join("\n"));
    assert!(evidence.contains(said), "{evidence}");
    let begins = "offset 0, where an input the program set before the call begins";
    assert!(
        words(&block.replace("\"\n", " ").replace('"', " ")).contains(begins),
        "{block}"
    );
    let findings = wb.layout_findings(&closed()).into_iter().map(|i| i.text);
    let findings = findings.collect::<Vec<_>>().join("\n");
    assert!(findings.contains(said), "{findings}");
    let shown = wb.session.structure_evidence(&closed()).join("\n");
    assert!(shown.contains(said), "{shown}");

    // The control: the same writes with no input leave the start with nothing.
    let (_dir, without) = laid(None);
    assert_eq!(
        codes(&without.session),
        [
            "field-not-at-an-access-start",
            "field-at-an-unmeasured-offset"
        ]
    );
    // A field over the input and what the call wrote is two.
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let mut wide = Workbench::new(session(&dir, Some(input())));
    wide.split(&closed(), 8).expect("splits");
    let m = wide.layout_model(&closed()).expect("a layout");
    let mut fields = m.fields.clone();
    fields.truncate(1);
    fields[0]["type"] = json!("uint32_t[6]");
    fields[0]["name"] = json!("wide");
    wide.session
        .replace_fields(&closed(), fields)
        .expect("replaced");
    assert!(codes(&wide.session).contains(&"field-across-the-input"));
    assert_eq!(
        layouts::split_points(&m).into_iter().collect::<Vec<_>>(),
        [8]
    );
}
