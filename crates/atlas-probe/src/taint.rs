// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Which integer arguments each general register and each byte of memory derives from, on the one
//! path the run took (ps4-abi ABI-144): data-flow taint, propagated through every executed instruction by
//! the registers and memory it reads and writes. ps4-abi ABI-53 follows a value that arrives intact and
//! ps4-abi ABI-130 a register through copies; this follows a value through arithmetic too.
//!
//! The rules, which the report's `assumes` states: data flow only, so a value a branch chose carries
//! nothing and the flags carry nothing; an address a memory operand is computed from does not taint
//! what is read through it (a `lea` computes a value from it, and does); an instruction's implicit
//! register operands (the dividend of a `div`, the accumulator of a `mul`) count like its explicit
//! ones; a write narrower than 32 bits keeps what the register held; the string instructions carry
//! nothing and clear what they write; a vector register carries nothing; a call the probe answers
//! returns a value that carries nothing, and a syscall's result carries nothing.

use std::collections::HashMap;

use iced_x86::{Instruction, InstructionInfo, Mnemonic, OpKind, Register as IcedReg};
use x86jit_core::Reg;

use crate::poison::INT_ARGS;
use crate::trace::{gpr, gpr_slot, reads, writes};

/// How many transforming instructions a taint keeps.
pub const VIA: usize = 4;

/// What a value derives from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Taint {
    /// Bit `i`: integer argument `i`.
    pub args: u8,
    /// An instruction other than a move transformed it: it is not the argument itself.
    pub derived: bool,
    /// Module addresses of the first [`VIA`] instructions that transformed it, in the order met.
    pub via: [u64; VIA],
    pub via_len: u8,
    /// More instructions transformed it than [`VIA`] keeps.
    pub more: bool,
}

impl Taint {
    fn argument(i: usize) -> Taint {
        Taint {
            args: 1 << i,
            derived: false,
            via: [0; VIA],
            via_len: 0,
            more: false,
        }
    }

    /// The arguments, lowest first.
    pub fn arguments(&self) -> Vec<usize> {
        (0..INT_ARGS)
            .filter(|i| self.args & (1 << i) != 0)
            .collect()
    }

    /// The transforming instructions kept.
    pub fn via(&self) -> &[u64] {
        &self.via[..usize::from(self.via_len)]
    }

    fn push(&mut self, at: u64) {
        if self.via().contains(&at) {
            return;
        }
        if usize::from(self.via_len) < VIA {
            self.via[usize::from(self.via_len)] = at;
            self.via_len += 1;
        } else {
            self.more = true;
        }
    }

    /// Both, as one value computed from them.
    fn union(a: Option<Taint>, b: Option<Taint>) -> Option<Taint> {
        match (a, b) {
            (None, x) | (x, None) => x,
            (Some(a), Some(b)) => {
                let mut out = a;
                out.args |= b.args;
                out.derived |= b.derived || a.args != b.args;
                out.more |= b.more;
                for at in b.via() {
                    out.push(*at);
                }
                Some(out)
            }
        }
    }

    /// Transformed by the instruction at `at`.
    fn transformed(t: Option<Taint>, at: u64) -> Option<Taint> {
        t.map(|mut t| {
            t.derived = true;
            t.push(at);
            t
        })
    }
}

/// The taint of every general register, in `trace::GPRS`' order, and of every byte of memory.
pub struct Tainting {
    regs: [Option<Taint>; 16],
    memory: HashMap<u64, Taint>,
}

/// Bytes a string instruction's write is cleared over, at most.
const STRING_CLEAR: u64 = 1 << 12;

fn is_move(m: Mnemonic) -> bool {
    use Mnemonic::*;
    matches!(
        m,
        Mov | Movzx | Movsx | Movsxd | Movd | Movq | Push | Pop | Xchg | Cbw | Cwde | Cdqe
    )
}

fn is_string(m: Mnemonic) -> bool {
    use Mnemonic::*;
    matches!(
        m,
        Stosb
            | Stosw
            | Stosd
            | Stosq
            | Movsb
            | Movsw
            | Movsd
            | Movsq
            | Lodsb
            | Lodsw
            | Lodsd
            | Lodsq
            | Cmpsb
            | Cmpsw
            | Cmpsd
            | Cmpsq
            | Scasb
            | Scasw
            | Scasd
            | Scasq
    ) && !(m == Movsd || m == Cmpsd) // the SSE forms share the mnemonic and take register operands
}

/// Registers never tainted: the stack and instruction pointers.
fn untracked(r: IcedReg) -> bool {
    matches!(r.full_register(), IcedReg::RSP | IcedReg::RIP)
}

