// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-18: at the return, which instruction last wrote `rax` and at what width. Each fixture's
//! answer is known by construction, and each is paired with a control that takes away what it tests
//! and shows the answer change with it.

mod support;

use std::collections::BTreeMap;

use atlas_probe::{probe, to_json, End, Inputs, Module, ProbeConfig, ReturnSeen, ReturnWriter};
use iced_x86::code_asm::*;
use iced_x86::BlockEncoderOptions;
use support::elf::{build, Seg};
use support::imports::{DATA, IMPORT_SLOT, SYMBOL, TEXT};

type Labels = Vec<(&'static str, CodeLabel)>;

/// Where the labelled instructions landed, and the module.
struct Built {
    elf: Vec<u8>,
    at: BTreeMap<&'static str, u64>,
}

fn mark(a: &mut CodeAssembler, labels: &mut Labels, name: &str) {
    let label = &mut labels.iter_mut().find(|(n, _)| *n == name).unwrap().1;
    a.set_label(label).unwrap();
}

fn label(labels: &Labels, name: &str) -> CodeLabel {
    labels.iter().find(|(n, _)| *n == name).unwrap().1
}

/// A function at `TEXT` written by `body`, in a module whose one import slot is relocated, so a
/// call through `IMPORT_SLOT` reaches an import the probe emulates. Labels: `w` the write under
/// test, `call` a call, `ret` the return, `helper` an internal function.
fn built(body: impl Fn(&mut CodeAssembler, &mut Labels)) -> Built {
    let mut a = CodeAssembler::new(64).unwrap();
    let mut labels: Labels = ["w", "call", "ret", "helper"]
        .into_iter()
        .map(|n| (n, a.create_label()))
        .collect();
    body(&mut a, &mut labels);
    let result = a
        .assemble_options(TEXT, BlockEncoderOptions::RETURN_NEW_INSTRUCTION_OFFSETS)
        .unwrap();
    let at = labels
        .iter()
        .filter_map(|(n, l)| result.label_ip(l).ok().map(|ip| (*n, ip)))
        .collect();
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
            Seg::text(TEXT, result.inner.code_buffer),
            Seg::data(DATA, data, 1),
            Seg::data(0x40_4000, dynamic, 2),
        ],
        false,
    );
    Built { elf, at }
}

fn returns(b: &Built) -> Vec<ReturnSeen> {
    let module = Module::parse(&b.elf).unwrap();
    let sig = probe(&module, TEXT, &ProbeConfig::default()).unwrap();
    sig.returns
}

fn insn(b: &Built, bits: u8, source_bits: Option<u8>) -> Option<ReturnWriter> {
    Some(ReturnWriter::Instruction {
        at: b.at["w"],
        bits,
        source_bits,
    })
}

fn one(b: &Built, writer: Option<ReturnWriter>) -> Vec<ReturnSeen> {
    vec![ReturnSeen {
        at: b.at["ret"],
        writer,
        import: false,
        thread: false,
    }]
}

// --- void: nothing written ----------------------------------------------------------------------

#[test]
fn a_function_that_never_writes_rax_says_nothing_was_written() {
    let b = built(|a, l| {
        a.mov(ecx, 1).unwrap();
        mark(a, l, "ret");
        a.ret().unwrap();
    });
    assert_eq!(returns(&b), one(&b, None));
}

#[test]
fn control_the_same_function_writing_eax_is_not_void() {
    let b = built(|a, l| {
        a.mov(ecx, 1).unwrap();
        mark(a, l, "w");
        a.xor(eax, eax).unwrap();
        mark(a, l, "ret");
        a.ret().unwrap();
    });
    assert_eq!(returns(&b), one(&b, insn(&b, 32, None)));
}

// --- int32 and int64: the width of the instruction, not of the value --------------------------

#[test]
fn a_32_bit_write_is_32() {
    let b = built(|a, l| {
        mark(a, l, "w");
        a.mov(eax, 7).unwrap();
        mark(a, l, "ret");
        a.ret().unwrap();
    });
    assert_eq!(returns(&b), one(&b, insn(&b, 32, None)));
}

#[test]
fn control_the_same_value_written_to_rax_is_64() {
    let b = built(|a, l| {
        mark(a, l, "w");
        a.mov(rax, 7i64).unwrap();
        mark(a, l, "ret");
        a.ret().unwrap();
    });
    assert_eq!(returns(&b), one(&b, insn(&b, 64, None)));
}

#[test]
fn a_sign_extension_into_rax_is_64_and_says_what_it_read() {
    let b = built(|a, l| {
        mark(a, l, "w");
        a.movsxd(rax, edi).unwrap();
        mark(a, l, "ret");
        a.ret().unwrap();
    });
    assert_eq!(returns(&b), one(&b, insn(&b, 64, Some(32))));
}

#[test]
fn control_a_plain_32_bit_move_reads_no_narrower_source() {
    let b = built(|a, l| {
        mark(a, l, "w");
        a.mov(eax, edi).unwrap();
        mark(a, l, "ret");
        a.ret().unwrap();
    });
    assert_eq!(returns(&b), one(&b, insn(&b, 32, None)));
}

