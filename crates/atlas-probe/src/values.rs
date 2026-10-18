// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The values a result takes, read from the function's code (ATL-86): the constant one return path
//! leaves in `rax` ([`returned::returned_constant`]), and the constants a caller compares a
//! callee's result with after the call ([`compared::compared_constants`]).
//!
//! Both read a path in a small instruction form of their own, [`Step`]: the few operations they
//! follow, and [`Op::Other`] for every other instruction, by the registers it writes and whether it
//! reads or writes the flags. Nothing here decodes: the wiring converts iced-x86's `Instruction`,
//! the decoder [`crate::disasm`] and [`crate::trace`] use, into it, one instruction at a time:
//!
//! - `mov`, `movabs` → [`Op::Mov`]; `movzx` → [`Op::Movzx`]; `movsx`, `movsxd` → [`Op::Movsx`],
//!   and `cdqe`, `cwde`, `cbw` as the `movsx` they are (`cdqe` is `movsx rax, eax`);
//! - `lea` → [`Op::Lea`]; `add`, `sub`, `and`, `or`, `xor` → [`Op::Alu`]; `inc`, `dec`, `neg`,
//!   `not` → [`Op::Unary`]; `cmp` → [`Op::Cmp`]; `test` → [`Op::Test`];
//! - a conditional jump → [`Op::Jcc`]; `jmp` → [`Op::Jmp`]; `call` → [`Op::Call`]; `ret` →
//!   [`Op::Ret`];
//! - `push` → [`Op::Push`]; `pop` → [`Op::Pop`]; `leave` → [`Op::Leave`] (ATL-88.6);
//! - any other instruction that writes memory → [`Op::Write`], with the address and the bytes
//!   it writes where the form has them, and what [`Op::Other`] would say of it;
//! - anything else, and any of the above naming `ah`, `bh`, `ch` or `dh` (which [`Reg`] has no
//!   form for), → [`Op::Other`] with every general register it writes (`setz al` writes `rax`
//!   and reads the flags, `cdq` writes `rdx`).
//!
//! [`returned`] and [`compared`] follow none of push, pop, leave or a memory write: they read each
//! as the [`Op::Other`] it was before the form had it ([`Op::unfollowed`]).
//!
//! An immediate is kept as the instruction applies it, sign-extended to 64 bits as iced gives it;
//! only its low bits at the operation's width count ([`low`]), so `or eax, -1` and
//! `or eax, 0xffffffff` are the same operation here.
//!
//! ⚠ A path is a listing read along one way through the code, `Static` evidence like
//! [`crate::patterns`], never an observation of a run: which way the code goes at a branch is the
//! caller's choice of path, not something read here. [`walk`] chooses them: every path of a
//! function's code to each of its `ret`s, and every path after a call site, converted by
//! [`form`]. The kernel interface scan (ATL-88 stage 3) reads every path from a function's entry to
//! a call site ([`paths`]) and what each register holds along each ([`held`]).

pub mod compared;
pub mod form;
pub mod held;
pub mod paths;
pub mod returned;
pub mod walk;

/// A general register, whole: the sixteen of x86-64.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Gpr {
    Rax,
    Rcx,
    Rdx,
    Rbx,
    Rsp,
    Rbp,
    Rsi,
    Rdi,
    R8,
    R9,
    R10,
    R11,
    R12,
    R13,
    R14,
    R15,
}

impl Gpr {
    /// The registers a SysV callee may leave changed: what a call overwrites. `rbx`, `rbp`, `rsp`
    /// and `r12`..`r15` a callee keeps.
    pub const CALLER_SAVED: [Gpr; 9] = [
        Gpr::Rax,
        Gpr::Rcx,
        Gpr::Rdx,
        Gpr::Rsi,
        Gpr::Rdi,
        Gpr::R8,
        Gpr::R9,
        Gpr::R10,
        Gpr::R11,
    ];
}

