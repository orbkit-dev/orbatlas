// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The constant a return path leaves in rax (ATL-86), over paths built here in the form of
//! `atlas_probe::values`. Each rule is held on several paths, each with a control: the same path
//! with the constant taken away (an argument, a call, a load in its place).

use atlas_probe::values::returned::{returned_constant, NoConstant, Returned};
use atlas_probe::values::{Addr, Alu, Base, Cond, Gpr, Op, Operand, Reg, Step, Unary};

use Gpr::{Rax, Rbx, Rcx, Rdi, Rdx, Rsp, R12, R8};

/// The address of a path's `i`th instruction: irregular steps, as instructions' lengths are.
fn at(i: usize) -> u64 {
    0x4a10 + 3 * i as u64 + (i as u64 % 2)
}

fn path(ops: Vec<Op>) -> Vec<Step> {
    ops.into_iter()
        .enumerate()
        .map(|(i, op)| Step { at: at(i), op })
        .collect()
}

fn constant(ops: Vec<Op>) -> Returned {
    let p = path(ops);
    returned_constant(&p).unwrap_or_else(|e| panic!("a constant is returned by {p:?}: {e:?}"))
}

fn none(ops: Vec<Op>) -> NoConstant {
    let p = path(ops);
    match returned_constant(&p) {
        Ok(r) => panic!("no constant is returned by {p:?}, yet {r:?}"),
        Err(e) => e,
    }
}

