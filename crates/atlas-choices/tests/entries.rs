// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! decision-8: a names file's entries are typed without loss. Every names file of the reference data
//! is read, typed, turned back into the map the writer writes, and written: the file comes back byte
//! for byte, comments included. The controls: a key the model does not know is kept and written
//! back, and a typed key of another type refuses the typing, not the reading.

use atlas_choices::entries::Names;
use atlas_choices::names;
use serde_json::{json, Value};

#[test]
fn every_reference_names_file_is_typed_and_written_back_byte_for_byte() {
    let paths: Vec<String> = atlas_testkit::reference::listed("names")
        .into_iter()
        .filter(|p| p.ends_with(".yaml"))
        .collect();
    assert!(!paths.is_empty(), "names/ holds no file");
    let mut typed_entries = 0;
    for (path, text) in atlas_testkit::reference::texts(&paths) {
        let (doc, comments) = names::read_commented(&text).unwrap_or_else(|e| panic!("{path}{e}"));
        let typed = Names::from_map(&doc).unwrap_or_else(|e| panic!("{path}: {e}"));
        typed_entries += typed.functions.len() + typed.structures.len();
        let back = typed.to_map();
        assert_eq!(back, doc, "{path}: the model lost or changed something");
        assert_eq!(
            names::write_commented(&back, &names::preamble(&text), &comments),
            text,
            "{path}"
        );
    }
    assert!(typed_entries > 0, "no entry was typed");
}

/// The control: a key the model does not know, at the top, in an entry and in a parameter, is kept
/// and written back where the writer puts it.
#[test]
fn control_an_unknown_key_is_kept() {
    let text = "schema: \"ps4-abi-names/1\"\nlibrary: \"libX\"\nplanted: 1\n\nfunctions:\n- function: \"sceX\"\n  params:\n  - {\"name\": \"a\", \"planted\": true}\n  planted: \"kept\"\n";
    let doc = names::read(text).expect("the file reads");
    let typed = Names::from_map(&doc).expect("typed");
    assert_eq!(typed.rest.get("planted"), Some(&json!(1)));
    assert_eq!(typed.functions[0].rest.get("planted"), Some(&json!("kept")));
    let params = typed.functions[0].params.as_ref().expect("params");
    assert_eq!(params[0].rest.get("planted"), Some(&Value::Bool(true)));
    assert_eq!(names::write(&typed.to_map(), ""), names::write(&doc, ""));
    assert!(names::write(&typed.to_map(), "").contains("planted: \"kept\""));
}

/// The control: a typed key of another type refuses the typing, while the reader, and the checker
/// after it, still read the file.
#[test]
fn control_a_key_of_another_type_refuses_the_typing() {
    let doc = names::read("functions:\n- function: \"sceX\"\n  returns: 3\n").expect("reads");
    assert!(Names::from_map(&doc).is_err());
    let doc = names::read("functions:\n- function: \"sceX\"\n  returns: \"int\"\n").expect("reads");
    assert!(Names::from_map(&doc).is_ok());
}

/// A reader after the check (the workbench's) takes the entries that type and leaves out one that
/// does not, which the checker reports. The control: the same entry, well typed, is read.
#[test]
fn an_entry_that_does_not_type_is_left_out_of_the_readers() {
    let text = |params: &str| {
        format!(
            "functions:\n- function: \"sceA\"\n- function: \"sceB\"\n  params: {params}\n\
             structures:\n- structure: \"S\"\n  id: \"str_ad2b36e95721a44bc0f6af73cec83d292f57faf05daf64c9d6b639d2655a3974\"\n  fields: {params}\n"
        )
    };
    let bad = names::read(&text("\"x\"")).expect("reads");
    let shown: Vec<String> = Names::functions_of(&bad)
        .into_iter()
        .map(|e| e.function)
        .collect();
    assert_eq!(shown, ["sceA"]);
    assert!(Names::structures_of(&bad).is_empty());
    let good = names::read(&text("[]")).expect("reads");
    assert_eq!(Names::functions_of(&good).len(), 2);
    assert_eq!(Names::structures_of(&good).len(), 1);
}

/// The parts an entry writes and no source backs, typed key or not. The control: a source for each
/// leaves none.
#[test]
fn unbacked_names_the_written_parts_no_source_backs() {
    use atlas_choices::entries::{Entry, FunctionEntry};
    let entry = |sources: &str| -> FunctionEntry {
        let doc = names::read(&format!(
            "functions:\n- function: \"sceA\"\n  returns: \"int\"\n  doc: \"d\"\n  sources: {sources}\n"
        ))
        .expect("reads");
        Names::functions_of(&doc).remove(0)
    };
    let parts = ["returns", "doc", "errors"];
    let one = entry(
        "[{\"for\": [\"returns\"], \"kind\": \"reading\", \"image\": \"a\", \"at\": \"0x0\"}]",
    );
    assert_eq!(one.unbacked(&parts), ["doc"]);
    assert_eq!(one.text("doc"), Some("d"));
    assert!(one.writes("returns") && !one.writes("errors"));
    let both = entry(
        "[{\"for\": [\"returns\", \"doc\"], \"kind\": \"reading\", \"image\": \"a\", \"at\": \"0x0\"}]",
    );
    assert!(both.unbacked(&parts).is_empty());
}
