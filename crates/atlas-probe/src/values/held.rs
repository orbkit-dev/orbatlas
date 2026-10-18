// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What each general register holds along one path (ATL-88.17, the kernel interface scan's K3b):
//! the path's instructions in the form ([`Step`]) read one after another from the function's entry,
//! each register held as a constant, an address in the image, an address in the function's frame,
//! a call's result, or not known with why ([`Held`]).
//!
//! ⚠ What it assumes: the path is a way the code can go, entered at the function's start, and
//! which way is taken is not known; a register the path does not write holds what the function
//! was entered with, which is not known, and `rsp` is the frame's entry; a call returns, writes
//! its result in `rax`, may leave every other caller-saved register changed and keeps `rbx`,
//! `rbp`, `rsp` and `r12`..`r15` (System V); memory is not followed (a load gives
//! [`Why::Load`]). The constants agree with [`super::returned::returned_constant`]'s wherever both
//! read an instruction.

use super::{low, signed, Addr, Alu, Base, Gpr, Op, Operand, Reg, Step, Unary};

/// Why a register's value is not known, with the address of the instruction it is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Why {
    /// What the function was entered with: an argument passed on, or what its caller left.
    Entry,
    /// A call on the path wrote it: a caller-saved register the callee may leave changed.
    Call { at: u64 },
    /// Read from memory the path does not follow.
    Load { at: u64 },
    /// Computed from a value that is not known, or an address cut to fewer than 64 bits.
    Computed { at: u64 },
    /// Written by an instruction the form does not follow ([`Op::Other`], [`Op::Write`]).
    Other { at: u64 },
    /// `rsp` was written with what is no address in the frame (`and rsp, -16`, `mov rsp, rax`), so
    /// where the frame is is not known from there on.
    FrameLost { at: u64 },
}

/// What a register holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Held {
    /// A constant: its low `known` bits are `value`'s, `value` zero above them. A register's
    /// `known` is 8, 16 or 64 (a 32-bit write zeroes the upper half); a read is at its width.
    Const { value: u64, known: u8 },
    /// An address in the image: a rip-relative `lea`, or a constant offset from one.
    Image { address: u64 },
    /// An address in the function's frame: `offset` bytes from `rsp` as the function was entered.
    Frame { offset: i64 },
    /// The low `bits` bits of what the call at `call` returned in `rax` (64, or fewer after a
    /// narrower copy), and nothing known above them.
    Result { call: u64, bits: u8 },
    /// Not known, and why.
    Unknown(Why),
}

/// What every general register holds at one point of a path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct State {
    /// Each register's value and the address of the instruction that last wrote it (`None`: not
    /// written on the path), by [`Gpr`]'s order.
    regs: [(Held, Option<u64>); 16],
}

fn idx(g: Gpr) -> usize {
    g as usize
}

/// `h` read at `bits`: a constant's low bits where that many are known; an address only whole; a
/// result at most as wide as it is. A narrower read than the value holds is
/// [`Why::Computed`] at `at`, the instruction that cut it (at a read with no instruction, the one
/// that last wrote the register).
fn narrow(h: Held, bits: u8, at: Option<u64>) -> Held {
    let computed = || Held::Unknown(at.map_or(Why::Entry, |at| Why::Computed { at }));
    match h {
        Held::Const { value, known } if known >= bits => Held::Const {
            value: low(value, bits),
            known: bits,
        },
        Held::Image { .. } | Held::Frame { .. } if bits >= 64 => h,
        Held::Result { call, bits: b } if bits <= b => Held::Result { call, bits },
        Held::Unknown(_) => h,
        _ => computed(),
    }
}

/// A constant of `bits` width.
fn constant(value: u64, bits: u8) -> Held {
    Held::Const {
        value: low(value, bits),
        known: bits,
    }
}

impl State {
    /// The state at a function's entry: every register what the function was entered with, `rsp`
    /// the frame's entry.
    pub fn entry() -> State {
        let mut regs = [(Held::Unknown(Why::Entry), None); 16];
        regs[idx(Gpr::Rsp)].0 = Held::Frame { offset: 0 };
        State { regs }
    }

