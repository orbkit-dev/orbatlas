// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What a function wrote before a call it made: which instruction last wrote each argument
//! register, and every write to memory, so that the bytes a pointer argument points at can be
//! attributed to the instructions that put them there. ps4-abi ABI-24.
//!
//! And, on every run, which instruction last wrote `rax` before the function returned (ps4-abi ABI-18),
//! and what happened first to each vector argument register (ps4-abi ABI-38).
//!
//! Observations of the path the run took, nothing more. A buffer's bytes written are what this
//! caller passes, not the size of the type it passes; a register's last write width is the width
//! of an instruction, not of a parameter.

use std::collections::{BTreeSet, VecDeque};

use iced_x86::{
    CodeSize, Instruction, InstructionInfoFactory, Mnemonic, OpAccess, OpKind, Register as IcedReg,
};
use x86jit_core::Reg;

use crate::poison::{FLOAT_ARGS, INT_ARGS};

/// The SysV integer argument registers, as iced names their 64-bit forms.
pub(crate) const ARG_REGS: [IcedReg; INT_ARGS] = [
    IcedReg::RDI,
    IcedReg::RSI,
    IcedReg::RDX,
    IcedReg::RCX,
    IcedReg::R8,
    IcedReg::R9,
];

/// Eightbytes above the return address watched as stack arguments (ps4-abi ABI-31).
pub const STACK_SLOTS: usize = 16;

/// Writes kept per run. A run that writes more loses the oldest, and says so.
const WRITE_LOG: usize = 1 << 16;

/// Who last wrote an argument register before a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RegWriter {
    /// An instruction of the function's own code. `bits` is the width of the register it wrote;
    /// `source_bits` the width of what a zero- or sign-extending move read.
    Instruction {
        at: u64,
        bits: u8,
        source_bits: Option<u8>,
    },
    /// A call the function made and the callee ran for real: whatever the register holds, the
    /// callee may have left it, and a SysV caller cannot rely on it.
    Callee { call_at: u64 },
    /// A call the probe emulated, which overwrote it with the clobber marker (ps4-abi decision-7).
    Emulated,
}

/// A constant the function's own code loaded into a register before a call (ps4-abi ABI-160): the load's
/// module address, and the width it wrote, 32 or 64 (a 32-bit write zero-extends). The value is the
/// register's at the call: nothing wrote it since.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Constant {
    pub at: u64,
    pub bits: u8,
}

/// Who last wrote `rax` before the function returned (ps4-abi ABI-18). "Nothing since entry" is `None`
/// beside it, not a variant: the register still holds what the probe planted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ReturnWriter {
    /// An instruction of the function's own code. `bits` is the width of the register it wrote —
    /// 32 for `eax`, which zero-extends — and `source_bits` the width a zero- or sign-extending
    /// move read.
    Instruction {
        at: u64,
        bits: u8,
        source_bits: Option<u8>,
    },
    /// A call the function made and the callee ran for real came after the last write: `rax` holds
    /// what that callee left, passed through.
    Callee { call_at: u64 },
    /// A call the probe emulated came after it: `rax` holds the value the probe returned for it.
    Emulated { call_at: u64 },
    /// A `syscall` of the function's own came after it: `rax` holds the value the probe made the
    /// kernel return.
    Syscall { at: u64 },
}

/// What happened first to a vector argument register on one run (ps4-abi ABI-38). A register nothing
/// touched has no entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum XmmFirst {
    /// An instruction read it before anything wrote it: it carried a value in. `in_callee` when the
    /// instruction was a callee's that ran for real, which the function passed it on to.
    Read { at: u64, in_callee: bool },
    /// Written before anything read it.
    Written,
    /// Still untouched when control passed to something the probe does not run — an import, a
    /// tail call — which may read it. Silence, not absence.
    Forwarded,
}

/// How one run left the function, as far as its return value goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ReturnSeen {
    /// Module address of the instruction of the function's own code that left it: the `ret`.
    pub at: u64,
    /// Who last wrote `rax`; `None` when nothing did since entry.
    pub writer: Option<ReturnWriter>,
    /// `rax` at the return holds an imported symbol's placeholder, or a value read through one: another
    /// module's value, as a stack-protector check leaves it, and nothing the function computed.
    pub import: bool,
    /// `rax` at the return holds a value read from the thread block: the thread's, not computed
    /// here (ps4-abi ABI-34).
    pub thread: bool,
}

/// How the function's own code first used `rax` after a call the probe emulated (ps4-abi ABI-28): what
/// one caller does with a callee's return value, on the path the run took.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ResultUse {
    /// An instruction read it. `bits` is the width read; `extend` says whether it was sign- or
    /// zero-extended as it was read; `address` that it was used as an address.
    Read {
        at: u64,
        bits: u8,
        extend: Option<Extend>,
        address: bool,
    },
    /// An instruction wrote it before anything read it: the value was not used here.
    Overwritten { at: u64 },
    /// The function returned with it unread: passed through to its own caller.
    Returned { at: u64 },
    /// Another call came before any read, and took `rax` with it.
    CallBefore { call_at: u64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Extend {
    Sign,
    Zero,
}

/// One emulated call's value, and its first use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CallResult {
    /// Module address of the call instruction.
    pub call_at: u64,
    pub used: ResultUse,
}

/// What a general register holds when a load put it there and nothing but moves touched it since
/// (ps4-abi ABI-77): the address read, and the width. Kept on every run, like `rax`'s writer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Loaded {
    /// The guest address the load read.
    pub guest: u64,
    /// Bytes read.
    pub width: u8,
    /// The narrowest width the value was held at since: the low bits of it that are the load's.
    pub bits: u8,
    /// Module address of the load.
    pub at: u64,
}