impl Default for Tainting {
    fn default() -> Tainting {
        let mut t = Tainting {
            regs: [None; 16],
            memory: HashMap::new(),
        };
        t.reset();
        t
    }
}

impl Tainting {
    /// Every integer argument in its own register, nothing else tainted: a run's entry.
    pub fn reset(&mut self) {
        self.regs = [None; 16];
        self.memory.clear();
        for (i, r) in crate::trace::ARG_REGS.iter().enumerate() {
            if let Some(s) = gpr_slot(*r) {
                self.regs[s] = Some(Taint::argument(i));
            }
        }
    }

    /// What `r` holds.
    pub fn reg(&self, r: IcedReg) -> Option<Taint> {
        self.regs[gpr_slot(r)?]
    }

    /// What `r`, as the probe names it, holds.
    pub fn of(&self, r: Reg) -> Option<Taint> {
        let r = match r {
            Reg::Rax => IcedReg::RAX,
            Reg::Rbx => IcedReg::RBX,
            Reg::Rcx => IcedReg::RCX,
            Reg::Rdx => IcedReg::RDX,
            Reg::Rsi => IcedReg::RSI,
            Reg::Rdi => IcedReg::RDI,
            Reg::Rbp => IcedReg::RBP,
            Reg::R8 => IcedReg::R8,
            Reg::R9 => IcedReg::R9,
            Reg::R10 => IcedReg::R10,
            Reg::R11 => IcedReg::R11,
            Reg::R12 => IcedReg::R12,
            Reg::R13 => IcedReg::R13,
            Reg::R14 => IcedReg::R14,
            Reg::R15 => IcedReg::R15,
            _ => return None,
        };
        self.reg(r)
    }

    /// The probe answered a syscall: the kernel's results in rax and rdx (ps4-abi ABI-147), and what the
    /// instruction itself leaves in rcx and r11, carry nothing.
    pub fn syscall_returned(&mut self) {
        self.clear(&[IcedReg::RAX, IcedReg::RDX, IcedReg::RCX, IcedReg::R11]);
    }

    /// Something other than the code wrote `regs`: the probe, answering a call or a syscall.
    pub fn clear(&mut self, regs: &[IcedReg]) {
        for r in regs {
            if let Some(s) = gpr_slot(*r) {
                self.regs[s] = None;
            }
        }
    }

    fn set_reg(&mut self, r: IcedReg, t: Option<Taint>) {
        if untracked(r) {
            return;
        }
        if let Some(s) = gpr_slot(r) {
            // A write narrower than 32 bits merges with what the register held.
            let t = if r.size() < 4 {
                Taint::union(self.regs[s], t)
            } else {
                t
            };
            self.regs[s] = t;
        }
    }

    fn memory(&self, guest: u64, len: u64) -> Option<Taint> {
        let mut out: Option<Taint> = None;
        let mut first: Option<Taint> = None;
        let mut same = true;
        for b in 0..len.min(64) {
            let t = self.memory.get(&guest.wrapping_add(b)).copied();
            if b == 0 {
                first = t;
            } else if t != first {
                same = false;
            }
            out = Taint::union(out, t);
        }
        // Bytes of one stored value read back together are that value, not a combination of it.
        if same {
            first
        } else {
            out
        }
    }

    fn set_memory(&mut self, guest: u64, len: u64, t: Option<Taint>) {
        for b in 0..len.min(STRING_CLEAR) {
            let a = guest.wrapping_add(b);
            match t {
                Some(t) => {
                    self.memory.insert(a, t);
                }
                None => {
                    self.memory.remove(&a);
                }
            }
        }
    }

