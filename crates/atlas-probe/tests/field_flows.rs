// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-77: a field's contents arriving at a call. A load through a pointer argument, then only
//! moves, puts the field in an argument register; anything that computes from it, and any call in
//! between, ends that. Fixtures whose every register is known by construction, each with a control.

mod support;

use atlas_probe::{probe, to_json, End, FieldCarried, Inputs, Module, ProbeConfig, Signature};
use iced_x86::code_asm::*;
use iced_x86::BlockEncoderOptions;
use support::elf::{build, Seg};
use support::imports::{DATA, IMPORT_SLOT, SYMBOL, TEXT};

fn elf(text: Vec<u8>) -> Vec<u8> {
    let mut data = vec![0u8; 16];
    data.extend_from_slice(&IMPORT_SLOT.to_le_bytes());
    data.extend_from_slice(&(((SYMBOL as u64) << 32) | 7).to_le_bytes());
    data.extend_from_slice(&0i64.to_le_bytes());
    let mut dynamic = Vec::new();
    for (t, v) in [(23u64, DATA + 16), (2, 24), (0, 0)] {
        dynamic.extend_from_slice(&t.to_le_bytes());
        dynamic.extend_from_slice(&v.to_le_bytes());
    }
    build(
        &[
            Seg::text(TEXT, text),
            Seg::data(DATA, data, 1),
            Seg::data(0x40_4000, dynamic, 2),
        ],
        false,
    )
}

/// The function `body` writes, ending in a return; the address of each label it asked for.
fn run(body: impl FnOnce(&mut CodeAssembler, &mut Vec<CodeLabel>)) -> (Signature, Vec<u64>) {
    let mut a = CodeAssembler::new(64).unwrap();
    let mut labels = Vec::new();
    a.push(rbx).unwrap();
    body(&mut a, &mut labels);
    a.pop(rbx).unwrap();
    a.ret().unwrap();
    let result = a
        .assemble_options(TEXT, BlockEncoderOptions::RETURN_NEW_INSTRUCTION_OFFSETS)
        .unwrap();
    let at = labels.iter().map(|l| result.label_ip(l).unwrap()).collect();
    let module = Module::parse(&elf(result.inner.code_buffer)).unwrap();
    let sig = probe(&module, TEXT, &ProbeConfig::default()).unwrap();
    assert_eq!(sig.end, End::Returned, "{sig:#?}");
    (sig, at)
}

/// A label at the next instruction.
fn here(a: &mut CodeAssembler, labels: &mut Vec<CodeLabel>) {
    let mut l = a.create_label();
    a.set_label(&mut l).unwrap();
    labels.push(l);
}

/// `o->b` read into esi and passed on: the call sees the field at +8, 4 bytes, arriving whole.
/// And a field held in a callee-saved register across a call reaches the next one.
#[test]
fn a_field_read_and_moved_is_seen_at_the_call() {
    let (sig, at) = run(|a, l| {
        here(a, l);
        a.mov(esi, dword_ptr(rdi + 8)).unwrap();
        here(a, l);
        a.mov(rbx, qword_ptr(rdi + 16)).unwrap();
        a.call(qword_ptr(IMPORT_SLOT)).unwrap();
        a.mov(rdx, rbx).unwrap();
        a.call(qword_ptr(IMPORT_SLOT)).unwrap();
    });
    let first = &sig.calls[0];
    assert_eq!(
        Some(FieldCarried {
            arg: 0,
            offset: 8,
            width: 4,
            bits: 32,
            read_at: at[0]
        }),
        first.fields[1]
    );
    // rdi is the pointer itself, planted, not a value read through it.
    assert_eq!(None, first.fields[0]);
    let second = &sig.calls[1];
    assert_eq!(
        Some(FieldCarried {
            arg: 0,
            offset: 16,
            width: 8,
            bits: 64,
            read_at: at[1]
        }),
        second.fields[2]
    );
    let json = to_json(&sig, &Inputs::default());
    assert_eq!(8, json["calls"][0]["positions"][1]["field"]["offset"]);
    assert_eq!(
        format!("{:#x}", at[0]),
        json["calls"][0]["positions"][1]["field"]["read_at"]
    );
    assert!(json["calls"][0]["positions"][0]["field"].is_null());
}

/// The controls: a value computed from the field, and one a call came between, are not the field;
/// a narrowing move keeps the field and says how many of its bits arrive.
#[test]
fn a_computed_or_clobbered_value_is_not_the_field_and_a_narrowed_one_says_so() {
    let (sig, _) = run(|a, _| {
        a.mov(esi, dword_ptr(rdi + 8)).unwrap();
        a.add(esi, 1).unwrap();
        a.mov(rdx, qword_ptr(rdi + 16)).unwrap();
        a.lea(rcx, qword_ptr(rdx + 0)).unwrap();
        a.call(qword_ptr(IMPORT_SLOT)).unwrap();
        a.call(qword_ptr(IMPORT_SLOT)).unwrap();
    });
    let first = &sig.calls[0];
    // esi was computed from the field, rcx from rdx: neither is it. rdx is, beside them.
    assert_eq!(None, first.fields[1]);
    assert_eq!(None, first.fields[3]);
    assert_eq!(Some(16), first.fields[2].map(|f| f.offset));
    // A call came between: whatever rdx holds now, a callee may have left it.
    assert_eq!([None; 6], sig.calls[1].fields);

    let (sig, at) = run(|a, l| {
        here(a, l);
        a.mov(rsi, qword_ptr(rdi + 24)).unwrap();
        a.movzx(esi, si).unwrap();
        a.call(qword_ptr(IMPORT_SLOT)).unwrap();
    });
    assert_eq!(
        Some(FieldCarried {
            arg: 0,
            offset: 24,
            width: 8,
            bits: 16,
            read_at: at[0]
        }),
        sig.calls[0].fields[1]
    );
}