/// The sixteen general registers, in the order [`Trace`] keeps what each was loaded from.
const GPRS: [IcedReg; 16] = [
    IcedReg::RAX,
    IcedReg::RCX,
    IcedReg::RDX,
    IcedReg::RBX,
    IcedReg::RSP,
    IcedReg::RBP,
    IcedReg::RSI,
    IcedReg::RDI,
    IcedReg::R8,
    IcedReg::R9,
    IcedReg::R10,
    IcedReg::R11,
    IcedReg::R12,
    IcedReg::R13,
    IcedReg::R14,
    IcedReg::R15,
];

/// The registers a SysV callee may leave changed: what a call ends every load's hold on.
const CALLER_SAVED: [IcedReg; 9] = [
    IcedReg::RAX,
    IcedReg::RCX,
    IcedReg::RDX,
    IcedReg::RSI,
    IcedReg::RDI,
    IcedReg::R8,
    IcedReg::R9,
    IcedReg::R10,
    IcedReg::R11,
];

pub(crate) fn gpr_slot(r: IcedReg) -> Option<usize> {
    let full = r.full_register();
    GPRS.iter().position(|g| *g == full)
}

/// A write to memory, with the instruction that made it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemWrite {
    pub guest: u64,
    pub len: u64,
    /// Module address of the instruction.
    pub at: u64,
    /// Made by a callee the function called, not by its own code.
    pub in_callee: bool,
}

/// One run's record. Reset on every entry.
///
/// Who wrote `rax` and every write to memory are always kept; the argument registers only when
/// `calls` is set, since a callee probe does not read its calls this closely.
pub struct Trace {
    calls: bool,
    regs: [Option<RegWriter>; INT_ARGS],
    writes: VecDeque<MemWrite>,
    dropped: bool,
    rax: Option<ReturnWriter>,
    /// The last instruction of the function's own code stepped, and whether control left the
    /// function by a jump the probe answered as a call (a tail call).
    last: Option<u64>,
    tail: bool,
    /// The emulated call whose value in `rax` nothing has used yet, and every use seen (ps4-abi ABI-28).
    pending: Option<u64>,
    results: Vec<CallResult>,
    xmm: [Option<XmmFirst>; FLOAT_ARGS],
    /// `rsp` at entry, where the return address is: stack argument `k` is at `entry_rsp + 8 + 8k`.
    entry_rsp: u64,
    /// Per stack argument slot, the widest read the function's own code made of it before writing
    /// it (ps4-abi ABI-31).
    stack_reads: [Option<u8>; STACK_SLOTS],
    stack_written: [bool; STACK_SLOTS],
    /// Every write the function's own code made since its last call, pushes included: the outgoing
    /// stack arguments of the next call are among them.
    outgoing: VecDeque<(u64, u64)>,
    /// Per general register, in [`GPRS`]' order: the load its value came from (ps4-abi ABI-77).
    loaded: [Option<Loaded>; 16],
    /// Guest ranges whose reads are recorded, sorted by start, and the starts of those the run read
    /// (ps4-abi ABI-95). Kept across runs; what was read is not.
    watched: Vec<(u64, u64)>,
    watched_read: BTreeSet<u64>,
    /// Per general register, in [`GPRS`]' order: the integer argument whose value it holds (ps4-abi ABI-130).
    held: [Option<Held>; 16],
    operand_reads: [Option<OperandRead>; INT_ARGS],
    /// Per general register, in [`GPRS`]' order: the constant the function's own code loaded into
    /// it (ps4-abi ABI-160). Kept on every run.
    constants: [Option<Constant>; 16],
    /// What each register and byte of memory derives from (ps4-abi ABI-144).
    taint: crate::taint::Tainting,
    info: InstructionInfoFactory,
}

impl Trace {
    pub fn new(calls: bool) -> Trace {
        let mut t = Trace {
            calls,
            regs: [None; INT_ARGS],
            writes: VecDeque::new(),
            dropped: false,
            rax: None,
            last: None,
            tail: false,
            pending: None,
            results: Vec::new(),
            xmm: [None; FLOAT_ARGS],
            entry_rsp: 0,
            stack_reads: [None; STACK_SLOTS],
            stack_written: [false; STACK_SLOTS],
            outgoing: VecDeque::new(),
            loaded: [None; 16],
            watched: Vec::new(),
            watched_read: BTreeSet::new(),
            held: [None; 16],
            operand_reads: [None; INT_ARGS],
            constants: [None; 16],
            taint: Default::default(),
            info: InstructionInfoFactory::new(),
        };
        t.hold_arguments();
        t
    }

    /// Record, on every run from now on, which of `ranges` (guest start, length) any instruction
    /// reads, the function's own or a callee's that runs for real (ps4-abi ABI-95).
    pub fn watch_reads(&mut self, mut ranges: Vec<(u64, u64)>) {
        ranges.sort_unstable();
        self.watched = ranges;
    }

    /// The starts of the watched ranges the run read, in order.
    pub fn watched_reads(&self) -> Vec<u64> {
        self.watched_read.iter().copied().collect()
    }

