// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The constants a caller compares a callee's result with (ATL-86): read along the path after the
//! call site, the result held in `rax` and in every register it is moved into, until the result
//! and every copy of it are overwritten, a call takes them, or the function returns. A
//! `cmp` of a copy with an immediate, a `test` of one with itself, and an `add`, `sub`, `inc` or
//! `dec` of one whose flags a conditional jump reads are each a compare, with the jump that
//! uses it.
//!
//! ⚠ What it assumes: the path is the way the code went (the caller chose it at each branch). A
//! compare says which constant the result equals when the compare's zero flag is set; what an
//! ordering condition (`jl`, `ja`) makes of it is the jump's, kept beside it, not read here. A
//! table the result indexes (a switch's jump table, or an array) is not followed.

use std::collections::HashMap;

use super::{low, signed, Addr, Alu, Cond, Gpr, Op, Operand, Reg, Step, Unary};

/// A conditional jump that reads a compare's flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Branch {
    /// The jump's module address.
    pub at: u64,
    pub cond: Cond,
    pub target: u64,
}

/// One compare of the result with a constant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Compared {
    /// The module address of the comparing instruction (`cmp`, `test`, `add`, `sub`, `inc`,
    /// `dec`).
    pub at: u64,
    /// The register compared as the instruction names it: `eax`, `al`, or a copy (`ecx`).
    pub reg: Reg,
    /// The constant the result equals when the compare's zero flag is set, the low `reg.bits`
    /// bits, zero above: `cmp eax, 1` gives 1, `test eax, eax` 0, `dec eax` 1.
    pub value: u64,
    /// `value` read as a signed integer of `reg.bits` bits (`cmp eax, -1` gives -1).
    pub signed: i64,
    /// What `add`, `sub`, `inc` and `dec` before this compare took off the result in the register
    /// compared, the low `reg.bits` bits: 0 when the register holds the result as it was returned.
    /// `dec eax; cmp eax, 4` compares with 5, `offset` 1.
    pub offset: u64,
    /// The conditional jump that reads this compare's flags, where the next instruction after it
    /// that reads or writes the flags is one.
    pub jcc: Option<Branch>,
}

/// Where reading the result stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum End {
    /// The instruction that overwrote the last register holding the result.
    Overwritten { at: u64 },
    /// A call, which takes the result with it.
    Call { at: u64 },
    /// A switch: an indirect jump, or a memory operand or `lea` indexed by the result
    /// (`[rcx + rax*4]`), as a switch reads its jump table. An array the result indexes ends it
    /// the same way: the two are not told apart here.
    Switch { at: u64 },
    /// A `ret`: the result, or what is left of it, is passed to the function's own caller.
    Returned { at: u64 },
    /// The path ran out with the result still held.
    PathEnds,
}

/// Every compare of the result on a path, in path order, and where reading stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Compares {
    pub compared: Vec<Compared>,
    pub end: End,
}

/// The constants the result of a call is compared with on `after`: the instructions after the
/// call site, in the order the code runs them, the result in `rax` as the first one runs.
pub fn compared_constants(after: &[Step]) -> Compares {
    let mut holders: HashMap<Gpr, u64> = HashMap::new();
    holders.insert(Gpr::Rax, 0);
    let mut compared = Vec::new();

    for (i, step) in after.iter().enumerate() {
        let at = step.at;
        let rest = &after[i + 1..];

        // The stops, before anything else.
        match &step.op {
            Op::Call { .. } => {
                return Compares {
                    compared,
                    end: End::Call { at },
                }
            }
            Op::Ret => {
                return Compares {
                    compared,
                    end: End::Returned { at },
                }
            }
            Op::Jmp { target: None } => {
                return Compares {
                    compared,
                    end: End::Switch { at },
                }
            }
            _ => {}
        }
        if index_is_holder(&step.op, &holders) {
            return Compares {
                compared,
                end: End::Switch { at },
            };
        }

        // A compare of a holder with an immediate, or of one with itself.
        match &step.op {
            Op::Cmp {
                a: Operand::Reg(r),
                b: Operand::Imm(i),
            } => {
                if let Some(&offset) = holders.get(&r.gpr) {
                    let value = offset.wrapping_add(*i as u64);
                    push(&mut compared, at, *r, value, offset, next_jcc(rest));
                }
            }
            Op::Test {
                a: Operand::Reg(x),
                b: Operand::Reg(y),
            } if x.gpr == y.gpr => {
                if let Some(&offset) = holders.get(&x.gpr) {
                    push(&mut compared, at, *x, offset, offset, next_jcc(rest));
                }
            }
            _ => {}
        }

        // An add, sub, inc or dec of a holder: the offset it takes off.
        let taken = match &step.op {
            Op::Alu {
                op: Alu::Sub,
                dst: Operand::Reg(r),
                src: Operand::Imm(i),
            } => holders
                .get(&r.gpr)
                .map(|&k| (*r, k.wrapping_add(*i as u64))),
            Op::Alu {
                op: Alu::Add,
                dst: Operand::Reg(r),
                src: Operand::Imm(i),
            } => holders
                .get(&r.gpr)
                .map(|&k| (*r, k.wrapping_sub(*i as u64))),
            Op::Unary {
                op: Unary::Dec,
                dst: Operand::Reg(r),
            } => holders.get(&r.gpr).map(|&k| (*r, k.wrapping_add(1))),
            Op::Unary {
                op: Unary::Inc,
                dst: Operand::Reg(r),
            } => holders.get(&r.gpr).map(|&k| (*r, k.wrapping_sub(1))),
            _ => None,
        };
        match taken {
            Some((reg, offset2)) => {
                let offset = holders[&reg.gpr];
                if let Some(jump) = next_jcc(rest) {
                    push(&mut compared, at, reg, offset2, offset, Some(jump));
                }
                holders.insert(reg.gpr, offset2);
            }
            None => forget_writes(&step.op, &mut holders),
        }

        // The last holder, and every copy of it, is gone: the result is lost.
        if holders.is_empty() {
            return Compares {
                compared,
                end: End::Overwritten { at },
            };
        }
    }

    Compares {
        compared,
        end: End::PathEnds,
    }
}

