// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! iced-x86's instructions converted into the form (ATL-88.7, the plan's K0b): `values::form::step`
//! and `values::form::flow` over fixed bytes decoded at a fixed address. Each rule with its
//! control: an instruction of the same shape that the rule does not take.

use atlas_probe::values::form::{flow, step, Flow};
use atlas_probe::values::{Addr, Alu, Base, Cond, Gpr, Op, Operand, Reg, Unary};
use iced_x86::{Decoder, DecoderOptions, Instruction, InstructionInfoFactory};

use Gpr::{Rax, Rbp, Rbx, Rcx, Rdi, Rdx, Rsp, R11};

/// The one instruction `bytes` holds, decoded at `ip`.
fn insn(bytes: &[u8], ip: u64) -> Instruction {
    let mut d = Decoder::with_ip(64, bytes, ip, DecoderOptions::NONE);
    let i = d.decode();
    assert!(!i.is_invalid(), "{bytes:02x?} decodes");
    assert_eq!(i.len(), bytes.len(), "{bytes:02x?} is one instruction");
    i
}

fn op_at(bytes: &[u8], ip: u64) -> Op {
    let i = insn(bytes, ip);
    let s = step(&i, &mut InstructionInfoFactory::new());
    assert_eq!(s.at, ip);
    s.op
}

fn op(bytes: &[u8]) -> Op {
    op_at(bytes, 0x1000)
}

fn flow_of(bytes: &[u8], ip: u64) -> Flow {
    flow(&insn(bytes, ip))
}

fn reg(r: Reg) -> Operand {
    Operand::Reg(r)
}

fn at_reg(base: Gpr, disp: i64) -> Addr {
    Addr {
        base: Some(Base::Gpr(base)),
        index: None,
        disp,
    }
}

fn other_writes(op: &Op) -> Vec<Gpr> {
    match op {
        Op::Other { writes, .. } => writes.clone(),
        other => panic!("an Other, found {other:?}"),
    }
}

#[test]
fn a_mov_of_an_immediate_is_a_mov() {
    assert_eq!(
        op(&[0xb8, 0x05, 0, 0, 0]),
        Op::Mov {
            dst: reg(Reg::r32(Rax)),
            src: Operand::Imm(5)
        }
    );
    assert_eq!(
        op(&[0x89, 0xc3]),
        Op::Mov {
            dst: reg(Reg::r32(Rbx)),
            src: reg(Reg::r32(Rax))
        }
    );
    assert_eq!(
        op(&[0xc7, 0x44, 0x24, 0x08, 1, 0, 0, 0]),
        Op::Mov {
            dst: Operand::Mem {
                addr: at_reg(Rsp, 8),
                bits: 32
            },
            src: Operand::Imm(1)
        }
    );
}

#[test]
fn control_a_mov_naming_ah_is_other() {
    // mov al, ah
    let o = op(&[0x88, 0xe0]);
    assert_eq!(other_writes(&o), vec![Rax]);
    // mov [rdi], ah writes memory, and is still Other: the form has no width for ah.
    assert!(matches!(op(&[0x88, 0x27]), Op::Other { .. }));
}

#[test]
fn a_rip_relative_operand_carries_its_resolved_address() {
    assert_eq!(
        op(&[0x48, 0x8d, 0x3d, 0x10, 0, 0, 0]),
        Op::Lea {
            dst: Reg::r64(Rdi),
            addr: Addr {
                base: Some(Base::Rip),
                index: None,
                disp: 0x1017
            }
        }
    );
}

#[test]
fn control_a_register_based_operand_has_no_rip() {
    // lea rdi, [rsi+0x10]
    assert_eq!(
        op(&[0x48, 0x8d, 0x7e, 0x10]),
        Op::Lea {
            dst: Reg::r64(Rdi),
            addr: at_reg(Gpr::Rsi, 0x10)
        }
    );
}

