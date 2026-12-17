// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-84: a C kept on the person's machine reads back as it was written, and the digest of the
//! code that makes it covers every source of this crate. Synthetic values only.

use atlas_choices::annotations::{Register, Storage};
use atlas_decomp::c::{CLine, CToken, Call, MergedValue, Pseudo, Reading, Said};
use atlas_decomp::compiler::Fold;
use atlas_decomp::decomp::TokenKind;
use atlas_image::image::Jump;

fn token(text: &str) -> CToken {
    CToken {
        kind: TokenKind::Variable,
        text: text.into(),
        said: Some(Said::Guess("a synthetic guess".into())),
        local: Some(Storage::Register {
            register: Register::named("RDI").expect("RDI"),
            at: 0x1010,
        }),
        local_range: None,
        temporary: false,
        global: Some(0x2000),
        person: true,
        value: Some(0),
        address: Some(0x1010),
        field: Some(("TinyPair".into(), 8)),
        passed: None,
        reading: Some(Reading {
            number: "0x10".into(),
            words: "a synthetic reading".into(),
        }),
        display: None,
    }
}

fn pseudo() -> Pseudo {
    let line = CLine {
        tokens: vec![token("a"), token("b")],
        calls: vec![
            Call {
                name: "sceTinyTakesPath".into(),
                said: Said::Names,
                jump: Some(Jump::Import {
                    nid: "AAAAAAAAAAA".into(),
                    library: Some("libSceTiny".into()),
                }),
                passed: None,
            },
            Call {
                name: "fn_ac0".into(),
                said: Said::Object {
                    named: false,
                    words: "synthetic".into(),
                },
                jump: Some(Jump::Function {
                    address: 0xac0,
                    end: 0xb00,
                    callers: 2,
                }),
                passed: Some(0xac0),
            },
        ],
        addresses: vec![0x1010, 0x1014],
    };
    Pseudo {
        name: "fn_1000".into(),
        address: 0x1000,
        said: Said::LibcUnchecked("int f(void)".into()),
        lines: vec![line.clone()],
        warnings: vec!["a warning".into()],
        annotations: vec![],
        values: vec![MergedValue {
            variable: "a".into(),
            storage: Some(Storage::Stack { offset: -0x40 }),
            writes: vec!["0x1010".into()],
            line: Some(0),
        }],
        folds: vec![Fold {
            what: "stack protector".into(),
            line,
            at: 0,
            hidden: vec![0],
            dedent: vec![],
            by: 0,
            slot: Storage::Stack { offset: -0x10 },
            role: "canary".into(),
        }],
    }
}

/// A C written and read back is the same C, its registers, stack slots and jumps too. The
/// control: one changed field reads back different.
#[test]
fn a_kept_c_reads_back_as_written() {
    let p = pseudo();
    let text = serde_json::to_string(&p).expect("written");
    let back: Pseudo = serde_json::from_str(&text).expect("read");
    assert_eq!(p, back);
    let changed = text.replace("\"RDI\"", "\"RSI\"");
    assert_ne!(text, changed, "the register is spelled by its name");
    let other: Pseudo = serde_json::from_str(&changed).expect("read");
    assert_ne!(p, other);
    // A register no x86-64 names does not read.
    assert!(serde_json::from_str::<Pseudo>(&text.replace("\"RDI\"", "\"XMM9\"")).is_err());
}

/// Every .rs file under src/ is hashed into the code digest. The control: the list with one taken
/// away is not the directory's.
#[test]
fn the_code_digest_covers_every_source() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = Vec::new();
    let mut dirs = vec![src.clone()];
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(&d).expect("src").flatten() {
            let p = e.path();
            if p.is_dir() {
                dirs.push(p);
            } else if p.extension().is_some_and(|x| x == "rs") {
                found.push(
                    p.strip_prefix(&src)
                        .expect("under src")
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
            }
        }
    }
    found.sort();
    let mut hashed: Vec<String> = atlas_decomp::code_sources()
        .into_iter()
        .map(str::to_string)
        .collect();
    hashed.sort();
    assert_eq!(found, hashed);
    assert!(hashed.iter().any(|s| s == "c.rs"));
    let mut fewer = hashed.clone();
    fewer.retain(|s| s != "wire.rs");
    assert_ne!(found, fewer, "the control");
    assert_eq!(64, atlas_decomp::code_digest().len());
}
