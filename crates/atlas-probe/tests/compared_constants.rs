// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The constants a caller compares a callee's result with (ATL-86), over paths after a call site
//! built here in the form of `atlas_probe::values`. As a dialog's caller loops while the status
//! is 1 (`call; cmp eax, 1; je`). Each rule is held on several paths, each with a control: the
//! same compare of a register that does not hold the result, or with no jump reading it.

use atlas_probe::values::compared::{compared_constants, Branch, Compared, Compares, End};
use atlas_probe::values::{Addr, Alu, Base, Cond, Gpr, Op, Operand, Reg, Step, Unary};

use Gpr::{Rax, Rbx, Rcx, Rdi, Rdx, Rsp};

/// The address of a path's `i`th instruction: irregular steps, as instructions' lengths are.
fn at(i: usize) -> u64 {
    0x7c20 + 4 * i as u64 + (i as u64 % 3)
}

fn path(ops: Vec<Op>) -> Vec<Step> {
    ops.into_iter()
        .enumerate()
        .map(|(i, op)| Step { at: at(i), op })
        .collect()
}

fn compares(ops: Vec<Op>) -> Compares {
    compared_constants(&path(ops))
}

fn reg(r: Reg) -> Operand {
    Operand::Reg(r)
}
fn imm(v: i64) -> Operand {
    Operand::Imm(v)
}
fn mem(base: Gpr, index: Option<(Gpr, u8)>, disp: i64, bits: u8) -> Operand {
    Operand::Mem {
        addr: Addr {
            base: Some(Base::Gpr(base)),
            index,
            disp,
        },
        bits,
    }
}
fn mov(dst: Reg, src: Operand) -> Op {
    Op::Mov { dst: reg(dst), src }
}
fn cmp(a: Reg, v: i64) -> Op {
    Op::Cmp {
        a: reg(a),
        b: imm(v),
    }
}
fn test(a: Reg, b: Reg) -> Op {
    Op::Test {
        a: reg(a),
        b: reg(b),
    }
}
fn alu(op: Alu, dst: Reg, src: Operand) -> Op {
    Op::Alu {
        op,
        dst: reg(dst),
        src,
    }
}
fn unary(op: Unary, dst: Reg) -> Op {
    Op::Unary { op, dst: reg(dst) }
}
fn jcc(cond: Cond, target: u64) -> Op {
    Op::Jcc { cond, target }
}
fn call() -> Op {
    Op::Call {
        target: Some(0x9000),
    }
}

const EAX: Reg = Reg::r32(Rax);
const RAX: Reg = Reg::r64(Rax);
const AL: Reg = Reg::r8(Rax);
const ECX: Reg = Reg::r32(Rcx);
const RCX: Reg = Reg::r64(Rcx);
const EDX: Reg = Reg::r32(Rdx);
const EBX: Reg = Reg::r32(Rbx);
const RBX: Reg = Reg::r64(Rbx);

/// A compare at the `i`th instruction whose flags the `j`th, a jump, reads.
fn compared(
    i: usize,
    reg: Reg,
    value: u64,
    signed: i64,
    offset: u64,
    jump: Option<(usize, Cond, u64)>,
) -> Compared {
    Compared {
        at: at(i),
        reg,
        value,
        signed,
        offset,
        jcc: jump.map(|(j, cond, target)| Branch {
            at: at(j),
            cond,
            target,
        }),
    }
}

#[test]
fn cmp_of_the_result_with_an_immediate_and_its_jump() {
    // The loop while the status is 1.
    assert_eq!(
        compares(vec![cmp(EAX, 1), jcc(Cond::E, 0x7b00)]),
        Compares {
            compared: vec![compared(0, EAX, 1, 1, 0, Some((1, Cond::E, 0x7b00)))],
            end: End::PathEnds,
        }
    );
}