    /// The register read at its width: a constant's low bits where that many are known, an
    /// address only at 64 bits, a call's result at most as wide as it was kept; anything else
    /// [`Why::Computed`] at the instruction that last wrote the register.
    pub fn read(&self, r: Reg) -> Held {
        let (h, last) = self.regs[idx(r.gpr)];
        narrow(h, r.bits, last)
    }

    /// The register read by the instruction at `at`.
    fn read_in(&self, r: Reg, at: u64) -> Held {
        narrow(self.regs[idx(r.gpr)].0, r.bits, Some(at))
    }

    /// `h` written into `r` at its width by the instruction at `at`: a 64-bit write replaces the
    /// register; a 32-bit one zeroes the upper half (a constant is then known whole, a result only
    /// in its low 32 bits, an address is cut); an 8- or 16-bit one keeps the bits above it (a
    /// constant over a constant merges, over anything else only its own bits are known). `rsp`
    /// written with what is no frame address loses the frame.
    fn write(&mut self, r: Reg, h: Held, at: u64) {
        let i = idx(r.gpr);
        let old = self.regs[i].0;
        let computed = Held::Unknown(Why::Computed { at });
        let mut new = match (r.bits, h) {
            (64.., _) => h,
            (32, Held::Const { value, .. }) => Held::Const {
                value: low(value, 32),
                known: 64,
            },
            (_, Held::Const { value, .. }) => match old {
                Held::Const { value: o, known } => Held::Const {
                    value: (o & !low(u64::MAX, r.bits)) | low(value, r.bits),
                    known: known.max(r.bits),
                },
                _ => constant(value, r.bits),
            },
            (_, Held::Result { call, bits }) => Held::Result {
                call,
                bits: bits.min(r.bits),
            },
            (_, Held::Image { .. } | Held::Frame { .. }) => computed,
            (_, Held::Unknown(_)) => h,
        };
        if r.gpr == Gpr::Rsp && !matches!(new, Held::Frame { .. }) {
            new = match old {
                // The frame was lost before: that is where.
                Held::Unknown(Why::FrameLost { .. }) => old,
                _ => Held::Unknown(Why::FrameLost { at }),
            };
        }
        self.regs[i] = (new, Some(at));
    }

    /// What `src` holds, read at its width by the instruction at `at`; an immediate as a constant
    /// of `bits`.
    fn operand(&self, src: &Operand, bits: u8, at: u64) -> Held {
        match src {
            Operand::Reg(s) => self.read_in(*s, at),
            Operand::Imm(i) => constant(*i as u64, bits),
            Operand::Mem { addr, bits } => self.load(addr, *bits, at),
        }
    }

    /// What memory at `addr`, `bits` wide, holds: not followed.
    fn load(&self, _addr: &Addr, _bits: u8, at: u64) -> Held {
        Held::Unknown(Why::Load { at })
    }

    /// The address `lea` computes: in the image from `rip`; moved from an address in the image or
    /// the frame by `disp` alone; a constant from constants; where its base is in a frame that was
    /// lost, that loss; anything else [`Why::Computed`].
    fn address(&self, addr: &Addr, at: u64) -> Held {
        let computed = Held::Unknown(Why::Computed { at });
        let whole = |g: Gpr| self.read_in(Reg::r64(g), at);
        let disp = addr.disp;
        match (addr.base, addr.index) {
            (Some(Base::Rip), _) => Held::Image {
                address: disp as u64,
            },
            (None, None) => constant(disp as u64, 64),
            (Some(Base::Gpr(b)), None) => match whole(b) {
                Held::Image { address } => Held::Image {
                    address: address.wrapping_add(disp as u64),
                },
                Held::Frame { offset } => Held::Frame {
                    offset: offset.wrapping_add(disp),
                },
                Held::Const { value, .. } => constant(value.wrapping_add(disp as u64), 64),
                lost @ Held::Unknown(Why::FrameLost { .. }) => lost,
                _ => computed,
            },
            (base, Some((index, scale))) => {
                let base = match base {
                    Some(Base::Gpr(b)) => whole(b),
                    _ => constant(0, 64),
                };
                match (base, whole(index)) {
                    (Held::Const { value: b, .. }, Held::Const { value: i, .. }) => constant(
                        b.wrapping_add(i.wrapping_mul(u64::from(scale)))
                            .wrapping_add(disp as u64),
                        64,
                    ),
                    _ => computed,
                }
            }
        }
    }