    /// Note which watched ranges `insn`, about to execute, reads; `reg` as [`Self::step`]'s, `down`
    /// the direction flag. `false` where the addresses or the size of what it reads are not known.
    pub fn note_watched_reads(
        &mut self,
        insn: &Instruction,
        down: bool,
        reg: impl Fn(Reg) -> u64,
    ) -> bool {
        let value = |r: IcedReg, _, _| match r {
            IcedReg::ES | IcedReg::CS | IcedReg::SS | IcedReg::DS => Some(0),
            IcedReg::FS => Some(reg(Reg::FsBase)),
            IcedReg::GS => Some(reg(Reg::GsBase)),
            r => gpr(r).map(&reg),
        };
        let (mut known, mut read) = (true, Vec::new());
        for mem in self.info.info(insn).used_memory() {
            if !reads(mem.access()) {
                continue;
            }
            // iced gives a repeated string instruction's memory no size: the element's is the
            // instruction's own.
            let size = match insn.is_string_instruction() {
                true => insn.memory_size(),
                false => mem.memory_size(),
            }
            .size() as u64;
            let Some(guest) = mem.virtual_address(0, value).filter(|_| size > 0) else {
                known = false;
                continue;
            };
            let repeated = insn.is_string_instruction()
                && (insn.has_rep_prefix() || insn.has_repe_prefix() || insn.has_repne_prefix());
            read.push(if repeated {
                // rcx elements, which iced lists as one: up from the address, or down.
                let count = match mem.address_size() {
                    CodeSize::Code32 => reg(Reg::Rcx) & 0xffff_ffff,
                    _ => reg(Reg::Rcx),
                };
                let len = size.saturating_mul(count);
                match down {
                    true => (guest.saturating_sub(len.saturating_sub(size)), len),
                    false => (guest, len),
                }
            } else if let Some(bit) = bit_index(insn, &reg) {
                // The bit string's byte, which may lie on either side of the operand iced lists.
                (guest.wrapping_add_signed(bit >> 3), 1)
            } else {
                (guest, size)
            });
        }
        for (guest, len) in read {
            self.note_watched(guest, len);
        }
        known
    }

    /// Note the watched ranges that overlap the `len` bytes at `guest`.
    pub fn note_watched(&mut self, guest: u64, len: u64) {
        let end = guest.saturating_add(len);
        for &(start, l) in &self.watched {
            if start >= end {
                break;
            }
            if start.saturating_add(l) > guest {
                self.watched_read.insert(start);
            }
        }
    }

    /// Note every watched range: an instruction ran whose reads are not known.
    pub fn note_every_watched(&mut self) {
        self.watched_read
            .extend(self.watched.iter().map(|(start, _)| *start));
    }
}

/// The index of the bit a `bt`, `bts`, `btr` or `btc` of memory by a register names, which may lie
/// outside the operand: signed, of the register's width.
fn bit_index(insn: &Instruction, reg: &impl Fn(Reg) -> u64) -> Option<i64> {
    let bit_test = matches!(
        insn.mnemonic(),
        Mnemonic::Bt | Mnemonic::Bts | Mnemonic::Btr | Mnemonic::Btc
    );
    if !bit_test || insn.op0_kind() != OpKind::Memory || insn.op1_kind() != OpKind::Register {
        return None;
    }
    let value = reg(gpr(insn.op1_register())?);
    Some(match insn.op1_register().size() {
        2 => i64::from(value as i16),
        4 => i64::from(value as i32),
        _ => value as i64,
    })
}

/// The width an instruction wrote `rax` at, and what an extending move read, when it wrote it.
fn rax_write(insn: &Instruction, written: &[IcedReg]) -> Option<(u8, Option<u8>)> {
    // The implicit sign-extensions of the accumulator name no operand.
    match insn.mnemonic() {
        Mnemonic::Cbw => return Some((16, Some(8))),
        Mnemonic::Cwde => return Some((32, Some(16))),
        Mnemonic::Cdqe => return Some((64, Some(32))),
        _ => {}
    }
    let r = written.iter().find(|r| r.full_register() == IcedReg::RAX)?;
    Some((reg_width(insn, *r), None))
}

/// The width `r` was written at: an explicit operand's size, since iced lists a 32-bit write as the
/// 64-bit register it zero-extends into, or the listed register's for an implicit one.
fn reg_width(insn: &Instruction, r: IcedReg) -> u8 {
    let operand = (0..insn.op_count())
        .filter(|&k| insn.op_kind(k) == OpKind::Register)
        .map(|k| insn.op_register(k))
        .find(|o| o.full_register() == r.full_register());
    (operand.map_or(r.size(), IcedReg::size) * 8) as u8
}

/// iced's name for a 64-bit general register, as x86jit names it.
pub(crate) fn gpr(r: IcedReg) -> Option<Reg> {
    Some(match r.full_register() {
        IcedReg::RAX => Reg::Rax,
        IcedReg::RBX => Reg::Rbx,
        IcedReg::RCX => Reg::Rcx,
        IcedReg::RDX => Reg::Rdx,
        IcedReg::RSI => Reg::Rsi,
        IcedReg::RDI => Reg::Rdi,
        IcedReg::RBP => Reg::Rbp,
        IcedReg::RSP => Reg::Rsp,
        IcedReg::R8 => Reg::R8,
        IcedReg::R9 => Reg::R9,
        IcedReg::R10 => Reg::R10,
        IcedReg::R11 => Reg::R11,
        IcedReg::R12 => Reg::R12,
        IcedReg::R13 => Reg::R13,
        IcedReg::R14 => Reg::R14,
        IcedReg::R15 => Reg::R15,
        IcedReg::RIP => Reg::Rip,
        _ => return None,
    })
}

pub(crate) fn writes(access: OpAccess) -> bool {
    matches!(
        access,
        OpAccess::Write | OpAccess::CondWrite | OpAccess::ReadWrite | OpAccess::ReadCondWrite
    )
}

impl Trace {
    pub fn clear(&mut self) {
        self.regs = [None; INT_ARGS];
        self.writes.clear();
        self.dropped = false;
        self.rax = None;
        self.last = None;
        self.tail = false;
        self.pending = None;
        self.results.clear();
        self.xmm = [None; FLOAT_ARGS];
        self.stack_reads = [None; STACK_SLOTS];
        self.stack_written = [false; STACK_SLOTS];
        self.outgoing.clear();
        self.loaded = [None; 16];
        self.watched_read.clear();
        self.constants = [None; 16];
        self.hold_arguments();
        self.taint.reset();
    }

    /// A run begins with `rsp` pointing at the return address.
    pub fn entered(&mut self, rsp: u64) {
        self.entry_rsp = rsp;
    }

