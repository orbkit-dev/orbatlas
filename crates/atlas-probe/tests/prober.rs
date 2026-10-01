// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-21: one sandbox per module, reset between runs, must measure exactly what a new sandbox per
//! run measures. ⚠ The comparison is the point: every function is probed both ways, in an order
//! where each shared run follows another function's writes, and the signatures must be equal.

mod support;

use atlas_probe::{probe, Module, ProbeConfig, Prober};
use support::cases::{all, ADDR};

#[test]
fn a_shared_prober_measures_what_a_fresh_sandbox_measures_on_every_fixture() {
    let config = ProbeConfig::default();
    for fixture in all() {
        let module = Module::parse(&fixture.elf()).expect("a fixture parses");
        let mut shared = Prober::new(&module);
        for _ in 0..2 {
            let fresh = probe(&module, ADDR, &config).expect("probes");
            assert_eq!(
                fresh,
                shared.probe(ADDR, &config).expect("probes"),
                "{}",
                fixture.name
            );
        }
    }
}

/// ⚠ The control that makes the test above (and abi-core's over a real module) mean something: a function that leaves state in
/// the module (A sets a global flag) and one whose path depends on it (B dereferences its argument
/// only once the flag is set — the lazy-init guard libScePsmUtil's thunks are built from). A reset
/// that restored nothing would let A's write reach B's run, and B would measure an argument a fresh
/// sandbox never sees. Asked in the order A, B, B.
#[test]
fn a_write_one_run_leaves_in_the_module_does_not_reach_the_next() {
    use atlas_elftest::elf::{build, Seg};
    use iced_x86::code_asm::*;
    const TEXT: u64 = 0x40_1000;
    const FLAG: u64 = 0x40_2000;
    let mut a = CodeAssembler::new(64).expect("assembler");
    let mut b = a.create_label();
    let mut skip = a.create_label();
    // A: flag = 1
    a.mov(dword_ptr(FLAG), 1).expect("asm");
    a.ret().expect("asm");
    // B: if (flag) return *arg0; return 0
    a.set_label(&mut b).expect("asm");
    a.xor(eax, eax).expect("asm");
    a.cmp(dword_ptr(FLAG), 0).expect("asm");
    a.je(skip).expect("asm");
    a.mov(rax, qword_ptr(rdi)).expect("asm");
    a.set_label(&mut skip).expect("asm");
    a.ret().expect("asm");
    let assembled = a
        .assemble_options(
            TEXT,
            iced_x86::BlockEncoderOptions::RETURN_NEW_INSTRUCTION_OFFSETS,
        )
        .expect("assembles");
    let b_at = assembled.label_ip(&b).expect("b placed");
    let elf = build(
        &[
            Seg::text(TEXT, assembled.inner.code_buffer),
            Seg::data(FLAG, vec![0u8; 16], 1),
        ],
        false,
    );
    let module = Module::parse(&elf).expect("parses");
    let config = ProbeConfig::default();
    let fresh_b = probe(&module, b_at, &config).expect("probes");
    assert_eq!(
        atlas_probe::Arity::Unknown,
        fresh_b.arity,
        "B alone never reads its argument"
    );
    let mut shared = Prober::new(&module);
    shared.probe(TEXT, &config).expect("probes A");
    assert_eq!(fresh_b, shared.probe(b_at, &config).expect("probes B"));
    assert_eq!(
        fresh_b,
        shared.probe(b_at, &config).expect("probes B again")
    );
}
