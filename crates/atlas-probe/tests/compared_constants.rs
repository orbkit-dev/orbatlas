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

fn movzx(dst: Reg, src: Operand) -> Op {
    Op::Movzx { dst, src }
}
fn movsx(dst: Reg, src: Operand) -> Op {
    Op::Movsx { dst, src }
}

/// atl-107.58: a `movzx` or `movsx` from memory overwrites its register, as a `mov` from memory
/// does: what is compared after it is what was loaded.
#[test]
fn an_extending_load_ends_the_registers_hold_on_the_result() {
    for load in [
        movzx(EAX, mem(Rbx, None, 0x10, 8)),
        movsx(EAX, mem(Rbx, None, 0x10, 8)),
        // `movsxd rax, [rbx]`, and a load through the result itself.
        movsx(RAX, mem(Rbx, None, 0, 32)),
        movzx(EAX, mem(Rax, None, 0, 16)),
    ] {
        assert_eq!(
            compares(vec![load.clone(), cmp(EAX, 0x2f), jcc(Cond::E, 0xd000)]),
            Compares {
                compared: vec![],
                end: End::Overwritten { at: at(0) },
            },
            "{load:?}"
        );
    }
    // Of two registers holding it, the one loaded into ends, whichever it is.
    let c = compares(vec![
        mov(ECX, reg(EAX)),
        movzx(ECX, mem(Rbx, None, 0, 8)),
        cmp(ECX, 9),
        cmp(EAX, 3),
    ]);
    assert_eq!(c.compared, vec![compared(3, EAX, 3, 3, 0, None)]);
    assert_eq!(c.end, End::PathEnds);
}

/// The control: a copy of the result in another register is still followed past the load.
#[test]
fn control_a_copy_is_followed_past_an_extending_load() {
    for load in [
        movzx(EAX, mem(Rdi, None, 0, 8)),
        movsx(EAX, mem(Rdi, None, 0, 16)),
    ] {
        assert_eq!(
            compares(vec![
                mov(EBX, reg(EAX)),
                load.clone(),
                cmp(EAX, 0x2f),
                cmp(EBX, 7),
                jcc(Cond::E, 0xd100),
                movsx(EBX, mem(Rdi, None, 0, 8)),
            ]),
            Compares {
                compared: vec![compared(3, EBX, 7, 7, 0, Some((4, Cond::E, 0xd100)))],
                end: End::Overwritten { at: at(5) },
            },
            "{load:?}"
        );
    }
}

/// atl-107.58: a write of a register's low 8 or 16 bits leaves the rest what it was, so only the
/// bits written are the result (or the result with what was taken off): a compare of more of the
/// register compares something else.
#[test]
fn a_partial_write_holds_the_result_in_the_bits_it_wrote() {
    const CL: Reg = Reg::r8(Rcx);
    const DL: Reg = Reg::r8(Rdx);
    const CX: Reg = Reg::r16(Rcx);
    // `mov cl, al`: ecx's upper bits are not the result's.
    let c = compares(vec![
        mov(CL, reg(AL)),
        mov(EAX, imm(0)),
        cmp(ECX, 3),
        test(ECX, ECX),
        cmp(CX, 3),
    ]);
    assert_eq!(c.compared, vec![]);
    // `add al, 5`: eax is not the result plus 5 where the byte carries.
    let c = compares(vec![alu(Alu::Add, AL, imm(5)), cmp(EAX, 6)]);
    assert_eq!(c.compared, vec![]);
    // A wider dec of such a register is no compare either.
    let c = compares(vec![
        unary(Unary::Dec, AL),
        unary(Unary::Dec, EAX),
        jcc(Cond::E, 0xd200),
    ]);
    assert_eq!(c.compared, vec![]);

    // The controls: the bits written are followed, through a wider copy and an extension too.
    let c = compares(vec![
        mov(CL, reg(AL)),
        mov(EAX, imm(0)),
        cmp(CL, 3),
        mov(EDX, reg(ECX)),
        cmp(EDX, 4),
        cmp(DL, 5),
        movzx(EDX, reg(CL)),
        cmp(EDX, 6),
    ]);
    assert_eq!(
        c.compared,
        vec![
            compared(2, CL, 3, 3, 0, None),
            compared(5, DL, 5, 5, 0, None),
            compared(7, EDX, 6, 6, 0, None),
        ]
    );
    let c = compares(vec![alu(Alu::Add, AL, imm(5)), cmp(AL, 6)]);
    assert_eq!(c.compared, vec![compared(1, AL, 1, 1, 0xfb, None)]);
}