/// A general register as an instruction names it: which one, and the width of the part named, 8,
/// 16, 32 or 64 bits (`al` 8, `ax` 16, `eax` 32, `rax` 64; `r8b`, `r8w`, `r8d`, `r8` likewise).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Reg {
    pub gpr: Gpr,
    pub bits: u8,
}

impl Reg {
    /// The register's low byte: `al`.
    pub const fn r8(gpr: Gpr) -> Reg {
        Reg { gpr, bits: 8 }
    }
    /// Its low 16 bits: `ax`.
    pub const fn r16(gpr: Gpr) -> Reg {
        Reg { gpr, bits: 16 }
    }
    /// Its low 32 bits: `eax`.
    pub const fn r32(gpr: Gpr) -> Reg {
        Reg { gpr, bits: 32 }
    }
    /// All of it: `rax`.
    pub const fn r64(gpr: Gpr) -> Reg {
        Reg { gpr, bits: 64 }
    }
}

/// What an address is computed from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Base {
    /// A general register, read whole.
    Gpr(Gpr),
    /// The instruction pointer: the address is in the image, and [`Addr::disp`] is that address as
    /// the wiring resolved it (`rip` + displacement), a module address.
    Rip,
}

/// The address an instruction computes: `base + index * scale + disp`, each part optional.
/// `lea eax, [5]` has neither base nor index and `disp` 5.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Addr {
    pub base: Option<Base>,
    /// The index register, read whole, and its scale: 1, 2, 4 or 8.
    pub index: Option<(Gpr, u8)>,
    pub disp: i64,
}

/// An operand: a register, an immediate, or memory of `bits` width at an address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Operand {
    Reg(Reg),
    /// An immediate, sign-extended to 64 bits; only its low bits at the operation's width count.
    Imm(i64),
    Mem {
        addr: Addr,
        bits: u8,
    },
}

/// The two-operand arithmetic and logic [`Op::Alu`] follows: `dst = dst <op> src`, flags written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Alu {
    Add,
    Sub,
    And,
    Or,
    Xor,
}

/// The one-operand arithmetic [`Op::Unary`] follows. `inc`, `dec` and `neg` write the flags; `not`
/// does not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Unary {
    Inc,
    Dec,
    Neg,
    Not,
}

/// A conditional jump's condition, as its mnemonic names it (`je` is [`Cond::E`], `jb` [`Cond::B`],
/// `jg` [`Cond::G`]); the aliases (`jz`, `jc`, `jnle`) are the same conditions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Cond {
    O,
    No,
    B,
    Ae,
    E,
    Ne,
    Be,
    A,
    S,
    Ns,
    P,
    Np,
    L,
    Ge,
    Le,
    G,
}

/// One instruction of the form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    /// `mov dst, src`. x86 gives both the same width; a memory `dst` is a store, which writes no
    /// register.
    Mov { dst: Operand, src: Operand },
    /// `movzx dst, src`: `src` (a register or memory, of its own width) zero-extended to `dst`'s.
    Movzx { dst: Reg, src: Operand },
    /// `movsx dst, src`, `movsxd`, `cdqe`, `cwde`, `cbw`: `src` sign-extended to `dst`'s width.
    Movsx { dst: Reg, src: Operand },
    /// `lea dst, [addr]`: the address computed, nothing read from it.
    Lea { dst: Reg, addr: Addr },
    /// `add`, `sub`, `and`, `or`, `xor`: `dst = dst <op> src` at `dst`'s width, flags written.
    Alu { op: Alu, dst: Operand, src: Operand },
    /// `inc`, `dec`, `neg`, `not` of `dst`.
    Unary { op: Unary, dst: Operand },
    /// `cmp a, b`: flags written from `a - b`, nothing else.
    Cmp { a: Operand, b: Operand },
    /// `test a, b`: flags written from `a & b`, nothing else.
    Test { a: Operand, b: Operand },
    /// A conditional jump: reads the flags.
    Jcc { cond: Cond, target: u64 },
    /// `jmp`: `target` where it is direct, `None` for an indirect jump (`jmp rax`,
    /// `jmp [table + rcx*8]`).
    Jmp { target: Option<u64> },
    /// `call`: `target` where it is direct, `None` for an indirect call.
    Call { target: Option<u64> },
    /// `ret`.
    Ret,
    /// `push src`: rsp -= 8, then the 64 bits of `src` stored at `[rsp]`. The flags are left.
    Push { src: Operand },
    /// `pop dst`: the 64 bits at `[rsp]` into `dst`, then rsp += 8. The flags are left.
    Pop { dst: Operand },
    /// `leave`: rsp = rbp, then `pop rbp`. The flags are left.
    Leave,
    /// Any other instruction that writes memory (`movaps [rsp+0x10], xmm0`, `rep stosq`, `xchg
    /// [rdi], eax`, `cmpxchg`, `setcc [mem]`): the address written where it has one memory operand
    /// the form has an address for (`None` otherwise), how many bytes from it (0 where the count is
    /// not fixed: a string instruction writes from `rdi` on), every general register it writes, and
    /// whether it reads or writes the flags, as [`Op::Other`] says them.
    Write {
        addr: Option<Addr>,
        bytes: u16,
        writes: Vec<Gpr>,
        reads_flags: bool,
        writes_flags: bool,
    },
    /// Any other instruction: every general register it writes, and whether it reads or writes the
    /// flags.
    Other {
        writes: Vec<Gpr>,
        reads_flags: bool,
        writes_flags: bool,
    },
}

