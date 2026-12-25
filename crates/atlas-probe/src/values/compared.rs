// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The constants a caller compares a callee's result with (ATL-86): read along the path after the
//! call site, the result held in `rax` and in every register it is moved into, until the result
//! and every copy of it are overwritten, a call takes them, or the function returns. A
//! `cmp` of a copy with an immediate, a `test` of one with itself, and an `add`, `sub`, `inc` or
//! `dec` of one whose flags a conditional jump reads are each a compare, with the jump that
//! uses it. A register written by any instruction but a copy of the result no longer holds it
//! (`forget_writes`); one written in its low 8 or 16 bits only holds it in those (`Holder`), and a
//! compare of more of it is none. What was taken off wraps at the width it was taken off at, and a
//! compare of an extended register with what its extension cannot give is none either.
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

/// What was done to the result on its way into a register, one step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Done {
    /// `by` taken off by an `add`, `sub`, `inc` or `dec`, which wraps at its own width.
    Taken { by: u64 },
    /// The low `from` bits extended over the rest: by their sign, or by zeros, as a 32-bit write
    /// does too.
    Extended { from: u8, sign: bool },
}

/// What a register holds of the result: its low `bits` bits are the result's, with `done` to them
/// in order. A write of 32 or 64 bits sets the whole register (64); a narrower one leaves the bits
/// above it what they were, which the result is not in (8 or 16).
#[derive(Debug, Clone)]
struct Holder {
    bits: u8,
    /// All that was taken off together.
    offset: u64,
    done: Vec<Done>,
}

impl Holder {
    /// The register once `by` is taken off it at `reg`'s width.
    fn taken(&self, reg: Reg, by: u64) -> Holder {
        let mut after = self.clone();
        after.offset = after.offset.wrapping_add(by);
        after.done.push(Done::Taken { by });
        after.written(reg, reg, false)
    }

    /// What a register holds once the value read as `read` is written at `written`'s width,
    /// extended by its sign or by zeros: a read wider than what is held passes on only what is.
    fn written(&self, read: Reg, written: Reg, sign: bool) -> Holder {
        let mut after = self.clone();
        if read.bits < written.bits {
            after.done.push(Done::Extended {
                from: read.bits,
                sign,
            });
        }
        if written.bits == 32 {
            after.done.push(Done::Extended {
                from: 32,
                sign: false,
            });
        }
        after.bits = match written.bits {
            _ if read.bits > self.bits => self.bits,
            32.. => 64,
            narrow => narrow,
        };
        after
    }

    /// The result where the register read as `reg` equals `value`, extended as the register was;
    /// `None` where not all of what is read is the result, or no result makes them equal (0x100
    /// of a zero-extended byte).
    fn equal(&self, reg: Reg, value: u64) -> Option<u64> {
        if reg.bits > self.bits {
            return None;
        }
        // Undone from the last step back: each says the low `bits` bits of what it was done to.
        let (mut bits, mut value) = (reg.bits, low(value, reg.bits));
        for done in self.done.iter().rev() {
            match *done {
                Done::Taken { by } => value = low(value.wrapping_add(by), bits),
                Done::Extended { from, sign } if from < bits => {
                    if low(extended(value, from, sign), bits) != value {
                        return None;
                    }
                    (bits, value) = (from, low(value, from));
                }
                Done::Extended { .. } => {}
            }
        }
        for done in &self.done {
            if let Done::Extended { from, sign } = *done {
                value = extended(value, from, sign);
            }
        }
        Some(low(value, reg.bits))
    }
}

/// `value`'s low `from` bits extended to 64, by their sign or by zeros.
fn extended(value: u64, from: u8, sign: bool) -> u64 {
    if sign {
        signed(value, from) as u64
    } else {
        low(value, from)
    }
}

