// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! decision-25: the error codes a library's functions return, each named by Sony's image, in its
//! header as a `#define` of its value, and on the function's manual page by name and value; over
//! libSceIme's test names document and its measurement written for the tests (tests/ime), with
//! invented codes and names. The controls: with no name the header defines no code and the page
//! lists the code as it did; the header is the same twice, and compiles.

mod ime;
mod support;

use std::collections::BTreeMap;

use atlas_choices::names;
use serde_json::{json, Map, Value};

fn doc() -> Map<String, Value> {
    names::read(
        &std::fs::read_to_string(atlas_testkit::synthetic("libSceIme.names.yaml"))
            .expect("the test names document"),
    )
    .expect("reads")
}

fn sony(value: &str) -> Value {
    json!({"for": ["name"], "kind": "sony-name",
           "image": "system/common/lib/Sce.Tiny.dll.sprx", "platform": "ps4",
           "firmware": "11.00", "value": value, "enum": "Sce.Tiny.Common.ErrorCode"})
}

fn tie() -> Value {
    json!({"for": ["code"], "kind": "reading", "image": "libSceIme.sprx", "at": "0x10"})
}

fn with_errors(mut doc: Map<String, Value>, function: &str, errors: Value) -> Map<String, Value> {
    let entry = doc["functions"]
        .as_array_mut()
        .and_then(|l| l.iter_mut().find(|e| e["function"] == function))
        .expect("named");
    entry["errors"] = errors;
    doc
}

fn header(d: &Map<String, Value>) -> String {
    atlas_generate::generate::header_text(
        "libSceIme",
        &ime::measured(),
        d,
        "names/libSceIme.yaml",
        "measured/libSceIme.json",
        &Default::default(),
        support::pinned().headers(),
    )
    .expect("generates")
}

/// The header gains exactly the defines of the codes held with a name: one each, by name, a code
/// two functions return once, after the prototypes and outside `extern "C"`; a code with no name
/// defines nothing. Everything before the section is the same byte for byte; the header is the
/// same twice and compiles, its names the values. The control: the names without a named error
/// give the header with no such section.
#[test]
fn the_header_defines_exactly_the_codes_held_with_a_name() {
    let plain = header(&doc());
    let named = |code: &str, name: &str| json!({"code": code, "name": name, "sources": [tie(), sony(code)]});
    let with = with_errors(
        with_errors(
            doc(),
            "sceImeClose",
            json!([named("0x80FF0002", "SCE_TINY_ERROR_TWO"), named("0x80FF0001", "SCE_TINY_ERROR_ONE"),
                   {"code": "0x80FF0003", "text": "Not named."}]),
        ),
        "sceImeOpen",
        json!([named("0x80FF0001", "SCE_TINY_ERROR_ONE")]),
    );
    let sources = |e: &mut Map<String, Value>| {
        // The list's source, for the error of no name.
        e["functions"]
            .as_array_mut()
            .and_then(|l| l.iter_mut().find(|f| f["function"] == "sceImeClose"))
            .and_then(|f| f["sources"].as_array_mut())
            .expect("sources")
            .push(json!({"for": ["errors"], "kind": "reading", "image": "libSceIme.sprx", "at": "0x10"}));
    };
    let mut with = with;
    sources(&mut with);
    let text = header(&with);
    assert_eq!(text, header(&with), "the same twice");
    let defines: Vec<&str> = text
        .lines()
        .filter(|l| l.starts_with("#define SCE_TINY"))
        .collect();
    assert_eq!(2, defines.len(), "{text}");
    assert!(
        defines[0].starts_with(
            "#define SCE_TINY_ERROR_ONE 0x80ff0001 /* sceImeClose, sceImeOpen; name: sony-name "
        ),
        "{defines:?}"
    );
    assert!(
        defines[1].starts_with("#define SCE_TINY_ERROR_TWO 0x80ff0002 /* sceImeClose; "),
        "{defines:?}"
    );
    assert!(
        !text.contains("0x80ff0003"),
        "a code of no name is not defined: {text}"
    );
    let section = text.find("/* --- error codes").expect("a section");
    let closed = text
        .find("#ifdef __cplusplus\n}\n#endif")
        .expect("extern \"C\" closed");
    assert!(closed < section, "{text}");
    assert_eq!(plain[..closed], text[..closed], "nothing before it changes");
    assert!(!plain.contains("--- error codes"), "the control: {plain}");

    let mut files = BTreeMap::new();
    files.insert(
        "types.h".to_string(),
        atlas_generate::generate::TYPES_H.to_string(),
    );
    files.insert(
        "libSceIme.h".to_string(),
        format!(
            "{text}_Static_assert(SCE_TINY_ERROR_ONE == 0x80ff0001u && SCE_TINY_ERROR_TWO == \
             0x80ff0002u, \"named\");\n"
        ),
    );
    let pinned = support::pinned();
    assert!(matches!(
        atlas_generate::compile::compile_alone(
            &pinned.bin,
            &files,
            "libSceIme.h",
            pinned.trees.first()
        ),
        Ok(Ok(_))
    ));
}