/// One compare of `reg` (as the instruction names it) with `value`, taken off by `offset`,
/// with the jump `jcc` that reads its flags.
fn push(
    compared: &mut Vec<Compared>,
    at: u64,
    reg: Reg,
    value: u64,
    offset: u64,
    jcc: Option<Branch>,
) {
    let value = low(value, reg.bits);
    compared.push(Compared {
        at,
        reg,
        value,
        signed: signed(value, reg.bits),
        offset: low(offset, reg.bits),
        jcc,
    });
}

/// The jump `rest`'s first instruction that is one: the next conditional jump, or `None` where
/// a call, a ret, an indirect jump, or an instruction that reads or writes the flags is first.
/// Movs, movzx, movsx, lea, a `not`, a direct jmp, and a flag-quiet other instruction leave
/// the flags, and are looked past.
fn next_jcc(rest: &[Step]) -> Option<Branch> {
    for step in rest {
        match &step.op {
            Op::Jcc { cond, target } => {
                return Some(Branch {
                    at: step.at,
                    cond: *cond,
                    target: *target,
                })
            }
            Op::Call { .. } | Op::Ret | Op::Jmp { target: None } => return None,
            Op::Alu { .. } | Op::Cmp { .. } | Op::Test { .. } => return None,
            Op::Unary { op, .. } if *op != Unary::Not => return None,
            op if op
                .unfollowed()
                .is_some_and(|u| u.reads_flags || u.writes_flags) =>
            {
                return None
            }
            _ => {}
        }
    }
    None
}

/// Whether the instruction reads a holder through a memory operand's index (`[base + holder*scale
/// + disp]`), or a `lea` of an address indexed by one: a switch on the result.
fn index_is_holder(op: &Op, holders: &HashMap<Gpr, u64>) -> bool {
    let index_is = |addr: &Addr| {
        addr.index
            .is_some_and(|(gpr, _)| holders.contains_key(&gpr))
    };
    let mem_indexes =
        |operand: &Operand| matches!(operand, Operand::Mem { addr, .. } if index_is(addr));
    match op {
        Op::Mov { dst, src } => mem_indexes(dst) || mem_indexes(src),
        Op::Movzx { src, .. } | Op::Movsx { src, .. } => mem_indexes(src),
        Op::Alu { dst, src, .. } => mem_indexes(dst) || mem_indexes(src),
        Op::Unary { dst, .. } => mem_indexes(dst),
        Op::Cmp { a, b } => mem_indexes(a) || mem_indexes(b),
        Op::Test { a, b } => mem_indexes(a) || mem_indexes(b),
        Op::Lea { addr, .. } => index_is(addr),
        _ => false,
    }
}

/// The registers the instruction writes that stop being holders: a mov, movzx or movsx from a
/// holder copies it into its destination, and every other register written loses the result.
/// A memory destination writes no register, and `cmp`, `test`, the jumps and `ret` write none.
fn forget_writes(op: &Op, holders: &mut HashMap<Gpr, u64>) {
    match op {
        Op::Mov {
            dst: Operand::Reg(dst),
            src: Operand::Reg(src),
        } => {
            copy_or_forget(*src, *dst, holders);
        }
        Op::Movzx {
            dst,
            src: Operand::Reg(src),
        }
        | Op::Movsx {
            dst,
            src: Operand::Reg(src),
        } => {
            copy_or_forget(*src, *dst, holders);
        }
        Op::Mov {
            dst: Operand::Reg(dst),
            ..
        }
        | Op::Alu {
            dst: Operand::Reg(dst),
            ..
        }
        | Op::Unary {
            dst: Operand::Reg(dst),
            ..
        }
        | Op::Lea { dst, .. } => {
            holders.remove(&dst.gpr);
        }
        op => {
            for gpr in op.unfollowed().map(|u| u.writes).unwrap_or_default() {
                holders.remove(&gpr);
            }
        }
    }
}

/// `src` holding the result copies it into `dst`, and a `dst` written from anything else loses
/// the result.
fn copy_or_forget(src: Reg, dst: Reg, holders: &mut HashMap<Gpr, u64>) {
    match holders.get(&src.gpr) {
        Some(&offset) => {
            holders.insert(dst.gpr, offset);
        }
        None => {
            holders.remove(&dst.gpr);
        }
    }
}
