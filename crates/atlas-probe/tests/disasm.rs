// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The disassembly has to agree with an independent one before anything is built on it.

use atlas_elftest::elf::{build, Seg};
use atlas_probe::{disassemble, Module};
use iced_x86::code_asm::*;

const BASE: u64 = 0x40_1000;

/// The shape of `sceKernelStat` as `plan.md` §2 describes it: a thunk over a worker, with an early
/// return, so a listing that stops at the first `ret` is short by one block.
fn thunk_with_two_returns() -> Vec<u8> {
    let mut a = CodeAssembler::new(64).unwrap();
    let mut worker = a.create_label();
    let mut fail = a.create_label();
    a.push(rbp).unwrap();
    a.mov(rbp, rsp).unwrap();
    a.call(worker).unwrap();
    a.test(eax, eax).unwrap();
    a.js(fail).unwrap();
    a.xor(eax, eax).unwrap();
    a.pop(rbp).unwrap();
    a.ret().unwrap();
    a.set_label(&mut fail).unwrap();
    a.mov(dword_ptr(rbp - 4), eax).unwrap();
    a.mov(eax, -1).unwrap();
    a.pop(rbp).unwrap();
    a.ret().unwrap();
    a.int3().unwrap();
    a.set_label(&mut worker).unwrap();
    a.mov(eax, 188).unwrap();
    a.mov(r10, rcx).unwrap();
    a.syscall().unwrap();
    a.ret().unwrap();
    a.assemble(BASE).unwrap()
}

#[test]
fn a_function_with_an_early_return_is_listed_to_its_last_one() {
    let elf = build(&[Seg::text(BASE, thunk_with_two_returns())], false);
    let module = Module::parse(&elf).unwrap();
    let listing = disassemble(&module, BASE, 100).unwrap();
    let mnemonics: Vec<&str> = listing.iter().map(|i| i.mnemonic()).collect();
    assert_eq!(
        mnemonics,
        ["push", "mov", "call", "test", "js", "xor", "pop", "ret", "mov", "mov", "pop", "ret"]
    );
}

#[test]
fn a_file_without_section_headers_is_read_through_its_program_headers() {
    let elf = build(&[Seg::text(BASE, thunk_with_two_returns())], false);
    // e_shoff and e_shnum are zero: there is nothing but the program headers to go on.
    assert_eq!(&elf[0x28..0x30], &[0; 8]);
    assert_eq!(&elf[0x3c..0x3e], &[0; 2]);
    let module = Module::parse(&elf).unwrap();
    assert_eq!(module.segments.len(), 1);
    assert!(module.segments[0].executable);
    assert_eq!(module.segments[0].vaddr, BASE);
}

#[test]
fn the_listing_agrees_with_llvm_objdump() {
    let code = thunk_with_two_returns();
    let elf = build(&[Seg::text(BASE, code.clone())], true);
    let module = Module::parse(&elf).unwrap();
    let ours = disassemble(&module, BASE, 100).unwrap();
    let stop = ours
        .last()
        .map(|i| i.address + i.bytes.len() as u64)
        .unwrap();

    let theirs = atlas_elftest::objdump::disassemble(&elf, BASE, stop);
    assert_eq!(
        ours.len(),
        theirs.len(),
        "instruction count\nours: {ours:#?}\ntheirs: {theirs:#?}"
    );
    for (o, t) in ours.iter().zip(&theirs) {
        assert_eq!(o.address, t.address);
        assert_eq!(o.bytes, t.bytes, "bytes at {:#x}", o.address);
        assert_eq!(o.mnemonic(), t.mnemonic, "mnemonic at {:#x}", o.address);
    }
}

#[test]
fn the_pinned_llvm_objdump_is_there() {
    let tool = atlas_elftest::objdump::find().expect("the pinned llvm-objdump");
    assert!(tool.ends_with("bin/llvm-objdump"), "{}", tool.display());
}

#[test]
fn control_a_missing_llvm_objdump_is_an_error_not_a_skip() {
    let home = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("no-llvm-home");
    let pins = "[llvm]\nversion = \"22.1.8\"\n";
    let tool = atlas_elftest::objdump::pinned(pins, &home).expect("a host with a pinned LLVM");
    let e = atlas_elftest::objdump::located(tool).expect_err("nothing is under the scratch home");
    assert!(e.contains("cargo xtask bootstrap"), "{e}");
    assert!(atlas_elftest::objdump::pinned("[mandoc]\nversion = \"1\"\n", &home).is_err());
}

#[test]
fn control_the_comparison_sees_a_changed_byte() {
    let code = thunk_with_two_returns();
    let elf = build(&[Seg::text(BASE, code.clone())], true);
    let module = Module::parse(&elf).unwrap();
    let ours = disassemble(&module, BASE, 100).unwrap();
    let stop = ours
        .last()
        .map(|i| i.address + i.bytes.len() as u64)
        .unwrap();
    // The same function with its `push rbp` (55) made `push rbx` (53): same length, other bytes.
    let mut other = code;
    assert_eq!(other[0], 0x55);
    other[0] = 0x53;
    let theirs =
        atlas_elftest::objdump::disassemble(&build(&[Seg::text(BASE, other)], true), BASE, stop);
    assert_eq!(ours.len(), theirs.len());
    assert!(ours
        .iter()
        .zip(&theirs)
        .any(|(o, t)| o.bytes != t.bytes || o.mnemonic() != t.mnemonic));
}
