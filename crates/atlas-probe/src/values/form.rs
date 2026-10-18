// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! iced-x86's decoded instruction in the form [`super::returned`] and [`super::compared`] read
//! ([`Step`]), one instruction at a time, as [`super`] says: the operations the form follows, a
//! memory write as [`Op::Write`], and every other instruction as [`Op::Other`] with the general
//! registers it writes and whether it reads or writes the flags; and how control leaves it
//! ([`flow`], ATL-88.7). Nothing is followed here: an instruction is converted as it is. The one
//! conversion: every reader of the form (ATL-86's walk, ATL-88's kernel scan) converts with it.

use iced_x86::{
    ConditionCode, FlowControl, Instruction, InstructionInfoFactory, Mnemonic, OpAccess, OpKind,
    Register,
};

use super::{Addr, Alu, Base, Cond, Gpr, Op, Operand, Reg, Step, Unary};

/// The sixteen general registers by their 64-bit names.
const GPRS: [(Register, Gpr); 16] = [
    (Register::RAX, Gpr::Rax),
    (Register::RCX, Gpr::Rcx),
    (Register::RDX, Gpr::Rdx),
    (Register::RBX, Gpr::Rbx),
    (Register::RSP, Gpr::Rsp),
    (Register::RBP, Gpr::Rbp),
    (Register::RSI, Gpr::Rsi),
    (Register::RDI, Gpr::Rdi),
    (Register::R8, Gpr::R8),
    (Register::R9, Gpr::R9),
    (Register::R10, Gpr::R10),
    (Register::R11, Gpr::R11),
    (Register::R12, Gpr::R12),
    (Register::R13, Gpr::R13),
    (Register::R14, Gpr::R14),
    (Register::R15, Gpr::R15),
];

/// The whole general register a register is part of, `None` for any other register.
fn gpr(r: Register) -> Option<Gpr> {
    let full = r.full_register();
    GPRS.iter().find(|(g, _)| *g == full).map(|(_, g)| *g)
}

/// A general register as an instruction names it; `None` for `ah`, `bh`, `ch` and `dh`, which the
/// form has no width for, and for any register that is not a general one.
fn reg(r: Register) -> Option<Reg> {
    if matches!(r, Register::AH | Register::BH | Register::CH | Register::DH) {
        return None;
    }
    let bits = if r.is_gpr8() {
        8
    } else if r.is_gpr16() {
        16
    } else if r.is_gpr32() {
        32
    } else if r.is_gpr64() {
        64
    } else {
        return None;
    };
    Some(Reg { gpr: gpr(r)?, bits })
}

/// The address a memory operand computes; `None` where a part of it is no general register.
fn addr(insn: &Instruction) -> Option<Addr> {
    let base = match insn.memory_base() {
        Register::None => None,
        Register::RIP | Register::EIP => {
            return Some(Addr {
                base: Some(Base::Rip),
                index: None,
                disp: insn.ip_rel_memory_address() as i64,
            })
        }
        r => Some(Base::Gpr(gpr(r)?)),
    };
    let index = match insn.memory_index() {
        Register::None => None,
        r => Some((gpr(r)?, insn.memory_index_scale() as u8)),
    };
    Some(Addr {
        base,
        index,
        disp: insn.memory_displacement64() as i64,
    })
}

/// An immediate, sign-extended to 64 bits from the width the instruction holds it at.
fn immediate(insn: &Instruction, operand: u32) -> Option<i64> {
    Some(match insn.op_kind(operand) {
        OpKind::Immediate8 => i64::from(insn.immediate8() as i8),
        OpKind::Immediate16 => i64::from(insn.immediate16() as i16),
        OpKind::Immediate32 => i64::from(insn.immediate32() as i32),
        OpKind::Immediate64 => insn.immediate64() as i64,
        OpKind::Immediate8to16 => i64::from(insn.immediate8to16()),
        OpKind::Immediate8to32 => i64::from(insn.immediate8to32()),
        OpKind::Immediate8to64 => insn.immediate8to64(),
        OpKind::Immediate32to64 => insn.immediate32to64(),
        _ => return None,
    })
}

