// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Step 2 of plan.md §5: run a function under x86jit and come back with an Exit.

mod support;

use atlas_probe::{Access, Module, Sandbox, Stop};
use iced_x86::code_asm::*;
use support::elf::{build, Seg};
use x86jit_core::Reg;

const ADDR: u64 = 0x40_1000;

fn sandbox(code: impl FnOnce(&mut CodeAssembler) -> Result<(), IcedError>, budget: u64) -> Sandbox {
    let mut a = CodeAssembler::new(64).unwrap();
    code(&mut a).unwrap();
    sandbox_bytes(&a.assemble(ADDR).unwrap(), budget)
}

fn sandbox_bytes(bytes: &[u8], budget: u64) -> Sandbox {
    let module = Module::parse(&build(&[Seg::text(ADDR, bytes.to_vec())], false)).unwrap();
    let mut s = Sandbox::new(&module, budget).unwrap();
    s.enter(ADDR);
    s
}

#[test]
fn a_syscall_wrapper_stops_at_the_syscall_with_its_registers_readable() {
    let mut s = sandbox(
        |a| {
            a.mov(eax, 188)?;
            a.mov(r10, rcx)?;
            a.syscall()?;
            a.ret()
        },
        1000,
    );
    s.set_reg(Reg::Rcx, 0x1234_5678);
    assert_eq!(s.run(), Stop::Syscall);
    assert_eq!(s.reg(Reg::Rax), 188);
    assert_eq!(s.reg(Reg::R10), 0x1234_5678);
    // Resumed without emulating anything, the wrapper returns.
    s.set_reg(Reg::Rax, 0);
    assert_eq!(s.run(), Stop::Returned);
}

#[test]
fn a_loop_that_never_ends_exhausts_the_budget_instead_of_hanging() {
    let mut s = sandbox(
        |a| {
            let mut top = a.create_label();
            a.set_label(&mut top)?;
            a.inc(rax)?;
            a.jmp(top)
        },
        10_000,
    );
    assert_eq!(s.run(), Stop::Budget);
    assert!(s.executed() >= 10_000);
}

#[test]
fn an_unimplemented_instruction_is_reported_as_itself() {
    // `vmcall`: a real instruction x86jit does not lift, and user code never executes.
    let bytes = [0x0f, 0x01, 0xc1, 0xc3];
    let mut s = sandbox_bytes(&bytes, 1000);
    match s.run() {
        Stop::UnknownInstruction { addr, bytes } => {
            assert_eq!(addr, ADDR);
            assert_eq!(bytes, [0x0f, 0x01, 0xc1]);
        }
        other => panic!("expected an unknown instruction, got {other:?}"),
    }
}

#[test]
fn a_guest_exception_is_not_an_unknown_instruction() {
    let mut s = sandbox(|a| a.ud2(), 1000);
    assert!(matches!(s.run(), Stop::Exception { addr: ADDR, .. }));
}

#[test]
fn an_access_to_nothing_is_distinguishable_from_a_crash() {
    let mut s = sandbox(
        |a| {
            a.mov(rax, qword_ptr(rdi + 0x10))?;
            a.ret()
        },
        1000,
    );
    s.set_reg(Reg::Rdi, 0x1230);
    assert_eq!(
        s.run(),
        Stop::Unmapped {
            addr: 0x1240,
            access: Access::Read
        }
    );
}

#[test]
fn a_probe_region_names_each_access_and_resumes() {
    let mut s = sandbox(
        |a| {
            a.mov(eax, dword_ptr(rdi + 8))?;
            a.mov(word_ptr(rdi - 2), ax)?;
            a.ret()
        },
        1000,
    );
    let p = Sandbox::probe_pointer(0);
    s.set_reg(Reg::Rdi, p);
    assert_eq!(
        s.run(),
        Stop::ProbeRead {
            addr: p + 8,
            size: 4
        }
    );
    s.complete_read(0xbeef);
    assert_eq!(
        s.run(),
        Stop::ProbeWrite {
            addr: p - 2,
            size: 2,
            value: 0xbeef
        }
    );
    s.complete_write();
    assert_eq!(s.run(), Stop::Returned);
    assert_eq!(Sandbox::probe_slot(p - 2), Some((0, -2)));
}

#[test]
fn a_module_linked_at_zero_is_moved_off_page_zero() {
    let bytes = [0x48, 0x8b, 0x07, 0xc3]; // mov rax, [rdi] ; ret
    let module = Module::parse(&build(&[Seg::text(0, bytes.to_vec())], false)).unwrap();
    let mut s = Sandbox::new(&module, 1000).unwrap();
    s.enter(0);
    s.set_reg(Reg::Rdi, 0);
    // A null dereference faults at 0, not inside the module's own bytes.
    assert_eq!(
        s.run(),
        Stop::Unmapped {
            addr: 0,
            access: Access::Read
        }
    );
    assert_ne!(s.guest(0), 0);
}

#[test]
fn a_loop_over_a_probe_region_still_exhausts_the_budget() {
    let mut s = sandbox(
        |a| {
            let mut top = a.create_label();
            a.set_label(&mut top)?;
            a.mov(eax, dword_ptr(rdi))?;
            a.jmp(top)
        },
        1000,
    );
    s.set_reg(Reg::Rdi, Sandbox::probe_pointer(0));
    let mut stops = 0;
    loop {
        match s.run() {
            Stop::ProbeRead { .. } => s.complete_read(0),
            Stop::Budget => break,
            other => panic!("{other:?}"),
        }
        stops += 1;
        assert!(
            stops <= 1000,
            "the budget did not bound a loop of probe reads"
        );
    }
}
