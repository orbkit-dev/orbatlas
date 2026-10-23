// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-82: synthetic symbol spellings, their display answers and readable search.
mod support;

use atlas_api::{Atlas, FunctionId, ListQuery};
use atlas_app::api::{code, App};
use atlas_app::launch::Inputs;
use atlas_shared::nid;
use serde_json::json;

const SYMBOL: &str = "_ZN7OrbTest4readEi";
const READABLE: &str = "OrbTest::read(int)";

#[test]
fn the_list_searches_readable_names_and_preserves_the_symbol() {
    let dir = std::env::temp_dir().join(format!("atlas-app-demangled-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("names")).expect("mkdir");
    let functions = [SYMBOL, "orb_test_plain", "_Zbroken"];
    let mut measured = support::ime::measured();
    measured["functions"] = json!({});
    for (i, name) in functions.iter().enumerate() {
        measured["functions"][nid(name)] = json!({
            "nid": nid(name), "library": "libSceIme", "address": format!("0x{:x}", 16 + i * 16),
            "not_established": {}
        });
    }
    support::ime::write_doc(&dir.join("measured/ps4/libSceIme"), &measured);
    std::fs::write(
        dir.join("names/libSceIme.yaml"),
        format!(
            "schema: \"{}\"\nlibrary: \"libSceIme\"\nfunctions:\n{}",
            atlas_choices::names::SCHEMA,
            functions
                .iter()
                .map(|n| format!("- function: \"{n}\"\n"))
                .collect::<String>()
        ),
    )
    .expect("names");
    let mut inputs = Inputs::new(&dir, dir.join("store"), support::settings());
    inputs.pinned_pages = false;
    let app = App::open(inputs, None, "libSceIme", "synthetic").expect("opens");
    let at = app.revision();
    let list = app
        .function_list(at, &ListQuery::of("libSceIme"))
        .expect("list");
    let rows: Vec<_> = list.groups.iter().flat_map(|g| &g.rows).collect();
    let mangled = rows
        .iter()
        .find(|r| r.function.function == nid(SYMBOL))
        .expect("symbol");
    assert_eq!(mangled.name, SYMBOL);
    assert_eq!(mangled.demangled.as_deref(), Some(READABLE));
    for plain in &functions[1..] {
        assert_eq!(
            rows.iter()
                .find(|r| r.function.function == nid(plain))
                .expect("plain")
                .demangled,
            None
        );
    }
    for (search, count) in [
        ("orbtest::READ(int)", 1),
        ("OrbTest::write(int)", 0),
        (SYMBOL, 1),
    ] {
        let q = ListQuery {
            search: search.into(),
            ..ListQuery::of("libSceIme")
        };
        let list = app.function_list(at, &q).expect("search");
        assert_eq!(
            list.groups.iter().map(|g| g.rows.len()).sum::<usize>(),
            count,
            "{search}"
        );
    }
    std::fs::remove_dir_all(dir).expect("cleanup");
}

#[test]
fn cards_carry_readable_text_separately_from_the_symbol() {
    let f = FunctionId {
        library: "libOrbTest".into(),
        function: nid(SYMBOL),
    };
    for (symbol, extra) in [
        (SYMBOL, Some(READABLE)),
        ("orb_test_plain", None),
        ("_Zbroken", None),
    ] {
        let card = atlas_app::workbench::Card {
            library: f.library.clone(),
            function: f.function.clone(),
            name: symbol.into(),
            state: "measured".into(),
            said: atlas_app::code::Said::Measured,
            signature: None,
            doc: None,
            from: String::new(),
            follow: String::new(),
            followable: true,
            passed: false,
        };
        let answer = code::card(&card);
        assert_eq!(answer.name, symbol);
        assert_eq!(answer.demangled.as_deref(), extra);
        let summary = atlas_app::workbench::summary::Summary {
            sections: vec![],
            direct: None,
        };
        assert_eq!(
            code::summary(&f, &summary, symbol).demangled.as_deref(),
            extra
        );
    }
}

#[test]
fn c_and_assembly_keep_mangled_symbols() {
    use atlas_app::code::{CLine, CToken, Call, Pseudo, Said};
    use atlas_decomp::decomp::TokenKind;
    use atlas_decomp::listing::{Jump, Line, Span, SpanKind};
    let f = FunctionId {
        library: "libOrbTest".into(),
        function: nid(SYMBOL),
    };
    for symbol in [SYMBOL, "orb_test_plain", "_Zbroken"] {
        let token = CToken {
            kind: TokenKind::Function,
            text: symbol.into(),
            said: None,
            local: None,
            temporary: false,
            global: None,
            person: false,
            value: None,
            address: Some(0x10),
            field: None,
            passed: None,
            reading: None,
            display: None,
        };
        let jump = Jump::Function {
            address: 0x20,
            end: 0x30,
            callers: 1,
        };
        let pseudo = Pseudo {
            name: symbol.into(),
            address: 0x10,
            said: Said::Measured,
            lines: vec![CLine {
                tokens: vec![token],
                calls: vec![Call {
                    name: symbol.into(),
                    said: Said::Measured,
                    jump: Some(jump.clone()),
                    passed: None,
                }],
                addresses: vec![0x10],
            }],
            warnings: vec![],
            annotations: vec![],
            values: vec![],
            folds: vec![],
        };
        let c = code::function_c(&f, &pseudo).expect("C");
        assert_eq!(c.name, symbol);
        assert_eq!(c.lines[0].tokens[0].text, symbol);
        assert_eq!(c.lines[0].calls[0].name, symbol);
        let lines = [Line {
            address: Some(0x10),
            spans: vec![Span {
                kind: SpanKind::Name,
                text: symbol.into(),
            }],
            jump: Some(jump),
            marks: vec![],
            note_at: None,
            notes: vec![],
        }];
        let assembly = code::listing(&f, &lines, None, &[]);
        assert_eq!(assembly.lines[0].line.tokens[0].text, symbol);
        assert_eq!(assembly.lines[0].line.calls[0].name, symbol);
        // Control: the readable spelling is different from the symbol being preserved.
        assert_ne!(c.lines[0].tokens[0].text, READABLE);
        assert_ne!(assembly.lines[0].line.tokens[0].text, READABLE);
    }
}