/// An operand of the instruction; `None` for a kind the form has none for (a segment or vector
/// register, `ah`, a far pointer).
fn operand(insn: &Instruction, n: u32) -> Option<Operand> {
    match insn.op_kind(n) {
        OpKind::Register => reg(insn.op_register(n)).map(Operand::Reg),
        OpKind::Memory => Some(Operand::Mem {
            addr: addr(insn)?,
            bits: (insn.memory_size().size() * 8).min(255) as u8,
        }),
        _ => immediate(insn, n).map(Operand::Imm),
    }
}

/// A register operand, where it is one the form names.
fn reg_operand(insn: &Instruction, n: u32) -> Option<Reg> {
    match operand(insn, n)? {
        Operand::Reg(r) => Some(r),
        _ => None,
    }
}

fn cond(c: ConditionCode) -> Option<Cond> {
    Some(match c {
        ConditionCode::o => Cond::O,
        ConditionCode::no => Cond::No,
        ConditionCode::b => Cond::B,
        ConditionCode::ae => Cond::Ae,
        ConditionCode::e => Cond::E,
        ConditionCode::ne => Cond::Ne,
        ConditionCode::be => Cond::Be,
        ConditionCode::a => Cond::A,
        ConditionCode::s => Cond::S,
        ConditionCode::ns => Cond::Ns,
        ConditionCode::p => Cond::P,
        ConditionCode::np => Cond::Np,
        ConditionCode::l => Cond::L,
        ConditionCode::ge => Cond::Ge,
        ConditionCode::le => Cond::Le,
        ConditionCode::g => Cond::G,
        _ => return None,
    })
}

/// A condition as its jump's mnemonic names it: `je`, `jne`, `jl`.
pub fn mnemonic(c: Cond) -> &'static str {
    match c {
        Cond::O => "jo",
        Cond::No => "jno",
        Cond::B => "jb",
        Cond::Ae => "jae",
        Cond::E => "je",
        Cond::Ne => "jne",
        Cond::Be => "jbe",
        Cond::A => "ja",
        Cond::S => "js",
        Cond::Ns => "jns",
        Cond::P => "jp",
        Cond::Np => "jnp",
        Cond::L => "jl",
        Cond::Ge => "jge",
        Cond::Le => "jle",
        Cond::G => "jg",
    }
}

/// The form's operation for the instructions it follows; `None` for every other, and for one of
/// them naming an operand the form has no form for.
fn followed(insn: &Instruction) -> Option<Op> {
    let two = || Some((operand(insn, 0)?, operand(insn, 1)?));
    let alu = |op: Alu| {
        let (dst, src) = two()?;
        Some(Op::Alu { op, dst, src })
    };
    let unary = |op: Unary| {
        Some(Op::Unary {
            op,
            dst: operand(insn, 0)?,
        })
    };
    let extend = |from: Register, to: Register| {
        Some(Op::Movsx {
            dst: reg(to)?,
            src: Operand::Reg(reg(from)?),
        })
    };
    match insn.mnemonic() {
        Mnemonic::Mov => {
            let (dst, src) = two()?;
            Some(Op::Mov { dst, src })
        }
        Mnemonic::Movzx => Some(Op::Movzx {
            dst: reg_operand(insn, 0)?,
            src: operand(insn, 1)?,
        }),
        Mnemonic::Movsx | Mnemonic::Movsxd => Some(Op::Movsx {
            dst: reg_operand(insn, 0)?,
            src: operand(insn, 1)?,
        }),
        Mnemonic::Cdqe => extend(Register::EAX, Register::RAX),
        Mnemonic::Cwde => extend(Register::AX, Register::EAX),
        Mnemonic::Cbw => extend(Register::AL, Register::AX),
        Mnemonic::Lea => Some(Op::Lea {
            dst: reg_operand(insn, 0)?,
            addr: addr(insn)?,
        }),
        Mnemonic::Add => alu(Alu::Add),
        Mnemonic::Sub => alu(Alu::Sub),
        Mnemonic::And => alu(Alu::And),
        Mnemonic::Or => alu(Alu::Or),
        Mnemonic::Xor => alu(Alu::Xor),
        Mnemonic::Inc => unary(Unary::Inc),
        Mnemonic::Dec => unary(Unary::Dec),
        Mnemonic::Neg => unary(Unary::Neg),
        Mnemonic::Not => unary(Unary::Not),
        Mnemonic::Cmp => {
            let (a, b) = two()?;
            Some(Op::Cmp { a, b })
        }
        Mnemonic::Test => {
            let (a, b) = two()?;
            Some(Op::Test { a, b })
        }
        Mnemonic::Ret => Some(Op::Ret),
        Mnemonic::Push => Some(Op::Push {
            src: operand(insn, 0)?,
        }),
        Mnemonic::Pop => Some(Op::Pop {
            dst: operand(insn, 0)?,
        }),
        Mnemonic::Leave => Some(Op::Leave),
        _ => match insn.flow_control() {
            FlowControl::ConditionalBranch => Some(Op::Jcc {
                cond: cond(insn.condition_code())?,
                target: insn.near_branch_target(),
            }),
            FlowControl::UnconditionalBranch if insn.mnemonic() == Mnemonic::Jmp => Some(Op::Jmp {
                target: Some(insn.near_branch_target()).filter(|&t| t != 0),
            }),
            FlowControl::IndirectBranch => Some(Op::Jmp { target: None }),
            FlowControl::Call => Some(Op::Call {
                target: Some(insn.near_branch_target()).filter(|&t| t != 0),
            }),
            FlowControl::IndirectCall => Some(Op::Call { target: None }),
            _ => None,
        },
    }
}

