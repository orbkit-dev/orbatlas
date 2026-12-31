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

/// decision-25 amended 2026-12-31: a name a model took is defined as a person's is, once, whoever
/// took it on each function, and its line says the model, or that several took it where they differ.
/// The header compiles as C and as C++; the control, the same name defined as another value after
/// it, compiles as neither.
#[test]
fn a_name_a_model_took_is_defined_once_and_compiles_as_c_and_cxx() {
    let by = |model: Option<&str>| {
        let mut source = sony("0x80FF0001");
        if let Some(model) = model {
            source["model"] = json!(model);
        }
        source
    };
    let error = |source: Value| {
        json!([{"code": "0x80FF0001", "name": "SCE_TINY_ERROR_ONE",
            "sources": [tie(), source]}])
    };
    let of = |close: Option<&str>, open: Option<&str>| {
        let names = with_errors(doc(), "sceImeClose", error(by(close)));
        header(&with_errors(names, "sceImeOpen", error(by(open))))
    };
    let (one, other) = (Some("synthetic/model"), Some("other/model"));
    let text = of(one, one);
    let define = "#define SCE_TINY_ERROR_ONE 0x80ff0001 /* sceImeClose, sceImeOpen; ";
    assert_eq!(1, text.matches("#define SCE_TINY_ERROR_ONE").count());
    assert!(text.contains(define), "{text}");
    assert!(
        text.contains("Sce.Tiny.Common.ErrorCode taken by synthetic/model */"),
        "{text}"
    );
    // Whoever comes first, the line is one: no taker of one function stands for the others.
    let several = of(one, None);
    assert!(
        several.contains("Sce.Tiny.Common.ErrorCode taken by several */"),
        "{several}"
    );
    assert!(!several.contains("synthetic/model"), "{several}");
    for (close, open) in [(None, one), (one, other), (other, one)] {
        assert_eq!(several, of(close, open));
    }
    assert!(!of(None, None).contains("taken by"));
    let value = "typedef char named_so[SCE_TINY_ERROR_ONE == 0x80ff0001u ? 1 : -1];\n";
    let again = "#define SCE_TINY_ERROR_ONE 0x80ff0002\n";
    for cxx in [false, true] {
        compiled(&format!("{several}{value}"), cxx).unwrap_or_else(|e| panic!("cxx {cxx}: {e}"));
        compiled(&format!("{text}{value}"), cxx).unwrap_or_else(|e| panic!("cxx {cxx}: {e}"));
        assert!(compiled(&format!("{text}{again}"), cxx).is_err(), "{cxx}");
    }
}

/// `text`, libSceIme's header, compiled alone for the console as C or as C++, every warning an
/// error.
fn compiled(text: &str, cxx: bool) -> Result<(), String> {
    let pinned = support::pinned();
    let tree = pinned.trees.first().expect("FreeBSD's tree");
    let dir = atlas_testkit::temp::TempDir::new().expect("scratch");
    let files = BTreeMap::from([
        (
            "types.h".to_string(),
            atlas_generate::generate::TYPES_H.to_string(),
        ),
        ("libSceIme.h".to_string(), text.to_string()),
    ]);
    let text = atlas_generate::compile::inlined(&files, "libSceIme.h").expect("a header");
    let file = dir.join(if cxx { "only.cc" } else { "only.c" });
    std::fs::write(&file, text).expect("written");
    let includes = atlas_external::freebsd_layout::Includes::of(tree, &pinned.bin)?;
    let out = atlas_testkit::process::command(pinned.bin.join("clang"))
        .arg(format!("--target={}", atlas_generate::compile::TARGET))
        .arg(if cxx { "-std=c++17" } else { "-std=c11" })
        .args(["-ffreestanding", "-fsyntax-only", "-Werror"])
        .args(includes.args())
        .arg(&file)
        .output()
        .map_err(|e| e.to_string())?;
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    out.status.success().then_some(()).ok_or(said)
}