    /// Record what `insn`, about to execute at `depth` (0 is the function's own code), will write.
    /// `reg` reads the registers as they are before it executes; `at` is its module address.
    pub fn step(&mut self, insn: &Instruction, depth: i64, at: u64, reg: impl Fn(Reg) -> u64) {
        let in_callee = depth > 0;
        if !in_callee {
            self.operand_step(insn, at);
        }
        let info = self.info.info(insn);
        self.taint.step(insn, info, at, &reg);
        xmm_step(&mut self.xmm, insn, info, at, in_callee);
        if !in_callee {
            let stack = StackArea {
                entry_rsp: self.entry_rsp,
                reads: &mut self.stack_reads,
                written: &mut self.stack_written,
                outgoing: &mut self.outgoing,
            };
            stack.step(info, &reg);
        }
        log_writes(
            &mut self.writes,
            &mut self.dropped,
            insn,
            info,
            at,
            in_callee,
            &reg,
        );
        if in_callee && !self.calls {
            return;
        }
        if !in_callee {
            if let Some(call_at) = self.pending {
                if let Some(used) = first_use(insn, info, at) {
                    self.results.push(CallResult { call_at, used });
                    self.pending = None;
                }
            }
            self.last = Some(at);
            let source_bits = match insn.mnemonic() {
                Mnemonic::Movzx | Mnemonic::Movsx | Mnemonic::Movsxd => match insn.op1_kind() {
                    OpKind::Register => Some((insn.op1_register().size() * 8) as u8),
                    OpKind::Memory => Some((insn.memory_size().size() * 8) as u8),
                    _ => None,
                },
                _ => None,
            };
            let written: Vec<IcedReg> = info
                .used_registers()
                .iter()
                .filter(|u| writes(u.access()) && u.register().is_gpr())
                .map(|u| u.register())
                .collect();
            let moved = moved_load(&self.loaded, insn, &reg, at);
            for r in &written {
                if let Some(i) = gpr_slot(*r) {
                    self.loaded[i] = None;
                }
            }
            if let Some((i, l)) = moved {
                self.loaded[i] = Some(l);
            }
            if insn.mnemonic() == Mnemonic::Syscall {
                self.rax = Some(ReturnWriter::Syscall { at });
            } else if let Some((bits, extended)) = rax_write(insn, &written) {
                self.rax = Some(ReturnWriter::Instruction {
                    at,
                    bits,
                    source_bits: extended.or(source_bits),
                });
            }
            if self.calls {
                for r in written {
                    if let Some(i) = ARG_REGS.iter().position(|a| *a == r.full_register()) {
                        self.regs[i] = Some(RegWriter::Instruction {
                            at,
                            bits: reg_width(insn, r),
                            source_bits,
                        });
                    }
                }
            }
        }
    }
}

/// Log every write `insn` makes to memory, the function's own and a callee's, on every run: the
/// bytes a pointer argument points at are attributed from it (ps4-abi ABI-24), and a planted value stored
/// by the function's own code and passed on by address is found in it (ps4-abi ABI-125).
fn log_writes(
    log: &mut VecDeque<MemWrite>,
    dropped: &mut bool,
    insn: &Instruction,
    info: &iced_x86::InstructionInfo,
    at: u64,
    in_callee: bool,
    reg: &impl Fn(Reg) -> u64,
) {
    // A string instruction with a repeat prefix writes rcx elements, which iced lists as one.
    let rep = insn.has_rep_prefix() || insn.has_repe_prefix() || insn.has_repne_prefix();
    let string = matches!(
        insn.mnemonic(),
        Mnemonic::Stosb
            | Mnemonic::Stosw
            | Mnemonic::Stosd
            | Mnemonic::Stosq
            | Mnemonic::Movsb
            | Mnemonic::Movsw
            | Mnemonic::Movsd
            | Mnemonic::Movsq
    ) && insn.op0_kind() == OpKind::MemoryESRDI;
    // A push saves a register and a call its return address: neither builds an object a
    // pointer is passed to, and both land right above a caller's locals.
    if matches!(
        insn.mnemonic(),
        Mnemonic::Push | Mnemonic::Pushfq | Mnemonic::Call
    ) {
        return;
    }
    for mem in info.used_memory() {
        if !writes(mem.access()) {
            continue;
        }
        // A segment base this run never set (fs, gs) is not an address anything here names.
        if matches!(mem.segment(), IcedReg::FS | IcedReg::GS) {
            continue;
        }
        // iced asks for a segment's base too; outside fs and gs, it is zero in long mode.
        let value = |r: IcedReg, _, _| match r {
            IcedReg::ES | IcedReg::CS | IcedReg::SS | IcedReg::DS => Some(0),
            r => gpr(r).map(reg),
        };
        let Some(guest) = mem.virtual_address(0, value) else {
            continue;
        };
        let size = mem.memory_size().size() as u64;
        let len = if string && rep {
            size.saturating_mul(reg(Reg::Rcx)).min(1 << 20)
        } else {
            size
        };
        if len == 0 {
            continue;
        }
        if log.len() == WRITE_LOG {
            log.pop_front();
            *dropped = true;
        }
        log.push_back(MemWrite {
            guest,
            len,
            at,
            in_callee,
        });
    }
}