#[test]
fn push_pop_and_leave_are_their_own_ops() {
    assert_eq!(
        op(&[0x55]),
        Op::Push {
            src: reg(Reg::r64(Rbp))
        }
    );
    assert_eq!(
        op(&[0x5b]),
        Op::Pop {
            dst: reg(Reg::r64(Rbx))
        }
    );
    assert_eq!(op(&[0xc9]), Op::Leave);
    // push 1: an immediate, sign-extended.
    assert_eq!(
        op(&[0x6a, 0xff]),
        Op::Push {
            src: Operand::Imm(-1)
        }
    );
    // The control: pushfq is none of them.
    assert!(matches!(op(&[0x9c]), Op::Write { .. } | Op::Other { .. }));
}

#[test]
fn an_instruction_that_writes_memory_is_a_write() {
    // movaps [rsp+0x10], xmm0
    assert_eq!(
        op(&[0x0f, 0x29, 0x44, 0x24, 0x10]),
        Op::Write {
            addr: Some(at_reg(Rsp, 0x10)),
            bytes: 16,
            writes: vec![],
            reads_flags: false,
            writes_flags: false
        }
    );
    // xchg [rdi], eax writes eax, and lock cmpxchg [rdi], ecx writes eax and the flags.
    assert_eq!(
        op(&[0x87, 0x07]),
        Op::Write {
            addr: Some(at_reg(Rdi, 0)),
            bytes: 4,
            writes: vec![Rax],
            reads_flags: false,
            writes_flags: false
        }
    );
    match op(&[0xf0, 0x0f, 0xb1, 0x0f]) {
        Op::Write {
            addr,
            bytes,
            writes,
            writes_flags,
            ..
        } => {
            assert_eq!((addr, bytes), (Some(at_reg(Rdi, 0)), 4));
            assert_eq!(writes, vec![Rax]);
            assert!(writes_flags);
        }
        other => panic!("a Write, found {other:?}"),
    }
    // sete [rdi] reads the flags.
    match op(&[0x0f, 0x94, 0x07]) {
        Op::Write {
            bytes, reads_flags, ..
        } => assert_eq!((bytes, reads_flags), (1, true)),
        other => panic!("a Write, found {other:?}"),
    }
}

#[test]
fn control_a_load_is_no_write() {
    // movaps xmm0, [rsp+0x10]: a load into a vector register writes no memory and no general
    // register.
    assert_eq!(
        op(&[0x0f, 0x28, 0x44, 0x24, 0x10]),
        Op::Other {
            writes: vec![],
            reads_flags: false,
            writes_flags: false
        }
    );
}

#[test]
fn a_string_store_writes_from_rdi_with_no_fixed_count() {
    let rdi = Some(at_reg(Rdi, 0));
    // rep stosq: rcx and rdi moved on, the direction flag read.
    assert_eq!(
        op(&[0xf3, 0x48, 0xab]),
        Op::Write {
            addr: rdi,
            bytes: 0,
            writes: vec![Rcx, Rdi],
            reads_flags: true,
            writes_flags: false
        }
    );
    // movsb: from rsi to rdi, both moved on; the direction flag read.
    match op(&[0xa4]) {
        Op::Write {
            addr,
            bytes,
            writes,
            ..
        } => {
            assert_eq!((addr, bytes), (rdi, 0));
            assert_eq!(writes, vec![Gpr::Rsi, Rdi]);
        }
        other => panic!("a Write, found {other:?}"),
    }
    // The control: lodsb reads from rsi and writes no memory.
    assert!(matches!(op(&[0xac]), Op::Other { .. }));
}

#[test]
fn cdqe_cwde_cbw_are_sign_extensions() {
    let movsx = |dst, src| Op::Movsx { dst, src: reg(src) };
    assert_eq!(op(&[0x48, 0x98]), movsx(Reg::r64(Rax), Reg::r32(Rax)));
    assert_eq!(op(&[0x98]), movsx(Reg::r32(Rax), Reg::r16(Rax)));
    assert_eq!(op(&[0x66, 0x98]), movsx(Reg::r16(Rax), Reg::r8(Rax)));
    // The control: cdq writes rdx, and is no extension of rax.
    assert_eq!(other_writes(&op(&[0x99])), vec![Rdx]);
}

