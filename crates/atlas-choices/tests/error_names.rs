// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! decision-25: an error code's name in Sony's image, as names/ records it and the file alone can
//! check it, over the test names document (atlas-testkit's synthetic libSceIme.names.yaml) and the
//! measurement written for it, with invented codes and names. Each refusal planted alone, beside
//! its control: the same document with the name as it should be passes.

mod support;

use atlas_choices::names::{self, read, Fault};
use serde_json::{json, Map, Value};
use support::check;

fn measured() -> Value {
    let path = atlas_testkit::synthetic("libSceIme.measured.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).expect("JSON")
}

fn names() -> Map<String, Value> {
    let text = std::fs::read_to_string(atlas_testkit::synthetic("libSceIme.names.yaml"))
        .expect("the test names document");
    read(&text).expect("reads")
}

/// The name's source as the errors step writes it, of `value`.
fn sony(value: &str) -> Value {
    json!({"for": ["name"], "kind": "sony-name",
           "image": "system/common/lib/Sce.Tiny.dll.sprx", "platform": "ps4",
           "firmware": "11.00", "value": value, "enum": "Sce.Tiny.Common.ErrorCode"})
}

/// A reading of where `function` returns its code: its own tie (decision-25 #4).
fn tie() -> Value {
    json!({"for": ["code"], "kind": "reading", "image": "libSceIme.sprx", "at": "0x10"})
}

/// `doc` with `function`'s errors `errors`.
fn with_errors(mut doc: Map<String, Value>, function: &str, errors: Value) -> Map<String, Value> {
    let entry = doc["functions"]
        .as_array_mut()
        .and_then(|l| l.iter_mut().find(|e| e["function"] == function))
        .expect("named");
    entry["errors"] = errors;
    doc
}

fn faults(doc: &Map<String, Value>) -> Vec<Fault> {
    check(doc, &measured())
}

#[track_caller]
fn refused(doc: &Map<String, Value>, code: &str, at: &str) {
    let all = faults(doc);
    assert!(
        all.iter().any(|f| f.code == code && f.at.contains(at)),
        "expected {code} at {at}: {all:#?}"
    );
}

#[track_caller]
fn passes(doc: &Map<String, Value>) {
    assert_eq!(Vec::<Fault>::new(), faults(doc));
}

/// An error named by Sony's image, its name backed by a `sony-name` source and its code tied to
/// the function by a reading of its own, needs neither a text nor the entry's errors source. The
/// controls: each part taken away, or backed by another kind, is refused.
#[test]
fn a_named_error_is_backed_by_sonys_image_and_tied_by_its_own_source() {
    let named = |sources: Value| json!([{"code": "0x80FF0001", "name": "SCE_TINY_ERROR_ONE", "sources": sources}]);
    passes(&with_errors(
        names(),
        "sceImeClose",
        named(json!([tie(), sony("0x80FF0001")])),
    ));
    // The name without its source.
    refused(
        &with_errors(names(), "sceImeClose", named(json!([tie()]))),
        "missing-source",
        "errors[0].sources",
    );
    // ATL-58: a reading may back a code absent from Sony's table.
    let reading = json!({"for": ["name"], "kind": "reading",
                         "image": "libSceIme.sprx", "at": "0x10"});
    passes(&with_errors(
        names(),
        "sceImeClose",
        named(json!([tie(), reading])),
    ));
    // A source of another kind remains refused.
    refused(
        &with_errors(
            names(),
            "sceImeClose",
            named(json!([tie(),
            {"for": ["name"], "kind": "sony-string", "image": "libSceIme.sprx",
             "at": "0x10", "text": "a string"}])),
        ),
        "bad-source",
        "errors[0].sources[1]",
    );
    // Removing the reading's line loses its provenance.
    refused(
        &with_errors(
            names(),
            "sceImeClose",
            named(json!([tie(),
            {"for": ["name"], "kind": "reading", "image": "libSceIme.sprx"}])),
        ),
        "bad-source",
        "errors[0].sources[1]",
    );
    // The code with no tie, the list with no source of the entry's.
    refused(
        &with_errors(names(), "sceImeClose", named(json!([sony("0x80FF0001")]))),
        "missing-source",
        "functions.sceImeClose.sources",
    );
    // A tie of a kind no error's code cites.
    refused(
        &with_errors(
            names(),
            "sceImeClose",
            named(
                json!([{"for": ["code"], "kind": "measurement", "fact": "it returns it"},
                         sony("0x80FF0001")]),
            ),
        ),
        "bad-source",
        "errors[0].sources[0]",
    );
    // The name's source of another value.
    refused(
        &with_errors(
            names(),
            "sceImeClose",
            named(json!([tie(), sony("0x80FF0002")])),
        ),
        "bad-source",
        "errors[0].sources[1]",
    );
    // A name that is no C identifier, and a code that is no value.
    refused(
        &with_errors(
            names(),
            "sceImeClose",
            json!([{"code": "0x80FF0001", "name": "SCE TINY", "sources": [tie(), sony("0x80FF0001")]}]),
        ),
        "bad-doc",
        "errors[0].name",
    );
    refused(
        &with_errors(
            names(),
            "sceImeClose",
            json!([{"code": "EINVAL", "name": "SCE_TINY_ERROR_ONE", "sources": [tie(), sony("0x80FF0001")]}]),
        ),
        "bad-doc",
        "errors[0]",
    );
    // An error of no name still needs its text.
    refused(
        &with_errors(
            names(),
            "sceImeClose",
            json!([{"code": "0x80FF0001", "sources": [tie()]}]),
        ),
        "bad-doc",
        "errors[0]",
    );
}

/// decision-25 amended 2026-12-31: the source of a name that a model took says which, in the words of
/// the evidence and of what is published, and only that kind takes the key. The controls: the same
/// source without the key passes and says no model; an empty id, and the key on a reading, are
/// refused.
#[test]
fn a_name_a_model_took_says_which() {
    let with = |change: &dyn Fn(&mut Value, &mut Value)| {
        let (mut tie, mut name) = (tie(), sony("0x80FF0001"));
        change(&mut tie, &mut name);
        json!([{"code": "0x80FF0001", "name": "SCE_TINY_ERROR_ONE", "sources": [tie, name]}])
    };
    let doc = |errors: &Value| with_errors(names(), "sceImeClose", errors.clone());
    let person = with(&|_, _| {});
    let model = with(&|_, name| name["model"] = json!("synthetic/model"));
    passes(&doc(&person));
    passes(&doc(&model));
    let said = |errors: &Value| {
        let source = &errors[0]["sources"][1];
        [
            names::describe_source(source),
            names::describe_published_source(source),
        ]
    };
    assert!(said(&model)
        .iter()
        .all(|s| s.ends_with(" taken by synthetic/model")));
    assert!(said(&person).iter().all(|s| !s.contains("taken by")));
    let taken = |errors: &Value| {
        let source = &errors[0]["sources"][1];
        let read = names::SonyName::of_source(source).expect("a name of Sony's image");
        assert_eq!(source, &read.source(), "nothing is lost");
        names::persons_error_names(&json!({"errors": errors}))
    };
    assert!(taken(&model).is_empty());
    let name = "SCE_TINY_ERROR_ONE".to_string();
    assert_eq!(taken(&person), [(0x80FF_0001, name)].into());
    for id in [json!(""), json!(7)] {
        let empty = with(&|_, name| name["model"] = id.clone());
        refused(&doc(&empty), "bad-source", "errors[0].sources[1]");
    }
    let reading = with(&|tie, _| tie["model"] = json!("synthetic/model"));
    refused(&doc(&reading), "bad-source", "errors[0].sources[0]");
}

/// A name in Sony's image backs an error's name alone: the control, the same source backing a
/// function's return type, is refused.
#[test]
fn a_name_in_sonys_image_backs_nothing_else() {
    let mut doc = names();
    let entry = doc["functions"]
        .as_array_mut()
        .and_then(|l| l.iter_mut().find(|e| e["function"] == "sceImeClose"))
        .expect("named");
    let mut s = sony("0x80FF0001");
    s["for"] = json!(["returns"]);
    entry["sources"].as_array_mut().expect("sources").push(s);
    refused(&doc, "bad-source", "functions.sceImeClose.sources");
}

/// The header defines a name once: one name per value and one value per name over the library,
/// and no name the header writes already or a FreeBSD header defines. The control: the same name
/// of the same value on two functions passes.
#[test]
fn a_name_the_header_cannot_define_once_is_refused() {
    let error = |code: &str, name: &str| json!([{"code": code, "name": name, "sources": [tie(), sony(code)]}]);
    let two =
        |a: Value, b: Value| with_errors(with_errors(names(), "sceImeClose", a), "sceImeOpen", b);
    passes(&two(
        error("0x80FF0001", "SCE_TINY_ERROR_ONE"),
        error("0x80FF0001", "SCE_TINY_ERROR_ONE"),
    ));
    refused(
        &two(
            error("0x80FF0001", "SCE_TINY_ERROR_ONE"),
            error("0x80FF0001", "SCE_TINY_ERROR_UNO"),
        ),
        names::ERROR_NAME_CONFLICT,
        "functions.sceImeClose.errors[0].name",
    );
    refused(
        &two(
            error("0x80FF0001", "SCE_TINY_ERROR_ONE"),
            error("0x80FF0002", "SCE_TINY_ERROR_ONE"),
        ),
        names::ERROR_NAME_CONFLICT,
        "functions.sceImeClose.errors[0].name",
    );
    // A function's name, and one of FreeBSD's #defines.
    refused(
        &with_errors(names(), "sceImeClose", error("0x80FF0001", "sceImeOpen")),
        names::ERROR_NAME_CONFLICT,
        "errors[0].name",
    );
    refused(
        &with_errors(names(), "sceImeClose", error("0x80FF0001", "EINVAL")),
        "freebsd-name",
        "errors[0].name",
    );
}

/// What names/ records of a named error, read back for the generator and the store's check: its
/// place, its function, its value, its name and its source. The control: an error of no name is
/// not among them.
#[test]
fn the_named_errors_read_back() {
    let doc = with_errors(
        names(),
        "sceImeClose",
        json!([{"code": "0x80ff0001", "name": "SCE_TINY_ERROR_ONE", "sources": [tie(), sony("0x80FF0001")]},
               {"code": "0x80FF0002", "text": "Busy."}]),
    );
    let named = names::named_errors(&doc);
    assert_eq!(1, named.len(), "{named:?}");
    let e = &named[0];
    assert_eq!(
        (
            "functions.sceImeClose.errors[0]",
            "sceImeClose",
            0x80ff_0001,
            "SCE_TINY_ERROR_ONE"
        ),
        (e.at.as_str(), e.function.as_str(), e.value, e.name.as_str())
    );
    assert_eq!(1, e.sources.len());
    assert_eq!(sony("0x80FF0001"), e.sources[0].1.source());
}
