// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-136.6: a front end drops unsaved edits and sends back the line a commit asked for. A discard
//! reads the names file again as it is on disk and writes nothing; the control, an edit kept, shows
//! the edit was there to drop. Every target a commit asks for next comes back from its JSON as the
//! same target; the control, a source's part that is no part, is refused.

use std::path::PathBuf;

use atlas_app::workbench::{Target, Workbench, SOURCE_PARTS};
use atlas_app::{NamesPath, Part, Session, Sourced};
use atlas_shared::nid;
use serde_json::json;

mod support;

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

const NAMES: &str = "schema: \"ps4-abi-names/1\"\nlibrary: \"libX\"\n\nfunctions:\n\
                     - function: \"sceXOpen\"\n  returns: \"int32_t\"\n  sources:\n  \
                     - {\"for\": [\"returns\"], \"kind\": \"measurement\", \"fact\": \"a test's\"}\n";

fn workbench(name: &str) -> (Scratch, PathBuf, Workbench) {
    let dir = std::env::temp_dir().join(format!(
        "ps4-abi-session-discard-{name}-{}",
        std::process::id()
    ));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(dir.join("names")).expect("mkdir");
    let file = dir.join("names/libX.yaml");
    std::fs::write(&file, NAMES).expect("writes");
    let measured = json!({
        "library": "libX",
        "functions": { nid("sceXOpen"): {"address": "0x10"} },
    });
    let session = Session::from_parts(
        NamesPath::new(&file).expect("a names path"),
        measured,
        Some(NAMES),
    )
    .expect("opens")
    .with_tools(support::tools().clone());
    let wb = Workbench::new(session);
    (Scratch(dir), file, wb)
}

#[test]
fn a_discard_drops_every_unsaved_edit_and_writes_nothing() {
    let (_s, file, mut wb) = workbench("drop");
    let open = nid("sceXOpen");
    let before = std::fs::read_to_string(&file).expect("reads");
    wb.session
        .toggle_function_flag(&open, "unsure")
        .expect("flags");
    assert!(wb.session.is_dirty());
    let revision = wb.session.revision();
    let flagged = wb.session.names()["functions"][0]["unsure"].clone();
    assert_eq!(json!(true), flagged, "the edit is there to drop");

    let d = wb.discard().expect("discards");
    assert_eq!(vec![file.clone()], d.files);
    assert!(d.message.contains("discarded"), "{}", d.message);
    assert!(!wb.session.is_dirty());
    assert_ne!(revision, wb.session.revision(), "every view is built again");
    assert!(wb.session.names()["functions"][0].get("unsure").is_none());
    assert_eq!(before, std::fs::read_to_string(&file).expect("reads"));

    // Nothing unsaved: nothing to discard.
    assert!(wb.discard().expect("discards").files.is_empty());

    // A file changed on disk since it was read is what a discard reads, and a save after it
    // overwrites nothing it did not read.
    std::fs::write(&file, NAMES.replace("int32_t", "int64_t")).expect("writes");
    wb.session
        .toggle_function_flag(&open, "unsure")
        .expect("flags");
    wb.discard().expect("discards");
    assert_eq!("int64_t", wb.session.names()["functions"][0]["returns"]);
}

#[test]
fn every_target_comes_back_from_its_json() {
    let mut targets = vec![
        Target::FunctionName,
        Target::Returns,
        Target::Param {
            index: 1,
            part: Part::Type,
        },
        Target::StructureName,
        Target::Field {
            index: 2,
            part: Part::Name,
        },
        Target::Doc { param: Some(0) },
        Target::Doc { param: None },
        Target::ReturnsDoc,
        Target::Error,
        Target::SeeAlso,
        Target::Label { address: 0x40 },
        Target::LabelSource { address: 0x40 },
    ];
    for part in SOURCE_PARTS {
        for what in [
            Sourced::Function,
            Sourced::Param(3),
            Sourced::Structure,
            Sourced::Field(0),
        ] {
            targets.push(Target::Source { what, part });
        }
    }
    for t in targets {
        let v = serde_json::to_value(t).expect("serialises");
        let back: Target = serde_json::from_value(v.clone()).expect("reads back");
        assert_eq!(t, back, "{v}");
    }
    // A parameter's part is sent: a name and a type are different lines.
    assert_eq!(
        json!({"kind": "param", "index": 1, "part": "type"}),
        serde_json::to_value(Target::Param {
            index: 1,
            part: Part::Type
        })
        .expect("serialises")
    );
    // Controls: a part no source backs, and a kind that is none, are refused.
    let bad = json!({"kind": "source", "what": "function", "part": "colour"});
    assert!(serde_json::from_value::<Target>(bad).is_err());
    assert!(serde_json::from_value::<Target>(json!({"kind": "nothing"})).is_err());
}