    /// `dst <op> src` at `w` bits, `d` and `s` what each holds: the idioms that need neither
    /// (`xor r, r`, `sub r, r`, `or` with all ones, `and` with 0), a load not followed, an address
    /// moved by a constant, two constants, an address in a frame that was lost; anything else
    /// [`Why::Computed`].
    fn alu(op: Alu, same: bool, src: &Operand, d: Held, s: Held, w: u8, at: u64) -> Held {
        let all = low(u64::MAX, w);
        match (op, src) {
            (Alu::Xor | Alu::Sub, Operand::Reg(_)) if same => return constant(0, w),
            (Alu::Or, Operand::Imm(i)) if low(*i as u64, w) == all => return constant(all, w),
            (Alu::And, Operand::Imm(i)) if low(*i as u64, w) == 0 => return constant(0, w),
            _ => {}
        }
        if let (Operand::Mem { .. }, Held::Unknown(Why::Load { .. })) = (src, s) {
            return Held::Unknown(Why::Load { at });
        }
        match (d, s) {
            (Held::Const { value: dv, .. }, Held::Const { value: sv, .. }) => constant(
                match op {
                    Alu::Add => dv.wrapping_add(sv),
                    Alu::Sub => dv.wrapping_sub(sv),
                    Alu::And => dv & sv,
                    Alu::Or => dv | sv,
                    Alu::Xor => dv ^ sv,
                },
                w,
            ),
            (Held::Image { address }, Held::Const { value, .. }) if w >= 64 => match op {
                Alu::Add => Held::Image {
                    address: address.wrapping_add(value),
                },
                Alu::Sub => Held::Image {
                    address: address.wrapping_sub(value),
                },
                _ => Held::Unknown(Why::Computed { at }),
            },
            (Held::Frame { offset }, Held::Const { value, .. }) if w >= 64 => match op {
                Alu::Add => Held::Frame {
                    offset: offset.wrapping_add(value as i64),
                },
                Alu::Sub => Held::Frame {
                    offset: offset.wrapping_sub(value as i64),
                },
                _ => Held::Unknown(Why::Computed { at }),
            },
            (lost @ Held::Unknown(Why::FrameLost { .. }), _) => lost,
            _ => Held::Unknown(Why::Computed { at }),
        }
    }

    /// `op` of `v` at `w` bits: a constant's, else [`Why::Computed`].
    fn unary(op: Unary, v: Held, w: u8, at: u64) -> Held {
        match v {
            Held::Const { value, .. } => constant(
                match op {
                    Unary::Inc => value.wrapping_add(1),
                    Unary::Dec => value.wrapping_sub(1),
                    Unary::Neg => value.wrapping_neg(),
                    Unary::Not => !value,
                },
                w,
            ),
            _ => Held::Unknown(Why::Computed { at }),
        }
    }

    /// `rsp` moved by `by` bytes where it is in the frame; left as it is where it is not.
    fn move_rsp(&mut self, by: i64, at: u64) {
        if let Held::Frame { offset } = self.regs[idx(Gpr::Rsp)].0 {
            self.regs[idx(Gpr::Rsp)] = (
                Held::Frame {
                    offset: offset.wrapping_add(by),
                },
                Some(at),
            );
        }
    }
}

/// The state after every step of `path`, in order, from [`State::entry`].
pub fn state_after(path: &[Step]) -> State {
    let mut state = State::entry();
    for s in path {
        step(&mut state, s);
    }
    state
}

