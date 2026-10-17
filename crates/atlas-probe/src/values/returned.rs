// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The constant one return path leaves in `rax` (ATL-86): read along the path from the function's
//! entry to its `ret`, each general register held as a constant where the path's own instructions
//! put one there, or unknown with the reason. What the return is, is `rax` at the `ret`.
//!
//! ⚠ What it assumes: the path is the way the code went (the caller chose it at each branch); a
//! register the path does not write holds what the function was entered with, which is not known;
//! a call leaves every caller-saved register as the callee chose (SysV), and keeps the others.
//! Memory is never followed: a value read from it is unknown, whatever was stored there before.

use super::{low, signed, Alu, Base, Gpr, Op, Operand, Step, Unary};

/// The constant a return path leaves in `rax`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Returned {
    /// The module address of the last instruction on the path that wrote `rax` (any part of it).
    pub at: u64,
    /// The width that instruction wrote, as written: 8, 16, 32 or 64 (`mov al, 1` 8, `mov eax, 1`
    /// 32, `mov rax, 1` 64).
    pub bits: u8,
    /// `rax`'s low `bits` bits at the `ret`, zero above.
    pub value: u64,
    /// `value` read as a signed integer of `bits` bits (`or eax, -1` gives -1).
    pub signed: i64,
    /// All 64 bits of `rax`, where the path set every one of them: a 32-bit write zeroes the upper
    /// half, so `mov eax, -1` gives `Some(0xffff_ffff)`; a narrower write keeps the bits above it,
    /// so `mov al, 1` gives `None` unless the path set the rest before.
    pub rax: Option<u64>,
}

/// Why a return path leaves no constant in `rax`, with the address of the instruction the reason
/// is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NoConstant {
    /// The path has no `ret`.
    NoRet,
    /// `rax` holds, or was copied from, a value the path did not set: what the function was
    /// entered with (an argument, or what its caller left).
    Entry,
    /// A call wrote it: what the callee returned, or left in a caller-saved register.
    Call { at: u64 },
    /// An instruction read it from memory.
    Load { at: u64 },
    /// A `lea` of an address in the image (`lea rax, [rip + x]`): an address, not a constant.
    Address { at: u64 },
    /// An instruction computed it from a value that is not known (`add eax, 1` where `eax` is
    /// not, `lea eax, [rdi + 1]`).
    Computed { at: u64 },
    /// An instruction the form does not follow ([`super::Op::Other`]) wrote it.
    Other { at: u64 },
}

/// What a register holds: how many of its low bits are a known constant (0, 8, 16 or 64: a
/// 32-bit write zeroes the upper half, so it makes all 64 known), those bits, and why the bits
/// above them are not known.
struct Held {
    known: u8,
    value: u64,
    why: NoConstant,
}

impl Held {
    /// Entry: nothing of the register is known yet; it holds what the function was entered with.
    const fn entry() -> Self {
        Held {
            known: 0,
            value: 0,
            why: NoConstant::Entry,
        }
    }

    /// The register read at width `bits`: its value where that many of its low bits are known.
    fn read(&self, bits: u8) -> Option<u64> {
        if self.known >= bits {
            Some(low(self.value, bits))
        } else {
            None
        }
    }

    /// A value written at width `bits`: a 32- or 64-bit write zeroes the bits above it, a
    /// narrower one keeps them.
    fn write_value(&mut self, value: u64, bits: u8) {
        if bits >= 32 {
            self.value = low(value, bits);
            self.known = 64;
        } else {
            self.value = (self.value & !low(u64::MAX, bits)) | low(value, bits);
            self.known = self.known.max(bits);
        }
    }

    /// A reason written: the whole register is not known, for that reason.
    fn write_why(&mut self, why: NoConstant) {
        self.known = 0;
        self.why = why;
    }
}