#[test]
fn the_accumulators_implicit_extensions_are_read_by_mnemonic() {
    for (build_it, bits, source) in [
        (
            (|a: &mut CodeAssembler| a.cdqe()) as fn(&mut CodeAssembler) -> Result<(), IcedError>,
            64,
            32,
        ),
        (|a: &mut CodeAssembler| a.cwde(), 32, 16),
        (|a: &mut CodeAssembler| a.cbw(), 16, 8),
    ] {
        let b = built(|a, l| {
            a.mov(eax, edi).unwrap();
            mark(a, l, "w");
            build_it(a).unwrap();
            mark(a, l, "ret");
            a.ret().unwrap();
        });
        assert_eq!(returns(&b), one(&b, insn(&b, bits, Some(source))));
    }
}

// --- a pointer: 64 bits, and nothing says pointer -------------------------------------------------

#[test]
fn a_pointer_formed_with_lea_is_64() {
    let b = built(|a, l| {
        mark(a, l, "w");
        a.lea(rax, qword_ptr(DATA)).unwrap();
        mark(a, l, "ret");
        a.ret().unwrap();
    });
    assert_eq!(returns(&b), one(&b, insn(&b, 64, None)));
    let json = to_json(
        &probe(
            &Module::parse(&b.elf).unwrap(),
            TEXT,
            &ProbeConfig::default(),
        )
        .unwrap(),
        &Inputs::default(),
    );
    let writer = &json["returns"][0]["writer"];
    assert_eq!(writer["by"], "instruction");
    assert_eq!(writer["bits"], 64);
    // ⚠ Width only: nothing in the report calls it a pointer.
    assert!(!json["returns"].to_string().contains("pointer"));
}

#[test]
fn control_only_the_last_write_counts() {
    let b = built(|a, l| {
        a.lea(rax, qword_ptr(DATA)).unwrap();
        mark(a, l, "w");
        a.mov(al, 1).unwrap();
        mark(a, l, "ret");
        a.ret().unwrap();
    });
    assert_eq!(returns(&b), one(&b, insn(&b, 8, None)));
}

// --- a callee's value passed through ------------------------------------------------------------

#[test]
fn a_value_an_internal_callee_left_is_passed_through_not_written() {
    let b = built(|a, l| {
        let helper = label(l, "helper");
        mark(a, l, "call");
        a.call(helper).unwrap();
        mark(a, l, "ret");
        a.ret().unwrap();
        mark(a, l, "helper");
        a.mov(eax, 3).unwrap(); // at depth 1: the helper's, never the function's
        a.ret().unwrap();
    });
    let callee = Some(ReturnWriter::Callee {
        call_at: b.at["call"],
    });
    assert_eq!(returns(&b), one(&b, callee));
}

#[test]
fn control_a_write_after_the_call_is_the_functions_own() {
    let b = built(|a, l| {
        let helper = label(l, "helper");
        a.call(helper).unwrap();
        mark(a, l, "w");
        a.mov(eax, eax).unwrap();
        mark(a, l, "ret");
        a.ret().unwrap();
        mark(a, l, "helper");
        a.mov(eax, 3).unwrap();
        a.ret().unwrap();
    });
    assert_eq!(returns(&b), one(&b, insn(&b, 32, None)));
}

#[test]
fn a_value_an_emulated_import_returned_is_passed_through_not_written() {
    let b = built(|a, l| {
        mark(a, l, "call");
        a.call(qword_ptr(IMPORT_SLOT)).unwrap();
        mark(a, l, "ret");
        a.ret().unwrap();
    });
    let emulated = Some(ReturnWriter::Emulated {
        call_at: b.at["call"],
    });
    // The import's placeholder, returned by the probe: another module's value, and said so.
    let got = returns(&b);
    assert_eq!(got.len(), 1);
    assert_eq!(
        (got[0].at, got[0].writer, got[0].import),
        (b.at["ret"], emulated, true)
    );
}

#[test]
fn control_a_write_after_the_emulated_call_is_the_functions_own() {
    let b = built(|a, l| {
        a.call(qword_ptr(IMPORT_SLOT)).unwrap();
        mark(a, l, "w");
        a.xor(eax, eax).unwrap();
        mark(a, l, "ret");
        a.ret().unwrap();
    });
    assert_eq!(returns(&b), one(&b, insn(&b, 32, None)));
}

#[test]
fn a_value_the_kernel_returned_is_passed_through_not_written() {
    let b = built(|a, l| {
        a.mov(eax, 20).unwrap();
        mark(a, l, "w");
        a.syscall().unwrap();
        mark(a, l, "ret");
        a.ret().unwrap();
    });
    let syscall = Some(ReturnWriter::Syscall { at: b.at["w"] });
    assert_eq!(returns(&b), one(&b, syscall));
}