/// The constants the result of a call is compared with on `after`: the instructions after the
/// call site, in the order the code runs them, the result in `rax` as the first one runs.
pub fn compared_constants(after: &[Step]) -> Compares {
    let mut holders: HashMap<Gpr, Holder> = HashMap::new();
    holders.insert(
        Gpr::Rax,
        Holder {
            bits: 64,
            offset: 0,
            done: Vec::new(),
        },
    );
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
                if let Some(held) = holders.get(&r.gpr) {
                    push(&mut compared, at, *r, held, *i as u64, next_jcc(rest));
                }
            }
            Op::Test {
                a: Operand::Reg(x),
                b: Operand::Reg(y),
            } if x.gpr == y.gpr => {
                if let Some(held) = holders.get(&x.gpr) {
                    push(&mut compared, at, *x, held, 0, next_jcc(rest));
                }
            }
            _ => {}
        }

        // An add, sub, inc or dec of a holder: what it takes off.
        let taken = match &step.op {
            Op::Alu {
                op: Alu::Sub,
                dst: Operand::Reg(r),
                src: Operand::Imm(i),
            } => Some((*r, *i as u64)),
            Op::Alu {
                op: Alu::Add,
                dst: Operand::Reg(r),
                src: Operand::Imm(i),
            } => Some((*r, (*i as u64).wrapping_neg())),
            Op::Unary {
                op: Unary::Dec,
                dst: Operand::Reg(r),
            } => Some((*r, 1)),
            Op::Unary {
                op: Unary::Inc,
                dst: Operand::Reg(r),
            } => Some((*r, 1u64.wrapping_neg())),
            _ => None,
        };
        match taken.and_then(|(reg, by)| Some((reg, by, holders.get(&reg.gpr)?))) {
            Some((reg, by, held)) => {
                // Its flags compare what it took off with what the register held: `sub eax, 3`
                // is zero where that was 3.
                if let Some(jump) = next_jcc(rest) {
                    push(&mut compared, at, reg, held, by, Some(jump));
                }
                let after = held.taken(reg, by);
                holders.insert(reg.gpr, after);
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

/// One compare of `reg` (as the instruction names it), which holds `held`, with `value`, with the
/// jump `jcc` that reads its flags; none where the result cannot make them equal.
fn push(
    compared: &mut Vec<Compared>,
    at: u64,
    reg: Reg,
    held: &Holder,
    value: u64,
    jcc: Option<Branch>,
) {
    if let Some(value) = held.equal(reg, value) {
        compared.push(Compared {
            at,
            reg,
            value,
            signed: signed(value, reg.bits),
            offset: low(held.offset, reg.bits),
            jcc,
        });
    }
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
fn index_is_holder(op: &Op, holders: &HashMap<Gpr, Holder>) -> bool {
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
/// holder copies it into its destination, and every other register written, a load's of any kind
/// too, loses the result. A memory destination writes no register, and `cmp`, `test`, the jumps
/// and `ret` write none. Every operation is named, so one added to the form is placed here before
/// it compiles.
fn forget_writes(op: &Op, holders: &mut HashMap<Gpr, Holder>) {
    match op {
        Op::Mov {
            dst: Operand::Reg(dst),
            src: Operand::Reg(src),
        }
        | Op::Movzx {
            dst,
            src: Operand::Reg(src),
        } => copy_or_forget(*src, *dst, false, holders),
        Op::Movsx {
            dst,
            src: Operand::Reg(src),
        } => copy_or_forget(*src, *dst, true, holders),
        Op::Mov {
            dst: Operand::Reg(dst),
            src: Operand::Mem { .. } | Operand::Imm(_),
        }
        | Op::Movzx {
            dst,
            src: Operand::Mem { .. } | Operand::Imm(_),
        }
        | Op::Movsx {
            dst,
            src: Operand::Mem { .. } | Operand::Imm(_),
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
        Op::Mov {
            dst: Operand::Mem { .. } | Operand::Imm(_),
            ..
        }
        | Op::Alu {
            dst: Operand::Mem { .. } | Operand::Imm(_),
            ..
        }
        | Op::Unary {
            dst: Operand::Mem { .. } | Operand::Imm(_),
            ..
        }
        | Op::Cmp { .. }
        | Op::Test { .. }
        | Op::Jcc { .. }
        | Op::Jmp { .. } => {}
        // Both end the reading before this is asked.
        Op::Call { .. } | Op::Ret => {}
        Op::Push { .. } | Op::Pop { .. } | Op::Leave | Op::Write { .. } | Op::Other { .. } => {
            for gpr in op.unfollowed().map(|u| u.writes).unwrap_or_default() {
                holders.remove(&gpr);
            }
        }
    }
}

/// `src` holding the result copies it into `dst`, extended by its `sign` or by zeros, and a `dst`
/// written from anything else loses the result.
fn copy_or_forget(src: Reg, dst: Reg, sign: bool, holders: &mut HashMap<Gpr, Holder>) {
    match holders.get(&src.gpr) {
        Some(held) => {
            let copy = held.written(src, dst, sign);
            holders.insert(dst.gpr, copy);
        }
        None => {
            holders.remove(&dst.gpr);
        }
    }
}
