// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-24: at each call, which instruction last wrote each argument register and at what width,
//! and what the caller wrote where a pointer argument points. A fixture whose answer is known by
//! construction, and the control: with tracing off, nothing of it is reported.

mod support;

use atlas_probe::{probe, to_json, Constant, End, Inputs, Module, ProbeConfig, RegWriter, Region};
use iced_x86::code_asm::*;
use iced_x86::BlockEncoderOptions;
use support::elf::{build, Seg};
use support::imports::{DATA, IMPORT_SLOT, SYMBOL, TEXT};

struct Built {
    elf: Vec<u8>,
    /// Module addresses of the labelled instructions.
    at: std::collections::BTreeMap<&'static str, u64>,
}

/// `caller()`: fills three bytes of a local and one more 24 bytes on, has an internal helper write a
/// fourth byte, sets the argument registers at four widths, and calls an import twice.
fn caller() -> Built {
    let mut a = CodeAssembler::new(64).unwrap();
    let mut labels: Vec<(&'static str, CodeLabel)> = [
        "fill_call",
        "lea",
        "mov_edi",
        "mov_dl",
        "movsx",
        "mov_r8",
        "store_r",
        "store_far",
        "helper_store",
    ]
    .into_iter()
    .map(|n| (n, a.create_label()))
    .collect();
    let mut helper = a.create_label();
    let mut at = |a: &mut CodeAssembler, name: &str| {
        let l = &mut labels.iter_mut().find(|(n, _)| *n == name).unwrap().1;
        a.set_label(l).unwrap();
    };
    a.sub(rsp, 0x28).unwrap();
    at(&mut a, "store_r");
    a.mov(byte_ptr(rsp + 8), 0x11).unwrap();
    a.mov(byte_ptr(rsp + 9), 0x22).unwrap();
    a.mov(byte_ptr(rsp + 10), 0x33).unwrap();
    at(&mut a, "store_far");
    a.mov(dword_ptr(rsp + 0x20), 0x77).unwrap(); // a neighbouring local, 24 bytes on
    a.lea(rdi, ptr(rsp + 8)).unwrap();
    at(&mut a, "fill_call");
    a.call(helper).unwrap(); // runs for real: the helper writes byte 3
    at(&mut a, "lea");
    a.lea(rsi, ptr(rsp + 8)).unwrap();
    at(&mut a, "mov_edi");
    a.mov(edi, 5).unwrap();
    at(&mut a, "mov_dl");
    a.mov(dl, 3).unwrap();
    a.mov(ax, 0x1234).unwrap();
    at(&mut a, "movsx");
    a.movsx(ecx, ax).unwrap();
    a.call(qword_ptr(IMPORT_SLOT)).unwrap(); // the call under test
    at(&mut a, "mov_r8");
    a.mov(r8, 1i64).unwrap();
    a.call(qword_ptr(IMPORT_SLOT)).unwrap(); // after an emulated call
    a.add(rsp, 0x28).unwrap();
    a.ret().unwrap();
    a.set_label(&mut helper).unwrap();
    a.nop().unwrap(); // one label per instruction
    at(&mut a, "helper_store");
    a.mov(byte_ptr(rdi + 3), 0x44).unwrap();
    a.ret().unwrap();
    let result = a
        .assemble_options(TEXT, BlockEncoderOptions::RETURN_NEW_INSTRUCTION_OFFSETS)
        .unwrap();
    let at = labels
        .iter()
        .map(|(n, l)| (*n, result.label_ip(l).unwrap()))
        .collect();
    let text = result.inner.code_buffer;
    let mut data = vec![0u8; 16];
    data.extend_from_slice(&IMPORT_SLOT.to_le_bytes());
    data.extend_from_slice(&(((SYMBOL as u64) << 32) | 7).to_le_bytes());
    data.extend_from_slice(&0i64.to_le_bytes());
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
    Built { elf, at }
}

fn traced() -> ProbeConfig {
    ProbeConfig {
        trace_calls: true,
        ..ProbeConfig::default()
    }
}

#[test]
fn each_argument_register_names_the_instruction_that_last_wrote_it_and_its_width() {
    let b = caller();
    let module = Module::parse(&b.elf).unwrap();
    let sig = probe(&module, TEXT, &traced()).unwrap();
    assert_eq!(sig.end, End::Returned, "{sig:#?}");
    let calls: Vec<_> = sig.calls.iter().filter(|c| c.target.is_none()).collect();
    assert_eq!(calls.len(), 2, "{:#?}", sig.calls);
    let insn = |name: &str, bits: u8, source_bits: Option<u8>| {
        Some(RegWriter::Instruction {
            at: b.at[name],
            bits,
            source_bits,
        })
    };
    let callee = Some(RegWriter::Callee {
        call_at: b.at["fill_call"],
    });
    assert_eq!(
        calls[0].writers,
        [
            insn("mov_edi", 32, None),
            insn("lea", 64, None),
            insn("mov_dl", 8, None),
            insn("movsx", 32, Some(16)),
            callee,
            callee,
        ]
    );
    // After an emulated call only what was written since counts.
    let e = Some(RegWriter::Emulated);
    assert_eq!(calls[1].writers, [e, e, e, e, insn("mov_r8", 64, None), e]);
}

