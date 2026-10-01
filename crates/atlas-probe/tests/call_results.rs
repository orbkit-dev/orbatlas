// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-28: what a caller does with the value a call left in `rax`, read at its first use. A fixture
//! whose every use is known by construction, and controls: a width that moves with the instruction,
//! and no result where there was no emulated call.

mod support;

use atlas_probe::{
    probe, to_json, CallResult, End, Extend, Inputs, Module, ProbeConfig, ResultUse,
};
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

/// Nine calls through the import, each followed by a different first use of `rax`. Returns the
/// module and the addresses of each call and each use.
fn caller(uses: &[fn(&mut CodeAssembler)]) -> (Vec<u8>, Vec<u64>, Vec<u64>) {
    let mut a = CodeAssembler::new(64).unwrap();
    let mut calls = Vec::new();
    let mut after = Vec::new();
    a.push(rbx).unwrap();
    a.sub(rsp, 0x10).unwrap();
    for u in uses {
        let mut c = a.create_label();
        let mut n = a.create_label();
        a.set_label(&mut c).unwrap();
        a.call(qword_ptr(IMPORT_SLOT)).unwrap();
        a.set_label(&mut n).unwrap();
        u(&mut a);
        calls.push(c);
        after.push(n);
    }
    a.add(rsp, 0x10).unwrap();
    a.pop(rbx).unwrap();
    a.ret().unwrap();
    let result = a
        .assemble_options(TEXT, BlockEncoderOptions::RETURN_NEW_INSTRUCTION_OFFSETS)
        .unwrap();
    let ip = |l: &CodeLabel| result.label_ip(l).unwrap();
    let calls = calls.iter().map(ip).collect();
    let after = after.iter().map(ip).collect();
    (elf(result.inner.code_buffer), calls, after)
}

fn results(module: &[u8]) -> Vec<CallResult> {
    let module = Module::parse(module).unwrap();
    let sig = probe(&module, TEXT, &ProbeConfig::default()).unwrap();
    assert_eq!(sig.end, End::Returned, "{sig:#?}");
    sig.call_results
}

#[test]
fn each_first_use_of_a_calls_value_is_what_the_caller_did() {
    let uses: [fn(&mut CodeAssembler); 9] = [
        |a| a.test(eax, eax).unwrap(),
        |a| a.mov(qword_ptr(rsp), rax).unwrap(),
        |a| a.movsxd(rcx, eax).unwrap(),
        |a| a.movzx(ecx, al).unwrap(),
        |a| a.mov(rbx, qword_ptr(rax + 8)).unwrap(),
        |a| a.mov(eax, 7).unwrap(),
        |a| a.xor(eax, eax).unwrap(),
        |a| a.nop().unwrap(), // touches nothing: the next call comes first
        |a| a.nop().unwrap(), // and after the last, the function returns
    ];
    let (module, calls, after) = caller(&uses);
    let got = results(&module);
    let read = |i: usize, bits, extend, address| CallResult {
        call_at: calls[i],
        used: ResultUse::Read {
            at: after[i],
            bits,
            extend,
            address,
        },
    };
    let expected = vec![
        read(0, 32, None, false),
        read(1, 64, None, false),
        read(2, 32, Some(Extend::Sign), false),
        read(3, 8, Some(Extend::Zero), false),
        read(4, 64, None, true),
        CallResult {
            call_at: calls[5],
            used: ResultUse::Overwritten { at: after[5] },
        },
        CallResult {
            call_at: calls[6],
            used: ResultUse::Overwritten { at: after[6] },
        },
        CallResult {
            call_at: calls[7],
            used: ResultUse::CallBefore { call_at: calls[8] },
        },
    ];
    assert_eq!(expected, got[..8].to_vec());
    // The last: the function returns with it unread, so it is passed through.
    assert!(matches!(
        got[8],
        CallResult { call_at, used: ResultUse::Returned { .. } } if call_at == calls[8]
    ));
    assert_eq!(9, got.len());
    let json = to_json(
        &probe(
            &Module::parse(&module).unwrap(),
            TEXT,
            &ProbeConfig::default(),
        )
        .unwrap(),
        &Inputs::default(),
    );
    assert_eq!(json["call_results"][2]["used"]["extend"], "sign");
    assert_eq!(json["schema"], "ps4-abi-probe/23");
}

/// The control for the width: the same use at another width reads as that width.
#[test]
fn the_width_is_the_instructions() {
    for (use_, bits) in [
        (|a: &mut CodeAssembler| a.test(al, al).unwrap()) as fn(&mut CodeAssembler),
        |a| a.test(ax, ax).unwrap(),
        |a| a.test(eax, eax).unwrap(),
        |a| a.test(rax, rax).unwrap(),
    ]
    .into_iter()
    .zip([8u8, 16, 32, 64])
    {
        let (module, _, _) = caller(&[use_]);
        let got = results(&module);
        assert!(
            matches!(got[0].used, ResultUse::Read { bits: b, .. } if b == bits),
            "{got:?}"
        );
    }
}

/// The control for the whole: without a call there is no value to follow, so nothing is recorded,
/// though `rax` is read.
#[test]
fn no_emulated_call_no_result() {
    let mut a = CodeAssembler::new(64).unwrap();
    a.test(eax, eax).unwrap();
    a.mov(eax, 1).unwrap();
    a.ret().unwrap();
    let text = a.assemble(TEXT).unwrap();
    assert!(results(&elf(text)).is_empty());
}