/// atl-107.58: arithmetic wraps at the width it was done at, whatever width the register is
/// compared at after an extension: `dec al; movzx eax, al; cmp eax, 0xff` is true of an `al` of 0.
/// The value is the result's, extended as the register's was.
#[test]
fn narrow_arithmetic_wraps_at_its_own_width_under_an_extension() {
    const AX: Reg = Reg::r16(Rax);
    let one = |ops: Vec<Op>| {
        let c = compares(ops).compared;
        assert_eq!(c.len(), 1, "{c:?}");
        (c[0].value, c[0].signed)
    };
    let zx = |r: Reg| movzx(EAX, reg(r));
    let sx = |r: Reg| movsx(EAX, reg(r));
    let (dec, inc) = (|r| unary(Unary::Dec, r), |r| unary(Unary::Inc, r));
    for (name, ops, value) in [
        ("dec al", vec![dec(AL), zx(AL), cmp(EAX, 0xff)], (0, 0)),
        ("inc al", vec![inc(AL), zx(AL), cmp(EAX, 0)], (0xff, 0xff)),
        (
            "add al",
            vec![alu(Alu::Add, AL, imm(5)), zx(AL), cmp(EAX, 1)],
            (0xfc, 0xfc),
        ),
        (
            "sub ax",
            vec![alu(Alu::Sub, AX, imm(2)), zx(AX), cmp(EAX, 0xffff)],
            (1, 1),
        ),
        ("dec al, movsx", vec![dec(AL), sx(AL), cmp(EAX, -1)], (0, 0)),
        (
            "inc al, movsx",
            vec![inc(AL), sx(AL), test(EAX, EAX)],
            (0xffff_ffff, -1),
        ),
        (
            "dec al, movsx, the sign's edge",
            vec![dec(AL), sx(AL), cmp(EAX, 0x7f)],
            (0xffff_ff80, -0x80),
        ),
        // 32-bit arithmetic zeroes the upper half: it wraps at 32 bits under a 64-bit compare.
        (
            "inc eax",
            vec![inc(EAX), test(RAX, RAX)],
            (0xffff_ffff, 0xffff_ffff),
        ),
        (
            "dec eax, cdqe",
            vec![dec(EAX), movsx(RAX, reg(EAX)), cmp(RAX, 0x7fff_ffff)],
            (0xffff_ffff_8000_0000, -0x8000_0000),
        ),
        // Arithmetic on both sides of the extension: al - 1, extended, less 2, is 0xfd.
        (
            "dec al, movzx, sub eax",
            vec![dec(AL), zx(AL), alu(Alu::Sub, EAX, imm(2)), cmp(EAX, 0xfd)],
            (0, 0),
        ),
    ] {
        assert_eq!(one(ops), value, "{name}");
    }
    // The jump that reads the arithmetic after an extension is a compare with the same rule.
    let c = compares(vec![
        inc(AL),
        zx(AL),
        alu(Alu::Sub, EAX, imm(0)),
        jcc(Cond::E, 0xd300),
    ]);
    assert_eq!(c.compared[0].value, 0xff);

    // The controls: arithmetic at the width compared, or after the extension, is what it was.
    assert_eq!(one(vec![dec(EAX), cmp(EAX, 0xff)]), (0x100, 0x100));
    assert_eq!(one(vec![dec(RAX), cmp(RAX, -1)]), (0, 0));
    assert_eq!(one(vec![zx(AL), dec(EAX), cmp(EAX, 4)]), (5, 5));
    assert_eq!(one(vec![dec(AL), zx(AL), cmp(EAX, 4)]), (5, 5));
    assert_eq!(one(vec![sx(AL), cmp(EAX, -3)]), (0xffff_fffd, -3));
}

/// atl-107.58: an extended register never equals an immediate its extension cannot give, so the
/// compare says no value of the result and none is recorded; the result stays held. The control:
/// the largest immediate it can equal.
#[test]
fn a_compare_an_extension_can_never_satisfy_is_not_recorded() {
    let dec = |r| unary(Unary::Dec, r);
    for (extend, impossible, possible) in [
        (movzx(EAX, reg(AL)), 0x100, 0xff),
        (movzx(EAX, reg(AL)), -1, 0xff),
        (movsx(EAX, reg(AL)), 0x80, 0x7f),
        (movsx(EAX, reg(AL)), 0xff, -0x80),
    ] {
        for before in [vec![], vec![dec(AL)]] {
            let ops = |v| {
                let mut ops = before.clone();
                ops.extend([extend.clone(), cmp(EAX, v), jcc(Cond::E, 0xd400)]);
                ops
            };
            let c = compares(ops(impossible));
            assert_eq!(c.compared, vec![], "{extend:?} {impossible:#x}");
            assert_eq!(c.end, End::PathEnds);
            assert_eq!(compares(ops(possible)).compared.len(), 1, "{possible:#x}");
        }
    }
    // al extended is at most 0xff: al - 1 in eax is never 0xff.
    let after = |v| {
        compares(vec![movzx(EAX, reg(AL)), dec(EAX), cmp(EAX, v)])
            .compared
            .len()
    };
    assert_eq!((after(0xff), after(0xfe), after(-1)), (0, 1, 1));
    // A 32-bit write zeroes the upper half: rax is never negative after it.
    let wide = |first: Op| compares(vec![first, cmp(RAX, -1)]).compared.len();
    assert_eq!((wide(dec(EAX)), wide(dec(RAX))), (0, 1));
}