#[test]
fn a_pointer_to_the_stack_carries_what_the_caller_wrote_there() {
    let b = caller();
    let module = Module::parse(&b.elf).unwrap();
    let sig = probe(&module, TEXT, &traced()).unwrap();
    let call = sig.calls.iter().find(|c| c.target.is_none()).unwrap();
    // rsi points at the local; rdi holds 5 and points nowhere.
    assert_eq!(call.buffers.len(), 1, "{:#?}", call.buffers);
    let buf = &call.buffers[0];
    assert_eq!(
        (buf.position, buf.region, buf.incomplete),
        (1, Region::Stack, false)
    );
    let got: Vec<(u64, Vec<u8>, u64, bool)> = buf
        .writes
        .iter()
        .map(|w| (w.offset, w.bytes.clone(), w.at, w.in_callee))
        .collect();
    let store_r = b.at["store_r"];
    assert_eq!(
        got,
        vec![
            (0, vec![0x11], store_r, false),
            (1, vec![0x22], store_r + 5, false),
            (2, vec![0x33], store_r + 10, false),
            // ⚠ Reported, not judged: a neighbouring local is indistinguishable from a field here.
            (24, vec![0x77, 0, 0, 0], b.at["store_far"], false),
            (3, vec![0x44], b.at["helper_store"], true),
        ]
    );
    let json = to_json(&sig, &Inputs::default());
    let first = json["calls"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["target"].is_null())
        .unwrap();
    assert_eq!(first["buffers"][0]["writes"][0]["bytes"], "11");
    assert_eq!(first["positions"][3]["writer"]["source_bits"], 16);
}

#[test]
fn the_control_without_tracing_reports_none_of_it() {
    let b = caller();
    let module = Module::parse(&b.elf).unwrap();
    let sig = probe(&module, TEXT, &ProbeConfig::default()).unwrap();
    for c in &sig.calls {
        assert_eq!(c.writers, [None; 6]);
        assert!(c.buffers.is_empty());
    }
    // And tracing changes nothing else a probe reports.
    let mut traced = probe(&module, TEXT, &traced()).unwrap();
    for c in &mut traced.calls {
        c.writers = [None; 6];
        c.buffers.clear();
    }
    assert_eq!(sig, traced);
}

/// ps4-abi ABI-160: a caller loading constants into argument registers in each form the trace takes as one,
/// beside values that are not: `mov eax, 0xf; mov edi, eax` (a constant copied), `xor esi, esi`
/// (zeroed), `mov rdx, -1` (64 bits), `mov r9d, 7` then `add r9d, 1` (computed from a constant: the
/// control), `lea rcx, [rsp+8]` (an address), `mov r8b, 3` (8 bits, the rest not the load's). Then
/// the same import again with nothing written, after the emulated call: none survives it.
fn constants_caller() -> Built {
    let mut a = CodeAssembler::new(64).unwrap();
    let mut labels: Vec<(&'static str, CodeLabel)> = ["mov_eax", "xor_esi", "mov_rdx"]
        .into_iter()
        .map(|n| (n, a.create_label()))
        .collect();
    let mut at = |a: &mut CodeAssembler, name: &str| {
        let l = &mut labels.iter_mut().find(|(n, _)| *n == name).unwrap().1;
        a.set_label(l).unwrap();
    };
    a.sub(rsp, 0x28).unwrap();
    at(&mut a, "mov_eax");
    a.mov(eax, 0xf).unwrap();
    a.mov(edi, eax).unwrap();
    at(&mut a, "xor_esi");
    a.xor(esi, esi).unwrap();
    at(&mut a, "mov_rdx");
    a.mov(rdx, -1i64).unwrap();
    a.lea(rcx, ptr(rsp + 8)).unwrap();
    a.mov(r8b, 3).unwrap();
    a.mov(r9d, 7).unwrap();
    a.add(r9d, 1).unwrap();
    a.call(qword_ptr(IMPORT_SLOT)).unwrap();
    a.call(qword_ptr(IMPORT_SLOT)).unwrap();
    a.add(rsp, 0x28).unwrap();
    a.ret().unwrap();
    let result = a
        .assemble_options(TEXT, BlockEncoderOptions::RETURN_NEW_INSTRUCTION_OFFSETS)
        .unwrap();
    let at = labels
        .iter()
        .map(|(n, l)| (*n, result.label_ip(l).unwrap()))
        .collect();
    Built {
        elf: with_import(result.inner.code_buffer),
        at,
    }
}

/// `text` at [`TEXT`], with one import whose slot is [`IMPORT_SLOT`].
fn with_import(text: Vec<u8>) -> Vec<u8> {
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

/// ps4-abi ABI-160: each argument register a constant was loaded into names the load and its width, the
/// value being the register's; every other register names none, and after an emulated call none
/// does. Kept whether or not calls are traced.
#[test]
fn a_constant_loaded_into_an_argument_register_is_named_and_a_computed_value_is_not() {
    let b = constants_caller();
    let module = Module::parse(&b.elf).unwrap();
    for config in [traced(), ProbeConfig::default()] {
        let sig = probe(&module, TEXT, &config).unwrap();
        let calls: Vec<_> = sig.calls.iter().filter(|c| c.target.is_none()).collect();
        assert_eq!(calls.len(), 2, "{:#?}", sig.calls);
        let k = |name: &str, bits| {
            Some(Constant {
                at: b.at[name],
                bits,
            })
        };
        assert_eq!(
            calls[0].constants,
            [
                k("mov_eax", 32),
                k("xor_esi", 32),
                k("mov_rdx", 64),
                None,
                None,
                None
            ]
        );
        assert_eq!(calls[0].values[..3], [0xf, 0, u64::MAX]);
        assert_eq!(calls[1].constants, [None; 6]);
        let json = to_json(&sig, &Inputs::default());
        let first = &json["calls"][0]["positions"];
        assert_eq!(first[0]["constant"]["value"], "0xf");
        assert_eq!(first[0]["constant"]["bits"], 32);
        assert!(first[5]["constant"].is_null());
    }
}
