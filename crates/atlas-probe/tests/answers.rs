// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-112: a call the probe answers instead of running. A function asks a helper for a value
//! through a pointer and takes one path or the other on it; the answer stored through the pointer
//! picks the path, so the argument the function reads, and so its floor, moves with it. Controls:
//! no answer (the helper runs and stores 0), an answer at an address nothing calls, and an answer at
//! the function's own entry, which is never answered.

mod support;

use atlas_probe::{probe, Answer, Arity, End, Module, ProbeConfig};
use iced_x86::code_asm::*;
use iced_x86::BlockEncoderOptions;
use support::elf::{build, Seg};

const TEXT: u64 = 0x40_1000;

/// The module, and the helper's address.
fn module() -> (Vec<u8>, u64) {
    let mut a = CodeAssembler::new(64).expect("assembler");
    let mut helper = a.create_label();
    let mut low = a.create_label();
    let mut out = a.create_label();
    a.push(rbx).expect("asm");
    a.push(r12).expect("asm");
    a.sub(rsp, 24).expect("asm");
    a.mov(rbx, rdi).expect("asm");
    a.mov(r12, rsi).expect("asm");
    a.lea(rdi, qword_ptr(rsp + 8)).expect("asm");
    a.call(helper).expect("asm");
    a.cmp(dword_ptr(rsp + 8), 0x0500_0000).expect("asm");
    a.jb(low).expect("asm");
    // At or above the threshold: the second argument is read.
    a.mov(eax, dword_ptr(r12)).expect("asm");
    a.jmp(out).expect("asm");
    a.set_label(&mut low).expect("asm");
    a.mov(eax, dword_ptr(rbx)).expect("asm");
    a.set_label(&mut out).expect("asm");
    a.add(rsp, 24).expect("asm");
    a.pop(r12).expect("asm");
    a.pop(rbx).expect("asm");
    a.ret().expect("asm");
    // The helper: stores 0 through its pointer and returns 0.
    a.set_label(&mut helper).expect("asm");
    a.mov(dword_ptr(rdi), 0).expect("asm");
    a.xor(eax, eax).expect("asm");
    a.ret().expect("asm");
    let result = a
        .assemble_options(TEXT, BlockEncoderOptions::RETURN_NEW_INSTRUCTION_OFFSETS)
        .expect("assembles");
    let at = result.label_ip(&helper).expect("a label");
    (
        build(&[Seg::text(TEXT, result.inner.code_buffer)], false),
        at,
    )
}

fn floor(module: &Module, at: u64, answers: &[(u64, u64)]) -> Arity {
    let config = ProbeConfig {
        answers: answers
            .iter()
            .map(|&(address, value)| {
                (
                    address,
                    Answer {
                        store: Some((4, value)),
                        rax: 0,
                    },
                )
            })
            .collect(),
        ..ProbeConfig::default()
    };
    let sig = probe(module, at, &config).expect("probes");
    assert_eq!(End::Returned, sig.end, "{sig:#?}");
    sig.arity
}

#[test]
fn an_answered_call_picks_the_path_its_stored_value_selects() {
    let (elf, helper) = module();
    let module = Module::parse(&elf).expect("parses");
    assert_eq!(
        Arity::AtLeast(2),
        floor(&module, TEXT, &[(helper, 0x0500_0000)])
    );
    assert_eq!(
        Arity::AtLeast(1),
        floor(&module, TEXT, &[(helper, 0x04ff_ffff)])
    );
    // Controls: the helper run for real stores 0; an answer nothing reaches changes nothing.
    assert_eq!(Arity::AtLeast(1), floor(&module, TEXT, &[]));
    assert_eq!(
        Arity::AtLeast(1),
        floor(&module, TEXT, &[(helper + 3, 0x0500_0000)])
    );
}

/// The function probed is never answered at its own entry: the helper probed with an answer at its
/// address still runs, and its store through rdi shows rdi is a pointer.
#[test]
fn the_entry_itself_is_never_answered() {
    let (elf, helper) = module();
    let module = Module::parse(&elf).expect("parses");
    assert_eq!(
        Arity::AtLeast(1),
        floor(&module, helper, &[(helper, 0x0500_0000)])
    );
}

/// ps4-abi ABI-144: a run that ends inside the callee of the function's own call names that call and its
/// target; answering it lets the run go on past it. Controls: a run that ends in the function's own
/// code, and one that returns, name none.
#[test]
fn a_run_that_ends_inside_a_callee_names_the_call() {
    let mut a = CodeAssembler::new(64).expect("assembler");
    let mut traps = a.create_label();
    let mut call = a.create_label();
    a.push(rbx).expect("asm");
    a.mov(rbx, rdi).expect("asm");
    a.set_label(&mut call).expect("asm");
    a.call(traps).expect("asm");
    a.mov(eax, dword_ptr(rbx)).expect("asm");
    a.pop(rbx).expect("asm");
    a.ret().expect("asm");
    a.set_label(&mut traps).expect("asm");
    a.ud2().expect("asm");
    // The control that traps in the function's own code.
    let mut own = a.create_label();
    a.set_label(&mut own).expect("asm");
    a.ud2().expect("asm");
    let result = a
        .assemble_options(TEXT, BlockEncoderOptions::RETURN_NEW_INSTRUCTION_OFFSETS)
        .expect("assembles");
    let (at, target, own) = (
        result.label_ip(&call).expect("a label"),
        result.label_ip(&traps).expect("a label"),
        result.label_ip(&own).expect("a label"),
    );
    let elf = build(&[Seg::text(TEXT, result.inner.code_buffer)], false);
    let module = Module::parse(&elf).expect("parses");

    let sig = probe(&module, TEXT, &ProbeConfig::default()).expect("probes");
    assert!(matches!(sig.end, End::Exception { .. }), "{sig:#?}");
    assert_eq!(Arity::Unknown, sig.arity);
    assert_eq!(
        Some(atlas_probe::EndedInCall {
            at,
            target: Some(target)
        }),
        sig.ended_in_call
    );
    // Answered, the run returns and reads through its first argument.
    let answered = ProbeConfig {
        answers: [(
            target,
            Answer {
                store: None,
                rax: 0,
            },
        )]
        .into(),
        ..ProbeConfig::default()
    };
    let sig = probe(&module, TEXT, &answered).expect("probes");
    assert_eq!(End::Returned, sig.end, "{sig:#?}");
    assert_eq!(Arity::AtLeast(1), sig.arity);
    assert_eq!(None, sig.ended_in_call);
    // The control: a trap in the function's own code names no call.
    let sig = probe(&module, own, &ProbeConfig::default()).expect("probes");
    assert!(matches!(sig.end, End::Exception { .. }), "{sig:#?}");
    assert_eq!(None, sig.ended_in_call);
}
