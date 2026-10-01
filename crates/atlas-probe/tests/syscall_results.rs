// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-147: the kernel returns in `rax` and, for a syscall with two results, `rdx`, so a read of
//! `rdx` after a syscall is the kernel's value, never the caller's third argument. The function is
//! assembled here, the shape of an old `pipe` stub (`syscall; mov [rdi],eax; mov [rdi+4],edx`),
//! so which argument it reads is known by construction. The control reads `rdx` before the
//! syscall, where it is still the caller's, and keeps the use.

mod support;

use atlas_probe::{probe, Arity, End, Module, ProbeConfig};
use iced_x86::code_asm::*;
use support::elf::{build, Seg};

const TEXT: u64 = 0x40_1000;

fn run(body: impl FnOnce(&mut CodeAssembler)) -> atlas_probe::Signature {
    let mut a = CodeAssembler::new(64).expect("assembler");
    body(&mut a);
    let elf = build(
        &[Seg::text(TEXT, a.assemble(TEXT).expect("assembles"))],
        false,
    );
    let module = Module::parse(&elf).expect("parses");
    let sig = probe(&module, TEXT, &ProbeConfig::default()).expect("probes");
    assert_eq!(sig.end, End::Returned, "{sig:#?}");
    sig
}

#[test]
fn rdx_after_a_syscall_is_the_kernels_and_not_an_argument() {
    let after = run(|a| {
        a.mov(eax, 42).expect("asm");
        a.mov(r10, rcx).expect("asm");
        a.syscall().expect("asm");
        a.mov(dword_ptr(rdi), eax).expect("asm");
        a.mov(dword_ptr(rdi + 4), edx).expect("asm");
        a.xor(eax, eax).expect("asm");
        a.ret().expect("asm");
    });
    assert_eq!(Arity::AtLeast(1), after.arity, "{after:#?}");

    // The control: the same store before the syscall reads the caller's rdx.
    let before = run(|a| {
        a.mov(dword_ptr(rdi + 4), edx).expect("asm");
        a.mov(eax, 42).expect("asm");
        a.mov(r10, rcx).expect("asm");
        a.syscall().expect("asm");
        a.mov(dword_ptr(rdi), eax).expect("asm");
        a.xor(eax, eax).expect("asm");
        a.ret().expect("asm");
    });
    assert_eq!(Arity::AtLeast(3), before.arity, "{before:#?}");
}
