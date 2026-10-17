// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! decision-26: a library's measurement split into the files of its kinds and assembled back is
//! the document it was, the one the ingest made in memory; each method text is written once per
//! file; and a file that does not belong is refused. Over synthetic documents only.

use std::collections::BTreeMap;

use atlas_format::layout::{self, Family};
use serde_json::{json, Value};

/// A document of every part the kinds take: a function with values, a gate, callers with what
/// they compared, the globals, a structure, and the same method text twice.
fn library() -> Value {
    json!({
        "schema": atlas_format::schema::MEASURED,
        "library": "libSceSynth",
        "module": "libSceSynth",
        "image": {"name": "libSceSynth.sprx", "source_path": "/system/common/lib/libSceSynth.sprx",
                  "sha256": "a".repeat(64), "firmware": "11.00"},
        "tools": [{"name": "orbatlas", "revision": "sha256:whatever", "note": "n"},
                  {"name": "x86jit", "revision": "r"}],
        "pins": [],
        "functions": {
            "AAAAAAAAAAA": {
                "nid": "AAAAAAAAAAA", "address": "0x10",
                "arity": {"floor": {"value": 2, "method": "M floor", "assumes": "A floor"}},
                "not_established": {"ceiling": "none", "returned_values": "no extent"},
                "callers": [
                    {"id": "a.sprx:fn_1:0x2", "accepted": true, "result_compared": {"compared": []}},
                    {"id": "a.sprx:fn_1:0x9", "accepted": false}
                ],
                "result_compares": {"sites": 1, "method": "M compares", "assumes": "A floor"},
                "sdk_gates": {"gates": [], "method": "M gates", "arms_method": "M arms",
                              "assumes": "A gates"}
            },
            "BBBBBBBBBBB": {
                "nid": "BBBBBBBBBBB", "address": "0x20",
                "returned_values": {"exits": [], "method": "M returned", "assumes": "A returned"},
                "not_established": {}
            }
        },
        "structures": {"libSceSynth:AAAAAAAAAAA:arg0": {"accesses": [], "method": "M floor"}},
        "globals": {"candidates": [], "method": "M globals", "assumes": "A globals"}
    })
}

fn digest(kind: &str) -> String {
    let c = match kind {
        "core" => "1",
        "gates" => "2",
        "globals" => "3",
        "structures" => "4",
        _ => "5",
    };
    c.repeat(64)
}

fn split(doc: &Value) -> BTreeMap<String, Value> {
    layout::split(doc, Family::Library, &digest).expect("splits")
}

/// The document with its orbatlas revision the files' digests together, as assembled.
fn as_assembled(mut doc: Value, files: &BTreeMap<String, Value>) -> Value {
    let digests = files
        .iter()
        .map(|(k, f)| (k.clone(), f["digest"].as_str().unwrap().to_string()))
        .collect();
    doc["tools"][0]["revision"] = json!(format!("sha256:{}", layout::combined(&digests)));
    doc
}

/// The loader's document is the one the files were split from, part for part.
#[test]
fn a_library_split_and_assembled_is_the_document_it_was() {
    let doc = library();
    let files = split(&doc);
    assert_eq!(
        files.keys().cloned().collect::<Vec<_>>(),
        layout::LIBRARY_KINDS
    );
    let back = layout::assemble(&files, Family::Library).expect("assembles");
    assert_eq!(back, as_assembled(doc.clone(), &files));
    // Each part in its kind's file and in no other.
    assert!(files["values"]["functions"]["BBBBBBBBBBB"]["returned_values"].is_object());
    assert_eq!(
        files["values"]["functions"]["AAAAAAAAAAA"]["not_established"]["returned_values"],
        "no extent"
    );
    assert!(
        files["core"]["functions"]["AAAAAAAAAAA"]["not_established"]["returned_values"].is_null()
    );
    assert_eq!(
        files["core"]["functions"]["AAAAAAAAAAA"]["not_established"]["ceiling"],
        "none"
    );
    assert!(files["core"]["functions"]["AAAAAAAAAAA"]["callers"][0]["result_compared"].is_null());
    assert_eq!(
        files["values"]["functions"]["AAAAAAAAAAA"]["callers"],
        json!([{"id": "a.sprx:fn_1:0x2", "result_compared": {"compared": []}},
               {"id": "a.sprx:fn_1:0x9"}])
    );
    assert!(files["gates"]["functions"]["AAAAAAAAAAA"]["sdk_gates"].is_object());
    assert!(files["core"]["functions"]["AAAAAAAAAAA"]["sdk_gates"].is_null());
    assert!(files["globals"]["globals"].is_object() && files["core"]["globals"].is_null());
    assert!(files["structures"]["structures"].is_object());
    // No file writes the revision: it is the files' digests together.
    assert!(files["core"]["tools"][0]["revision"].is_null());
    for (kind, file) in &files {
        assert_eq!(file["schema"], atlas_format::schema::MEASURED_FILES);
        assert_eq!(file["kind"], json!(kind));
        assert_eq!(file["library"], "libSceSynth");
        assert_eq!(file["digest"], json!(digest(kind)));
    }
    // The control: a document changed in one kind's part is not the one assembled.
    let mut other = doc;
    other["functions"]["BBBBBBBBBBB"]["returned_values"]["exits"] = json!([{"at": "0x1"}]);
    assert_ne!(back, as_assembled(other, &files));
}