/// Which slot the register's state is held in.
fn idx(g: Gpr) -> usize {
    match g {
        Gpr::Rax => 0,
        Gpr::Rcx => 1,
        Gpr::Rdx => 2,
        Gpr::Rbx => 3,
        Gpr::Rsp => 4,
        Gpr::Rbp => 5,
        Gpr::Rsi => 6,
        Gpr::Rdi => 7,
        Gpr::R8 => 8,
        Gpr::R9 => 9,
        Gpr::R10 => 10,
        Gpr::R11 => 11,
        Gpr::R12 => 12,
        Gpr::R13 => 13,
        Gpr::R14 => 14,
        Gpr::R15 => 15,
    }
}

/// Write `res` into `gpr` at width `bits`, and remember it as the last write of `rax` where it
/// is one (any part of it, a reason included).
fn apply(
    regs: &mut [Held; 16],
    rax_last: &mut Option<(u64, u8)>,
    at: u64,
    gpr: Gpr,
    bits: u8,
    res: Result<u64, NoConstant>,
) {
    match res {
        Ok(v) => regs[idx(gpr)].write_value(v, bits),
        Err(why) => regs[idx(gpr)].write_why(why),
    }
    if gpr == Gpr::Rax {
        *rax_last = Some((at, bits));
    }
}

/// `movzx`/`movsx` of `src`, read at its own width and zero- or sign-extended to `dst`'s.
fn extended(regs: &[Held], src: &Operand, sign: bool, at: u64) -> Result<u64, NoConstant> {
    match src {
        Operand::Reg(s) => match regs[idx(s.gpr)].read(s.bits) {
            Some(v) => Ok(if sign { signed(v, s.bits) as u64 } else { v }),
            None => Err(regs[idx(s.gpr)].why),
        },
        Operand::Mem { .. } => Err(NoConstant::Load { at }),
        Operand::Imm(..) => Err(NoConstant::Other { at }),
    }
}