/// Whether an operand of the instruction names `ah`, `bh`, `ch` or `dh`, which [`Reg`] has no
/// width for.
fn names_high_byte(insn: &Instruction) -> bool {
    (0..insn.op_count()).any(|n| {
        insn.op_kind(n) == OpKind::Register
            && matches!(
                insn.op_register(n),
                Register::AH | Register::BH | Register::CH | Register::DH
            )
    })
}

/// Where an instruction the form does not follow writes memory, as [`Op::Write`] says it: its
/// memory operand's address and size, `[rdi]` and no fixed count for a string instruction (`stos`,
/// `movs`, with or without `rep`), nothing for an address the form has no form for (a TLS operand
/// through `fs` or `gs`) or an implicit one.
fn written_memory(insn: &Instruction) -> (Option<Addr>, u16) {
    let kinds: Vec<OpKind> = (0..insn.op_count()).map(|n| insn.op_kind(n)).collect();
    if kinds.contains(&OpKind::Memory) {
        let tls = matches!(insn.memory_segment(), Register::FS | Register::GS);
        let bytes = u16::try_from(insn.memory_size().size()).unwrap_or(u16::MAX);
        return (if tls { None } else { addr(insn) }, bytes);
    }
    if kinds.iter().any(|k| {
        matches!(
            k,
            OpKind::MemoryESRDI | OpKind::MemoryESEDI | OpKind::MemoryESDI
        )
    }) {
        let at = Addr {
            base: Some(Base::Gpr(Gpr::Rdi)),
            index: None,
            disp: 0,
        };
        return (Some(at), 0);
    }
    (None, 0)
}

/// The instruction in the form: [`followed`]'s operation; else, where it writes memory,
/// [`Op::Write`]; else [`Op::Other`]: each with every general register it writes (iced's own
/// reading of its operands, the implicit ones included) and its flags. An instruction naming `ah`,
/// `bh`, `ch` or `dh` is `Other` whatever it does. A `syscall` also writes `rax` and `rdx`, which
/// the kernel returns in, and the flags.
pub fn step(insn: &Instruction, info: &mut InstructionInfoFactory) -> Step {
    let at = insn.ip();
    let syscall = insn.mnemonic() == Mnemonic::Syscall;
    let high = names_high_byte(insn);
    if let Some(op) = followed(insn).filter(|_| !syscall && !high) {
        return Step { at, op };
    }
    let written = |a: OpAccess| {
        matches!(
            a,
            OpAccess::Write | OpAccess::CondWrite | OpAccess::ReadWrite | OpAccess::ReadCondWrite
        )
    };
    let used = info.info(insn);
    let mut writes: Vec<Gpr> = used
        .used_registers()
        .iter()
        .filter(|u| written(u.access()))
        .filter_map(|u| gpr(u.register()))
        .collect();
    let writes_memory = used.used_memory().iter().any(|m| written(m.access()));
    if syscall {
        writes.extend([Gpr::Rax, Gpr::Rdx, Gpr::Rcx, Gpr::R11]);
    }
    writes.sort();
    writes.dedup();
    let reads_flags = insn.rflags_read() != 0;
    let writes_flags = syscall || insn.rflags_modified() != 0;
    let op = if writes_memory && !high {
        let (addr, bytes) = written_memory(insn);
        Op::Write {
            addr,
            bytes,
            writes,
            reads_flags,
            writes_flags,
        }
    } else {
        Op::Other {
            writes,
            reads_flags,
            writes_flags,
        }
    };
    Step { at, op }
}

