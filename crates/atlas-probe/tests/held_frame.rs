// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The frame's slots along a path (ATL-88.18, the plan's K3c): `values::held` reading back what a
//! path stored in the function's frame, over paths built here in the form. Each rule with its
//! control: the same path with what the rule is about taken away or changed.

use atlas_probe::values::held::{state_after, Held, Why};
use atlas_probe::values::{Addr, Alu, Base, Gpr, Op, Operand, Reg, Step, Unary};

use Gpr::{Rax, Rbp, Rbx, Rcx, Rdi, Rsi, Rsp};

/// The address of a path's `i`th instruction: irregular steps, as instructions' lengths are.
fn at(i: usize) -> u64 {
    0x5c30 + 5 * i as u64 + (i as u64 % 2)
}

fn path(ops: Vec<Op>) -> Vec<Step> {
    ops.into_iter()
        .enumerate()
        .map(|(i, op)| Step { at: at(i), op })
        .collect()
}

fn r64(g: Gpr) -> Reg {
    Reg::r64(g)
}
fn r32(g: Gpr) -> Reg {
    Reg::r32(g)
}
fn reg(r: Reg) -> Operand {
    Operand::Reg(r)
}
fn imm(v: i64) -> Operand {
    Operand::Imm(v)
}
fn on(base: Gpr, disp: i64) -> Addr {
    Addr {
        base: Some(Base::Gpr(base)),
        index: None,
        disp,
    }
}
fn mem(base: Gpr, disp: i64, bits: u8) -> Operand {
    Operand::Mem {
        addr: on(base, disp),
        bits,
    }
}
fn mov(dst: Operand, src: Operand) -> Op {
    Op::Mov { dst, src }
}
fn lea(dst: Reg, base: Gpr, disp: i64) -> Op {
    Op::Lea {
        dst,
        addr: on(base, disp),
    }
}
fn call() -> Op {
    Op::Call {
        target: Some(0x9100),
    }
}
fn push(g: Gpr) -> Op {
    Op::Push { src: reg(r64(g)) }
}
fn pop(g: Gpr) -> Op {
    Op::Pop { dst: reg(r64(g)) }
}
fn write(addr: Addr, bytes: u16, writes: Vec<Gpr>) -> Op {
    Op::Write {
        addr: Some(addr),
        bytes,
        writes,
        reads_flags: false,
        writes_flags: false,
    }
}
/// `push rbp; mov rbp, rsp`: rbp is the frame at -8.
fn prologue() -> Vec<Op> {
    vec![push(Rbp), mov(reg(r64(Rbp)), reg(r64(Rsp)))]
}

fn konst(value: u64, known: u8) -> Held {
    Held::Const { value, known }
}

#[test]
fn a_constant_stored_on_the_stack_is_read_back() {
    let s = state_after(&path(vec![
        mov(mem(Rsp, 8, 32), imm(1)),
        mov(mem(Rsp, 0xc, 32), imm(14)),
    ]));
    assert_eq!(
        s.slots(),
        vec![(8, 4, konst(1, 32)), (12, 4, konst(14, 32))]
    );
    assert_eq!(s.slot(8, 4, 0x77), konst(1, 32));
    // Into a register, through a frame address held in another register.
    let p = vec![
        mov(mem(Rsp, 8, 32), imm(1)),
        lea(r64(Rax), Rsp, 8),
        mov(reg(r32(Rdi)), mem(Rax, 0, 32)),
    ];
    assert_eq!(state_after(&path(p)).read(r32(Rdi)), konst(1, 32));
    // The control: nothing stored there.
    assert_eq!(
        state_after(&path(vec![mov(reg(r32(Rdi)), mem(Rsp, 8, 32))])).read(r32(Rdi)),
        Held::Unknown(Why::Load { at: at(0) })
    );
}

#[test]
fn control_another_width_is_not_read_back() {
    let s = state_after(&path(vec![mov(mem(Rsp, 8, 32), imm(1))]));
    assert_eq!(s.slot(8, 8, 0x77), Held::Unknown(Why::Load { at: 0x77 }));
    assert_eq!(s.slot(8, 2, 0x77), Held::Unknown(Why::Load { at: 0x77 }));
    assert_eq!(s.slot(9, 4, 0x77), Held::Unknown(Why::Load { at: 0x77 }));
    assert_eq!(s.slot(8, 4, 0x77), konst(1, 32));
}

/// decision-27 D9 is the int-array reading's (K3e): a slot keeps the width it was stored at. clang's
/// one 64-bit store of a two-entry MIB is one 8-byte slot here, and a 4-byte read of it is no
/// read back.
#[test]
fn a_wide_store_is_one_slot_of_its_own_width() {
    let s = state_after(&path(vec![
        mov(reg(r64(Rax)), imm(0xe_0000_0001)),
        mov(mem(Rsp, 8, 64), reg(r64(Rax))),
    ]));
    assert_eq!(s.slots(), vec![(8, 8, konst(0xe_0000_0001, 64))]);
    assert_eq!(s.slot(8, 4, 0x77), Held::Unknown(Why::Load { at: 0x77 }));
    // The control: read at its own width, it is read back.
    assert_eq!(s.slot(8, 8, 0x77), konst(0xe_0000_0001, 64));
}

