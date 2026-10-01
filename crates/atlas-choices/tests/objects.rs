// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-16: names/'s objects, a person's name for a data object by its NID. Read and written back
//! byte for byte, typed, held to their rules at every edit, and set and removed by the one edit.
//! Each check has its control: a file without the section reads as before, a NID that is none, a
//! name that is no identifier, a missing source and a second entry for one object are refused.

use atlas_choices::entries::Names;
use atlas_choices::names::{self, document_faults};
use serde_json::{json, Value};

const SOURCE: &str =
    r#"{"for": ["name"], "kind": "reading", "image": "libkernel.sprx", "at": "0x5e2c"}"#;

fn file(objects: &str) -> String {
    format!(
        "schema: \"orbatlas-names/1\"\nlibrary: \"libkernel\"\n\nfunctions:\n- function: \
         \"sceKernelUsleep\"\n\nobjects:\n{objects}"
    )
}

fn codes(text: &str) -> Vec<&'static str> {
    let doc = names::read(text).expect("reads");
    document_faults(&doc, &Value::Null)
        .iter()
        .map(|f| f.code)
        .collect()
}

#[test]
fn an_object_reads_writes_back_and_types() {
    let text = file(&format!(
        "- {{\"nid\": \"f7uOxY9mM1U\", \"name\": \"__stack_chk_guard\", \"type\": \"uint64_t\", \
         \"sources\": [{SOURCE}, {}]}}\n- {{\"nid\": \"DaPTAFrB0Lw\", \"library\": \"libc\", \
         \"name\": \"atlas_stdin\", \"sources\": [{SOURCE}]}}\n",
        SOURCE.replace("\"name\"", "\"type\"")
    ));
    let doc = names::read(&text).expect("reads");
    assert_eq!(text, names::write(&doc, ""), "written back byte for byte");
    let objects = Names::objects_of(&doc);
    assert_eq!(2, objects.len());
    assert_eq!("__stack_chk_guard", objects[0].name);
    assert_eq!(Some("uint64_t"), objects[0].ty.as_deref());
    assert_eq!(None, objects[0].library);
    assert_eq!(Some("libc"), objects[1].library.as_deref());
    assert!(codes(&text).is_empty(), "{:?}", codes(&text));

    // The control: a file without the section reads as it did, with no objects.
    let plain = names::read(
        "schema: \"orbatlas-names/1\"\nlibrary: \"libkernel\"\n\nfunctions:\n- function: \
         \"sceKernelUsleep\"\n",
    )
    .expect("reads");
    assert!(!plain.contains_key("objects"));
    assert!(Names::objects_of(&plain).is_empty());
}

#[test]
fn an_object_is_held_to_its_rules() {
    let one = |body: &str| codes(&file(&format!("- {body}\n")));
    assert!(one(&format!(
        "{{\"nid\": \"f7uOxY9mM1U\", \"name\": \"guard\", \"sources\": [{SOURCE}]}}"
    ))
    .is_empty());
    // The controls, one rule each.
    assert!(one(&format!(
        "{{\"nid\": \"not a nid\", \"name\": \"guard\", \"sources\": [{SOURCE}]}}"
    ))
    .contains(&"bad-object"));
    assert!(one(&format!(
        "{{\"nid\": \"f7uOxY9mM1U\", \"name\": \"1guard\", \"sources\": [{SOURCE}]}}"
    ))
    .contains(&"bad-object"));
    assert!(one("{\"nid\": \"f7uOxY9mM1U\", \"name\": \"guard\"}").contains(&"missing-source"));
    assert!(one(&format!(
        "{{\"nid\": \"f7uOxY9mM1U\", \"name\": \"guard\", \"size\": 8, \"sources\": [{SOURCE}]}}"
    ))
    .contains(&"unknown-key"));
    let twice = file(&format!(
        "- {{\"nid\": \"f7uOxY9mM1U\", \"name\": \"a\", \"sources\": [{SOURCE}]}}\n- {{\"nid\": \
         \"f7uOxY9mM1U\", \"name\": \"b\", \"sources\": [{SOURCE}]}}\n"
    ));
    assert!(codes(&twice).contains(&"duplicate-object"));
}

#[test]
fn an_object_is_set_typed_and_removed() {
    let mut doc = names::read(&file("")).expect("reads");
    let source = || serde_json::from_str::<Value>(SOURCE).expect("a source");
    let stands =
        names::set_object(&mut doc, "f7uOxY9mM1U", None, "name", "guard", source()).expect("named");
    assert!(stands);
    names::set_object(&mut doc, "f7uOxY9mM1U", None, "type", "uint64_t", source()).expect("typed");
    let o = &doc["objects"][0];
    assert_eq!(json!("guard"), o["name"]);
    assert_eq!(json!("uint64_t"), o["type"]);
    assert_eq!(json!(["name"]), o["sources"][0]["for"]);
    assert_eq!(json!(["type"]), o["sources"][1]["for"]);
    assert!(document_faults(&doc, &Value::Null).is_empty());
    // Renamed: its name's source replaced, the type's kept.
    names::set_object(&mut doc, "f7uOxY9mM1U", None, "name", "canary", source()).expect("renamed");
    assert_eq!(
        2,
        doc["objects"][0]["sources"].as_array().map_or(0, Vec::len)
    );
    // The control: a type for an object nobody named is refused.
    assert!(names::set_object(&mut doc, "DaPTAFrB0Lw", None, "type", "int", source()).is_err());
    // An empty name removes it, and the section with it.
    let stands =
        names::set_object(&mut doc, "f7uOxY9mM1U", None, "name", "", source()).expect("removed");
    assert!(!stands);
    assert!(!doc.contains_key("objects"));
}