/// atl-107.58: the rule held against the machine: over every chain of up to three narrow and wide
/// decs, incs, subs and extensions of `rax`, a value recorded makes the compare equal when the
/// chain is run from it, and where a chain ending in an extension records none, no `al` does.
#[test]
fn a_recorded_value_run_through_the_code_makes_the_compare_equal() {
    const AX: Reg = Reg::r16(Rax);
    let write = |rax: u64, r: Reg, v: u64| match r.bits {
        64 => v,
        32 => v & 0xffff_ffff,
        n => (rax & !((1 << n) - 1)) | (v & ((1 << n) - 1)),
    };
    let run = |ops: &[Op], rax: u64| {
        ops.iter().fold(rax, |rax, op| match op {
            Op::Unary { op, dst } => match (op, dst) {
                (Unary::Dec, Operand::Reg(r)) => write(rax, *r, rax.wrapping_sub(1)),
                (Unary::Inc, Operand::Reg(r)) => write(rax, *r, rax.wrapping_add(1)),
                other => panic!("{other:?}"),
            },
            Op::Alu {
                op: Alu::Sub,
                dst: Operand::Reg(r),
                src: Operand::Imm(i),
            } => write(rax, *r, rax.wrapping_sub(*i as u64)),
            Op::Movzx { dst, src } | Op::Movsx { dst, src } => {
                let Operand::Reg(s) = src else {
                    panic!("{src:?}")
                };
                let up = 64 - u32::from(s.bits);
                let v = match op {
                    Op::Movsx { .. } => (((rax << up) as i64) >> up) as u64,
                    _ => (rax << up) >> up,
                };
                write(rax, *dst, v)
            }
            other => panic!("{other:?}"),
        })
    };
    let mut steps = Vec::new();
    for r in [AL, AX, EAX, RAX] {
        steps.extend([
            unary(Unary::Dec, r),
            unary(Unary::Inc, r),
            alu(Alu::Sub, r, imm(0x7e)),
        ]);
    }
    let extensions = [
        movzx(EAX, reg(AL)),
        movsx(EAX, reg(AL)),
        movsx(AX, reg(AL)),
        movsx(EAX, reg(AX)),
        movsx(RAX, reg(EAX)),
    ];
    steps.extend(extensions.clone());
    let mut chains: Vec<Vec<Op>> = vec![vec![]];
    for from in [0, 1, 18] {
        let longest = chains[from..].to_vec();
        for c in longest {
            chains.extend(steps.iter().map(|s| [c.clone(), vec![s.clone()]].concat()));
        }
    }
    let equal = |ops: &[Op], x: u64, r: Reg, i: i64| {
        let cut = |v: u64| v << (64 - u32::from(r.bits));
        cut(run(ops, x)) == cut(i as u64)
    };
    let (mut recorded, mut none) = (0, 0);
    for ops in chains {
        for r in [AL, AX, EAX, RAX] {
            for i in [0, 1, 0x7f, 0x80, 0xff, 0x100, 0xffff, -1, -0x80] {
                let mut code = ops.clone();
                code.push(cmp(r, i));
                match compares(code).compared.last() {
                    Some(c) if c.at == at(ops.len()) => {
                        assert!(equal(&ops, c.value, r, i), "{ops:?} {r:?} {i:#x} {c:?}");
                        recorded += 1;
                    }
                    _ if r == EAX && ops.last().is_some_and(|l| extensions[..2].contains(l)) => {
                        assert!(
                            !(0..=0xff).any(|x| equal(&ops, x, r, i)),
                            "{ops:?} {r:?} {i:#x}"
                        );
                        none += 1;
                    }
                    _ => {}
                }
            }
        }
    }
    assert!(recorded > 10_000 && none > 1_000, "{recorded} {none}");
}