/// The register `insn` writes whole with a value a load read or a register a load filled, and what
/// it then holds (ps4-abi ABI-77). A move, zero- or sign-extending or not, keeps a value what it was;
/// anything else computes a new one, and a write narrower than 32 bits merges with the old.
fn moved_load(
    loaded: &[Option<Loaded>; 16],
    insn: &Instruction,
    reg: &impl Fn(Reg) -> u64,
    at: u64,
) -> Option<(usize, Loaded)> {
    if !matches!(
        insn.mnemonic(),
        Mnemonic::Mov | Mnemonic::Movzx | Mnemonic::Movsx | Mnemonic::Movsxd
    ) || insn.op0_kind() != OpKind::Register
    {
        return None;
    }
    let dest = insn.op0_register();
    let dest_bits = (dest.size() * 8) as u8;
    if !dest.is_gpr() || dest_bits < 32 {
        return None;
    }
    let slot = gpr_slot(dest)?;
    match insn.op1_kind() {
        OpKind::Memory => {
            if matches!(insn.memory_segment(), IcedReg::FS | IcedReg::GS) {
                return None;
            }
            let guest = insn.virtual_address(1, 0, |r, _, _| match r {
                IcedReg::ES | IcedReg::CS | IcedReg::SS | IcedReg::DS => Some(0),
                r => gpr(r).map(reg),
            })?;
            let width = u8::try_from(insn.memory_size().size()).ok()?;
            Some((
                slot,
                Loaded {
                    guest,
                    width,
                    bits: width.saturating_mul(8).min(dest_bits),
                    at,
                },
            ))
        }
        OpKind::Register => {
            let src = insn.op1_register();
            let before = loaded[gpr_slot(src)?]?;
            let bits = before.bits.min((src.size() * 8) as u8).min(dest_bits);
            Some((slot, Loaded { bits, ..before }))
        }
        _ => None,
    }
}

impl Trace {
    /// What general register `r` holds, when a load put it there (ps4-abi ABI-77).
    pub fn loaded(&self, r: IcedReg) -> Option<Loaded> {
        self.loaded[gpr_slot(r)?]
    }
}

/// The parts of a [`Trace`] the stack argument area touches, borrowed apart from its decoder.
struct StackArea<'a> {
    entry_rsp: u64,
    reads: &'a mut [Option<u8>; STACK_SLOTS],
    written: &'a mut [bool; STACK_SLOTS],
    outgoing: &'a mut VecDeque<(u64, u64)>,
}

impl StackArea<'_> {
    /// Reads and writes of the stack argument area, and every write since the last call (ps4-abi ABI-31).
    fn step(self, info: &iced_x86::InstructionInfo, reg: &impl Fn(Reg) -> u64) {
        let first = self.entry_rsp.wrapping_add(8);
        let area = first..first + 8 * STACK_SLOTS as u64;
        for mem in info.used_memory() {
            if matches!(mem.segment(), IcedReg::FS | IcedReg::GS) {
                continue;
            }
            let value = |r: IcedReg, _, _| match r {
                IcedReg::ES | IcedReg::CS | IcedReg::SS | IcedReg::DS => Some(0),
                r => gpr(r).map(reg),
            };
            let Some(guest) = mem.virtual_address(0, value) else {
                continue;
            };
            let size = (mem.memory_size().size() as u64).max(1);
            let slots = || {
                (guest.max(area.start)..(guest + size).min(area.end))
                    .step_by(1)
                    .map(|a| ((a - first) / 8) as usize)
                    .collect::<BTreeSet<usize>>()
            };
            if reads(mem.access()) && area.contains(&guest) {
                for k in slots() {
                    if !self.written[k] {
                        let bits = (size.min(8) * 8) as u8;
                        let slot = &mut self.reads[k];
                        *slot = Some(slot.map_or(bits, |b| b.max(bits)));
                    }
                }
            }
            if writes(mem.access()) {
                if guest < area.end && guest + size > area.start {
                    for k in slots() {
                        self.written[k] = true;
                    }
                }
                if self.outgoing.len() == WRITE_LOG {
                    self.outgoing.pop_front();
                }
                self.outgoing.push_back((guest, size));
            }
        }
    }
}

impl Trace {
    /// The stack argument slots the function read before writing them, with the widest read.
    pub fn stack_reads(&self) -> [Option<u8>; STACK_SLOTS] {
        self.stack_reads
    }

    /// How many eightbytes above `rsp` the function's own code wrote since its last call: 1 + the
    /// highest one written, or 0. At a call these are the outgoing stack arguments, if any.
    pub fn outgoing_slots(&self, rsp: u64) -> usize {
        (0..STACK_SLOTS)
            .rev()
            .find(|&k| {
                let slot = rsp + 8 * k as u64;
                self.outgoing
                    .iter()
                    .any(|&(g, len)| g < slot + 8 && g + len > slot)
            })
            .map_or(0, |k| k + 1)
    }

    /// A call instruction of the function's own code is about to run its callee for real.
    pub fn called(&mut self, call_at: u64) {
        self.outgoing.clear();
        if let Some(pending) = self.pending.take() {
            self.results.push(CallResult {
                call_at: pending,
                used: ResultUse::CallBefore { call_at },
            });
        }
        self.regs = [Some(RegWriter::Callee { call_at }); INT_ARGS];
        self.rax = Some(ReturnWriter::Callee { call_at });
        for r in CALLER_SAVED {
            if let Some(i) = gpr_slot(r) {
                self.loaded[i] = None;
            }
        }
        self.forget_caller_saved();
    }

    /// The probe answered a transfer to something it does not run — an import, a planted value —
    /// by returning from it. `depth` is the call depth before that return: 1 for a call the
    /// function's own code made, 0 for a jump, which is a tail call and leaves the function.
    pub fn emulated(&mut self, depth: i64) {
        // The value the probe returned is no argument's (ps4-abi ABI-144).
        self.taint.clear(&[IcedReg::RAX]);
        for x in self.xmm.iter_mut().filter(|x| x.is_none()) {
            *x = Some(XmmFirst::Forwarded);
        }
        match depth {
            d if d <= 0 => self.tail = true,
            1 => {
                if let Some(ReturnWriter::Callee { call_at }) = self.rax {
                    self.rax = Some(ReturnWriter::Emulated { call_at });
                    // What the function does with this value is its first use of rax from here.
                    self.pending = Some(call_at);
                }
            }
            // Inside a callee that runs for real: rax is that callee's, whoever it called.
            _ => {}
        }
    }