#[test]
fn control_a_write_after_the_syscall_is_the_functions_own() {
    let b = built(|a, l| {
        a.mov(eax, 20).unwrap();
        a.syscall().unwrap();
        mark(a, l, "w");
        a.movsxd(rax, eax).unwrap();
        mark(a, l, "ret");
        a.ret().unwrap();
    });
    assert_eq!(returns(&b), one(&b, insn(&b, 64, Some(32))));
}

// --- rax holding another module's value -----------------------------------------------------------

/// The stack-protector epilogue measured in libSceIme at 0x4ef: the canary is loaded into rax
/// through the import's slot and compared. rax then holds the import's value, which the report says.
#[test]
fn a_canary_check_in_rax_is_reported_as_an_imports_value() {
    let b = built(|a, l| {
        a.mov(r14, qword_ptr(IMPORT_SLOT)).unwrap();
        mark(a, l, "w");
        a.mov(rax, qword_ptr(r14)).unwrap();
        a.cmp(rax, qword_ptr(rsp - 8)).unwrap();
        mark(a, l, "ret");
        a.ret().unwrap();
    });
    let got = returns(&b);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].writer, insn(&b, 64, None));
    assert!(got[0].import);
}

#[test]
fn control_a_value_computed_after_the_check_is_not_an_imports() {
    let b = built(|a, l| {
        a.mov(r14, qword_ptr(IMPORT_SLOT)).unwrap();
        a.mov(rax, qword_ptr(r14)).unwrap();
        a.cmp(rax, qword_ptr(rsp - 8)).unwrap();
        mark(a, l, "w");
        a.xor(eax, eax).unwrap();
        mark(a, l, "ret");
        a.ret().unwrap();
    });
    assert_eq!(returns(&b), one(&b, insn(&b, 32, None)));
}

// --- paths that give nothing --------------------------------------------------------------------

#[test]
fn a_tail_call_gives_nothing() {
    let b = built(|a, _| {
        a.xor(eax, eax).unwrap();
        a.jmp(qword_ptr(IMPORT_SLOT)).unwrap();
    });
    let module = Module::parse(&b.elf).unwrap();
    let sig = probe(&module, TEXT, &ProbeConfig::default()).unwrap();
    assert_eq!(sig.end, End::Returned, "{sig:#?}");
    assert_eq!(sig.returns, vec![]);
}

#[test]
fn control_the_same_import_called_and_returned_from_gives_a_return() {
    let b = built(|a, l| {
        a.xor(eax, eax).unwrap();
        a.call(qword_ptr(IMPORT_SLOT)).unwrap();
        mark(a, l, "ret");
        a.ret().unwrap();
    });
    assert_eq!(returns(&b).len(), 1);
}

#[test]
fn a_run_that_faults_gives_nothing() {
    let b = built(|a, _| {
        a.mov(eax, dword_ptr(0x1234)).unwrap();
        a.ret().unwrap();
    });
    let module = Module::parse(&b.elf).unwrap();
    let sig = probe(&module, TEXT, &ProbeConfig::default()).unwrap();
    assert!(matches!(sig.end, End::Fault { .. }), "{sig:#?}");
    assert_eq!(sig.returns, vec![]);
}

#[test]
fn control_the_same_read_of_mapped_memory_returns() {
    let b = built(|a, l| {
        mark(a, l, "w");
        a.mov(eax, dword_ptr(DATA + 8)).unwrap(); // not the import slot
        mark(a, l, "ret");
        a.ret().unwrap();
    });
    assert_eq!(returns(&b), one(&b, insn(&b, 32, None)));
}

// --- across runs --------------------------------------------------------------------------------

/// The first run faults on the planted value and returns nothing; the run after, with the register
/// pointed at a probe region, returns. What that run saw is what is reported.
#[test]
fn a_return_is_collected_from_the_run_that_reached_it() {
    let b = built(|a, l| {
        mark(a, l, "w");
        a.movzx(eax, byte_ptr(rdi)).unwrap();
        mark(a, l, "ret");
        a.ret().unwrap();
    });
    let module = Module::parse(&b.elf).unwrap();
    let sig = probe(&module, TEXT, &ProbeConfig::default()).unwrap();
    assert_eq!(sig.runs, 2);
    assert_eq!(sig.returns, one(&b, insn(&b, 32, Some(8))));
}

/// Tracing calls does not change what is measured about the return.
#[test]
fn the_return_is_measured_the_same_with_calls_traced() {
    let b = built(|a, l| {
        a.call(qword_ptr(IMPORT_SLOT)).unwrap();
        mark(a, l, "w");
        a.mov(eax, 1).unwrap();
        mark(a, l, "ret");
        a.ret().unwrap();
    });
    let module = Module::parse(&b.elf).unwrap();
    let traced = ProbeConfig {
        trace_calls: true,
        ..ProbeConfig::default()
    };
    let with = probe(&module, TEXT, &traced).unwrap().returns;
    assert_eq!(with, returns(&b));
    assert_eq!(with, one(&b, insn(&b, 32, None)));
}