#[test]
fn push_and_pop_go_through_the_slots() {
    let s = state_after(&path(vec![push(Rbx)]));
    assert_eq!(s.slot(-8, 8, 0x77), Held::Unknown(Why::Entry));
    let p = vec![
        mov(reg(r64(Rbx)), imm(5)),
        push(Rbx),
        mov(reg(r64(Rbx)), imm(6)),
        pop(Rcx),
    ];
    let s = state_after(&path(p));
    assert_eq!(s.read(r64(Rcx)), konst(5, 64));
    assert_eq!(s.read(r64(Rsp)), Held::Frame { offset: 0 });
    // The control: a pop of what nothing pushed is a load.
    assert_eq!(
        state_after(&path(vec![pop(Rcx)])).read(r64(Rcx)),
        Held::Unknown(Why::Load { at: at(0) })
    );
}

#[test]
fn a_spilled_call_result_is_reloaded() {
    let mut p = prologue();
    p.extend([
        call(),
        mov(mem(Rbp, -0x14, 32), reg(r32(Rax))),
        mov(reg(r32(Rdi)), mem(Rbp, -0x14, 32)),
    ]);
    let s = state_after(&path(p));
    assert_eq!(
        s.slot(-0x1c, 4, 0x77),
        Held::Result {
            call: at(2),
            bits: 32
        }
    );
    assert_eq!(
        s.read(r32(Rdi)),
        Held::Result {
            call: at(2),
            bits: 32
        }
    );
}

#[test]
fn control_a_call_given_a_frame_address_loses_every_slot() {
    let mut p = prologue();
    p.extend([
        call(),
        mov(mem(Rbp, -0x14, 32), reg(r32(Rax))),
        lea(r64(Rsi), Rbp, -0x40),
        call(),
        mov(reg(r32(Rdi)), mem(Rbp, -0x14, 32)),
    ]);
    let s = state_after(&path(p));
    assert_eq!(s.read(r32(Rdi)), Held::Unknown(Why::Load { at: at(6) }));
    assert!(s.escaped());
    // The control: the same call given no frame address keeps the slot (it is above rsp).
    let mut p = prologue();
    p.extend([
        alu_sub_rsp(0x40),
        call(),
        mov(mem(Rbp, -0x14, 32), reg(r32(Rax))),
        mov(reg(r64(Rsi)), imm(0)),
        call(),
        mov(reg(r32(Rdi)), mem(Rbp, -0x14, 32)),
    ]);
    let s = state_after(&path(p));
    assert_eq!(
        s.read(r32(Rdi)),
        Held::Result {
            call: at(3),
            bits: 32
        }
    );
    assert!(!s.escaped());
}

fn alu_sub_rsp(by: i64) -> Op {
    Op::Alu {
        op: Alu::Sub,
        dst: reg(r64(Rsp)),
        src: imm(by),
    }
}

#[test]
fn once_escaped_every_later_call_loses_every_slot() {
    let p = vec![
        alu_sub_rsp(0x20),
        lea(r64(Rax), Rsp, 0x10),
        mov(mem(Rbx, 0, 64), reg(r64(Rax))),
        mov(mem(Rsp, 8, 32), imm(3)),
        call(),
    ];
    let s = state_after(&path(p.clone()));
    assert!(s.escaped());
    assert_eq!(s.slots(), vec![]);
    // The control: the frame's address kept in a register only, the slot above rsp stays.
    let kept = vec![
        alu_sub_rsp(0x20),
        lea(r64(Rbx), Rsp, 0x10),
        mov(mem(Rsp, 8, 32), imm(3)),
        call(),
    ];
    let s = state_after(&path(kept));
    assert!(!s.escaped());
    assert_eq!(s.slots(), vec![(-0x18, 4, konst(3, 32))]);
}

#[test]
fn a_call_writes_below_rsp() {
    // A slot below rsp (the red zone) is the call's.
    let p = vec![mov(mem(Rsp, -8, 64), imm(1)), call()];
    assert_eq!(state_after(&path(p)).slots(), vec![]);
    // The control: at rsp and above, it is kept.
    let p = vec![mov(mem(Rsp, 0, 64), imm(1)), call()];
    assert_eq!(state_after(&path(p)).slots(), vec![(0, 8, konst(1, 64))]);
}

#[test]
fn a_partial_overwrite_loses_the_slot() {
    let p = vec![mov(mem(Rsp, 8, 32), imm(1)), mov(mem(Rsp, 9, 16), imm(0))];
    let s = state_after(&path(p));
    assert_eq!(s.slot(8, 4, 0x77), Held::Unknown(Why::Load { at: 0x77 }));
    assert_eq!(s.slots(), vec![(9, 2, konst(0, 16))]);
    // The control: a store beside it keeps it.
    let p = vec![mov(mem(Rsp, 8, 32), imm(1)), mov(mem(Rsp, 12, 16), imm(0))];
    assert_eq!(state_after(&path(p)).slot(8, 4, 0x77), konst(1, 32));
}

