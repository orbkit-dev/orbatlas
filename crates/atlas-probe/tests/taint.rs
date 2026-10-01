// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-144: which arguments a value reaching a syscall or a call derives from, through arithmetic,
//! the stack and memory. Every function is assembled here, so each answer is known by
//! construction; each control takes the data flow away and the taint must go with it.

mod support;

use atlas_probe::taint::Taint;
use atlas_probe::{probe, End, Module, ProbeConfig};
use iced_x86::code_asm::*;
use support::elf::{build, Seg};
use support::imports::{DATA, IMPORT_SLOT, SYMBOL, TEXT};

/// A module whose one import slot, at [`IMPORT_SLOT`], is relocated to [`SYMBOL`].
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

/// The function `body` builds, then a syscall 11 and a return, probed; with the syscall's taint
/// per argument position, and the module address of each instruction `body` emitted by label.
fn syscall_taint(body: impl FnOnce(&mut CodeAssembler)) -> [Option<Taint>; 6] {
    let mut a = CodeAssembler::new(64).unwrap();
    body(&mut a);
    a.mov(eax, 11).unwrap();
    a.syscall().unwrap();
    a.xor(eax, eax).unwrap();
    a.ret().unwrap();
    let module = Module::parse(&elf(a.assemble(TEXT).unwrap())).unwrap();
    let sig = probe(&module, TEXT, &ProbeConfig::default()).unwrap();
    assert_eq!(sig.end, End::Returned, "{sig:#?}");
    assert_eq!(1, sig.syscalls.len(), "{sig:#?}");
    sig.syscalls[0].taint
}

fn args(t: Option<Taint>) -> (Vec<usize>, bool) {
    t.map_or((Vec::new(), false), |t| (t.arguments(), t.derived))
}

/// An argument in its own register reaches the syscall unmoved: the argument itself, not derived.
/// With a constant added, it is derived from it, and the add is named as what transformed it.
#[test]
fn an_argument_plus_a_constant_is_derived_from_it() {
    let unmoved = syscall_taint(|_| {});
    assert_eq!((vec![0], false), args(unmoved[0]));
    assert_eq!((vec![1], false), args(unmoved[1]));

    let added = syscall_taint(|a| {
        a.add(rdi, 0x10).unwrap();
    });
    assert_eq!((vec![0], true), args(added[0]));
    // The add is the function's first instruction.
    assert_eq!(&[TEXT], added[0].unwrap().via());
    assert_eq!((vec![1], false), args(added[1]));
}

/// Two arguments combined by a lea are derived from both; a lea of one register alone is a move.
#[test]
fn two_arguments_combined_by_lea_are_derived_from_both() {
    let both = syscall_taint(|a| {
        a.lea(rdi, qword_ptr(rdi + rsi)).unwrap();
    });
    assert_eq!((vec![0, 1], true), args(both[0]));
    let copied = syscall_taint(|a| {
        a.lea(rdx, qword_ptr(rsi)).unwrap();
    });
    assert_eq!((vec![1], false), args(copied[2]));
}

/// A value spilled to the stack and reloaded keeps its taint, derived or not; the register it was
/// spilled from is cleared in between, so only the memory carried it.
#[test]
fn a_value_spilled_to_the_stack_and_reloaded_keeps_its_taint() {
    let spilled = syscall_taint(|a| {
        a.sub(rsp, 0x18).unwrap();
        a.add(rdi, 1).unwrap();
        a.mov(qword_ptr(rsp + 8), rdi).unwrap();
        a.mov(qword_ptr(rsp), rsi).unwrap();
        a.xor(edi, edi).unwrap();
        a.xor(esi, esi).unwrap();
        a.mov(rdi, qword_ptr(rsp + 8)).unwrap();
        a.mov(rsi, qword_ptr(rsp)).unwrap();
        a.add(rsp, 0x18).unwrap();
    });
    assert_eq!((vec![0], true), args(spilled[0]));
    assert_eq!((vec![1], false), args(spilled[1]));
    // The control: what was stored is overwritten with a constant before the reload.
    let overwritten = syscall_taint(|a| {
        a.sub(rsp, 0x18).unwrap();
        a.mov(qword_ptr(rsp + 8), rdi).unwrap();
        a.mov(qword_ptr(rsp + 8), 5i32).unwrap();
        a.mov(rdi, qword_ptr(rsp + 8)).unwrap();
        a.add(rsp, 0x18).unwrap();
    });
    assert_eq!(None, overwritten[0]);
}

