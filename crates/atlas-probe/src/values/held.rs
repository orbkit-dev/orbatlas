// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What each general register holds along one path (ATL-88.17, the kernel interface scan's K3b):
//! the path's instructions in the form ([`Step`]) read one after another from the function's entry,
//! each register held as a constant, an address in the image, an address in the function's frame,
//! a call's result, or not known with why ([`Held`]); and what the path stored in the function's
//! frame, slot by slot (ATL-88.18, K3c): a store at a known offset of the frame is held at that
//! offset and width, and a load of exactly that offset and width reads it back.
//!
//! ⚠ What it assumes: the path is a way the code can go, entered at the function's start, and
//! which way is taken is not known; a register the path does not write holds what the function
//! was entered with, which is not known, and `rsp` is the frame's entry; a call returns, writes
//! its result in `rax`, may leave every other caller-saved register changed and keeps `rbx`,
//! `rbp`, `rsp` and `r12`..`r15` (System V). Memory other than the frame is not followed (a load
//! gives [`Why::Load`]). A call writes below `rsp` (its return address, the callee's own frame),
//! and, once the frame's address has been given to a call or stored anywhere (it **escaped**), may
//! write any slot; until then a store through a pointer the path does not know is assumed to write
//! nothing of the frame, and after it, any slot. A store whose address is in the frame at an offset
//! not known (an index, a frame that was lost) may write any slot. A callee's writes to its own
//! stack arguments, above `rsp`, are not followed. The constants agree with
//! [`super::returned::returned_constant`]'s wherever both read an instruction.

use std::collections::BTreeMap;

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

/// What every general register and every slot of the frame holds at one point of a path. Two
/// paths in equal states go on alike: [`step`] reads nothing else (the merged walk, decision-30).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct State {
    /// Each register's value and the address of the instruction that last wrote it (`None`: not
    /// written on the path), by [`Gpr`]'s order.
    regs: [(Held, Option<u64>); 16],
    /// What the path stored in the frame: an offset from the entry `rsp` → how many bytes were
    /// stored there and what.
    slots: BTreeMap<i64, (u8, Held)>,
    /// Whether the frame's address was given to a call or stored anywhere.
    escaped: bool,
}

fn idx(g: Gpr) -> usize {
    g as usize
}

/// Where a memory operand's address lies.
enum Place {
    /// In the frame, at this offset from the entry `rsp`.
    Slot(i64),
    /// In the frame, at an offset not known.
    InFrame,
    /// In the image (rip-relative): never the frame.
    Image,
    /// Not known.
    Unknown,
}