#[test]
fn every_compare_of_a_chain_is_collected_in_order() {
    let c = compares(vec![
        cmp(EAX, 1),
        jcc(Cond::E, 0x8000),
        cmp(EAX, 2),
        jcc(Cond::E, 0x8100),
        cmp(EAX, -1),
        jcc(Cond::Ne, 0x8200),
        mov(EAX, imm(0)),
    ]);
    assert_eq!(
        c,
        Compares {
            compared: vec![
                compared(0, EAX, 1, 1, 0, Some((1, Cond::E, 0x8000))),
                compared(2, EAX, 2, 2, 0, Some((3, Cond::E, 0x8100))),
                compared(4, EAX, 0xffff_ffff, -1, 0, Some((5, Cond::Ne, 0x8200))),
            ],
            end: End::Overwritten { at: at(6) },
        }
    );
}

#[test]
fn a_compare_is_at_the_width_its_register_is_named() {
    let c = compares(vec![cmp(AL, 0xff), cmp(RAX, -1), cmp(EAX, 0x1_0000_0005)]);
    assert_eq!(
        c.compared,
        vec![
            compared(0, AL, 0xff, -1, 0, None),
            compared(1, RAX, u64::MAX, -1, 0, None),
            compared(2, EAX, 5, 5, 0, None),
        ]
    );
}

#[test]
fn test_of_the_result_with_itself_is_a_compare_with_zero() {
    let c = compares(vec![
        test(EAX, EAX),
        jcc(Cond::Ne, 0x8300),
        test(AL, AL),
        jcc(Cond::E, 0x8400),
    ]);
    assert_eq!(
        c.compared,
        vec![
            compared(0, EAX, 0, 0, 0, Some((1, Cond::Ne, 0x8300))),
            compared(2, AL, 0, 0, 0, Some((3, Cond::E, 0x8400))),
        ]
    );
}

#[test]
fn control_a_test_with_a_mask_or_another_register_is_no_compare() {
    let c = compares(vec![
        Op::Test {
            a: reg(EAX),
            b: imm(4),
        },
        jcc(Cond::E, 0x8500),
        test(EAX, ECX),
        jcc(Cond::E, 0x8600),
        test(ECX, ECX),
        jcc(Cond::E, 0x8700),
    ]);
    assert_eq!(c.compared, vec![]);
    assert_eq!(c.end, End::PathEnds);
}

#[test]
fn a_register_the_result_is_moved_into_is_compared_too() {
    let c = compares(vec![
        mov(EBX, reg(EAX)),
        alu(Alu::Xor, EAX, reg(EAX)),
        cmp(EBX, 3),
        jcc(Cond::L, 0x8800),
        mov(RCX, reg(RBX)),
        mov(EBX, imm(0)),
        cmp(RCX, 9),
        mov(Reg::r32(Rcx), imm(5)),
        cmp(ECX, 7),
    ]);
    assert_eq!(
        c,
        Compares {
            compared: vec![
                compared(2, EBX, 3, 3, 0, Some((3, Cond::L, 0x8800))),
                compared(6, RCX, 9, 9, 0, None),
            ],
            end: End::Overwritten { at: at(7) },
        }
    );
    // movzx of the result is a copy of it.
    let c = compares(vec![
        Op::Movzx {
            dst: ECX,
            src: reg(AL),
        },
        mov(EAX, imm(0)),
        cmp(ECX, 1),
    ]);
    assert_eq!(c.compared, vec![compared(2, ECX, 1, 1, 0, None)]);
}

#[test]
fn control_a_register_that_never_held_the_result_is_not_compared() {
    let c = compares(vec![
        mov(ECX, reg(EDX)),
        cmp(ECX, 3),
        cmp(EDX, 4),
        Op::Cmp {
            a: reg(EAX),
            b: reg(ECX),
        },
        Op::Cmp {
            a: mem(Rsp, None, 8, 32),
            b: reg(EAX),
        },
        Op::Cmp {
            a: reg(ECX),
            b: reg(EAX),
        },
    ]);
    assert_eq!(c.compared, vec![]);
    assert_eq!(c.end, End::PathEnds);
}