    /// How the run left the function, once it has returned: `None` when it left by a tail call,
    /// whose value is the tail callee's and not observed here.
    pub fn returned(&self) -> Option<ReturnSeen> {
        if self.tail {
            return None;
        }
        Some(ReturnSeen {
            at: self.last?,
            writer: self.rax,
            import: false,
            thread: false,
        })
    }

    /// The probe overwrote the argument registers after a call it answered: what they hold is no
    /// argument's (ps4-abi ABI-144). Kept on every run.
    pub fn taint_clobbered(&mut self) {
        self.taint.clear(&ARG_REGS);
    }

    /// The probe answered a syscall (ps4-abi ABI-144): what it leaves in the registers is no argument's.
    pub fn taint_syscall_returned(&mut self) {
        self.taint.syscall_returned();
    }

    /// What general register `r` derives from (ps4-abi ABI-144). Kept on every run.
    pub fn taint(&self, r: Reg) -> Option<crate::taint::Taint> {
        self.taint.of(r)
    }

    /// The probe emulated a call's return and clobbered the argument registers.
    pub fn clobbered(&mut self) {
        self.regs = [Some(RegWriter::Emulated); INT_ARGS];
    }

    /// The probe overwrote the argument registers, whether or not calls are traced: no constant of
    /// the function's is left in them (ps4-abi ABI-160).
    pub fn forget_argument_constants(&mut self) {
        for r in ARG_REGS {
            if let Some(s) = gpr_slot(r) {
                self.constants[s] = None;
            }
        }
    }

    /// Who last wrote each argument register; `None` for one nothing wrote since entry.
    pub fn regs(&self) -> [Option<RegWriter>; INT_ARGS] {
        self.regs
    }

    /// Every write that reached `[start, start + len)`, oldest first. Kept on every run (ps4-abi ABI-125).
    pub fn writes_into(&self, start: u64, len: u64) -> impl Iterator<Item = &MemWrite> {
        self.writes.iter().filter(move |w| {
            w.guest < start.saturating_add(len) && w.guest.saturating_add(w.len) > start
        })
    }

    /// What happened first to each vector argument register on this run (ps4-abi ABI-38).
    pub fn xmm(&self) -> [Option<XmmFirst>; FLOAT_ARGS] {
        self.xmm
    }

    /// Whether the log lost its oldest writes.
    pub fn dropped(&self) -> bool {
        self.dropped
    }
}

impl Trace {
    /// Every emulated call's value and its first use, in the order they were settled (ps4-abi ABI-28). A
    /// value still unused when the run ended is not here: the run did not show what happens to it.
    pub fn results(&self) -> &[CallResult] {
        &self.results
    }
}

/// Compares whose result does not depend on their sources when every register operand is the same:
/// `pcmpeqd xmm0, xmm0` sets all ones and reads nothing. iced lists the xor and sub idioms as writes
/// already, but these as reads; libkernel's sigfillset opens with one (ps4-abi ABI-38).
const ALL_ONES: [Mnemonic; 8] = [
    Mnemonic::Pcmpeqb,
    Mnemonic::Pcmpeqw,
    Mnemonic::Pcmpeqd,
    Mnemonic::Pcmpeqq,
    Mnemonic::Vpcmpeqb,
    Mnemonic::Vpcmpeqw,
    Mnemonic::Vpcmpeqd,
    Mnemonic::Vpcmpeqq,
];

/// Scalar operations that keep the upper bits of a register they do not otherwise read: the
/// destination for the legacy forms (operand 0), the first source for the VEX forms (operand 1).
/// Keeping bits the value never lived in is no read of an argument.
fn merge_operand(m: Mnemonic) -> Option<u32> {
    use Mnemonic::*;
    match m {
        Movss | Movsd | Cvtsi2ss | Cvtsi2sd | Cvtss2sd | Cvtsd2ss | Sqrtss | Sqrtsd | Rcpss
        | Rsqrtss | Roundss | Roundsd => Some(0),
        Vmovss | Vmovsd | Vcvtsi2ss | Vcvtsi2sd | Vcvtss2sd | Vcvtsd2ss | Vsqrtss | Vsqrtsd
        | Vrcpss | Vrsqrtss | Vroundss | Vroundsd => Some(1),
        _ => None,
    }
}

/// The vector argument register `r` is, if it is one: xmm0-xmm7 or a wider view of them.
fn vector_arg(r: IcedReg) -> Option<usize> {
    (r.is_xmm() || r.is_ymm() || r.is_zmm())
        .then(|| r.number())
        .filter(|&n| n < FLOAT_ARGS)
}

/// Record the first read or write of each vector argument register `insn` makes (ps4-abi ABI-38).
fn xmm_step(
    xmm: &mut [Option<XmmFirst>; FLOAT_ARGS],
    insn: &Instruction,
    info: &iced_x86::InstructionInfo,
    at: u64,
    in_callee: bool,
) {
    // vzeroupper clears the upper halves only; the low 128 bits, where an argument lives, stay.
    if insn.mnemonic() == Mnemonic::Vzeroupper {
        return;
    }
    let mut read = [false; FLOAT_ARGS];
    let mut written = [false; FLOAT_ARGS];
    for u in info.used_registers() {
        if let Some(j) = vector_arg(u.register()) {
            read[j] |= reads(u.access());
            written[j] |= writes(u.access());
        }
    }
    let operands: Vec<Option<IcedReg>> = (0..insn.op_count())
        .map(|k| (insn.op_kind(k) == OpKind::Register).then(|| insn.op_register(k)))
        .collect();
    // `xorps xmm0, xmm0` and its kin read nothing: iced already lists the idiom as a write.
    if ALL_ONES.contains(&insn.mnemonic())
        && operands.len() >= 2
        && operands.iter().all(|o| o.is_some() && *o == operands[0])
    {
        if let Some(j) = operands[0].and_then(vector_arg) {
            read[j] = false;
        }
    }
    if let Some(k) = merge_operand(insn.mnemonic()) {
        let k = k as usize;
        if let Some(r) = operands.get(k).copied().flatten() {
            let elsewhere = operands
                .iter()
                .enumerate()
                .any(|(o, other)| o > k && *other == Some(r));
            if let (Some(j), false) = (vector_arg(r), elsewhere) {
                read[j] = false;
            }
        }
    }
    for j in 0..FLOAT_ARGS {
        if xmm[j].is_none() {
            if read[j] {
                xmm[j] = Some(XmmFirst::Read { at, in_callee });
            } else if written[j] {
                xmm[j] = Some(XmmFirst::Written);
            }
        }
    }
}

