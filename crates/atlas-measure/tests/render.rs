// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-96: how measured/ is written, and, a rule over orbdata's HEAD (decision-22), that
//! every file of its measured/ is written so.

use atlas_measure::ingest::{render, SHORT_ARRAY};
use serde_json::{json, Value};

fn pretty(doc: &Value) -> String {
    serde_json::to_string_pretty(doc).expect("renders") + "\n"
}

/// An array of scalars goes on one line; an array holding an object or an array, and a long one,
/// stay one element per line, and everything else is serde_json's pretty form. The controls: the
/// same document with no short array is byte for byte what serde_json writes, and one byte past
/// `SHORT_ARRAY` puts an array back on its own lines.
#[test]
fn a_short_array_of_scalars_is_one_line_and_nothing_else_moves() {
    let doc = json!({
        "b": [null, null, null, null, null, null],
        "a": {"mixed": [1, {"x": "y"}], "empty": [], "none": {}, "flags": [true, false]},
        "long": ["x".repeat(40), "x".repeat(40), "x".repeat(40)],
    });
    let text = render(&doc);
    assert_eq!(
        text,
        "{\n  \"a\": {\n    \"empty\": [],\n    \"flags\": [true, false],\n    \"mixed\": [\n      1,\n      \
         {\n        \"x\": \"y\"\n      }\n    ],\n    \"none\": {}\n  },\n  \"b\": [null, null, null, null, null, \
         null],\n  \"long\": [\n    \"{x}\",\n    \"{x}\",\n    \"{x}\"\n  ]\n}\n"
            .replace("{x}", &"x".repeat(40))
    );
    assert_eq!(doc, serde_json::from_str::<Value>(&text).expect("parses"));

    let no_short = json!({"a": {"mixed": [1, {"x": "y"}], "empty": [], "none": {}}, "n": 3});
    assert_eq!(pretty(&no_short), render(&no_short));
    assert_ne!(pretty(&doc), text, "the control: the short arrays differ");

    // `[1, "…"]`: exactly SHORT_ARRAY bytes, then one more.
    let fits = |extra: usize| {
        let s = "y".repeat(SHORT_ARRAY - 7 + extra);
        (json!({ "k": [1, s] }), format!("[1, \"{s}\"]"))
    };
    let (at_limit, line) = fits(0);
    assert_eq!(SHORT_ARRAY, line.len());
    assert!(render(&at_limit).contains(&line), "{}", render(&at_limit));
    let (past, line) = fits(1);
    assert_eq!(SHORT_ARRAY + 1, line.len());
    assert_eq!(pretty(&past), render(&past));
}

/// Keys are sorted, every scalar is written as serde_json writes it, and a document read back is
/// the document. The control: keys given out of order come back sorted.
#[test]
fn scalars_and_keys_are_written_as_serde_json_writes_them() {
    let doc = json!({
        "z": "⚠ \"quoted\" \\ back\tslash\n\u{1}",
        "a": [-1, 18446744073709551615u64, 0.5, "é", null],
        "m": {"b": 1, "a": 2},
    });
    let text = render(&doc);
    assert_eq!(doc, serde_json::from_str::<Value>(&text).expect("parses"));
    let scalars = json!({"z": doc["z"], "m": doc["m"]});
    assert_eq!(pretty(&scalars), render(&scalars));
    assert!(
        text.find("\"a\":") < text.find("\"m\":") && text.find("\"m\":") < text.find("\"z\":"),
        "{text}"
    );
    assert!(
        text.contains("[-1, 18446744073709551615, 0.5, \"é\", null]"),
        "{text}"
    );
}

/// A rule over orbdata's HEAD: every file under its measured/ (a library's, a corpus's and the
/// hardware's) is what `render` writes of it, so every writer of measured/ writes one form. The
/// controls: serde_json's own pretty form, a planted broken copy, is not that form for any file that
/// holds a short array of scalars, which `render` puts on one line (a small corpus file may hold
/// none, and then the two forms agree).
#[test]
fn every_measured_file_is_what_render_writes() {
    let files: Vec<String> = atlas_testkit::reference::listed("measured")
        .into_iter()
        .filter(|f| f.ends_with(".json"))
        .collect();
    for dir in ["callers", "hardware"] {
        assert!(
            files.iter().any(|f| f.contains(&format!("/{dir}/"))),
            "no file under measured/{dir}"
        );
    }
    let mut with_short = 0;
    for file in &files {
        let text = atlas_testkit::reference::text(file);
        let doc: Value = serde_json::from_str(&text).expect("parses");
        assert!(render(&doc) == text, "{file}: not what render writes");
        if has_short_array(&doc) {
            with_short += 1;
            assert_ne!(
                pretty(&doc),
                text,
                "{file}: holds a short array, yet is serde_json's pretty form"
            );
        }
    }
    assert!(
        with_short > 0,
        "no file under measured/ holds a short array"
    );
}

/// Whether `doc` holds a non-empty array of scalars short enough for `render` to write on one line.
fn has_short_array(doc: &Value) -> bool {
    match doc {
        Value::Array(a) => {
            (!a.is_empty()
                && a.iter().all(|v| !v.is_array() && !v.is_object())
                && serde_json::to_string(doc)
                    .is_ok_and(|t| t.len() <= atlas_measure::ingest::SHORT_ARRAY))
                || a.iter().any(has_short_array)
        }
        Value::Object(o) => o.values().any(has_short_array),
        _ => false,
    }
}