#[test]
fn sub_and_dec_before_a_jump_are_compares() {
    let c = compares(vec![
        unary(Unary::Dec, EAX),
        jcc(Cond::E, 0x9100),
        unary(Unary::Dec, EAX),
        jcc(Cond::E, 0x9200),
        alu(Alu::Sub, EAX, imm(3)),
        jcc(Cond::E, 0x9300),
    ]);
    assert_eq!(
        c.compared,
        vec![
            compared(0, EAX, 1, 1, 0, Some((1, Cond::E, 0x9100))),
            compared(2, EAX, 2, 2, 1, Some((3, Cond::E, 0x9200))),
            compared(4, EAX, 5, 5, 2, Some((5, Cond::E, 0x9300))),
        ]
    );
    // add and inc take off a negative amount.
    let c = compares(vec![
        alu(Alu::Add, EAX, imm(-1)),
        jcc(Cond::E, 0x9400),
        unary(Unary::Inc, EAX),
        unary(Unary::Inc, EAX),
        jcc(Cond::Ne, 0x9500),
    ]);
    assert_eq!(
        c.compared,
        vec![
            compared(0, EAX, 1, 1, 0, Some((1, Cond::E, 0x9400))),
            compared(3, EAX, 0xffff_ffff, -1, 0, Some((4, Cond::Ne, 0x9500))),
        ]
    );
}

#[test]
fn control_sub_or_dec_with_no_jump_reading_it_is_no_compare() {
    // The cmp after it is the compare, with what the sub took off.
    let c = compares(vec![
        alu(Alu::Sub, EAX, imm(3)),
        cmp(EAX, 1),
        jcc(Cond::E, 0x9600),
    ]);
    assert_eq!(
        c.compared,
        vec![compared(1, EAX, 4, 4, 3, Some((2, Cond::E, 0x9600)))]
    );
    // A sub whose flags nothing reads, and a dec whose flags an instruction other than a jump
    // reads.
    let c = compares(vec![
        unary(Unary::Dec, EAX),
        mov(ECX, imm(1)),
        alu(Alu::Sub, EAX, imm(2)),
        Op::Other {
            writes: vec![Rcx],
            reads_flags: true,
            writes_flags: false,
        },
        jcc(Cond::E, 0x9700),
    ]);
    assert_eq!(c.compared, vec![]);
    assert_eq!(c.end, End::PathEnds);
}

#[test]
fn what_was_taken_off_a_copy_is_carried_with_it() {
    let c = compares(vec![
        unary(Unary::Dec, EAX),
        mov(ECX, reg(EAX)),
        mov(EAX, imm(0)),
        cmp(ECX, 4),
        jcc(Cond::E, 0x9800),
    ]);
    assert_eq!(
        c.compared,
        vec![compared(3, ECX, 5, 5, 1, Some((4, Cond::E, 0x9800)))]
    );
}

#[test]
fn the_jump_is_the_next_instruction_that_reads_or_writes_the_flags() {
    // Moves, lea and a direct jmp leave the flags; the jump after them reads the cmp's.
    let c = compares(vec![
        cmp(EAX, 1),
        mov(ECX, imm(2)),
        Op::Lea {
            dst: EDX,
            addr: Addr {
                base: Some(Base::Gpr(Rdi)),
                index: None,
                disp: 8,
            },
        },
        Op::Jmp {
            target: Some(0x9900),
        },
        unary(Unary::Not, ECX),
        jcc(Cond::G, 0x9a00),
    ]);
    assert_eq!(
        c.compared,
        vec![compared(0, EAX, 1, 1, 0, Some((5, Cond::G, 0x9a00)))]
    );
    // The overwrite of the result after the compare stops reading it, not the jump's.
    let c = compares(vec![cmp(EAX, 1), mov(EAX, imm(0)), jcc(Cond::E, 0x9b00)]);
    assert_eq!(
        c,
        Compares {
            compared: vec![compared(0, EAX, 1, 1, 0, Some((2, Cond::E, 0x9b00)))],
            end: End::Overwritten { at: at(1) },
        }
    );
}

