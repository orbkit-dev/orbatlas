// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-42: a word in a log string is tied to a parameter only when the log call passes, under it,
//! the value the caller passes the function at that position in the same run.

use atlas_elftest::elf::{build, Seg};
use atlas_elftest::imports::{DATA, IMPORT_SLOT, SYMBOL, TEXT};
use atlas_measure::hints::{config, tie};
use atlas_probe::{probe, ImportReturn, Module, ProbeConfig, Reloc, RelocKind};
use iced_x86::code_asm::*;

const FORMAT: u64 = DATA + 0x100;

/// A caller that keeps its second argument, logs `format` with `logged` in rsi, then calls the
/// function with 3 and its second argument. Both calls go through the one import.
fn caller(format: &str, logged: impl Fn(&mut CodeAssembler)) -> (Module, [u64; 2]) {
    let mut a = CodeAssembler::new(64).unwrap();
    a.push(rbx).unwrap();
    a.mov(rbx, rsi).unwrap();
    a.lea(rdi, qword_ptr(FORMAT)).unwrap();
    logged(&mut a);
    a.call(qword_ptr(IMPORT_SLOT)).unwrap();
    a.mov(edi, 3).unwrap();
    a.mov(rsi, rbx).unwrap();
    a.call(qword_ptr(IMPORT_SLOT)).unwrap();
    a.pop(rbx).unwrap();
    a.ret().unwrap();
    let text = a.assemble(TEXT).unwrap();
    let mut data = vec![0u8; 16];
    data.extend_from_slice(&IMPORT_SLOT.to_le_bytes());
    data.extend_from_slice(&(((SYMBOL as u64) << 32) | 7).to_le_bytes());
    data.extend_from_slice(&0i64.to_le_bytes());
    data.resize(0x100, 0);
    data.extend_from_slice(format.as_bytes());
    data.push(0);
    let mut dynamic = Vec::new();
    for (t, v) in [(23u64, DATA + 16), (2, 24), (0, 0)] {
        dynamic.extend_from_slice(&t.to_le_bytes());
        dynamic.extend_from_slice(&v.to_le_bytes());
    }
    let elf = build(
        &[
            Seg::text(TEXT, text),
            Seg::data(DATA, data, 1),
            Seg::data(0x40_4000, dynamic, 2),
        ],
        false,
    );
    let module = Module::parse(&elf).unwrap();
    let sig = probe(&module, TEXT, &ProbeConfig::default()).unwrap();
    assert_eq!(2, sig.calls.len(), "{:#?}", sig.calls);
    (module, [sig.calls[0].at, sig.calls[1].at])
}

fn hints(format: &str, logged: impl Fn(&mut CodeAssembler)) -> Vec<(usize, String)> {
    let (module, [_, call]) = caller(format, logged);
    let sig = probe(&module, TEXT, &ProbeConfig::default()).unwrap();
    tie(&sig.calls, call, "sceTarget")
        .into_iter()
        .map(|h| (h.position, h.word))
        .collect()
}

#[test]
fn a_logged_argument_ties_its_word_to_its_position() {
    let got = hints("sceTarget failed: mode=%d", |a| a.mov(rsi, rbx).unwrap());
    assert_eq!(got, vec![(1, "mode".to_string())]);
}

/// The controls: a local constant logged under the word ties nothing, nor does the argument logged
/// by a string that does not name the function.
#[test]
fn a_logged_local_or_an_unnamed_string_ties_nothing() {
    assert!(hints("sceTarget failed: mode=%d", |a| a
        .mov(esi, 0x1234_5678)
        .unwrap())
    .is_empty());
    assert!(hints("something failed: mode=%d", |a| a.mov(rsi, rbx).unwrap()).is_empty());
}

/// atl-107.79: a caller whose run reads a word only the loader knows before its log call gives no
/// hint, whatever the file has there. The control: the same caller with no such relocation.
#[test]
fn a_run_that_reads_a_word_only_the_loader_knows_ties_nothing_after_it() {
    let word = DATA + 0x80;
    let (clean, [_, call]) = caller("sceTarget failed: mode=%d", |a| {
        a.mov(rax, qword_ptr(word)).unwrap();
        a.mov(rsi, rbx).unwrap();
    });
    let mut planted = clean.clone();
    planted.relocations.push(Reloc {
        offset: word,
        kind: RelocKind::Other { r_type: 16 },
    });
    let hints = |module: &Module| {
        let sig = probe(module, TEXT, &config(ImportReturn::Placeholder)).unwrap();
        tie(&sig.calls, call, "sceTarget").len()
    };
    assert_eq!((1, 0), (hints(&clean), hints(&planted)));
}
