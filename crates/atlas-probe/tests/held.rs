// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What each register holds along a path (ATL-88.17, the plan's K3b): `values::held` over paths
//! built here in the form. Each rule with its control: the same path with what the rule is about
//! taken away or changed.

use atlas_probe::values::held::{state_after, Held, Why};
use atlas_probe::values::returned::returned_constant;
use atlas_probe::values::{Addr, Alu, Base, Gpr, Op, Operand, Reg, Step, Unary};

use Gpr::{Rax, Rbp, Rbx, Rcx, Rdi, Rdx, Rsi, Rsp, R12};

/// The address of a path's `i`th instruction: irregular steps, as instructions' lengths are.
fn at(i: usize) -> u64 {
    0x3b20 + 4 * i as u64 + (i as u64 % 3)
}

fn path(ops: Vec<Op>) -> Vec<Step> {
    ops.into_iter()
        .enumerate()
        .map(|(i, op)| Step { at: at(i), op })
        .collect()
}

fn held(ops: Vec<Op>, r: Reg) -> Held {
    state_after(&path(ops)).read(r)
}

fn r64(g: Gpr) -> Reg {
    Reg::r64(g)
}
fn r32(g: Gpr) -> Reg {
    Reg::r32(g)
}
fn r8(g: Gpr) -> Reg {
    Reg::r8(g)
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
fn lea(dst: Reg, base: Option<Base>, index: Option<(Gpr, u8)>, disp: i64) -> Op {
    Op::Lea {
        dst,
        addr: Addr { base, index, disp },
    }
}
fn lea_rip(dst: Reg, address: u64) -> Op {
    lea(dst, Some(Base::Rip), None, address as i64)
}
fn lea_on(dst: Reg, base: Gpr, disp: i64) -> Op {
    lea(dst, Some(Base::Gpr(base)), None, disp)
}
fn call() -> Op {
    Op::Call {
        target: Some(0x9000),
    }
}
fn push(g: Gpr) -> Op {
    Op::Push { src: reg(r64(g)) }
}
fn other(writes: Vec<Gpr>) -> Op {
    Op::Other {
        writes,
        reads_flags: true,
        writes_flags: false,
    }
}
fn ret() -> Op {
    Op::Ret
}

fn konst(value: u64, known: u8) -> Held {
    Held::Const { value, known }
}

#[test]
fn a_rip_relative_lea_is_an_image_address() {
    assert_eq!(
        held(vec![lea_rip(r64(Rdi), 0x8000)], r64(Rdi)),
        Held::Image { address: 0x8000 }
    );
    // The control: nothing written, and rdi is what the function was entered with.
    assert_eq!(held(vec![], r64(Rdi)), Held::Unknown(Why::Entry));
}

#[test]
fn an_image_address_is_carried_by_a_copy() {
    assert_eq!(
        held(
            vec![lea_rip(r64(Rax), 0x8000), mov(r64(Rdi), reg(r64(Rax)))],
            r64(Rdi)
        ),
        Held::Image { address: 0x8000 }
    );
}

#[test]
fn control_a_32_bit_copy_of_an_address_is_computed() {
    assert_eq!(
        held(
            vec![lea_rip(r64(Rax), 0x8000), mov(r32(Rdi), reg(r32(Rax)))],
            r64(Rdi)
        ),
        Held::Unknown(Why::Computed { at: at(1) })
    );
    // An address read at 32 bits is cut too.
    assert_eq!(
        held(vec![lea_rip(r64(Rdi), 0x8000)], r32(Rdi)),
        Held::Unknown(Why::Computed { at: at(0) })
    );
}

#[test]
fn an_image_address_moved_by_a_constant_stays_one() {
    assert_eq!(
        held(
            vec![lea_rip(r64(Rdi), 0x8000), alu(Alu::Add, r64(Rdi), imm(4))],
            r64(Rdi)
        ),
        Held::Image { address: 0x8004 }
    );
    assert_eq!(
        held(
            vec![lea_rip(r64(Rax), 0x8000), lea_on(r64(Rdi), Rax, 0x10)],
            r64(Rdi)
        ),
        Held::Image { address: 0x8010 }
    );
    // The control: moved by what is not known, it is computed.
    assert_eq!(
        held(
            vec![
                lea_rip(r64(Rdi), 0x8000),
                alu(Alu::Add, r64(Rdi), reg(r64(Rcx)))
            ],
            r64(Rdi)
        ),
        Held::Unknown(Why::Computed { at: at(1) })
    );
}

#[test]
fn a_32_bit_constant_is_known_whole() {
    assert_eq!(held(vec![mov(r32(Rsi), imm(2))], r32(Rsi)), konst(2, 32));
    assert_eq!(held(vec![mov(r32(Rsi), imm(2))], r64(Rsi)), konst(2, 64));
    // A 32-bit write zeroes the upper half: -1 is 0xffffffff whole.
    assert_eq!(
        held(vec![mov(r32(Rsi), imm(-1))], r64(Rsi)),
        konst(0xffff_ffff, 64)
    );
    // The control: an 8-bit constant over what is not known is known in its own bits only.
    assert_eq!(held(vec![mov(r8(Rsi), imm(2))], r8(Rsi)), konst(2, 8));
    assert_eq!(
        held(vec![mov(r8(Rsi), imm(2))], r32(Rsi)),
        Held::Unknown(Why::Computed { at: at(0) })
    );
}

#[test]
fn a_narrow_constant_over_a_constant_merges() {
    assert_eq!(
        held(vec![mov(r64(Rax), imm(-1)), mov(r8(Rax), imm(7))], r64(Rax)),
        konst(0xffff_ffff_ffff_ff07, 64)
    );
    // The control: over a call's result only the byte is known.
    assert_eq!(
        held(vec![call(), mov(r8(Rax), imm(7))], r8(Rax)),
        konst(7, 8)
    );
    assert_eq!(
        held(vec![call(), mov(r8(Rax), imm(7))], r64(Rax)),
        Held::Unknown(Why::Computed { at: at(1) })
    );
}

#[test]
fn a_call_writes_its_result_in_rax() {
    assert_eq!(
        held(vec![call()], r64(Rax)),
        Held::Result {
            call: at(0),
            bits: 64
        }
    );
    assert_eq!(
        held(vec![call()], r32(Rax)),
        Held::Result {
            call: at(0),
            bits: 32
        }
    );
    // Every other caller-saved register is the call's, every callee-saved one is kept.
    for g in [Rcx, Rdx, Rsi, Rdi, Gpr::R8, Gpr::R9, Gpr::R10, Gpr::R11] {
        assert_eq!(
            held(vec![call()], r64(g)),
            Held::Unknown(Why::Call { at: at(0) })
        );
    }
    assert_eq!(
        held(vec![mov(r64(R12), imm(5)), call()], r64(R12)),
        konst(5, 64)
    );
    // The control: the same constant in a caller-saved register is lost.
    assert_eq!(
        held(vec![mov(r64(Rcx), imm(5)), call()], r64(Rcx)),
        Held::Unknown(Why::Call { at: at(1) })
    );
}

#[test]
fn a_call_result_survives_in_a_callee_saved_register() {
    let p = vec![
        call(),
        mov(r32(Rbx), reg(r32(Rax))),
        call(),
        mov(r32(Rdi), reg(r32(Rbx))),
    ];
    assert_eq!(
        held(p, r32(Rdi)),
        Held::Result {
            call: at(0),
            bits: 32
        }
    );
}

#[test]
fn control_a_caller_saved_copy_is_overwritten_by_the_next_call() {
    let p = vec![
        call(),
        mov(r32(Rcx), reg(r32(Rax))),
        call(),
        mov(r32(Rdi), reg(r32(Rcx))),
    ];
    assert_eq!(held(p, r32(Rdi)), Held::Unknown(Why::Call { at: at(2) }));
}

#[test]
fn a_32_bit_copy_of_a_result_is_its_low_half() {
    let p = vec![
        call(),
        mov(r32(Rbx), reg(r32(Rax))),
        call(),
        mov(r32(Rdi), reg(r32(Rbx))),
    ];
    // Read whole, only its low 32 bits are the result.
    assert_eq!(
        held(p.clone(), r64(Rdi)),
        Held::Unknown(Why::Computed { at: at(3) })
    );
    // The control: a 64-bit copy is the result whole.
    let whole = vec![
        call(),
        mov(r64(Rbx), reg(r64(Rax))),
        call(),
        mov(r64(Rdi), reg(r64(Rbx))),
    ];
    assert_eq!(
        held(whole, r64(Rdi)),
        Held::Result {
            call: at(0),
            bits: 64
        }
    );
    // A sign extension of the low half is no more of the result than the half.
    let extended = vec![
        call(),
        Op::Movsx {
            dst: r64(Rdi),
            src: reg(r32(Rax)),
        },
    ];
    assert_eq!(
        held(extended.clone(), r32(Rdi)),
        Held::Result {
            call: at(0),
            bits: 32
        }
    );
    assert_eq!(
        held(extended, r64(Rdi)),
        Held::Unknown(Why::Computed { at: at(1) })
    );
}

#[test]
fn a_load_is_not_followed() {
    assert_eq!(
        held(vec![mov(r64(Rdi), mem(Rbx, 8, 64))], r64(Rdi)),
        Held::Unknown(Why::Load { at: at(0) })
    );
    // Nor a load into arithmetic.
    assert_eq!(
        held(
            vec![
                mov(r64(Rdi), imm(1)),
                alu(Alu::Add, r64(Rdi), mem(Rbx, 0, 64))
            ],
            r64(Rdi)
        ),
        Held::Unknown(Why::Load { at: at(1) })
    );
    // The control: the same register given a constant.
    assert_eq!(held(vec![mov(r64(Rdi), imm(8))], r64(Rdi)), konst(8, 64));
}

#[test]
fn the_frame_offset_follows_push_sub_and_lea() {
    let p = vec![
        push(Rbp),
        mov(r64(Rbp), reg(r64(Rsp))),
        alu(Alu::Sub, r64(Rsp), imm(0x20)),
        lea_on(r64(Rdi), Rsp, 8),
    ];
    assert_eq!(held(p.clone(), r64(Rdi)), Held::Frame { offset: -0x20 });
    assert_eq!(held(p, r64(Rsp)), Held::Frame { offset: -0x28 });
    assert_eq!(held(vec![], r64(Rsp)), Held::Frame { offset: 0 });
}

#[test]
fn rbp_frame_addresses_are_frame_offsets() {
    let p = vec![
        push(Rbp),
        mov(r64(Rbp), reg(r64(Rsp))),
        lea_on(r64(Rdi), Rbp, -0x10),
    ];
    assert_eq!(held(p, r64(Rdi)), Held::Frame { offset: -0x18 });
}

#[test]
fn control_and_rsp_loses_the_frame() {
    let p = vec![alu(Alu::And, r64(Rsp), imm(-16)), lea_on(r64(Rdi), Rsp, 8)];
    assert_eq!(
        held(p.clone(), r64(Rdi)),
        Held::Unknown(Why::FrameLost { at: at(0) })
    );
    assert_eq!(
        held(p, r64(Rsp)),
        Held::Unknown(Why::FrameLost { at: at(0) })
    );
    // rsp written by what the form does not follow, or copied from what is no frame address.
    assert_eq!(
        held(vec![other(vec![Rsp])], r64(Rsp)),
        Held::Unknown(Why::FrameLost { at: at(0) })
    );
    assert_eq!(
        held(vec![mov(r64(Rsp), reg(r64(Rax)))], r64(Rsp)),
        Held::Unknown(Why::FrameLost { at: at(0) })
    );
    // Where it was lost first is kept.
    assert_eq!(
        held(
            vec![
                alu(Alu::And, r64(Rsp), imm(-16)),
                alu(Alu::Sub, r64(Rsp), imm(0x20))
            ],
            r64(Rsp)
        ),
        Held::Unknown(Why::FrameLost { at: at(0) })
    );
    // An rbp frame survives it, and rsp is found again from rbp.
    let aligned = vec![
        push(Rbp),
        mov(r64(Rbp), reg(r64(Rsp))),
        alu(Alu::And, r64(Rsp), imm(-16)),
        lea_on(r64(Rdi), Rbp, -0x10),
        mov(r64(Rsp), reg(r64(Rbp))),
    ];
    assert_eq!(
        held(aligned.clone(), r64(Rdi)),
        Held::Frame { offset: -0x18 }
    );
    assert_eq!(held(aligned, r64(Rsp)), Held::Frame { offset: -8 });
}

#[test]
fn leave_takes_rsp_from_rbp() {
    let p = vec![
        push(Rbp),
        mov(r64(Rbp), reg(r64(Rsp))),
        alu(Alu::Sub, r64(Rsp), imm(0x40)),
        Op::Leave,
    ];
    assert_eq!(held(p, r64(Rsp)), Held::Frame { offset: 0 });
    // The control: with rbp no frame address, the frame is lost.
    assert_eq!(
        held(vec![Op::Leave], r64(Rsp)),
        Held::Unknown(Why::FrameLost { at: at(0) })
    );
}

#[test]
fn xor_of_a_register_with_itself_is_zero() {
    assert_eq!(
        held(vec![alu(Alu::Xor, r32(Rsi), reg(r32(Rsi)))], r32(Rsi)),
        konst(0, 32)
    );
    // The control: xor with another register not known is computed.
    assert_eq!(
        held(vec![alu(Alu::Xor, r32(Rsi), reg(r32(Rdi)))], r32(Rsi)),
        Held::Unknown(Why::Computed { at: at(0) })
    );
}

#[test]
fn an_instruction_not_followed_writes_what_it_writes() {
    assert_eq!(
        held(vec![mov(r64(Rax), imm(1)), other(vec![Rax])], r8(Rax)),
        Held::Unknown(Why::Other { at: at(1) })
    );
    // The control: a register it does not write is kept.
    assert_eq!(
        held(vec![mov(r64(Rcx), imm(1)), other(vec![Rax])], r64(Rcx)),
        konst(1, 64)
    );
}

#[test]
fn lea_of_constants_is_a_constant() {
    assert_eq!(
        held(vec![lea(r64(Rdi), None, None, 5)], r64(Rdi)),
        konst(5, 64)
    );
    assert_eq!(
        held(
            vec![
                mov(r64(Rcx), imm(3)),
                lea(r64(Rdi), Some(Base::Gpr(Rcx)), Some((Rcx, 4)), 1)
            ],
            r64(Rdi)
        ),
        konst(16, 64)
    );
    // The control: an index not known.
    assert_eq!(
        held(vec![lea(r64(Rdi), None, Some((Rcx, 4)), 1)], r64(Rdi)),
        Held::Unknown(Why::Computed { at: at(0) })
    );
}

/// Paths of the operations both evaluators follow, with no memory, each ending in `ret`: a
/// constant left in rax at several widths, and the same with the constant taken away.
fn shared_cases() -> Vec<Vec<Op>> {
    vec![
        vec![mov(r32(Rax), imm(5)), ret()],
        vec![mov(r64(Rax), imm(-1)), ret()],
        vec![mov(r32(Rax), imm(-1)), ret()],
        vec![mov(r8(Rax), imm(1)), ret()],
        vec![mov(r64(Rax), imm(-1)), mov(r8(Rax), imm(7)), ret()],
        vec![alu(Alu::Xor, r32(Rax), reg(r32(Rax))), ret()],
        vec![alu(Alu::Or, r32(Rax), imm(-1)), ret()],
        vec![alu(Alu::And, r32(Rax), imm(0)), ret()],
        vec![
            mov(r32(Rcx), imm(3)),
            alu(Alu::Add, r32(Rcx), imm(4)),
            mov(r32(Rax), reg(r32(Rcx))),
            ret(),
        ],
        vec![
            mov(r32(Rax), imm(1)),
            Op::Unary {
                op: Unary::Neg,
                dst: reg(r32(Rax)),
            },
            ret(),
        ],
        vec![
            mov(r32(Rax), imm(1)),
            Op::Unary {
                op: Unary::Not,
                dst: reg(r8(Rax)),
            },
            ret(),
        ],
        vec![
            mov(r8(Rcx), imm(-2)),
            Op::Movsx {
                dst: r32(Rax),
                src: reg(r8(Rcx)),
            },
            ret(),
        ],
        vec![
            mov(r8(Rcx), imm(-2)),
            Op::Movzx {
                dst: r32(Rax),
                src: reg(r8(Rcx)),
            },
            ret(),
        ],
        vec![
            mov(r64(Rcx), imm(2)),
            lea(r32(Rax), Some(Base::Gpr(Rcx)), Some((Rcx, 8)), 1),
            ret(),
        ],
        vec![
            mov(r64(Rbx), imm(9)),
            call(),
            mov(r64(Rax), reg(r64(Rbx))),
            ret(),
        ],
        // The constant taken away: an argument, a call, a load, an address, what is not followed.
        vec![ret()],
        vec![mov(r32(Rax), reg(r32(Rdi))), ret()],
        vec![mov(r32(Rax), imm(1)), call(), ret()],
        vec![mov(r32(Rax), mem(Rdi, 0, 32)), ret()],
        vec![lea_rip(r64(Rax), 0x8000), ret()],
        vec![mov(r32(Rax), imm(1)), other(vec![Rax]), ret()],
        vec![
            mov(r32(Rax), imm(1)),
            alu(Alu::Add, r32(Rax), reg(r32(Rdi))),
            ret(),
        ],
        vec![
            mov(r64(Rcx), imm(3)),
            call(),
            mov(r64(Rax), reg(r64(Rcx))),
            ret(),
        ],
    ]
}

/// atl-86a's constant rules, again: on every path both read, this evaluator holds rax as a constant
/// at the width the return path wrote it exactly where returned_constant finds one, with the same
/// value, known whole exactly where it says all 64 bits are set. The control is in the cases: each
/// constant taken away is no constant for either.
#[test]
fn constants_agree_with_returned_constant() {
    let mut constants = 0;
    for ops in shared_cases() {
        let p = path(ops);
        let before_ret = &p[..p.len() - 1];
        let state = state_after(before_ret);
        match returned_constant(&p) {
            Ok(r) => {
                constants += 1;
                assert_eq!(
                    state.read(Reg {
                        gpr: Rax,
                        bits: r.bits
                    }),
                    konst(r.value, r.bits),
                    "{p:?}"
                );
                let whole = state.read(r64(Rax));
                match r.rax {
                    Some(v) => assert_eq!(whole, konst(v, 64), "{p:?}"),
                    None => assert!(!matches!(whole, Held::Const { .. }), "{p:?}: {whole:?}"),
                }
            }
            Err(_) => {
                let low = state.read(r8(Rax));
                assert!(!matches!(low, Held::Const { .. }), "{p:?}: {low:?}");
            }
        }
    }
    assert_eq!(constants, 15, "the cases hold 15 constants");
}