/// `state` moved past one step.
pub fn step(state: &mut State, s: &Step) {
    let at = s.at;
    match &s.op {
        Op::Mov { dst, src } => {
            if let Operand::Reg(d) = dst {
                let h = state.operand(src, d.bits, at);
                state.write(*d, h, at);
            }
        }
        Op::Movzx { dst, src } | Op::Movsx { dst, src } => {
            let sign = matches!(s.op, Op::Movsx { .. });
            let h = match src {
                Operand::Reg(r) => state.read_in(*r, at),
                Operand::Mem { addr, bits } => state.load(addr, *bits, at),
                Operand::Imm(_) => Held::Unknown(Why::Other { at }),
            };
            let from = match src {
                Operand::Reg(r) => r.bits,
                Operand::Mem { bits, .. } => *bits,
                Operand::Imm(_) => 64,
            };
            let h = match h {
                Held::Const { value, .. } if sign => constant(signed(value, from) as u64, 64),
                Held::Const { value, .. } => constant(value, 64),
                Held::Result { .. } | Held::Unknown(_) => h,
                Held::Image { .. } | Held::Frame { .. } => Held::Unknown(Why::Computed { at }),
            };
            state.write(*dst, h, at);
        }
        Op::Lea { dst, addr } => {
            let h = state.address(addr, at);
            state.write(*dst, h, at);
        }
        Op::Alu { op, dst, src } => {
            if let Operand::Reg(d) = dst {
                let same = *src == Operand::Reg(*d);
                let dv = state.read_in(*d, at);
                let sv = state.operand(src, d.bits, at);
                let h = State::alu(*op, same, src, dv, sv, d.bits, at);
                state.write(*d, h, at);
            }
        }
        Op::Unary { op, dst } => {
            if let Operand::Reg(d) = dst {
                let h = State::unary(*op, state.read_in(*d, at), d.bits, at);
                state.write(*d, h, at);
            }
        }
        Op::Cmp { .. } | Op::Test { .. } | Op::Jcc { .. } | Op::Jmp { .. } | Op::Ret => {}
        Op::Call { .. } => {
            for g in Gpr::CALLER_SAVED {
                let h = if g == Gpr::Rax {
                    Held::Result { call: at, bits: 64 }
                } else {
                    Held::Unknown(Why::Call { at })
                };
                state.write(Reg::r64(g), h, at);
            }
        }
        Op::Push { .. } => state.move_rsp(-8, at),
        Op::Pop { dst } => {
            let bits = match dst {
                Operand::Reg(r) => r.bits,
                _ => 64,
            };
            let rsp = state.read_in(Reg::r64(Gpr::Rsp), at);
            let top = Addr {
                base: Some(Base::Gpr(Gpr::Rsp)),
                index: None,
                disp: 0,
            };
            let h = match rsp {
                Held::Frame { .. } => state.load(&top, bits, at),
                _ => Held::Unknown(Why::Load { at }),
            };
            state.move_rsp(8, at);
            if let Operand::Reg(r) = dst {
                state.write(*r, h, at);
            }
        }
        Op::Leave => match state.read_in(Reg::r64(Gpr::Rbp), at) {
            Held::Frame { offset } => {
                state.write(Reg::r64(Gpr::Rsp), Held::Frame { offset }, at);
                let top = Addr {
                    base: Some(Base::Gpr(Gpr::Rsp)),
                    index: None,
                    disp: 0,
                };
                let h = state.load(&top, 64, at);
                state.write(Reg::r64(Gpr::Rbp), h, at);
                state.move_rsp(8, at);
            }
            _ => {
                state.write(Reg::r64(Gpr::Rsp), Held::Unknown(Why::FrameLost { at }), at);
                state.write(Reg::r64(Gpr::Rbp), Held::Unknown(Why::Load { at }), at);
            }
        },
        Op::Write { writes, .. } | Op::Other { writes, .. } => {
            for g in writes {
                state.write(Reg::r64(*g), Held::Unknown(Why::Other { at }), at);
            }
        }
    }
}