fn reg(r: Reg) -> Operand {
    Operand::Reg(r)
}
fn imm(v: i64) -> Operand {
    Operand::Imm(v)
}
fn mem(base: Gpr, disp: i64, bits: u8) -> Operand {
    Operand::Mem {
        addr: Addr {
            base: Some(Base::Gpr(base)),
            index: None,
            disp,
        },
        bits,
    }
}
fn mov(dst: Reg, src: Operand) -> Op {
    Op::Mov { dst: reg(dst), src }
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
fn lea(dst: Reg, base: Option<Base>, index: Option<(Gpr, u8)>, disp: i64) -> Op {
    Op::Lea {
        dst,
        addr: Addr { base, index, disp },
    }
}
fn call() -> Op {
    Op::Call {
        target: Some(0x9000),
    }
}
fn other(writes: Vec<Gpr>) -> Op {
    Op::Other {
        writes,
        reads_flags: false,
        writes_flags: true,
    }
}

const EAX: Reg = Reg::r32(Rax);
const RAX: Reg = Reg::r64(Rax);
const AX: Reg = Reg::r16(Rax);
const AL: Reg = Reg::r8(Rax);
const ECX: Reg = Reg::r32(Rcx);
const CL: Reg = Reg::r8(Rcx);
const CX: Reg = Reg::r16(Rcx);
const EDX: Reg = Reg::r32(Rdx);
const RDX: Reg = Reg::r64(Rdx);
const EBX: Reg = Reg::r32(Rbx);
const EDI: Reg = Reg::r32(Rdi);

fn returned(at: u64, bits: u8, value: u64, signed: i64, rax: Option<u64>) -> Returned {
    Returned {
        at,
        bits,
        value,
        signed,
        rax,
    }
}

#[test]
fn mov_eax_of_an_immediate_before_ret_is_returned() {
    assert_eq!(
        constant(vec![mov(EAX, imm(5)), Op::Ret]),
        returned(at(0), 32, 5, 5, Some(5))
    );
    assert_eq!(
        constant(vec![mov(EAX, imm(0x8000_0001)), Op::Ret]),
        returned(at(0), 32, 0x8000_0001, -0x7fff_ffff, Some(0x8000_0001))
    );
}

#[test]
fn control_an_argument_moved_over_the_constant_is_no_constant() {
    assert_eq!(
        none(vec![mov(EAX, imm(5)), mov(EAX, reg(EDI)), Op::Ret]),
        NoConstant::Entry
    );
    // Nothing on the path wrote rax: what the function was entered with.
    assert_eq!(none(vec![Op::Ret]), NoConstant::Entry);
    assert_eq!(none(vec![mov(ECX, imm(1)), Op::Ret]), NoConstant::Entry);
}

#[test]
fn the_last_write_of_rax_is_the_one_returned() {
    assert_eq!(
        constant(vec![
            mov(EAX, imm(1)),
            mov(ECX, imm(7)),
            mov(EAX, imm(2)),
            Op::Ret
        ]),
        returned(at(2), 32, 2, 2, Some(2))
    );
}

#[test]
fn mov_rax_of_an_immediate_is_returned_at_64_bits() {
    assert_eq!(
        constant(vec![mov(RAX, imm(0x1_0000_0002)), Op::Ret]),
        returned(at(0), 64, 0x1_0000_0002, 0x1_0000_0002, Some(0x1_0000_0002))
    );
    assert_eq!(
        constant(vec![mov(RAX, imm(-1)), Op::Ret]),
        returned(at(0), 64, u64::MAX, -1, Some(u64::MAX))
    );
}

#[test]
fn an_immediate_counts_at_the_width_of_its_operation() {
    // 0xffff_ffff as a positive immediate, and -1 sign-extended: the same 32 bits.
    for v in [0xffff_ffff_i64, -1] {
        assert_eq!(
            constant(vec![mov(EAX, imm(v)), Op::Ret]),
            returned(at(0), 32, 0xffff_ffff, -1, Some(0xffff_ffff)),
            "{v:#x}"
        );
    }
    assert_eq!(
        constant(vec![mov(AL, imm(0x1ff)), Op::Ret]).value,
        0xff,
        "only the low 8 bits of an immediate written to al count"
    );
}

#[test]
fn xor_or_sub_of_a_register_with_itself_is_zero() {
    for (op, dst) in [
        (Alu::Xor, EAX),
        (Alu::Sub, EAX),
        (Alu::Xor, RAX),
        (Alu::Sub, RAX),
    ] {
        assert_eq!(
            constant(vec![alu(op, dst, reg(dst)), Op::Ret]),
            returned(at(0), dst.bits, 0, 0, Some(0)),
            "{op:?} {dst:?}"
        );
    }
    // Whatever eax held before: the idiom does not read it.
    assert_eq!(
        constant(vec![call(), alu(Alu::Xor, EAX, reg(EAX)), Op::Ret]),
        returned(at(1), 32, 0, 0, Some(0))
    );
}

#[test]
fn control_xor_with_another_register_reads_both() {
    assert_eq!(
        none(vec![alu(Alu::Xor, EAX, reg(ECX)), Op::Ret]),
        NoConstant::Computed { at: at(0) }
    );
    assert_eq!(
        constant(vec![
            mov(EAX, imm(5)),
            mov(ECX, imm(3)),
            alu(Alu::Xor, EAX, reg(ECX)),
            Op::Ret
        ]),
        returned(at(2), 32, 6, 6, Some(6))
    );
    // sub of another register reads both, as xor does.
    assert_eq!(
        none(vec![
            alu(Alu::Sub, EAX, reg(ECX)),
            mov(ECX, imm(1)),
            Op::Ret
        ]),
        NoConstant::Computed { at: at(0) }
    );
}

#[test]
fn or_with_all_ones_is_all_ones_whatever_was_there() {
    assert_eq!(
        constant(vec![alu(Alu::Or, EAX, imm(-1)), Op::Ret]),
        returned(at(0), 32, 0xffff_ffff, -1, Some(0xffff_ffff))
    );
    assert_eq!(
        constant(vec![call(), alu(Alu::Or, RAX, imm(-1)), Op::Ret]),
        returned(at(1), 64, u64::MAX, -1, Some(u64::MAX))
    );
    assert_eq!(
        constant(vec![alu(Alu::Or, EAX, imm(0xffff_ffff)), Op::Ret]).signed,
        -1
    );
    // And with 0 is 0, whatever was there.
    assert_eq!(
        constant(vec![alu(Alu::And, EAX, imm(0)), Op::Ret]),
        returned(at(0), 32, 0, 0, Some(0))
    );
}

#[test]
fn control_or_with_another_value_reads_the_register() {
    assert_eq!(
        none(vec![alu(Alu::Or, EAX, imm(1)), Op::Ret]),
        NoConstant::Computed { at: at(0) }
    );
    assert_eq!(
        constant(vec![mov(EAX, imm(4)), alu(Alu::Or, EAX, imm(1)), Op::Ret]),
        returned(at(1), 32, 5, 5, Some(5))
    );
    assert_eq!(
        none(vec![alu(Alu::And, EAX, imm(0xff)), Op::Ret]),
        NoConstant::Computed { at: at(0) }
    );
    // 0xffff is all ones of ax, not of eax.
    assert_eq!(
        none(vec![alu(Alu::Or, EAX, imm(0xffff)), Op::Ret]),
        NoConstant::Computed { at: at(0) }
    );
}

#[test]
fn a_32_bit_write_zeroes_the_upper_half() {
    assert_eq!(
        constant(vec![mov(RAX, imm(-1)), mov(EAX, imm(7)), Op::Ret]),
        returned(at(1), 32, 7, 7, Some(7))
    );
    assert_eq!(
        constant(vec![mov(RAX, imm(-1)), alu(Alu::Add, EAX, imm(1)), Op::Ret]),
        returned(at(1), 32, 0, 0, Some(0))
    );
    // Even over a value that is not known.
    assert_eq!(
        constant(vec![call(), mov(EAX, imm(7)), Op::Ret]).rax,
        Some(7)
    );
}

#[test]
fn control_a_narrower_write_keeps_the_bits_above_it() {
    assert_eq!(
        constant(vec![mov(RAX, imm(-1)), mov(AL, imm(7)), Op::Ret]),
        returned(at(1), 8, 7, 7, Some(0xffff_ffff_ffff_ff07))
    );
    assert_eq!(
        constant(vec![mov(RAX, imm(-1)), mov(AX, imm(7)), Op::Ret]),
        returned(at(1), 16, 7, 7, Some(0xffff_ffff_ffff_0007))
    );
}

#[test]
fn a_narrow_write_over_a_value_not_known_is_its_own_width() {
    // A bool returned after a call: al is set, the rest of rax is the callee's.
    assert_eq!(
        constant(vec![call(), mov(AL, imm(1)), Op::Ret]),
        returned(at(1), 8, 1, 1, None)
    );
    assert_eq!(
        constant(vec![mov(AX, imm(0x1234)), Op::Ret]),
        returned(at(0), 16, 0x1234, 0x1234, None)
    );
    // al over a known ax: the last write is 8 bits, 16 are known, not all 64.
    assert_eq!(
        constant(vec![mov(AX, imm(0x1234)), mov(AL, imm(0x80)), Op::Ret]),
        returned(at(1), 8, 0x80, -128, None)
    );
    // Set whole first, the narrow write leaves all 64 bits known.
    assert_eq!(
        constant(vec![alu(Alu::Xor, EAX, reg(EAX)), mov(AL, imm(1)), Op::Ret]),
        returned(at(1), 8, 1, 1, Some(1))
    );
}

#[test]
fn control_a_call_after_the_constant_takes_rax() {
    assert_eq!(
        none(vec![mov(AL, imm(1)), call(), Op::Ret]),
        NoConstant::Call { at: at(1) }
    );
    assert_eq!(
        none(vec![mov(EAX, imm(1)), Op::Call { target: None }, Op::Ret]),
        NoConstant::Call { at: at(1) }
    );
    // A narrow write of a value not known makes the whole register not known.
    assert_eq!(
        none(vec![
            alu(Alu::Xor, EAX, reg(EAX)),
            mov(AL, mem(Rdi, 0, 8)),
            Op::Ret
        ]),
        NoConstant::Load { at: at(1) }
    );
}

#[test]
fn a_constant_moved_from_another_register_is_returned() {
    assert_eq!(
        constant(vec![mov(ECX, imm(9)), mov(EAX, reg(ECX)), Op::Ret]),
        returned(at(1), 32, 9, 9, Some(9))
    );
    assert_eq!(
        constant(vec![
            mov(RDX, imm(0x1_0000_0003)),
            mov(EAX, reg(EDX)),
            Op::Ret
        ]),
        returned(at(1), 32, 3, 3, Some(3))
    );
    assert_eq!(
        constant(vec![
            mov(Reg::r64(R8), imm(-2)),
            mov(RAX, reg(Reg::r64(R8))),
            Op::Ret
        ]),
        returned(at(1), 64, u64::MAX - 1, -2, Some(u64::MAX - 1))
    );
}

#[test]
fn control_a_call_overwrites_the_caller_saved_registers_only() {
    assert_eq!(
        none(vec![mov(ECX, imm(9)), call(), mov(EAX, reg(ECX)), Op::Ret]),
        NoConstant::Call { at: at(1) }
    );
    assert_eq!(
        constant(vec![mov(EBX, imm(9)), call(), mov(EAX, reg(EBX)), Op::Ret]),
        returned(at(2), 32, 9, 9, Some(9))
    );
    assert_eq!(
        constant(vec![
            mov(Reg::r32(R12), imm(4)),
            call(),
            mov(EAX, reg(Reg::r32(R12))),
            Op::Ret
        ])
        .value,
        4
    );
}

#[test]
fn a_load_from_memory_is_no_constant() {
    assert_eq!(
        none(vec![mov(EAX, mem(Rdi, 8, 32)), Op::Ret]),
        NoConstant::Load { at: at(0) }
    );
    assert_eq!(
        none(vec![
            Op::Movzx {
                dst: EAX,
                src: mem(Rdi, 0, 8)
            },
            Op::Ret
        ]),
        NoConstant::Load { at: at(0) }
    );
    assert_eq!(
        none(vec![
            mov(EAX, imm(1)),
            alu(Alu::Add, EAX, mem(Rsp, 8, 32)),
            Op::Ret
        ]),
        NoConstant::Load { at: at(1) }
    );
    // A copy carries the reason of what it copied.
    assert_eq!(
        none(vec![mov(ECX, mem(Rdi, 0, 32)), mov(EAX, reg(ECX)), Op::Ret]),
        NoConstant::Load { at: at(0) }
    );
}

#[test]
fn control_a_store_writes_no_register() {
    assert_eq!(
        constant(vec![
            mov(EAX, imm(3)),
            Op::Mov {
                dst: mem(Rsp, 8, 32),
                src: reg(ECX)
            },
            Op::Alu {
                op: Alu::Add,
                dst: mem(Rsp, 8, 32),
                src: imm(1)
            },
            Op::Unary {
                op: Unary::Inc,
                dst: mem(Rsp, 8, 32)
            },
            Op::Ret
        ]),
        returned(at(0), 32, 3, 3, Some(3))
    );
}

#[test]
fn lea_of_a_constant_address_is_a_constant() {
    assert_eq!(
        constant(vec![lea(EAX, None, None, 5), Op::Ret]),
        returned(at(0), 32, 5, 5, Some(5))
    );
    assert_eq!(
        constant(vec![
            mov(ECX, imm(1)),
            lea(EAX, Some(Base::Gpr(Rcx)), None, 4),
            Op::Ret
        ]),
        returned(at(1), 32, 5, 5, Some(5))
    );
    assert_eq!(
        constant(vec![
            mov(ECX, imm(1)),
            mov(EDX, imm(3)),
            lea(Reg::r64(Rax), Some(Base::Gpr(Rcx)), Some((Rdx, 4)), -2),
            Op::Ret
        ]),
        returned(at(2), 64, 11, 11, Some(11))
    );
    assert_eq!(
        constant(vec![lea(EAX, None, None, -1), Op::Ret]),
        returned(at(0), 32, 0xffff_ffff, -1, Some(0xffff_ffff))
    );
}

#[test]
fn control_lea_of_an_address_not_known_or_of_the_image_is_none() {
    assert_eq!(
        none(vec![lea(EAX, Some(Base::Gpr(Rdi)), None, 1), Op::Ret]),
        NoConstant::Computed { at: at(0) }
    );
    assert_eq!(
        none(vec![
            mov(ECX, imm(1)),
            lea(EAX, Some(Base::Gpr(Rcx)), Some((Rdi, 8)), 0),
            Op::Ret
        ]),
        NoConstant::Computed { at: at(1) }
    );
    assert_eq!(
        none(vec![lea(RAX, Some(Base::Rip), None, 0x3c090), Op::Ret]),
        NoConstant::Address { at: at(0) }
    );
}

#[test]
fn sign_and_zero_extension_of_a_constant() {
    // cl is -2; the rest of rcx is the function's entry.
    let cl = mov(CL, imm(-2));
    assert_eq!(
        constant(vec![
            cl.clone(),
            Op::Movsx {
                dst: EAX,
                src: reg(CL)
            },
            Op::Ret
        ]),
        returned(at(1), 32, 0xffff_fffe, -2, Some(0xffff_fffe))
    );
    assert_eq!(
        constant(vec![
            cl.clone(),
            Op::Movzx {
                dst: EAX,
                src: reg(CL)
            },
            Op::Ret
        ]),
        returned(at(1), 32, 0xfe, 0xfe, Some(0xfe))
    );
    assert_eq!(
        constant(vec![
            cl,
            Op::Movsx {
                dst: RAX,
                src: reg(CL)
            },
            Op::Ret
        ]),
        returned(at(1), 64, u64::MAX - 1, -2, Some(u64::MAX - 1))
    );
    // cdqe, as movsx rax, eax.
    assert_eq!(
        constant(vec![
            mov(EAX, imm(-1)),
            Op::Movsx {
                dst: RAX,
                src: reg(EAX)
            },
            Op::Ret
        ]),
        returned(at(1), 64, u64::MAX, -1, Some(u64::MAX))
    );
    // A bool zero-extended: movzx eax, al.
    assert_eq!(
        constant(vec![
            call(),
            mov(AL, imm(1)),
            Op::Movzx {
                dst: EAX,
                src: reg(AL)
            },
            Op::Ret
        ]),
        returned(at(2), 32, 1, 1, Some(1))
    );
}

#[test]
fn control_extending_more_than_was_set_reads_the_entry() {
    // Only cl was set: cx's upper byte is what the function was entered with.
    assert_eq!(
        none(vec![
            mov(CL, imm(-2)),
            Op::Movsx {
                dst: EAX,
                src: reg(CX)
            },
            Op::Ret
        ]),
        NoConstant::Entry
    );
    assert_eq!(
        none(vec![mov(CL, imm(5)), mov(EAX, reg(ECX)), Op::Ret]),
        NoConstant::Entry
    );
    // After a call, the same read carries the call's reason.
    assert_eq!(
        none(vec![call(), mov(CL, imm(5)), mov(EAX, reg(ECX)), Op::Ret]),
        NoConstant::Call { at: at(0) }
    );
}

#[test]
fn arithmetic_on_constants_is_followed() {
    assert_eq!(
        constant(vec![mov(EAX, imm(1)), alu(Alu::Add, EAX, imm(2)), Op::Ret]),
        returned(at(1), 32, 3, 3, Some(3))
    );
    assert_eq!(
        constant(vec![
            alu(Alu::Xor, EAX, reg(EAX)),
            alu(Alu::Sub, EAX, imm(1)),
            Op::Ret
        ]),
        returned(at(1), 32, 0xffff_ffff, -1, Some(0xffff_ffff))
    );
    assert_eq!(
        constant(vec![
            mov(EAX, imm(0x0f0f)),
            alu(Alu::And, EAX, imm(0xff)),
            Op::Ret
        ])
        .value,
        0x0f
    );
    assert_eq!(
        constant(vec![mov(EAX, imm(5)), unary(Unary::Neg, EAX), Op::Ret]),
        returned(at(1), 32, 0xffff_fffb, -5, Some(0xffff_fffb))
    );
    assert_eq!(
        constant(vec![mov(EAX, imm(5)), unary(Unary::Inc, EAX), Op::Ret]).value,
        6
    );
    assert_eq!(
        constant(vec![
            alu(Alu::Xor, EAX, reg(EAX)),
            unary(Unary::Dec, EAX),
            Op::Ret
        ])
        .signed,
        -1
    );
    assert_eq!(
        constant(vec![mov(EAX, imm(0)), unary(Unary::Not, EAX), Op::Ret]).value,
        0xffff_ffff
    );
    assert_eq!(
        constant(vec![mov(AL, imm(0xff)), unary(Unary::Inc, AL), Op::Ret]),
        returned(at(1), 8, 0, 0, None)
    );
}

#[test]
fn control_arithmetic_on_a_value_not_known_is_none() {
    assert_eq!(
        none(vec![alu(Alu::Add, EAX, imm(2)), Op::Ret]),
        NoConstant::Computed { at: at(0) }
    );
    assert_eq!(
        none(vec![call(), alu(Alu::Add, EAX, imm(2)), Op::Ret]),
        NoConstant::Computed { at: at(1) }
    );
    assert_eq!(
        none(vec![
            mov(EAX, imm(2)),
            alu(Alu::Add, EAX, reg(EDI)),
            Op::Ret
        ]),
        NoConstant::Computed { at: at(1) }
    );
    assert_eq!(
        none(vec![unary(Unary::Neg, EAX), Op::Ret]),
        NoConstant::Computed { at: at(0) }
    );
}

#[test]
fn an_instruction_the_form_does_not_follow_makes_what_it_writes_unknown() {
    assert_eq!(
        none(vec![
            alu(Alu::Xor, EAX, reg(EAX)),
            Op::Cmp {
                a: reg(EDI),
                b: imm(3)
            },
            Op::Other {
                writes: vec![Rax],
                reads_flags: true,
                writes_flags: false
            },
            Op::Ret
        ]),
        NoConstant::Other { at: at(2) }
    );
    assert_eq!(
        none(vec![
            mov(ECX, imm(1)),
            other(vec![Rcx, Rdx]),
            mov(EAX, reg(ECX)),
            Op::Ret
        ]),
        NoConstant::Other { at: at(1) }
    );
}

#[test]
fn control_an_instruction_that_writes_other_registers_leaves_rax() {
    assert_eq!(
        constant(vec![mov(EAX, imm(3)), other(vec![Rcx, Rsp]), Op::Ret]),
        returned(at(0), 32, 3, 3, Some(3))
    );
}

#[test]
fn compares_and_jumps_on_the_path_change_no_register() {
    assert_eq!(
        constant(vec![
            mov(EAX, imm(4)),
            Op::Cmp {
                a: reg(EAX),
                b: imm(1)
            },
            Op::Jcc {
                cond: Cond::Ne,
                target: 0x5000
            },
            Op::Test {
                a: reg(EAX),
                b: reg(EAX)
            },
            Op::Jmp {
                target: Some(0x5100)
            },
            Op::Ret
        ]),
        returned(at(0), 32, 4, 4, Some(4))
    );
}

#[test]
fn the_path_ends_at_its_first_ret() {
    assert_eq!(
        constant(vec![mov(EAX, imm(1)), Op::Ret, mov(EAX, imm(2)), Op::Ret]),
        returned(at(0), 32, 1, 1, Some(1))
    );
    // Control: a path with no ret has no return.
    assert_eq!(none(vec![mov(EAX, imm(1))]), NoConstant::NoRet);
    assert_eq!(none(vec![]), NoConstant::NoRet);
    assert_eq!(
        none(vec![mov(EAX, imm(1)), Op::Jmp { target: None }]),
        NoConstant::NoRet
    );
}

/// ATL-88.6: `pop rax` writes rax, so it leaves no constant, as the `Other` it was; `leave` and a
/// memory write that writes rax (`xchg [rdi], eax`) too. The control: `push rax`, `leave` and a
/// memory write that writes no general register leave the constant set before them.
#[test]
fn pop_rax_makes_rax_not_a_constant() {
    assert_eq!(
        none(vec![mov(EAX, imm(5)), Op::Pop { dst: reg(RAX) }, Op::Ret]),
        NoConstant::Other { at: at(1) }
    );
    assert_eq!(
        none(vec![
            mov(EAX, imm(5)),
            Op::Write {
                addr: None,
                bytes: 4,
                writes: vec![Rax],
                reads_flags: false,
                writes_flags: false,
            },
            Op::Ret
        ]),
        NoConstant::Other { at: at(1) }
    );
    // The control: none of these writes rax.
    assert_eq!(
        constant(vec![
            mov(EAX, imm(5)),
            Op::Push { src: reg(RAX) },
            Op::Pop { dst: reg(RDX) },
            Op::Leave,
            Op::Write {
                addr: Some(Addr {
                    base: Some(Base::Gpr(Rsp)),
                    index: None,
                    disp: 0x10,
                }),
                bytes: 16,
                writes: vec![],
                reads_flags: false,
                writes_flags: false,
            },
            Op::Ret
        ]),
        returned(at(0), 32, 5, 5, Some(5))
    );
    // `pop rdx` took rdx, and `leave` rbp: what they held is gone.
    assert_eq!(
        none(vec![
            mov(EDX, imm(5)),
            Op::Pop { dst: reg(RDX) },
            mov(EAX, reg(EDX)),
            Op::Ret
        ]),
        NoConstant::Other { at: at(1) }
    );
    assert_eq!(
        none(vec![
            mov(Reg::r64(Gpr::Rbp), imm(5)),
            Op::Leave,
            mov(RAX, reg(Reg::r64(Gpr::Rbp))),
            Op::Ret
        ]),
        NoConstant::Other { at: at(1) }
    );
}