#[test]
fn setcc_is_other_reading_the_flags() {
    assert_eq!(
        op(&[0x0f, 0x94, 0xc0]),
        Op::Other {
            writes: vec![Rax],
            reads_flags: true,
            writes_flags: false
        }
    );
}

#[test]
fn syscall_flows_to_the_next_instruction() {
    let o = op(&[0x0f, 0x05]);
    assert_eq!(other_writes(&o), vec![Rax, Rcx, Rdx, R11]);
    assert_eq!(flow_of(&[0x0f, 0x05], 0x10), Flow::Next);
}

#[test]
fn a_conditional_jump_flows_both_ways() {
    assert_eq!(
        op_at(&[0x74, 0x02], 0x10),
        Op::Jcc {
            cond: Cond::E,
            target: 0x14
        }
    );
    assert_eq!(flow_of(&[0x74, 0x02], 0x10), Flow::Branch(0x14));
}

#[test]
fn an_indirect_jump_is_indirect() {
    assert_eq!(op(&[0xff, 0xe0]), Op::Jmp { target: None });
    assert_eq!(flow_of(&[0xff, 0xe0], 0x10), Flow::IndirectJump);
}

#[test]
fn control_a_direct_jump_has_its_target() {
    assert_eq!(op_at(&[0xeb, 0x02], 0x10), Op::Jmp { target: Some(0x14) });
    assert_eq!(flow_of(&[0xeb, 0x02], 0x10), Flow::Jump(0x14));
}

#[test]
fn calls_and_returns_flow_as_they_do() {
    assert_eq!(
        op_at(&[0xe8, 0, 0, 0, 0], 0x2000),
        Op::Call {
            target: Some(0x2005)
        }
    );
    assert_eq!(flow_of(&[0xe8, 0, 0, 0, 0], 0x2000), Flow::Call);
    assert_eq!(op(&[0xff, 0x15, 0x10, 0, 0, 0]), Op::Call { target: None });
    assert_eq!(flow_of(&[0xff, 0x15, 0x10, 0, 0, 0], 0x2000), Flow::Call);
    assert_eq!(op(&[0xc3]), Op::Ret);
    assert_eq!(flow_of(&[0xc3], 0x2000), Flow::Return);
    // The control: a mov flows on.
    assert_eq!(flow_of(&[0x89, 0xc3], 0x2000), Flow::Next);
}

#[test]
fn ud2_int3_and_hlt_stop() {
    assert_eq!(other_writes(&op(&[0x0f, 0x0b])), Vec::<Gpr>::new());
    // ud2, int3, int 3 (cd 03), hlt, int1.
    for bytes in [&[0x0f, 0x0b][..], &[0xcc], &[0xcd, 0x03], &[0xf4], &[0xf1]] {
        assert_eq!(flow_of(bytes, 0x10), Flow::Stop, "{bytes:02x?}");
    }
    // The control: a nop goes on.
    assert_eq!(flow_of(&[0x90], 0x10), Flow::Next);
}

#[test]
fn an_int_n_other_than_3_goes_on() {
    // ATL-98: int 41h, int 43h, int 44h, int 45h, int 80h return to the next instruction.
    for n in [0x41, 0x43, 0x44, 0x45, 0x80] {
        assert_eq!(flow_of(&[0xcd, n], 0x10), Flow::Next, "int {n:#x}");
    }
    // The control: int 3 encoded the same way, and int3, stop.
    assert_eq!(flow_of(&[0xcd, 0x03], 0x10), Flow::Stop);
    assert_eq!(flow_of(&[0xcc], 0x10), Flow::Stop);
}