#[test]
fn control_flags_read_or_written_by_another_instruction_first_leave_no_jump() {
    let setz = Op::Other {
        writes: vec![Rcx],
        reads_flags: true,
        writes_flags: false,
    };
    for between in [
        setz,
        alu(Alu::Add, ECX, imm(1)),
        unary(Unary::Inc, ECX),
        Op::Other {
            writes: vec![Rdx],
            reads_flags: false,
            writes_flags: true,
        },
        cmp(ECX, 2),
    ] {
        let c = compares(vec![cmp(EAX, 1), between.clone(), jcc(Cond::E, 0x9c00)]);
        assert_eq!(c.compared[0].jcc, None, "{between:?}");
    }
    // Nothing after it, or a call or a ret before a jump.
    assert_eq!(compares(vec![cmp(EAX, 1)]).compared[0].jcc, None);
    assert_eq!(
        compares(vec![cmp(EAX, 1), call(), jcc(Cond::E, 0x9d00)]).compared[0].jcc,
        None
    );
    assert_eq!(
        compares(vec![cmp(EAX, 1), Op::Ret, jcc(Cond::E, 0x9d00)]).compared[0].jcc,
        None
    );
}

#[test]
fn a_call_stops_reading_the_result() {
    let c = compares(vec![
        mov(EBX, reg(EAX)),
        cmp(EAX, 2),
        jcc(Cond::E, 0xa000),
        call(),
        cmp(EBX, 3),
        jcc(Cond::E, 0xa100),
    ]);
    assert_eq!(
        c,
        Compares {
            compared: vec![compared(1, EAX, 2, 2, 0, Some((2, Cond::E, 0xa000)))],
            end: End::Call { at: at(3) },
        }
    );
    assert_eq!(
        compares(vec![Op::Call { target: None }, cmp(EAX, 1)]),
        Compares {
            compared: vec![],
            end: End::Call { at: at(0) },
        }
    );
}

#[test]
fn a_ret_stops_reading_the_result() {
    assert_eq!(
        compares(vec![test(EAX, EAX), Op::Ret, cmp(EAX, 1)]),
        Compares {
            compared: vec![compared(0, EAX, 0, 0, 0, None)],
            end: End::Returned { at: at(1) },
        }
    );
}

#[test]
fn a_switch_on_the_result_is_said_and_not_followed() {
    // An indirect jump through a table of addresses.
    let c = compares(vec![
        cmp(EAX, 5),
        jcc(Cond::A, 0xb000),
        Op::Jmp { target: None },
        cmp(EAX, 1),
    ]);
    assert_eq!(
        c,
        Compares {
            compared: vec![compared(0, EAX, 5, 5, 0, Some((1, Cond::A, 0xb000)))],
            end: End::Switch { at: at(2) },
        }
    );
    // A table of offsets read by the result: lea rcx, [rip + table]; movsxd rax, [rcx + rax*4].
    let c = compares(vec![
        cmp(EAX, 5),
        jcc(Cond::A, 0xb000),
        Op::Lea {
            dst: RCX,
            addr: Addr {
                base: Some(Base::Rip),
                index: None,
                disp: 0x2_0000,
            },
        },
        Op::Movsx {
            dst: RAX,
            src: mem(Rcx, Some((Rax, 4)), 0, 32),
        },
        alu(Alu::Add, RAX, reg(RCX)),
        Op::Jmp { target: None },
    ]);
    assert_eq!(c.end, End::Switch { at: at(3) });
    assert_eq!(c.compared.len(), 1);
    // A copy indexing a table, read by lea.
    let c = compares(vec![
        mov(EDX, reg(EAX)),
        mov(EAX, imm(0)),
        Op::Lea {
            dst: RCX,
            addr: Addr {
                base: Some(Base::Gpr(Rdi)),
                index: Some((Rdx, 8)),
                disp: 0,
            },
        },
    ]);
    assert_eq!(c.end, End::Switch { at: at(2) });
}