pub(crate) fn reads(access: OpAccess) -> bool {
    matches!(
        access,
        OpAccess::Read | OpAccess::CondRead | OpAccess::ReadWrite | OpAccess::ReadCondWrite
    )
}

/// What `insn` does with `rax`, if anything: the first use of a value an emulated call left there.
fn first_use(insn: &Instruction, info: &iced_x86::InstructionInfo, at: u64) -> Option<ResultUse> {
    let is_rax = |r: IcedReg| r.full_register() == IcedReg::RAX;
    if matches!(insn.mnemonic(), Mnemonic::Ret | Mnemonic::Retf) {
        return Some(ResultUse::Returned { at });
    }
    // `xor eax, eax` and `sub eax, eax` read nothing: iced lists the idiom as a write.
    let zeroing = matches!(insn.mnemonic(), Mnemonic::Xor | Mnemonic::Sub)
        && insn.op_count() == 2
        && insn.op0_kind() == OpKind::Register
        && insn.op1_kind() == OpKind::Register
        && insn.op0_register() == insn.op1_register();
    let address = info
        .used_memory()
        .iter()
        .any(|m| is_rax(m.base()) || is_rax(m.index()))
        || (matches!(insn.mnemonic(), Mnemonic::Call | Mnemonic::Jmp)
            && insn.op0_kind() == OpKind::Register
            && is_rax(insn.op0_register()));
    let read = info
        .used_registers()
        .iter()
        .filter(|u| is_rax(u.register()) && reads(u.access()))
        .map(|u| (u.register().size() * 8) as u8)
        .max();
    if let (Some(bits), false) = (read, zeroing) {
        let extend = match insn.mnemonic() {
            Mnemonic::Movsx
            | Mnemonic::Movsxd
            | Mnemonic::Cbw
            | Mnemonic::Cwde
            | Mnemonic::Cdqe => Some(Extend::Sign),
            Mnemonic::Movzx => Some(Extend::Zero),
            _ => None,
        };
        // An extending move reads its source at the source's width.
        let bits = match insn.mnemonic() {
            Mnemonic::Movsx | Mnemonic::Movsxd | Mnemonic::Movzx
                if insn.op1_kind() == OpKind::Register =>
            {
                (insn.op1_register().size() * 8) as u8
            }
            _ => bits,
        };
        return Some(ResultUse::Read {
            at,
            bits: if address { 64 } else { bits },
            extend,
            address,
        });
    }
    let writes_rax = info
        .used_registers()
        .iter()
        .any(|u| is_rax(u.register()) && writes(u.access()));
    writes_rax.then_some(ResultUse::Overwritten { at })
}

/// An argument register's value, where the function's own code holds it (ps4-abi ABI-130): the argument it
/// is, the low bits of it that are still the argument's, and the move that copied it there, if one
/// did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Held {
    arg: usize,
    bits: u8,
    copied_at: Option<u64>,
}

/// The first read of an integer argument's value by an instruction of the function's own code that
/// does more than move it (ps4-abi ABI-130): an operand of arithmetic or of a compare, or an address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OperandRead {
    /// Module address of the reading instruction.
    pub at: u64,
    /// The low bits of the argument the read took.
    pub bits: u8,
    /// The move that copied the value into the register read, when it was not read in its own.
    pub copied_at: Option<u64>,
}

/// Instructions that move a register's value without using it: to another register, to memory or
/// onto the stack. What a move copied is a use only once it is read (ps4-abi ABI-130).
fn moves_value(m: Mnemonic) -> bool {
    use Mnemonic::*;
    matches!(
        m,
        Mov | Movzx
            | Movsx
            | Movsxd
            | Xchg
            | Push
            | Movd
            | Movq
            | Vmovd
            | Vmovq
            | Cmovo
            | Cmovno
            | Cmovb
            | Cmovae
            | Cmove
            | Cmovne
            | Cmovbe
            | Cmova
            | Cmovs
            | Cmovns
            | Cmovp
            | Cmovnp
            | Cmovl
            | Cmovge
            | Cmovle
            | Cmovg
    )
}

/// The general registers `insn`'s explicit operands read, each with whether it is read as a value (a
/// register operand) or as an address (the base or index of a memory operand). Implicit reads — the
/// count of a `rep`, the dividend of a `div` — are left out.
fn explicit_reads(insn: &Instruction, info: &iced_x86::InstructionInfo) -> Vec<(IcedReg, bool)> {
    let mut out = Vec::new();
    for k in 0..insn.op_count() {
        match insn.op_kind(k) {
            OpKind::Register if reads(info.op_access(k)) => out.push((insn.op_register(k), true)),
            // A multi-byte nop names an address and reads nothing through it.
            OpKind::Memory if insn.mnemonic() != Mnemonic::Nop => {
                for r in [insn.memory_base(), insn.memory_index()] {
                    if r.is_gpr() {
                        out.push((r, false));
                    }
                }
            }
            _ => {}
        }
    }
    out
}