/// How control leaves an instruction (ATL-88.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    /// To the next instruction: any instruction that does not branch, `syscall` included.
    Next,
    /// A direct `jmp` to the address.
    Jump(u64),
    /// A conditional jump: to the next instruction, or to the address.
    Branch(u64),
    /// A `jmp` through a register or memory.
    IndirectJump,
    /// A `call`, direct or indirect: to the next instruction once it returns.
    Call,
    /// A `ret`.
    Return,
    /// No next instruction: `ud2`, `int3` (and `int 3`), `int1`, `hlt`.
    Stop,
}

/// How control leaves `insn`, by iced's flow control; `syscall` goes on to the next instruction and
/// `hlt` stops. `int n` with n other than 3 is a call into the kernel that returns, and goes on to
/// the next instruction (ATL-98, owner 2026-10-18: `int 41h; pop rbp; ret`, `int 43h; ret`, `int
/// 45h; jmp` in the images, the code after it reached only through it); `int3`, and `int 3`, the
/// breakpoint, ends the path.
pub fn flow(insn: &Instruction) -> Flow {
    match insn.mnemonic() {
        Mnemonic::Syscall => return Flow::Next,
        Mnemonic::Hlt => return Flow::Stop,
        Mnemonic::Int if insn.immediate8() != 3 => return Flow::Next,
        _ => {}
    }
    match insn.flow_control() {
        FlowControl::UnconditionalBranch => Flow::Jump(insn.near_branch_target()),
        FlowControl::IndirectBranch => Flow::IndirectJump,
        FlowControl::ConditionalBranch => Flow::Branch(insn.near_branch_target()),
        FlowControl::Call | FlowControl::IndirectCall => Flow::Call,
        FlowControl::Return => Flow::Return,
        FlowControl::Interrupt | FlowControl::Exception => Flow::Stop,
        FlowControl::Next | FlowControl::XbeginXabortXend => Flow::Next,
    }
}

/// The condition a jump's mnemonic names, as [`mnemonic`] writes it.
pub fn cond_of(name: &str) -> Option<Cond> {
    CONDS.iter().copied().find(|c| mnemonic(*c) == name)
}

const CONDS: [Cond; 16] = [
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

/// A general register's 64-bit name: `rax`, `r8`.
pub fn gpr_name(g: Gpr) -> &'static str {
    match g {
        Gpr::Rax => "rax",
        Gpr::Rcx => "rcx",
        Gpr::Rdx => "rdx",
        Gpr::Rbx => "rbx",
        Gpr::Rsp => "rsp",
        Gpr::Rbp => "rbp",
        Gpr::Rsi => "rsi",
        Gpr::Rdi => "rdi",
        Gpr::R8 => "r8",
        Gpr::R9 => "r9",
        Gpr::R10 => "r10",
        Gpr::R11 => "r11",
        Gpr::R12 => "r12",
        Gpr::R13 => "r13",
        Gpr::R14 => "r14",
        Gpr::R15 => "r15",
    }
}

/// The general register [`gpr_name`] names.
pub fn gpr_of(name: &str) -> Option<Gpr> {
    GPRS.iter().map(|(_, g)| *g).find(|g| gpr_name(*g) == name)
}