/// The constant `path` leaves in `rax` at its first `ret`, or why there is none. `path` is the
/// instructions in the order the code runs them, from the function's entry; the instructions
/// after the first `ret` are not read.
pub fn returned_constant(path: &[Step]) -> Result<Returned, NoConstant> {
    let mut regs: [Held; 16] = std::array::from_fn(|_| Held::entry());
    // The `at` and the width of the last instruction that wrote `rax` (any part of it).
    let mut rax_last: Option<(u64, u8)> = None;

    for step in path {
        let at = step.at;
        match &step.op {
            Op::Ret => {
                let held = &regs[idx(Gpr::Rax)];
                if held.known == 0 {
                    return Err(held.why);
                }
                // `known` above 0 came from a write, so there is one; the fallback keeps the
                // answer out of a panic either way.
                return match rax_last {
                    Some((last_at, bits)) => Ok(Returned {
                        at: last_at,
                        bits,
                        value: low(held.value, bits),
                        signed: signed(held.value, bits),
                        rax: if held.known == 64 {
                            Some(held.value)
                        } else {
                            None
                        },
                    }),
                    None => Err(held.why),
                };
            }
            Op::Mov { dst, src } => {
                // A memory `dst` is a store: nothing is written.
                if let Operand::Reg(d) = dst {
                    match src {
                        Operand::Reg(s) => {
                            let res = regs[idx(s.gpr)]
                                .read(d.bits)
                                .map_or_else(|| Err(regs[idx(s.gpr)].why), Ok);
                            apply(&mut regs, &mut rax_last, at, d.gpr, d.bits, res);
                        }
                        Operand::Imm(i) => apply(
                            &mut regs,
                            &mut rax_last,
                            at,
                            d.gpr,
                            d.bits,
                            Ok(low(*i as u64, d.bits)),
                        ),
                        Operand::Mem { .. } => apply(
                            &mut regs,
                            &mut rax_last,
                            at,
                            d.gpr,
                            d.bits,
                            Err(NoConstant::Load { at }),
                        ),
                    }
                }
            }
            Op::Movzx { dst, src } => {
                let res = extended(&regs, src, false, at);
                apply(&mut regs, &mut rax_last, at, dst.gpr, dst.bits, res);
            }
            Op::Movsx { dst, src } => {
                let res = extended(&regs, src, true, at);
                apply(&mut regs, &mut rax_last, at, dst.gpr, dst.bits, res);
            }
            Op::Lea { dst, addr } => {
                let res = match addr.base {
                    Some(Base::Rip) => Err(NoConstant::Address { at }),
                    _ => {
                        // `base + index * scale + disp`, the parts that are not there 0, all
                        // wrapping; a register not known makes the address one.
                        let res = match addr.base {
                            Some(Base::Gpr(g)) => regs[idx(g)].read(64),
                            // Nothing there: 0. `rip` answered `Address` above.
                            None | Some(Base::Rip) => Some(0),
                        };
                        let res = res.and_then(|base| match addr.index {
                            Some((g, scale)) => regs[idx(g)].read(64).map(|index| {
                                base.wrapping_add(index.wrapping_mul(u64::from(scale)))
                            }),
                            None => Some(base),
                        });
                        res.map(|v| v.wrapping_add(addr.disp as u64))
                            .ok_or(NoConstant::Computed { at })
                    }
                };
                apply(&mut regs, &mut rax_last, at, dst.gpr, dst.bits, res);
            }
            Op::Alu { op, dst, src } => {
                // A memory `dst` writes nothing.
                if let Operand::Reg(d) = dst {
                    let w = d.bits;
                    let res = match src {
                        // The idiom does not read the register.
                        Operand::Reg(s) if (*op == Alu::Xor || *op == Alu::Sub) && *s == *d => {
                            Ok(0)
                        }
                        Operand::Imm(i)
                            if *op == Alu::Or && low(*i as u64, w) == low(u64::MAX, w) =>
                        {
                            Ok(u64::MAX)
                        }
                        Operand::Imm(i) if *op == Alu::And && low(*i as u64, w) == 0 => Ok(0),
                        Operand::Mem { .. } => Err(NoConstant::Load { at }),
                        _ => match regs[idx(d.gpr)].read(w) {
                            None => Err(NoConstant::Computed { at }),
                            Some(dv) => {
                                let sv = match src {
                                    Operand::Reg(s) => regs[idx(s.gpr)].read(w),
                                    Operand::Imm(i) => Some(low(*i as u64, w)),
                                    // Memory gave `Load` above.
                                    Operand::Mem { .. } => None,
                                };
                                match sv {
                                    None => Err(NoConstant::Computed { at }),
                                    Some(sv) => Ok(match op {
                                        Alu::Add => dv.wrapping_add(sv),
                                        Alu::Sub => dv.wrapping_sub(sv),
                                        Alu::And => dv & sv,
                                        Alu::Or => dv | sv,
                                        Alu::Xor => dv ^ sv,
                                    }),
                                }
                            }
                        },
                    };
                    apply(&mut regs, &mut rax_last, at, d.gpr, w, res);
                }
            }
            Op::Unary { op, dst } => {
                if let Operand::Reg(d) = dst {
                    let res = match regs[idx(d.gpr)].read(d.bits) {
                        None => Err(NoConstant::Computed { at }),
                        Some(v) => Ok(match op {
                            Unary::Inc => v.wrapping_add(1),
                            Unary::Dec => v.wrapping_sub(1),
                            Unary::Neg => v.wrapping_neg(),
                            Unary::Not => !v,
                        }),
                    };
                    apply(&mut regs, &mut rax_last, at, d.gpr, d.bits, res);
                }
            }
            // The path already is the way the code went.
            Op::Cmp { .. } | Op::Test { .. } | Op::Jcc { .. } | Op::Jmp { .. } => {}
            Op::Call { .. } => {
                for g in Gpr::CALLER_SAVED {
                    apply(
                        &mut regs,
                        &mut rax_last,
                        at,
                        g,
                        64,
                        Err(NoConstant::Call { at }),
                    );
                }
            }
            Op::Push { .. } | Op::Pop { .. } | Op::Leave | Op::Write { .. } | Op::Other { .. } => {
                for g in step.op.unfollowed().map(|u| u.writes).unwrap_or_default() {
                    apply(
                        &mut regs,
                        &mut rax_last,
                        at,
                        g,
                        64,
                        Err(NoConstant::Other { at }),
                    );
                }
            }
        }
    }
    Err(NoConstant::NoRet)
}