impl Trace {
    /// Where the integer arguments' values are, and which the function's own code has read
    /// (ps4-abi ABI-130). `insn` is about to execute at depth 0.
    fn operand_step(&mut self, insn: &Instruction, at: u64) {
        let info = self.info.info(insn);
        let m = insn.mnemonic();
        let operands: Vec<Option<IcedReg>> = (0..insn.op_count())
            .map(|k| (insn.op_kind(k) == OpKind::Register).then(|| insn.op_register(k)))
            .collect();
        // `xor edi, edi` and its kin read nothing, whatever an operand list says.
        let idiom = matches!(m, Mnemonic::Xor | Mnemonic::Sub | Mnemonic::Sbb)
            && operands.len() == 2
            && operands[0].is_some()
            && operands[0] == operands[1];
        let moves = moves_value(m);
        if !idiom {
            for (r, as_value) in explicit_reads(insn, info) {
                if as_value && moves {
                    continue;
                }
                let Some(h) = gpr_slot(r).and_then(|s| self.held[s]) else {
                    continue;
                };
                let slot = &mut self.operand_reads[h.arg];
                if slot.is_none() {
                    *slot = Some(OperandRead {
                        at,
                        bits: h.bits.min((r.size() * 8) as u8),
                        copied_at: h.copied_at,
                    });
                }
            }
        }
        // What a move leaves in its destination, worked out before anything written is forgotten.
        let mut copied: Vec<(usize, Option<Held>)> = Vec::new();
        if moves && insn.op0_kind() == OpKind::Register && insn.op0_register().is_gpr() {
            let dest = insn.op0_register();
            let from = (insn.op1_kind() == OpKind::Register)
                .then(|| insn.op1_register())
                .and_then(|s| Some((s, gpr_slot(s)?)));
            if let Some(d) = gpr_slot(dest) {
                let value = from.and_then(|(s, slot)| {
                    let h = self.held[slot]?;
                    Some(Held {
                        arg: h.arg,
                        bits: h
                            .bits
                            .min((s.size() * 8) as u8)
                            .min((dest.size() * 8) as u8),
                        copied_at: if s.full_register() == dest.full_register() {
                            h.copied_at
                        } else {
                            h.copied_at.or(Some(at))
                        },
                    })
                });
                copied.push((d, value));
                if m == Mnemonic::Xchg {
                    if let Some((_, s)) = from {
                        copied.push((s, self.held[d]));
                    }
                }
            }
        }
        let constant = constant_written(&self.constants, insn, m, idiom, at);
        for u in info.used_registers() {
            if writes(u.access()) && u.register().is_gpr() {
                if let Some(s) = gpr_slot(u.register()) {
                    self.held[s] = None;
                    self.constants[s] = None;
                }
            }
        }
        for (slot, value) in copied {
            self.held[slot] = value;
        }
        if let Some((slot, c)) = constant {
            self.constants[slot] = Some(c);
        }
        // The kernel may leave any caller-saved register changed.
        if m == Mnemonic::Syscall {
            self.forget_caller_saved();
        }
    }

    fn forget_caller_saved(&mut self) {
        for r in CALLER_SAVED {
            if let Some(s) = gpr_slot(r) {
                self.held[s] = None;
                self.constants[s] = None;
            }
        }
    }

    /// Per integer argument register: the constant the function's own code loaded there and nothing
    /// has written since (ps4-abi ABI-160).
    pub fn constants(&self) -> [Option<Constant>; INT_ARGS] {
        std::array::from_fn(|p| gpr_slot(ARG_REGS[p]).and_then(|s| self.constants[s]))
    }

    /// Every integer argument held in its own register, as at entry.
    fn hold_arguments(&mut self) {
        self.held = [None; 16];
        for (arg, r) in ARG_REGS.iter().enumerate() {
            if let Some(s) = gpr_slot(*r) {
                self.held[s] = Some(Held {
                    arg,
                    bits: 64,
                    copied_at: None,
                });
            }
        }
        self.operand_reads = [None; INT_ARGS];
    }

    /// The first read of each integer argument's value by the function's own code that did more than
    /// move it (ps4-abi ABI-130).
    pub fn operand_reads(&self) -> [Option<OperandRead>; INT_ARGS] {
        self.operand_reads
    }
}

/// The register `insn` leaves holding a constant, and the load it came from (ps4-abi ABI-160): a `mov`
/// of an immediate or a zeroing `xor`/`sub` of a register with itself, at 32 or 64 bits so that
/// every bit is the instruction's, or a `mov` from a register holding one. Anything narrower
/// leaves bits the instruction did not write, and is no constant.
fn constant_written(
    constants: &[Option<Constant>; 16],
    insn: &Instruction,
    m: Mnemonic,
    idiom: bool,
    at: u64,
) -> Option<(usize, Constant)> {
    if insn.op0_kind() != OpKind::Register || !insn.op0_register().is_gpr() {
        return None;
    }
    let dest = insn.op0_register();
    let bits = (dest.size() * 8) as u8;
    if bits < 32 {
        return None;
    }
    let slot = gpr_slot(dest)?;
    let loaded = |bits| Some((slot, Constant { at, bits }));
    if idiom && m != Mnemonic::Sbb {
        return loaded(bits);
    }
    if m != Mnemonic::Mov || insn.op_count() != 2 {
        return None;
    }
    match insn.op1_kind() {
        OpKind::Immediate8
        | OpKind::Immediate16
        | OpKind::Immediate32
        | OpKind::Immediate64
        | OpKind::Immediate8to32
        | OpKind::Immediate8to64
        | OpKind::Immediate32to64 => loaded(bits),
        OpKind::Register => {
            let from = constants[gpr_slot(insn.op1_register())?]?;
            Some((
                slot,
                Constant {
                    at: from.at,
                    bits: from.bits.min(bits),
                },
            ))
        }
        _ => None,
    }
}