/// The memory operand at `rsp`.
const TOP: Addr = Addr {
    base: Some(Base::Gpr(Gpr::Rsp)),
    index: None,
    disp: 0,
};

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
        State {
            regs,
            slots: BTreeMap::new(),
            escaped: false,
        }
    }

    /// What the path stored at frame offset `offset`, `bytes` wide: the stored value where a
    /// store of exactly that offset and width is held, read at `bytes * 8` bits, else
    /// [`Why::Load`] at `at`, the reading instruction. A slot of another width, or overwritten in
    /// part, is not read here.
    pub fn slot(&self, offset: i64, bytes: u8, at: u64) -> Held {
        match self.slots.get(&offset) {
            Some((b, h)) if *b == bytes => narrow(*h, bytes.saturating_mul(8), Some(at)),
            _ => Held::Unknown(Why::Load { at }),
        }
    }

    /// Every slot held, in offset order: its offset from the entry `rsp`, its width in bytes and
    /// what was stored there.
    pub fn slots(&self) -> Vec<(i64, u8, Held)> {
        self.slots.iter().map(|(o, (b, h))| (*o, *b, *h)).collect()
    }

    /// Whether the frame's address was given to a call or stored anywhere on the path.
    pub fn escaped(&self) -> bool {
        self.escaped
    }

    /// The register read at its width: a constant's low bits where that many are known, an
    /// address only at 64 bits, a call's result at most as wide as it was kept; anything else
    /// [`Why::Computed`] at the instruction that last wrote the register.
    pub fn read(&self, r: Reg) -> Held {
        let (h, last) = self.regs[idx(r.gpr)];
        narrow(h, r.bits, last)
    }

    /// The address of the instruction that last wrote `g` on the path; `None` where the path did
    /// not write it.
    pub fn written(&self, g: Gpr) -> Option<u64> {
        self.regs[idx(g)].1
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

    /// Where `addr` lies, read by the instruction at `at`: a base register in the frame and no
    /// index is a slot; a base or index in the frame otherwise, or a base or index whose frame was
    /// lost, is somewhere in the frame; rip-relative is the image.
    fn place(&self, addr: &Addr, at: u64) -> Place {
        let part = |g: Gpr| self.read_in(Reg::r64(g), at);
        let in_frame =
            |h: Held| matches!(h, Held::Frame { .. } | Held::Unknown(Why::FrameLost { .. }));
        let index_in_frame = addr.index.is_some_and(|(g, _)| in_frame(part(g)));
        match addr.base {
            Some(Base::Rip) => Place::Image,
            Some(Base::Gpr(b)) => match part(b) {
                Held::Frame { offset } if addr.index.is_none() => {
                    Place::Slot(offset.wrapping_add(addr.disp))
                }
                h if in_frame(h) || index_in_frame => Place::InFrame,
                _ => Place::Unknown,
            },
            None if index_in_frame => Place::InFrame,
            None => Place::Unknown,
        }
    }

    /// What memory at `addr`, `bits` wide, holds: a slot of the frame read back, else not
    /// followed.
    fn load(&self, addr: &Addr, bits: u8, at: u64) -> Held {
        match self.place(addr, at) {
            Place::Slot(s) => self.slot(s, bits / 8, at),
            _ => Held::Unknown(Why::Load { at }),
        }
    }

    /// The slots that `[from, from + bytes)` covers any byte of forgotten; `bytes` 0: every slot
    /// from `from` on.
    fn forget(&mut self, from: i64, bytes: u64) {
        self.slots.retain(|o, (b, _)| {
            let end = o.saturating_add(i64::from(*b));
            let before = end <= from;
            let after = bytes != 0 && *o >= from.saturating_add(bytes as i64);
            before || after
        });
    }

    /// A write of `bytes` at `addr` (0: a count not fixed, from `addr` on) whose value is not
    /// held: the slots it covers forgotten; in the frame at an offset not known, every slot; through
    /// a pointer not known, every slot once the frame has escaped, else none.
    fn clobber(&mut self, addr: &Addr, bytes: u64, at: u64) {
        match self.place(addr, at) {
            Place::Slot(s) => self.forget(s, bytes),
            Place::InFrame => self.slots.clear(),
            Place::Unknown if self.escaped => self.slots.clear(),
            Place::Unknown | Place::Image => {}
        }
    }

    /// `value` stored at `addr`, `bits` wide, by the instruction at `at`: held in its slot where
    /// the address is one, every slot it covers forgotten; elsewhere as [`State::clobber`]. A frame
    /// address stored anywhere makes the frame escaped.
    fn store(&mut self, addr: &Addr, bits: u8, value: Held, at: u64) {
        let bytes = bits / 8;
        match self.place(addr, at) {
            Place::Slot(s) if bytes > 0 => {
                self.forget(s, u64::from(bytes));
                self.slots.insert(s, (bytes, value));
            }
            _ => self.clobber(addr, u64::from(bytes.max(1)), at),
        }
        if matches!(value, Held::Frame { .. }) {
            self.escaped = true;
        }
    }

    /// What a call does to the frame: where the frame's address is passed in an argument register
    /// or has escaped, every slot is the callee's to write; else the slots below `rsp`, where the
    /// call puts its return address and the callee its frame (all of them where `rsp` is not
    /// known).
    fn call_frame(&mut self, at: u64) {
        const ARGUMENTS: [Gpr; 6] = [Gpr::Rdi, Gpr::Rsi, Gpr::Rdx, Gpr::Rcx, Gpr::R8, Gpr::R9];
        let passed = ARGUMENTS
            .iter()
            .any(|g| matches!(self.read_in(Reg::r64(*g), at), Held::Frame { .. }));
        if passed || self.escaped {
            self.slots.clear();
            self.escaped = true;
            return;
        }
        match self.regs[idx(Gpr::Rsp)].0 {
            Held::Frame { offset } => self.slots.retain(|o, _| *o >= offset),
            _ => self.slots.clear(),
        }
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
        Op::Mov { dst, src } => match dst {
            Operand::Reg(d) => {
                let h = state.operand(src, d.bits, at);
                state.write(*d, h, at);
            }
            Operand::Mem { addr, bits } => {
                let h = state.operand(src, *bits, at);
                state.store(addr, *bits, h, at);
            }
            Operand::Imm(_) => {}
        },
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
        Op::Alu { op, dst, src } => match dst {
            Operand::Reg(d) => {
                let same = *src == Operand::Reg(*d);
                let dv = state.read_in(*d, at);
                let sv = state.operand(src, d.bits, at);
                let h = State::alu(*op, same, src, dv, sv, d.bits, at);
                state.write(*d, h, at);
            }
            // Read, modified, written back: a slot's constant where both are known.
            Operand::Mem { addr, bits } => {
                let dv = state.load(addr, *bits, at);
                let sv = state.operand(src, *bits, at);
                let h = match State::alu(*op, false, src, dv, sv, *bits, at) {
                    Held::Unknown(Why::Load { .. }) => Held::Unknown(Why::Computed { at }),
                    h => h,
                };
                state.store(addr, *bits, h, at);
            }
            Operand::Imm(_) => {}
        },
        Op::Unary { op, dst } => match dst {
            Operand::Reg(d) => {
                let h = State::unary(*op, state.read_in(*d, at), d.bits, at);
                state.write(*d, h, at);
            }
            Operand::Mem { addr, bits } => {
                let h = State::unary(*op, state.load(addr, *bits, at), *bits, at);
                state.store(addr, *bits, h, at);
            }
            Operand::Imm(_) => {}
        },
        Op::Cmp { .. } | Op::Test { .. } | Op::Jcc { .. } | Op::Jmp { .. } | Op::Ret => {}
        Op::Call { .. } => {
            state.call_frame(at);
            for g in Gpr::CALLER_SAVED {
                let h = if g == Gpr::Rax {
                    Held::Result { call: at, bits: 64 }
                } else {
                    Held::Unknown(Why::Call { at })
                };
                state.write(Reg::r64(g), h, at);
            }
        }
        Op::Push { src } => {
            // The value as it was before rsp moves (`push rsp` pushes the old rsp).
            let h = state.operand(src, 64, at);
            state.move_rsp(-8, at);
            state.store(&TOP, 64, h, at);
        }
        Op::Pop { dst } => {
            let bits = match dst {
                Operand::Reg(r) => r.bits,
                _ => 64,
            };
            let h = state.load(&TOP, bits, at);
            state.move_rsp(8, at);
            match dst {
                Operand::Reg(r) => state.write(*r, h, at),
                // `pop [mem]` writes its address as rsp is after the pop.
                Operand::Mem { addr, .. } => state.store(addr, 64, h, at),
                Operand::Imm(_) => {}
            }
        }
        Op::Leave => match state.read_in(Reg::r64(Gpr::Rbp), at) {
            Held::Frame { offset } => {
                state.write(Reg::r64(Gpr::Rsp), Held::Frame { offset }, at);
                let h = state.load(&TOP, 64, at);
                state.write(Reg::r64(Gpr::Rbp), h, at);
                state.move_rsp(8, at);
            }
            _ => {
                state.write(Reg::r64(Gpr::Rsp), Held::Unknown(Why::FrameLost { at }), at);
                state.write(Reg::r64(Gpr::Rbp), Held::Unknown(Why::Load { at }), at);
            }
        },
        Op::Write { writes, .. } | Op::Other { writes, .. } => {
            // The memory first, at its address as the instruction computes it before it writes
            // any register.
            if let Op::Write {
                addr: Some(addr),
                bytes,
                ..
            } = &s.op
            {
                state.clobber(addr, u64::from(*bytes), at);
            }
            for g in writes {
                state.write(Reg::r64(*g), Held::Unknown(Why::Other { at }), at);
            }
        }
    }
}