/// What an instruction [`returned`] and [`compared`] do not follow does to the registers and the
/// flags: the general registers it writes, and whether it reads or writes the flags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unfollowed {
    pub writes: Vec<Gpr>,
    pub reads_flags: bool,
    pub writes_flags: bool,
}

impl Op {
    /// The operation as an instruction [`returned`] and [`compared`] do not follow: [`Op::Other`],
    /// and [`Op::Push`], [`Op::Pop`], [`Op::Leave`] and [`Op::Write`], which they read as the
    /// `Other` each was before the form had it (`push` writes `rsp`, `pop rbx` writes `rbx` and
    /// `rsp`, `leave` writes `rsp` and `rbp`, none of them the flags). `None` for an operation
    /// they follow.
    pub fn unfollowed(&self) -> Option<Unfollowed> {
        let quiet = |writes: Vec<Gpr>| Unfollowed {
            writes,
            reads_flags: false,
            writes_flags: false,
        };
        match self {
            Op::Push { .. } => Some(quiet(vec![Gpr::Rsp])),
            Op::Pop { dst } => {
                let mut writes = vec![Gpr::Rsp];
                if let Operand::Reg(r) = dst {
                    writes.push(r.gpr);
                }
                writes.sort();
                writes.dedup();
                Some(quiet(writes))
            }
            Op::Leave => Some(quiet(vec![Gpr::Rsp, Gpr::Rbp])),
            Op::Write {
                writes,
                reads_flags,
                writes_flags,
                ..
            }
            | Op::Other {
                writes,
                reads_flags,
                writes_flags,
            } => Some(Unfollowed {
                writes: writes.clone(),
                reads_flags: *reads_flags,
                writes_flags: *writes_flags,
            }),
            _ => None,
        }
    }
}

/// One instruction of a path: its module address and its operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub at: u64,
    pub op: Op,
}

/// `value`'s low `bits` bits, zero above (`bits` 64 or more: all of it).
pub fn low(value: u64, bits: u8) -> u64 {
    if bits >= 64 {
        value
    } else {
        value & ((1u64 << bits) - 1)
    }
}

/// `value`'s low `bits` bits read as a signed integer of that width: `signed(0xff, 8)` is -1,
/// `signed(0xffff_ffff, 32)` is -1, `signed(0x7f, 8)` is 127.
pub fn signed(value: u64, bits: u8) -> i64 {
    if bits == 0 {
        return 0;
    }
    if bits >= 64 {
        return value as i64;
    }
    let shift = 64 - u32::from(bits);
    ((low(value, bits) << shift) as i64) >> shift
}