/// A part of one kind changed changes that kind's file and no other's, byte for byte.
#[test]
fn a_change_to_one_kinds_part_changes_only_its_file() {
    let before: BTreeMap<String, String> =
        layout::rendered(&library(), Family::Library, &digest).expect("renders");
    let mut doc = library();
    doc["functions"]["BBBBBBBBBBB"]["returned_values"]["exits"] = json!([{"at": "0x1"}]);
    doc["functions"]["AAAAAAAAAAA"]["callers"][0]["result_compared"] = json!({"compared": [1]});
    let after = layout::rendered(&doc, Family::Library, &digest).expect("renders");
    let changed: Vec<&String> = after.keys().filter(|k| before[*k] != after[*k]).collect();
    assert_eq!(changed, vec!["values"]);
    // The control: a core fact changed changes core's file.
    let mut doc = library();
    doc["functions"]["AAAAAAAAAAA"]["arity"]["floor"]["value"] = json!(3);
    let after = layout::rendered(&doc, Family::Library, &digest).expect("renders");
    let changed: Vec<&String> = after.keys().filter(|k| before[*k] != after[*k]).collect();
    assert_eq!(changed, vec!["core"]);
}

/// decision-26 §4: each method and assumes text is written once per file, in its table, and a
/// record names it by id.
#[test]
fn a_method_text_is_written_once_per_file() {
    let files = split(&library());
    let core = &files["core"];
    let floor = &core["functions"]["AAAAAAAAAAA"]["arity"]["floor"];
    let id = floor["method"].as_str().expect("an id");
    assert_eq!(id, layout::method_id("M floor"));
    assert_eq!(core["methods"][id], "M floor");
    // "A floor" is named twice in the document; core's table holds it once, values' too.
    let text = atlas_format::render::render(core);
    assert_eq!(text.matches("\"A floor\"").count(), 1);
    assert_eq!(
        files["values"]["methods"][layout::method_id("A floor")],
        "A floor"
    );
    assert!(files["gates"]["methods"]
        .as_object()
        .unwrap()
        .values()
        .any(|v| v == "M arms"));
    // The control: the text written in each record, the table taken away, is refused.
    let mut bare = files.clone();
    bare.get_mut("core").unwrap()["methods"] = json!({});
    let err = layout::assemble(&bare, Family::Library).expect_err("an unknown id");
    assert!(err.contains("not in the file's methods table"), "{err}");
    let mut extra = files;
    extra.get_mut("core").unwrap()["methods"]["000000000000"] = json!("unused");
    let err = layout::assemble(&extra, Family::Library).expect_err("an unused entry");
    assert!(err.contains("named by no record"), "{err}");
}

/// A file that does not belong with the others is refused, never read hopefully: the old layout's
/// schema, another library's, a kind missing, a function or a caller core does not hold.
#[test]
fn a_file_that_does_not_belong_is_refused() {
    let files = split(&library());
    let refused = |edit: &dyn Fn(&mut BTreeMap<String, Value>), want: &str| {
        let mut f = files.clone();
        edit(&mut f);
        let err = layout::assemble(&f, Family::Library).expect_err(want);
        assert!(err.contains(want), "{err} (wanted {want})");
    };
    assert!(layout::assemble(&files, Family::Library).is_ok());
    refused(
        &|f| f.get_mut("values").unwrap()["schema"] = json!("orbatlas/1"),
        "schema",
    );
    refused(
        &|f| f.get_mut("gates").unwrap()["library"] = json!("libOther"),
        "is of libOther",
    );
    refused(
        &|f| {
            f.remove("globals");
        },
        "no globals.json",
    );
    refused(
        &|f| f.get_mut("structures").unwrap()["kind"] = json!("values"),
        "kind",
    );
    refused(
        &|f| f.get_mut("core").unwrap()["digest"] = json!("short"),
        "no digest",
    );
    refused(
        &|f| {
            let v = f.get_mut("values").unwrap();
            v["functions"]["CCCCCCCCCCC"] = v["functions"]["BBBBBBBBBBB"].clone();
        },
        "a function core.json does not hold",
    );
    refused(
        &|f| {
            f.get_mut("values").unwrap()["functions"]["AAAAAAAAAAA"]["callers"][1]["id"] =
                json!("b.sprx:fn_1:0x9");
        },
        "where core.json lists",
    );
    refused(
        &|f| {
            f.get_mut("values").unwrap()["functions"]["AAAAAAAAAAA"]["callers"]
                .as_array_mut()
                .unwrap()
                .pop();
        },
        "core.json lists 2",
    );
    refused(
        &|f| f.get_mut("gates").unwrap()["stray"] = json!(1),
        "no reader of it reads",
    );
}