#[test]
fn a_vector_store_loses_what_it_covers() {
    let p = vec![
        mov(mem(Rsp, 8, 64), imm(0)),
        mov(mem(Rsp, 0x18, 64), imm(2)),
        write(on(Rsp, 0), 16, vec![]),
    ];
    let s = state_after(&path(p));
    assert_eq!(s.slot(8, 8, 0x77), Held::Unknown(Why::Load { at: 0x77 }));
    // The control: past its 16 bytes, kept.
    assert_eq!(s.slot(0x18, 8, 0x77), konst(2, 64));
}

#[test]
fn a_string_store_loses_everything_above_it() {
    let p = vec![
        mov(mem(Rsp, -0x10, 64), imm(1)),
        mov(mem(Rsp, 0x40, 64), imm(2)),
        lea(r64(Rdi), Rsp, 0),
        write(on(Rdi, 0), 0, vec![Rdi, Rcx]),
    ];
    let s = state_after(&path(p));
    assert_eq!(s.slot(0x40, 8, 0x77), Held::Unknown(Why::Load { at: 0x77 }));
    // The control: below where it starts, kept.
    assert_eq!(s.slot(-0x10, 8, 0x77), konst(1, 64));
    assert_eq!(s.read(r64(Rdi)), Held::Unknown(Why::Other { at: at(3) }));
}

#[test]
fn an_unknown_store_keeps_the_frame() {
    let p = vec![
        mov(mem(Rsp, 8, 32), imm(1)),
        mov(reg(r64(Rax)), mem(Rdi, 0, 64)),
        mov(mem(Rax, 0, 32), imm(5)),
    ];
    assert_eq!(state_after(&path(p)).slot(8, 4, 0x77), konst(1, 32));
    // The control: once the frame has escaped, the same store may write it.
    let p = vec![
        lea(r64(Rcx), Rsp, 8),
        mov(mem(Rbx, 0, 64), reg(r64(Rcx))),
        mov(mem(Rsp, 8, 32), imm(1)),
        mov(reg(r64(Rax)), mem(Rdi, 0, 64)),
        mov(mem(Rax, 0, 32), imm(5)),
    ];
    assert_eq!(
        state_after(&path(p)).slot(8, 4, 0x77),
        Held::Unknown(Why::Load { at: 0x77 })
    );
}

#[test]
fn a_store_in_the_frame_at_an_unknown_offset_loses_every_slot() {
    let indexed = Operand::Mem {
        addr: Addr {
            base: Some(Base::Gpr(Rsp)),
            index: Some((Rcx, 4)),
            disp: 0x10,
        },
        bits: 32,
    };
    let p = vec![mov(mem(Rsp, 8, 32), imm(1)), mov(indexed, imm(0))];
    assert_eq!(state_after(&path(p)).slots(), vec![]);
    // The control: a store at a known offset beside it.
    let p = vec![
        mov(mem(Rsp, 8, 32), imm(1)),
        mov(mem(Rsp, 0x10, 32), imm(0)),
    ];
    assert_eq!(state_after(&path(p)).slots().len(), 2);
}

#[test]
fn a_slot_modified_in_place_is_recomputed() {
    let p = vec![
        mov(mem(Rsp, 8, 32), imm(1)),
        Op::Alu {
            op: Alu::Add,
            dst: mem(Rsp, 8, 32),
            src: imm(4),
        },
        Op::Unary {
            op: Unary::Inc,
            dst: mem(Rsp, 8, 32),
        },
    ];
    assert_eq!(state_after(&path(p)).slot(8, 4, 0x77), konst(6, 32));
    // The control: modified by what is not known, it is computed.
    let p = vec![
        mov(mem(Rsp, 8, 32), imm(1)),
        Op::Alu {
            op: Alu::Add,
            dst: mem(Rsp, 8, 32),
            src: reg(r32(Rdi)),
        },
    ];
    assert_eq!(
        state_after(&path(p)).slot(8, 4, 0x77),
        Held::Unknown(Why::Computed { at: at(1) })
    );
}

#[test]
fn leave_restores_rbp_and_rsp() {
    let mut p = prologue();
    p.extend([push(Rbx), pop(Rbx), Op::Leave]);
    let s = state_after(&path(p));
    assert_eq!(s.read(r64(Rbp)), Held::Unknown(Why::Entry));
    assert_eq!(s.read(r64(Rsp)), Held::Frame { offset: 0 });
    // The control: rbp's saved slot overwritten before the leave.
    let mut p = prologue();
    p.extend([mov(mem(Rbp, 0, 64), imm(7)), Op::Leave]);
    assert_eq!(state_after(&path(p)).read(r64(Rbp)), konst(7, 64));
}