    /// Propagate what `insn`, about to execute, does. `reg` reads the registers before it; `at` is
    /// its module address.
    pub fn step(
        &mut self,
        insn: &Instruction,
        info: &InstructionInfo,
        at: u64,
        reg: &impl Fn(Reg) -> u64,
    ) {
        let m = insn.mnemonic();
        let address = |mem: &iced_x86::UsedMemory| {
            let value = |r: IcedReg, _, _| match r {
                IcedReg::ES | IcedReg::CS | IcedReg::SS | IcedReg::DS => Some(0),
                r => gpr(r).map(reg),
            };
            if matches!(mem.segment(), IcedReg::FS | IcedReg::GS) {
                return None;
            }
            let guest = mem.virtual_address(0, value)?;
            Some((guest, (mem.memory_size().size() as u64).max(1)))
        };
        let written_regs: Vec<IcedReg> = info
            .used_registers()
            .iter()
            .filter(|u| writes(u.access()) && u.register().is_gpr())
            .map(|u| u.register())
            .collect();
        if m == Mnemonic::Syscall {
            // What it writes is cleared once the probe has answered it ([`Self::syscall_returned`]),
            // after the syscall's arguments were read.
            return;
        }
        if is_string(m) {
            let rep = insn.has_rep_prefix() || insn.has_repe_prefix() || insn.has_repne_prefix();
            for mem in info.used_memory() {
                if writes(mem.access()) {
                    if let Some((guest, size)) = address(mem) {
                        let n = if rep { reg(Reg::Rcx).max(1) } else { 1 };
                        let len = size.saturating_mul(n).min(STRING_CLEAR);
                        self.set_memory(guest, len, None);
                    }
                }
            }
            for r in &written_regs {
                if !matches!(
                    r.full_register(),
                    IcedReg::RSI | IcedReg::RDI | IcedReg::RCX
                ) {
                    self.set_reg(*r, None);
                }
            }
            return;
        }
        let operands: Vec<Option<IcedReg>> = (0..insn.op_count())
            .map(|k| (insn.op_kind(k) == OpKind::Register).then(|| insn.op_register(k)))
            .collect();
        // `xor eax, eax` and its kin compute a constant, whatever an operand list says.
        if matches!(m, Mnemonic::Xor | Mnemonic::Sub | Mnemonic::Sbb)
            && operands.len() == 2
            && operands[0].is_some()
            && operands[0] == operands[1]
        {
            if let Some(r) = operands[0] {
                self.set_reg(r, None);
            }
            return;
        }
        if m == Mnemonic::Xchg {
            self.exchange(insn, info, &address);
            return;
        }
        // The sources: every register read, but one only an address is computed from (outside a
        // lea, which computes a value from it), and every byte of memory read.
        let explicit: Vec<IcedReg> = operands
            .iter()
            .flatten()
            .map(|r| r.full_register())
            .collect();
        let addressing: Vec<IcedReg> = info
            .used_memory()
            .iter()
            .flat_map(|mem| [mem.base(), mem.index()])
            .filter(|r| r.is_gpr())
            .map(|r| r.full_register())
            .collect();
        let lea = m == Mnemonic::Lea;
        let mut source: Option<Taint> = None;
        let mut count = 0;
        for u in info.used_registers() {
            let r = u.register();
            if !reads(u.access()) || !r.is_gpr() || untracked(r) {
                continue;
            }
            let full = r.full_register();
            if !lea && addressing.contains(&full) && !explicit.contains(&full) {
                continue;
            }
            // A register a move writes is not read; a narrower-than-32 write keeps it (set_reg).
            count += 1;
            source = Taint::union(source, self.reg(r));
        }
        for mem in info.used_memory() {
            if reads(mem.access()) {
                if let Some((guest, size)) = address(mem) {
                    count += 1;
                    source = Taint::union(source, self.memory(guest, size));
                }
            }
        }
        // A move keeps the value what it was; a lea of a register alone is one.
        let plain_lea = lea
            && insn.memory_index() == IcedReg::None
            && insn.memory_displacement64() == 0
            && insn.memory_base().is_gpr();
        let result = if (is_move(m) || plain_lea) && count <= 1 {
            source
        } else {
            Taint::transformed(source, at)
        };
        for u in info.used_registers() {
            let r = u.register();
            if !writes(u.access()) || !r.is_gpr() {
                continue;
            }
            // A conditional write (a cmov) may leave the register as it was: both, as data.
            let t = if matches!(
                u.access(),
                iced_x86::OpAccess::CondWrite | iced_x86::OpAccess::ReadCondWrite
            ) {
                Taint::union(self.reg(r), result)
            } else {
                result
            };
            self.set_reg(r, t);
        }
        for mem in info.used_memory() {
            if writes(mem.access()) {
                if let Some((guest, size)) = address(mem) {
                    // A call's return address and anything a push of a constant stores carry
                    // nothing; a push of a register carries it.
                    self.set_memory(guest, size, if m == Mnemonic::Call { None } else { result });
                }
            }
        }
    }

    fn exchange(
        &mut self,
        insn: &Instruction,
        info: &InstructionInfo,
        address: &impl Fn(&iced_x86::UsedMemory) -> Option<(u64, u64)>,
    ) {
        let reg_of = |k: u32| (insn.op_kind(k) == OpKind::Register).then(|| insn.op_register(k));
        match (reg_of(0), reg_of(1)) {
            (Some(a), Some(b)) => {
                let (ta, tb) = (self.reg(a), self.reg(b));
                self.set_reg(a, tb);
                self.set_reg(b, ta);
            }
            (a, b) => {
                let Some(r) = a.or(b) else { return };
                let Some((guest, size)) = info.used_memory().iter().find_map(address) else {
                    return;
                };
                let (tm, tr) = (self.memory(guest, size), self.reg(r));
                self.set_memory(guest, size, tr);
                self.set_reg(r, tm);
            }
        }
    }
}