#[test]
fn control_the_result_as_a_pointer_or_another_index_is_no_switch() {
    let c = compares(vec![
        mov(ECX, mem(Rax, None, 8, 32)),
        mov(EDX, mem(Rdi, Some((Rcx, 4)), 0, 32)),
        cmp(EAX, 0),
    ]);
    assert_eq!(c.end, End::PathEnds);
    assert_eq!(c.compared, vec![compared(2, EAX, 0, 0, 0, None)]);
}

#[test]
fn the_result_overwritten_ends_reading_it() {
    let load = mov(EAX, mem(Rdi, None, 0, 32));
    let xor = alu(Alu::Xor, EAX, reg(EAX));
    let narrow = mov(AL, imm(1));
    let and = alu(Alu::And, EAX, imm(1));
    let sub_reg = alu(Alu::Sub, EAX, reg(ECX));
    let neg = unary(Unary::Neg, EAX);
    let lea = Op::Lea {
        dst: EAX,
        addr: Addr {
            base: Some(Base::Gpr(Rdi)),
            index: None,
            disp: 1,
        },
    };
    let other = Op::Other {
        writes: vec![Rdx, Rax],
        reads_flags: false,
        writes_flags: false,
    };
    for op in [load, xor, narrow, and, sub_reg, neg, lea, other] {
        let c = compares(vec![op.clone(), cmp(EAX, 1), jcc(Cond::E, 0xc000)]);
        assert_eq!(
            c,
            Compares {
                compared: vec![],
                end: End::Overwritten { at: at(0) },
            },
            "{op:?}"
        );
    }
}

#[test]
fn control_a_copy_keeps_the_result_alive_past_its_overwrite() {
    let c = compares(vec![
        mov(RBX, reg(RAX)),
        alu(Alu::Xor, EAX, reg(EAX)),
        cmp(EAX, 1),
        cmp(EBX, 7),
        jcc(Cond::Ne, 0xc100),
        mov(EBX, reg(EDX)),
    ]);
    assert_eq!(
        c,
        Compares {
            compared: vec![compared(3, EBX, 7, 7, 0, Some((4, Cond::Ne, 0xc100)))],
            end: End::Overwritten { at: at(5) },
        }
    );
    // A store of the result writes no register: it stays held.
    let c = compares(vec![
        Op::Mov {
            dst: mem(Rsp, None, 8, 32),
            src: reg(EAX),
        },
        cmp(EAX, 3),
    ]);
    assert_eq!(c.compared, vec![compared(1, EAX, 3, 3, 0, None)]);
    assert_eq!(c.end, End::PathEnds);
}

#[test]
fn nothing_after_the_call_is_no_compare() {
    assert_eq!(
        compares(vec![]),
        Compares {
            compared: vec![],
            end: End::PathEnds,
        }
    );
}

/// ATL-88.6: `pop rax` overwrites the result, as the `Other` it was, and a memory write that
/// writes the flags (`cmpxchg`) stands between a compare and its jump. The control: `push rax`
/// keeps the result, and a flag-quiet memory write (`movaps`) is looked past.
#[test]
fn pop_rax_makes_rax_not_the_result() {
    assert_eq!(
        compares(vec![
            Op::Pop { dst: reg(RAX) },
            cmp(EAX, 1),
            jcc(Cond::E, 0x10)
        ]),
        Compares {
            compared: vec![],
            end: End::Overwritten { at: at(0) },
        }
    );
    let write = |writes_flags| Op::Write {
        addr: Some(Addr {
            base: Some(Base::Gpr(Rsp)),
            index: None,
            disp: 0x10,
        }),
        bytes: 16,
        writes: vec![],
        reads_flags: false,
        writes_flags,
    };
    assert_eq!(
        compares(vec![cmp(EAX, 1), write(true), jcc(Cond::E, 0x10)]).compared,
        vec![compared(0, EAX, 1, 1, 0, None)]
    );
    // The control.
    assert_eq!(
        compares(vec![
            Op::Push { src: reg(RAX) },
            Op::Leave,
            cmp(EAX, 1),
            write(false),
            jcc(Cond::E, 0x10)
        ])
        .compared,
        vec![compared(2, EAX, 1, 1, 0, Some((4, Cond::E, 0x10)))]
    );
}