#[test]
fn a_tls_operand_is_not_followed() {
    // mov rax, fs:[0] is a load, read as before ATL-88.7 (the form reads the address without its
    // segment). A store through fs that the form does not follow is a Write with no address.
    assert!(matches!(
        op(&[0x64, 0x48, 0x8b, 0x04, 0x25, 0, 0, 0, 0]),
        Op::Mov { .. }
    ));
    // xchg fs:[0], rax
    match op(&[0x64, 0x48, 0x87, 0x04, 0x25, 0, 0, 0, 0]) {
        Op::Write { addr, bytes, .. } => assert_eq!((addr, bytes), (None, 8)),
        other => panic!("a Write, found {other:?}"),
    }
    // The control: the same store through ds has its address.
    match op(&[0x48, 0x87, 0x04, 0x25, 0, 0, 0, 0]) {
        Op::Write { addr, .. } => assert_eq!(
            addr,
            Some(Addr {
                base: None,
                index: None,
                disp: 0
            })
        ),
        other => panic!("a Write, found {other:?}"),
    }
}

#[test]
fn every_alu_and_unary_mnemonic_maps() {
    let eax = || reg(Reg::r32(Rax));
    let alu = |op| Op::Alu {
        op,
        dst: eax(),
        src: Operand::Imm(1),
    };
    // add/or/and/sub/xor eax, 1 (83 /0 /1 /4 /5 /6)
    for (modrm, a) in [
        (0xc0, Alu::Add),
        (0xc8, Alu::Or),
        (0xe0, Alu::And),
        (0xe8, Alu::Sub),
        (0xf0, Alu::Xor),
    ] {
        assert_eq!(op(&[0x83, modrm, 1]), alu(a), "{a:?}");
    }
    for (modrm, u) in [
        (0xc0, Unary::Inc),
        (0xc8, Unary::Dec),
        (0xd8, Unary::Neg),
        (0xd0, Unary::Not),
    ] {
        let opcode = if matches!(u, Unary::Inc | Unary::Dec) {
            0xff
        } else {
            0xf7
        };
        assert_eq!(
            op(&[opcode, modrm]),
            Op::Unary { op: u, dst: eax() },
            "{u:?}"
        );
    }
    // The control: adc is followed by none of them.
    assert!(matches!(op(&[0x83, 0xd0, 1]), Op::Other { .. }));
}

#[test]
fn jcc_conditions_map_to_cond() {
    let conds = [
        Cond::O,
        Cond::No,
        Cond::B,
        Cond::Ae,
        Cond::E,
        Cond::Ne,
        Cond::Be,
        Cond::A,
        Cond::S,
        Cond::Ns,
        Cond::P,
        Cond::Np,
        Cond::L,
        Cond::Ge,
        Cond::Le,
        Cond::G,
    ];
    for (n, cond) in conds.iter().enumerate() {
        // The short form 7x and the near form 0f 8x.
        assert_eq!(
            op_at(&[0x70 + n as u8, 0x02], 0x10),
            Op::Jcc {
                cond: *cond,
                target: 0x14
            }
        );
        assert_eq!(
            op_at(&[0x0f, 0x80 + n as u8, 2, 0, 0, 0], 0x10),
            Op::Jcc {
                cond: *cond,
                target: 0x18
            }
        );
    }
}

#[test]
fn an_immediate_is_sign_extended_as_iced_gives_it() {
    assert_eq!(
        op(&[0x48, 0xc7, 0xc0, 0xff, 0xff, 0xff, 0xff]),
        Op::Mov {
            dst: reg(Reg::r64(Rax)),
            src: Operand::Imm(-1)
        }
    );
    // mov eax, 0xffffffff: a 32-bit immediate, sign-extended as iced holds it.
    assert_eq!(
        op(&[0xb8, 0xff, 0xff, 0xff, 0xff]),
        Op::Mov {
            dst: reg(Reg::r32(Rax)),
            src: Operand::Imm(-1)
        }
    );
    // The control: movabs keeps its 64 bits.
    assert_eq!(
        op(&[0x48, 0xb8, 1, 0, 0, 0, 0x0e, 0, 0, 0]),
        Op::Mov {
            dst: reg(Reg::r64(Rax)),
            src: Operand::Imm(0x0e_0000_0001)
        }
    );
}