/// The controls of data flow: `xor reg, reg` clears an argument's taint; a compare passes none, even
/// through the flag a setcc reads; and a value a branch on an argument selected carries none.
#[test]
fn zeroing_a_compare_and_a_branch_carry_no_taint() {
    let zeroed = syscall_taint(|a| {
        a.xor(edi, edi).unwrap();
    });
    assert_eq!(None, zeroed[0]);

    let compared = syscall_taint(|a| {
        a.xor(ecx, ecx).unwrap();
        a.cmp(rdi, 5).unwrap();
        a.setg(cl).unwrap();
        a.movzx(edi, cl).unwrap();
    });
    assert_eq!(None, compared[0]);

    let branched = syscall_taint(|a| {
        let mut skip = a.create_label();
        a.mov(esi, 5).unwrap();
        a.test(rdi, rdi).unwrap();
        a.jz(skip).unwrap();
        a.mov(esi, 7).unwrap();
        a.set_label(&mut skip).unwrap();
        a.mov(rdi, rsi).unwrap();
    });
    assert_eq!(None, branched[0]);
    assert_eq!(None, branched[1]);
}

/// At a call, as at a syscall: an argument added to another reaches the import derived from both,
/// and the import's answer carries nothing.
#[test]
fn a_call_records_what_each_argument_register_derives_from() {
    let mut a = CodeAssembler::new(64).unwrap();
    a.push(rbx).unwrap();
    a.add(rsi, rdi).unwrap();
    a.call(qword_ptr(IMPORT_SLOT)).unwrap();
    a.mov(rdi, rax).unwrap();
    a.call(qword_ptr(IMPORT_SLOT)).unwrap();
    a.pop(rbx).unwrap();
    a.ret().unwrap();
    let module = Module::parse(&elf(a.assemble(TEXT).unwrap())).unwrap();
    let sig = probe(&module, TEXT, &ProbeConfig::default()).unwrap();
    assert_eq!(2, sig.calls.len(), "{sig:#?}");
    assert_eq!((vec![0, 1], true), args(sig.calls[0].taint[1]));
    assert_eq!((vec![0], false), args(sig.calls[0].taint[0]));
    assert_eq!(None, sig.calls[1].taint[0]);
}

/// What a syscall leaves in rax and rdx is the kernel's (ps4-abi ABI-147): a value computed from either
/// after one carries nothing, where the same computation from rdx before any carries its argument.
#[test]
fn a_syscalls_results_carry_no_taint() {
    let mut a = CodeAssembler::new(64).unwrap();
    a.mov(eax, 20).unwrap();
    a.syscall().unwrap();
    a.lea(rdi, qword_ptr(rdx + 1)).unwrap();
    a.lea(rsi, qword_ptr(rax + 1)).unwrap();
    a.mov(eax, 11).unwrap();
    a.syscall().unwrap();
    a.xor(eax, eax).unwrap();
    a.ret().unwrap();
    let module = Module::parse(&elf(a.assemble(TEXT).unwrap())).unwrap();
    let sig = probe(&module, TEXT, &ProbeConfig::default()).unwrap();
    assert_eq!(2, sig.syscalls.len(), "{sig:#?}");
    assert_eq!((vec![2], false), args(sig.syscalls[0].taint[2]));
    assert_eq!(None, sig.syscalls[1].taint[0]);
    assert_eq!(None, sig.syscalls[1].taint[1]);
    // The control: the same lea before any syscall is derived from rdx's argument.
    let before = syscall_taint(|a| {
        a.lea(rdi, qword_ptr(rdx + 1)).unwrap();
    });
    assert_eq!((vec![2], true), args(before[0]));
}