/// A corpus's files split and assembled are the document they were.
#[test]
fn a_corpus_split_and_assembled_is_the_document_it_was() {
    let doc = json!({
        "schema": atlas_format::schema::CALLERS,
        "library": "libSceSynth",
        "corpus": {"id": "npxs", "name": "Sony's", "images": 1, "unreadable": []},
        "callee": {"measured": "measured/ps4/libSceSynth/", "image_sha256": "a".repeat(64)},
        "tools": [{"name": "orbatlas", "revision": "sha256:x"}],
        "budget": 1000,
        "functions": {"AAAAAAAAAAA": {
            "callers": [{"id": "a.sprx:fn_1:0x2", "result_compared": null}],
            "result_compares": {"sites": 0, "method": "M"}}},
        "structures": {"libSceSynth:AAAAAAAAAAA:arg0": {"from": {"arg": 0}}}
    });
    let files = layout::split(&doc, Family::Corpus, &digest).expect("splits");
    assert_eq!(
        files.keys().cloned().collect::<Vec<_>>(),
        layout::CORPUS_KINDS
    );
    assert_eq!(files["core"]["schema"], atlas_format::schema::CALLERS_FILES);
    let back = layout::assemble(&files, Family::Corpus).expect("assembles");
    assert_eq!(back, as_assembled(doc.clone(), &files));
    // The control: a library's files are not a corpus's.
    let lib = split(&library());
    assert!(layout::assemble(&lib, Family::Corpus).is_err());
}

/// Written into a directory, only the files whose bytes differ are written; read back, the
/// document is the one written; and the recorded digests are each file's.
#[test]
fn a_directory_written_twice_is_left_untouched_and_reads_back() {
    let dir = std::env::temp_dir().join(format!("atlas-format-layout-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let doc = library();
    let written = layout::write(&dir, &doc, Family::Library, &digest, None).expect("writes");
    assert_eq!(written, layout::LIBRARY_KINDS);
    assert!(layout::is_measured(&dir));
    let again = layout::write(&dir, &doc, Family::Library, &digest, None).expect("writes");
    assert!(again.is_empty(), "{again:?}");
    let files = split(&doc);
    assert_eq!(
        layout::read_library(&dir).expect("reads"),
        as_assembled(doc.clone(), &files)
    );
    let recorded = layout::recorded_digests(&dir, Family::Library);
    for kind in layout::LIBRARY_KINDS {
        assert_eq!(recorded[*kind], digest(kind));
    }
    // The control: one kind's part changed, only its file is written.
    let mut changed = doc;
    changed["globals"]["candidates"] = json!([1]);
    let written = layout::write(&dir, &changed, Family::Library, &digest, None).expect("writes");
    assert_eq!(written, vec!["globals"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A root's libraries are its directories holding a core.json, the reserved ones aside, and its
/// corpora those under callers/.
#[test]
fn a_roots_libraries_and_corpora_are_listed_by_their_directories() {
    let root = std::env::temp_dir().join(format!("atlas-format-roots-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for dir in [
        "libA",
        "libB",
        "callers/npxs/libA",
        "hardware",
        "firmware/9.00/libA",
        "empty",
    ] {
        std::fs::create_dir_all(root.join(dir)).unwrap();
    }
    for dir in ["libA", "libB", "callers/npxs/libA", "firmware/9.00/libA"] {
        std::fs::write(root.join(dir).join("core.json"), "{}").unwrap();
    }
    assert_eq!(layout::libraries(&root), vec!["libA", "libB"]);
    assert_eq!(
        layout::corpora(&root),
        vec![("npxs".to_string(), "libA".to_string())]
    );
    assert_eq!(layout::libraries(&root.join("firmware/9.00")), vec!["libA"]);
    // The control: a directory without its core.json is not a library.
    std::fs::remove_file(root.join("libB/core.json")).unwrap();
    assert_eq!(layout::libraries(&root), vec!["libA"]);
    let _ = std::fs::remove_dir_all(&root);
}
