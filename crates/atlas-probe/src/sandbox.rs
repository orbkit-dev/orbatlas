// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A module's code, mapped and run under `x86jit` until it reaches something the embedder owns.
//!
//! No syscall is emulated, deliberately: the register state at the boundary is the observation.
//! Everything here is guest memory layout and bookkeeping; what a stop *means* is decided by the
//! probe that asked for it.

use std::fmt;

use iced_x86::{FlowControl, InstructionInfoFactory, Mnemonic, OpAccess, UsedMemory};
use x86jit_core::{AccessKind, Exit, Prot, Reg, RegionKind, StepResult, Vcpu, Vm, VmConfig};

use crate::module::{Module, RelocKind};

/// The guest address space: one flat, lazily-zeroed buffer. Everything below is placed inside it.
pub const SPACE: u64 = 0x4000_0000;
/// Nothing is ever mapped below this, so a null or small-integer dereference faults.
pub const NULL_GUARD: u64 = 0x1_0000;
/// Where a module whose segments start near zero is moved to, so that page zero stays unmapped.
pub const LOW_MODULE_BIAS: u64 = 0x1000_0000;
/// Trap regions a probe may point arguments at: `PROBE_SLOTS` regions of `PROBE_SIZE` bytes.
pub const PROBE_BASE: u64 = 0x3000_0000;
pub const PROBE_SIZE: u64 = 0x100_0000;
pub const PROBE_SLOTS: u64 = 8;
pub const STACK_BASE: u64 = 0x3800_0000;
pub const STACK_SIZE: u64 = 0x10_0000;
/// Trap region standing in for everything this module imports: symbol `s` is the placeholder
/// address `IMPORT_BASE + s * IMPORT_STRIDE + IMPORT_STRIDE / 2`. Every access to it is observed and
/// named, as for a probe; see sigprobe's doc-1 on import poison.
pub const IMPORT_BASE: u64 = 0x3900_0000;
pub const IMPORT_SIZE: u64 = 0x600_0000;
pub const IMPORT_STRIDE: u64 = 0x1000;
/// The thread block `fs` points into (ps4-abi ABI-34): a trap region, so every access to it is observed.
/// `fs:0` holds the thread pointer itself, as x86-64 ELF TLS requires, and TLS variables sit below it,
/// so the pointer is in the middle. Nothing about any platform's thread structure is modelled.
pub const THREAD_BASE: u64 = 0x3f10_0000;
pub const THREAD_SIZE: u64 = 0x2_0000;
pub const THREAD_POINTER: u64 = THREAD_BASE + THREAD_SIZE / 2;
/// The return address planted under the entry frame. Never mapped: fetching from it means the
/// function returned.
pub const RETURN_SENTINEL: u64 = 0x3f00_0000;
/// Plain memory a read-modify-write of a trap region is run against (ps4-abi ABI-101): x86jit cannot finish
/// one there, so its operand is moved here, the value the probe answered for the read put in it, and
/// what the instruction left read back as its write. Nothing else ever points here.
pub const SCRATCH_BASE: u64 = 0x3f20_0000;
const SCRATCH_SIZE: u64 = 0x2000;
/// Where the moved operand lands: the middle of the scratch, so a neighbouring byte is mapped too.
const SCRATCH: u64 = SCRATCH_BASE + SCRATCH_SIZE / 2;
/// The bytes one relocation writes: every type this sandbox applies writes a 64-bit word.
const RELOC_WORD: u64 = 8;

/// A module that cannot be placed in the sandbox's address space. Distinct from anything a run
/// observes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SandboxError {
    /// A segment does not fit below the sandbox's reserved regions.
    DoesNotFit { vaddr: u64, memsz: u64 },
    /// x86jit refused the mapping.
    Map { vaddr: u64, why: String },
}

impl fmt::Display for SandboxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SandboxError::DoesNotFit { vaddr, memsz } => write!(
                f,
                "segment at {vaddr:#x} ({memsz:#x} bytes) does not fit the sandbox's address space"
            ),
            SandboxError::Map { vaddr, why } => write!(f, "mapping {vaddr:#x}: {why}"),
        }
    }
}

impl std::error::Error for SandboxError {}

/// Why a run handed control back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stop {
    /// Execution arrived at a module address the embedder asked to answer ([`Sandbox::answer_at`]),
    /// other than the entry: nothing of it has run. Answer with [`Sandbox::emulate_return`].
    Answer { addr: u64 },
    /// The function's own code (depth 0) is about to execute a call; it has not executed yet, so
    /// the registers are what the function prepared for the callee. The next `run` executes it.
    Call { addr: u64, target: Option<u64> },
    /// `syscall` executed. `rip` is past it and the registers are as the kernel would see them.
    Syscall,
    /// The function returned to the sentinel.
    Returned,
    /// A read from a probe region: resume with [`Sandbox::complete_read`].
    ProbeRead { addr: u64, size: u8 },
    /// A write to a probe region: resume with [`Sandbox::complete_write`].
    ProbeWrite { addr: u64, size: u8, value: u64 },
    /// An access to an address nothing is mapped at. Not resumable.
    Unmapped { addr: u64, access: Access },
    /// An instruction x86jit does not implement. A finding about the engine, not the function.
    UnknownInstruction { addr: u64, bytes: Vec<u8> },
    /// A CPU exception raised by the guest itself — `ud2`, `int3`, a divide by zero.
    Exception { addr: u64, vector: u8 },
    /// `hlt`, or port I/O: privileged, and never expected of user-mode library code.
    Privileged { addr: u64 },
    /// A read-modify-write of a trap region the sandbox could not run (ps4-abi ABI-101): an operand wider
    /// than 8 bytes, or an address no register it can move computes. Not resumable.
    ReadModifyWrite { addr: u64 },
    /// The instruction at `addr` reads the word at module address `word`, which a relocation this
    /// sandbox does not apply fills ([`Sandbox::stop_at_unapplied`]); `None` where what it reads is not
    /// known, so that it may. It has not run. Not resumable.
    UnappliedRead { addr: u64, word: Option<u64> },
    /// The instruction budget ran out.
    Budget,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Access {
    Read,
    Write,
    Execute,
}

impl From<AccessKind> for Access {
    fn from(a: AccessKind) -> Self {
        match a {
            AccessKind::Read => Access::Read,
            AccessKind::Write => Access::Write,
            AccessKind::Execute => Access::Execute,
        }
    }
}

/// The longest instruction, in bytes.
const MAX_INSN: u64 = 15;

/// A module mapped for execution, and one vcpu to run it on.
pub struct Sandbox {
    vm: Vm,
    cpu: Vcpu,
    /// Added to every module address to get the guest address.
    bias: u64,
    /// What applying the module's relocations did.
    pub relocations: RelocSummary,
    /// Module addresses of the relocations not applied, sorted.
    unapplied: Vec<u64>,
    /// End a run before the instruction that reads one of them (atl-107.79).
    stop_at_unapplied: bool,
    /// Guest ranges the module's segments occupy.
    module_ranges: Vec<(u64, u64)>,
    budget: u64,
    /// Instructions stepped since the last `enter`; the budget counts these.
    steps: u64,
    /// Call depth relative to the function entered: 0 is its own code.
    depth: i64,
    /// Guest addresses whose execution stops the run with [`Stop::Answer`] (ps4-abi ABI-112).
    answered: std::collections::BTreeSet<u64>,
    /// Calls answered by [`Self::emulate_return`] since the last `enter`.
    emulated: usize,
    /// Set after a [`Stop::Call`] was returned, so the next `run` executes that call.
    released: bool,
    /// The call of the function's own code last executed, by module address, and its direct target:
    /// the one in progress while `depth` is above 0 (ps4-abi ABI-144).
    outer_call: Option<(u64, Option<u64>)>,
    /// Depth effect of an instruction stopped mid-way by a probe access, and whether the caller
    /// has answered it.
    resuming_flow: i64,
    resuming: Option<i64>,
    /// Each module page as `new` left it — segments written and relocations applied — so a reset
    /// can put back exactly the pages a run wrote (ps4-abi ABI-21).
    pristine: std::collections::BTreeMap<u64, Box<[u8]>>,
    /// Who last wrote rax before the return (ps4-abi ABI-18), and, when asked for, what the function wrote
    /// before each call it makes (ps4-abi ABI-24).
    trace: crate::trace::Trace,
    tracing_calls: bool,
    /// The instruction the last probe stop belongs to, and the registers its address came from.
    access: AccessSite,
    /// A read-modify-write of a trap region in progress (ps4-abi ABI-101).
    rmw: Option<Rmw>,
}

/// Where the last trap access came from.
#[derive(Debug, Clone, Copy, Default)]
struct AccessSite {
    rip: u64,
    from: [Option<u64>; 2],
}

/// A read-modify-write of a trap region: the read stopped and waits for its value, or the write
/// was reported and waits for its acknowledgement.
#[derive(Debug, Clone, Copy)]
struct Rmw {
    addr: u64,
    size: u8,
    read: Option<u64>,
    written: bool,
}

impl Sandbox {
    /// Map every loadable segment of `module`, a stack, and the probe regions. `budget` bounds
    /// each call in guest instructions, counted at block granularity.
    pub fn new(module: &Module, budget: u64) -> Result<Sandbox, SandboxError> {
        let lowest = module.segments.iter().map(|s| s.vaddr).min().unwrap_or(0);
        let bias = if lowest < NULL_GUARD {
            LOW_MODULE_BIAS
        } else {
            0
        };
        let mut vm = Vm::new(VmConfig::flat(SPACE));
        let mut module_ranges = Vec::new();
        for seg in &module.segments {
            let start = seg.vaddr.wrapping_add(bias) & !0xfff;
            let end = seg
                .vaddr
                .checked_add(bias)
                .and_then(|a| a.checked_add(seg.memsz))
                .map(|e| (e + 0xfff) & !0xfff);
            let fits = end.is_some_and(|e| start >= NULL_GUARD && e <= PROBE_BASE);
            let Some(end) = end.filter(|_| fits) else {
                return Err(SandboxError::DoesNotFit {
                    vaddr: seg.vaddr,
                    memsz: seg.memsz,
                });
            };
            map_union(&mut vm, start, end, RegionKind::Ram, seg.vaddr)?;
            module_ranges.push((seg.vaddr + bias, seg.vaddr + bias + seg.memsz));
            // Page by page: a write must lie inside one region, and a shared page may belong to
            // the previous segment's.
            let mut at = seg.vaddr + bias;
            for chunk in split_at_pages(at, &seg.data) {
                vm.write_bytes(at, chunk).map_err(|e| SandboxError::Map {
                    vaddr: seg.vaddr,
                    why: format!("{e:?}"),
                })?;
                at += chunk.len() as u64;
            }
        }
        map(&mut vm, STACK_BASE, STACK_SIZE, RegionKind::Ram)?;
        map(&mut vm, IMPORT_BASE, IMPORT_SIZE, RegionKind::Trap)?;
        map(&mut vm, THREAD_BASE, THREAD_SIZE, RegionKind::Trap)?;
        map(&mut vm, SCRATCH_BASE, SCRATCH_SIZE, RegionKind::Ram)?;
        let (relocations, unapplied) = apply_relocations(&vm, module, bias);
        for slot in 0..PROBE_SLOTS {
            map(
                &mut vm,
                PROBE_BASE + slot * PROBE_SIZE,
                PROBE_SIZE,
                RegionKind::Trap,
            )?;
        }
        // Every page a run may write — the module's and the stack's — is watched, and the module's
        // are kept as they are now, so a reset restores the pages written and no others.
        let mut pristine = std::collections::BTreeMap::new();
        for &(lo, hi) in &module_ranges {
            for page in ((lo & !0xfff)..hi).step_by(0x1000) {
                if let std::collections::btree_map::Entry::Vacant(slot) = pristine.entry(page) {
                    let mut bytes = vec![0u8; 0x1000].into_boxed_slice();
                    vm.read_bytes(page, &mut bytes)
                        .map_err(|e| SandboxError::Map {
                            vaddr: page,
                            why: format!("{e:?}"),
                        })?;
                    slot.insert(bytes);
                }
            }
        }
        for &page in pristine.keys() {
            vm.watch_range(page, 0x1000);
        }
        vm.watch_range(STACK_BASE, STACK_SIZE);
        let _ = vm.take_dirty_ranges();
        let cpu = vm.new_vcpu();
        let mut sandbox = Sandbox {
            vm,
            cpu,
            bias,
            budget,
            relocations,
            unapplied,
            stop_at_unapplied: false,
            module_ranges,
            steps: 0,
            depth: 0,
            answered: std::collections::BTreeSet::new(),
            emulated: 0,
            released: false,
            outer_call: None,
            resuming_flow: 0,
            resuming: None,
            pristine,
            trace: crate::trace::Trace::new(false),
            tracing_calls: false,
            access: AccessSite::default(),
            rmw: None,
        };
        sandbox.watch_unapplied();
        Ok(sandbox)
    }

    /// Every run reads the words of the relocations not applied under watch (ps4-abi ABI-95).
    fn watch_unapplied(&mut self) {
        let ranges = self
            .unapplied
            .iter()
            .map(|&a| (a.wrapping_add(self.bias), RELOC_WORD))
            .collect();
        self.trace.watch_reads(ranges);
    }

    /// The module address of each unapplied relocation's word the last run read, by any instruction
    /// it stepped, a callee's that ran for real included (ps4-abi ABI-95). All of them where it ran
    /// an instruction whose reads are not known.
    pub fn unapplied_reads(&self) -> Vec<u64> {
        self.trace
            .watched_reads()
            .into_iter()
            .map(|g| self.module_addr(g))
            .collect()
    }

    /// End every run from now on before the instruction that reads the word of a relocation not
    /// applied, with [`Stop::UnappliedRead`]: only the loader knows what is there, so nothing a run
    /// sees rests on the bytes the file has in its place (atl-107.79).
    pub fn stop_at_unapplied(&mut self, on: bool) {
        self.stop_at_unapplied = on;
    }

    /// Whether the byte at `guest` is of a word a relocation not applied fills.
    pub fn is_unapplied(&self, guest: u64) -> bool {
        crate::module::word_in(&self.unapplied, self.module_addr(guest), 1)
    }

    /// Put the sandbox back as [`Sandbox::new`] left it, for another run: every page the last run
    /// wrote — x86jit reports them — restored, a module page from its pristine copy and a stack
    /// page to zero, and a fresh vCPU. ⚠ Those pages are all the RAM a run can change; everything
    /// else is a trap region, which holds nothing. So a run after a reset sees exactly what a run
    /// in a new sandbox sees, at a cost of the pages it wrote rather than a 1 GiB space (ps4-abi ABI-21).
    pub fn reset(&mut self, budget: u64) -> Result<(), SandboxError> {
        const ZERO: [u8; 0x1000] = [0; 0x1000];
        for (start, len) in self.vm.take_dirty_ranges() {
            for page in (start..start + len).step_by(0x1000) {
                let bytes: &[u8] = self.pristine.get(&page).map_or(&ZERO, |p| p);
                self.vm
                    .write_bytes(page, bytes)
                    .map_err(|e| SandboxError::Map {
                        vaddr: page,
                        why: format!("{e:?}"),
                    })?;
            }
        }
        // The restoring writes land on watched pages too; they are not the next run's.
        let _ = self.vm.take_dirty_ranges();
        self.cpu = self.vm.new_vcpu();
        self.budget = budget;
        self.steps = 0;
        self.depth = 0;
        self.emulated = 0;
        self.released = false;
        self.outer_call = None;
        self.resuming_flow = 0;
        self.resuming = None;
        self.rmw = None;
        Ok(())
    }

    /// The guest address of a module address.
    pub fn guest(&self, module_addr: u64) -> u64 {
        module_addr.wrapping_add(self.bias)
    }

    /// The module address of a guest address inside one of the module's segments; `None` for any
    /// other address, which has no module address to report.
    pub fn in_module(&self, guest: u64) -> Option<u64> {
        self.module_ranges
            .iter()
            .any(|&(lo, hi)| (lo..hi).contains(&guest))
            .then(|| self.module_addr(guest))
    }

    /// The module address of a guest address.
    pub fn module_addr(&self, guest: u64) -> u64 {
        guest.wrapping_sub(self.bias)
    }

    /// The address a probe slot's pointer is planted at: the middle of its region, so negative
    /// offsets land inside it too.
    pub fn probe_pointer(slot: u64) -> u64 {
        PROBE_BASE + slot * PROBE_SIZE + PROBE_SIZE / 2
    }

    /// The placeholder address standing in for imported symbol `symbol`, if it has one.
    pub fn import_pointer(symbol: u32) -> Option<u64> {
        let at = (symbol as u64).checked_mul(IMPORT_STRIDE)?;
        (at < IMPORT_SIZE).then_some(IMPORT_BASE + at + IMPORT_STRIDE / 2)
    }

    /// Which imported symbol, and at what offset from its placeholder, a guest address lies at.
    pub fn import_slot(addr: u64) -> Option<(u32, i64)> {
        if !(IMPORT_BASE..IMPORT_BASE + IMPORT_SIZE).contains(&addr) {
            return None;
        }
        let symbol = ((addr - IMPORT_BASE) / IMPORT_STRIDE) as u32;
        let base = Self::import_pointer(symbol)?;
        Some((symbol, addr as i64 - base as i64))
    }

    /// Where in the thread block a guest address lies, as an offset from the thread pointer.
    pub fn thread_slot(addr: u64) -> Option<i64> {
        (THREAD_BASE..THREAD_BASE + THREAD_SIZE)
            .contains(&addr)
            .then(|| addr as i64 - THREAD_POINTER as i64)
    }

    /// Which probe slot, and at what offset from its pointer, a guest address lies in.
    pub fn probe_slot(addr: u64) -> Option<(u64, i64)> {
        if !(PROBE_BASE..PROBE_BASE + PROBE_SLOTS * PROBE_SIZE).contains(&addr) {
            return None;
        }
        let slot = (addr - PROBE_BASE) / PROBE_SIZE;
        Some((slot, addr as i64 - Self::probe_pointer(slot) as i64))
    }

    /// Reset the vcpu to a fresh call of `module_addr`: every register zero, a clean stack whose
    /// top holds the return sentinel, as a `call` would leave it.
    pub fn enter(&mut self, module_addr: u64) {
        self.trace.clear();
        self.cpu = self.vm.new_vcpu();
        self.steps = 0;
        self.depth = 0;
        self.emulated = 0;
        self.released = false;
        self.outer_call = None;
        self.resuming = None;
        self.rmw = None;
        let rsp = STACK_BASE + STACK_SIZE - 0x1000 - 8;
        let _ = self.vm.write_bytes(rsp, &RETURN_SENTINEL.to_le_bytes());
        for k in 0..crate::trace::STACK_SLOTS {
            let slot = rsp + 8 + 8 * k as u64;
            let _ = self
                .vm
                .write_bytes(slot, &crate::poison::stack(k).to_le_bytes());
        }
        self.trace.entered(rsp);
        self.cpu.set_reg(Reg::Rsp, rsp);
        self.cpu.set_reg(Reg::FsBase, THREAD_POINTER);
        self.cpu.set_reg(Reg::Rip, self.guest(module_addr));
    }

    pub fn reg(&self, reg: Reg) -> u64 {
        self.cpu.reg(reg)
    }

    /// Stop with [`Stop::Answer`] whenever execution arrives at one of these module addresses, from
    /// the next run on; replaces any set before.
    pub fn answer_at(&mut self, module_addrs: impl IntoIterator<Item = u64>) {
        self.answered = module_addrs.into_iter().map(|a| self.guest(a)).collect();
    }

    /// Write `bytes` at `guest`, if every byte of it is mapped memory.
    pub fn write(&mut self, guest: u64, bytes: &[u8]) -> Option<()> {
        self.vm.write_bytes(guest, bytes).ok()
    }

    pub fn set_reg(&mut self, reg: Reg, value: u64) {
        self.cpu.set_reg(reg, value);
    }

    pub fn xmm(&self, index: usize) -> u128 {
        self.cpu.xmm(index)
    }

    pub fn set_xmm(&mut self, index: usize, value: u128) {
        self.cpu.set_xmm(index, value);
    }

    /// Record, from the next entry on, what the function writes before each call (ps4-abi ABI-24). Costs a
    /// decode of every instruction's operands, so a probe asks for it only where it reads calls.
    pub fn trace_calls(&mut self, on: bool) {
        if on != self.tracing_calls {
            self.trace = crate::trace::Trace::new(on);
            self.tracing_calls = on;
            self.watch_unapplied();
        }
    }

    /// What the function wrote before its calls, when [`Self::trace_calls`] asked for it.
    pub fn trace(&self) -> Option<&crate::trace::Trace> {
        self.tracing_calls.then_some(&self.trace)
    }

    /// Per integer argument register: the constant the function's own code loaded there (ps4-abi ABI-160).
    /// Kept on every run, traced or not.
    pub fn constants(&self) -> [Option<crate::trace::Constant>; crate::poison::INT_ARGS] {
        self.trace.constants()
    }

    /// How the run left the function, after [`Stop::Returned`]: the `ret` and who last wrote rax
    /// before it, or `None` when it left by a tail call (ps4-abi ABI-18).
    pub fn returned(&self) -> Option<crate::trace::ReturnSeen> {
        let import = Self::import_slot(self.cpu.reg(Reg::Rax)).is_some();
        let thread = Self::thread_slot(self.cpu.reg(Reg::Rax)).is_some();
        self.trace.returned().map(|r| crate::trace::ReturnSeen {
            import,
            thread,
            ..r
        })
    }

    /// The stack argument slots the last run read before writing them, with the widest read (ps4-abi ABI-31).
    pub fn stack_reads(&self) -> [Option<u8>; crate::trace::STACK_SLOTS] {
        self.trace.stack_reads()
    }

    /// How many eightbytes above the current `rsp` the function's own code wrote since its last call.
    pub fn outgoing_slots(&self) -> usize {
        self.trace.outgoing_slots(self.cpu.reg(Reg::Rsp))
    }

    /// What happened first to each vector argument register in the last run (ps4-abi ABI-38).
    pub fn xmm_first(&self) -> [Option<crate::trace::XmmFirst>; crate::poison::FLOAT_ARGS] {
        self.trace.xmm()
    }

    /// The first read of each integer argument's value by the function's own code, other than a
    /// move, in the last run (ps4-abi ABI-130).
    pub fn operand_reads(&self) -> [Option<crate::trace::OperandRead>; crate::poison::INT_ARGS] {
        self.trace.operand_reads()
    }

    /// Every emulated call's value and its first use in the last run (ps4-abi ABI-28).
    pub fn call_results(&self) -> &[crate::trace::CallResult] {
        self.trace.results()
    }

    /// What an argument register holds when a load put it there and only moves touched it since
    /// (ps4-abi ABI-77). Kept on every run.
    pub fn loaded(&self, reg: Reg) -> Option<crate::trace::Loaded> {
        use iced_x86::Register as R;
        let r = match reg {
            Reg::Rdi => R::RDI,
            Reg::Rsi => R::RSI,
            Reg::Rdx => R::RDX,
            Reg::Rcx => R::RCX,
            Reg::R8 => R::R8,
            Reg::R9 => R::R9,
            Reg::R10 => R::R10,
            _ => return None,
        };
        self.trace.loaded(r)
    }

    /// Every write to memory this run made that reached `[start, start + len)`, oldest first, the
    /// function's own and its callees' alike (ps4-abi ABI-125). Kept on every run.
    pub fn writes_into(
        &self,
        start: u64,
        len: u64,
    ) -> impl Iterator<Item = &crate::trace::MemWrite> {
        self.trace.writes_into(start, len)
    }

    /// The probe overwrote the argument registers after an emulated call.
    pub fn trace_clobbered(&mut self) {
        self.trace.forget_argument_constants();
        self.trace.taint_clobbered();
        if self.tracing_calls {
            self.trace.clobbered();
        }
    }

    /// The probe answered a syscall: what it left in the registers derives from no argument (ps4-abi ABI-144).
    pub fn taint_syscall_returned(&mut self) {
        self.trace.taint_syscall_returned();
    }

    /// Which of the function's integer arguments `reg` derives from, on this run (ps4-abi ABI-144).
    pub fn taint(&self, reg: Reg) -> Option<crate::taint::Taint> {
        self.trace.taint(reg)
    }

    /// Which region a guest address lies in, for a reader of a pointer's target.
    pub fn region_of(&self, guest: u64) -> Option<Region> {
        if (STACK_BASE..STACK_BASE + STACK_SIZE).contains(&guest) {
            Some(Region::Stack)
        } else if self.in_module(guest).is_some() {
            Some(Region::Module)
        } else {
            None
        }
    }

    /// `len` bytes at `guest`, if every one is mapped memory.
    pub fn read(&self, guest: u64, len: usize) -> Option<Vec<u8>> {
        let mut b = vec![0u8; len];
        self.vm.read_bytes(guest, &mut b).ok().map(|_| b)
    }

    pub fn clear_carry(&mut self) {
        let mut flags = self.cpu.flags();
        flags.cf = false;
        self.cpu.set_flags(flags);
    }

    /// The call of the function's own code whose callee the run is inside, by module address, with
    /// its direct target: `None` in the function's own code (ps4-abi ABI-144).
    pub fn in_call(&self) -> Option<(u64, Option<u64>)> {
        if self.depth > 0 {
            self.outer_call
        } else {
            None
        }
    }

    /// Instructions stepped since the last [`Self::enter`]: what the budget counts.
    pub fn executed(&self) -> u64 {
        self.steps
    }

    pub fn read_u64(&self, guest: u64) -> Option<u64> {
        let mut b = [0u8; 8];
        self.vm.read_bytes(guest, &mut b).ok()?;
        Some(u64::from_le_bytes(b))
    }

    /// The memory operand size of the instruction at `guest`, in bytes, if it decodes and has one.
    pub fn operand_size(&self, guest: u64) -> Option<u8> {
        let size = self.decode(guest)?.memory_size().size();
        (size > 0 && size <= u8::MAX as usize).then_some(size as u8)
    }

    /// Return from a call as if the callee had done nothing: pop the return address into rip,
    /// set rax to `rax`. For a call into a planted value, which faults on the fetch.
    pub fn emulate_return(&mut self, rax: u64) -> Option<()> {
        let rsp = self.cpu.reg(Reg::Rsp);
        let ret = self.read_u64(rsp)?;
        self.cpu.set_reg(Reg::Rip, ret);
        self.cpu.set_reg(Reg::Rsp, rsp + 8);
        self.cpu.set_reg(Reg::Rax, rax);
        self.trace.emulated(self.depth);
        self.depth -= 1;
        self.emulated += 1;
        Some(())
    }

    /// How many calls [`Self::emulate_return`] answered since the last [`Self::enter`].
    pub fn emulated_calls(&self) -> usize {
        self.emulated
    }

    /// Supply the value a stopped probe read returns, before resuming.
    pub fn complete_read(&mut self, value: u64) {
        match self.rmw.as_mut() {
            Some(rmw) => rmw.read = Some(value),
            None => self.cpu.complete_mmio_read(value),
        }
        self.resuming = Some(self.resuming_flow);
    }

    /// Acknowledge a stopped probe write, before resuming.
    pub fn complete_write(&mut self) {
        // A read-modify-write's instruction has already finished against the scratch; x86jit has
        // no write outstanding, and an acknowledgement it kept would swallow the next one.
        if self.rmw.is_none() {
            self.cpu.complete_mmio_write();
        }
        self.resuming = Some(self.resuming_flow);
    }

    /// The guest address of the instruction the last probe stop belongs to. After a
    /// read-modify-write's write, `rip` is already past it; this is not.
    pub fn access_rip(&self) -> u64 {
        self.access.rip
    }

    /// The values, when the last probe stop's access was made, of the registers its address was
    /// computed from: the base, and an index scaled by 1. An address none of them lies near is a
    /// far offset from whatever pointer the function held (ps4-abi ABI-101).
    pub fn access_from(&self) -> [Option<u64>; 2] {
        self.access.from
    }

    /// Run until something the embedder owns, or the budget.
    pub fn run(&mut self) -> Stop {
        loop {
            if self.steps >= self.budget {
                return Stop::Budget;
            }
            // A probe access the caller has answered: one run() step finishes exactly that
            // instruction.
            if let Some(flow) = self.resuming.take() {
                self.steps += 1;
                if let Some(rmw) = self.rmw.take() {
                    // Answered read: run it. Acknowledged write: the instruction is done.
                    if let (Some(value), false) = (rmw.read, rmw.written) {
                        match self.emulate_rmw(&rmw, value) {
                            Some(Some(written)) => {
                                self.rmw = Some(Rmw {
                                    written: true,
                                    ..rmw
                                });
                                self.resuming_flow = flow;
                                return Stop::ProbeWrite {
                                    addr: rmw.addr,
                                    size: rmw.size,
                                    value: written,
                                };
                            }
                            Some(None) => {}
                            None => {
                                return Stop::ReadModifyWrite {
                                    addr: self.access.rip,
                                }
                            }
                        }
                    }
                    self.depth += flow;
                    continue;
                }
                match self.cpu.run(&self.vm, Some(1)) {
                    Exit::BudgetExhausted => {
                        self.depth += flow;
                        continue;
                    }
                    exit => return self.stop(exit, flow),
                }
            }
            let rip = self.cpu.reg(Reg::Rip);
            // Trap regions are never code. x86jit may fetch their backing as zero bytes and run
            // `add [rax], al` across them, so execution arriving there is stopped here, as what it
            // is, rather than left to the engine.
            if Self::probe_slot(rip).is_some()
                || Self::import_slot(rip).is_some()
                || Self::thread_slot(rip).is_some()
            {
                return Stop::Unmapped {
                    addr: rip,
                    access: Access::Execute,
                };
            }
            if self.steps > 0 && self.answered.contains(&rip) {
                return Stop::Answer {
                    addr: self.module_addr(rip),
                };
            }
            let insn = self.decode(rip);
            let (flow, target) = insn.as_ref().map_or((0, None), flow_of);
            if flow == 1 && self.depth == 0 && !self.released {
                self.released = true;
                return Stop::Call { addr: rip, target };
            }
            self.released = false;
            // Nothing is watched in an image whose every relocation was applied.
            let mut known = true;
            if !self.unapplied.is_empty() {
                let (t, cpu) = (&mut self.trace, &self.cpu);
                t.note_watched(rip, insn.as_ref().map_or(MAX_INSN, |i| i.len() as u64));
                if let Some(insn) = insn.as_ref() {
                    known = t.note_watched_reads(insn, cpu.flags().df, |r| cpu.reg(r));
                }
                if self.stop_at_unapplied {
                    let word = t.watched_reads().first().copied();
                    if word.is_some() || !known {
                        return Stop::UnappliedRead {
                            addr: rip,
                            word: word.map(|w| w.wrapping_sub(self.bias)),
                        };
                    }
                }
            }
            if let Some(insn) = insn.as_ref() {
                let (t, cpu) = (&mut self.trace, &self.cpu);
                t.step(insn, self.depth, rip.wrapping_sub(self.bias), |r| {
                    cpu.reg(r)
                });
                if flow == 1 && self.depth == 0 {
                    t.called(rip.wrapping_sub(self.bias));
                    self.outer_call = Some((
                        rip.wrapping_sub(self.bias),
                        target.map(|g| g.wrapping_sub(self.bias)),
                    ));
                }
            }
            self.steps += 1;
            let step = self.cpu.step_instruction(&self.vm);
            // An instruction the engine does not know read nothing.
            if !known && !matches!(step, StepResult::Exit(Exit::UnknownInstruction { .. })) {
                self.trace.note_every_watched();
            }
            match step {
                StepResult::Continue => self.depth += flow,
                StepResult::Exit(exit) => return self.stop(exit, flow),
            }
        }
    }

    fn decode(&self, guest: u64) -> Option<iced_x86::Instruction> {
        // The instruction may sit at the end of a region: take as many of 15 bytes as are there.
        let bytes = (1..=15usize).rev().find_map(|n| {
            let mut b = vec![0u8; n];
            self.vm.read_bytes(guest, &mut b).ok().map(|_| b)
        })?;
        let insn =
            iced_x86::Decoder::with_ip(64, &bytes, guest, iced_x86::DecoderOptions::NONE).decode();
        (!insn.is_invalid()).then_some(insn)
    }

    fn stop(&mut self, exit: Exit, flow: i64) -> Stop {
        match exit {
            // The step finished the instruction: rip is past it.
            Exit::Syscall => {
                self.depth += flow;
                Stop::Syscall
            }
            Exit::UnmappedMemory {
                addr,
                access: AccessKind::Execute,
            } if addr == RETURN_SENTINEL => Stop::Returned,
            // A fetch from a trap region comes back as a read of address 0 with rip on the
            // region: report it as what it is, an attempt to execute there.
            Exit::UnmappedMemory { .. }
                if Self::probe_slot(self.cpu.reg(Reg::Rip)).is_some()
                    || Self::import_slot(self.cpu.reg(Reg::Rip)).is_some()
                    || Self::thread_slot(self.cpu.reg(Reg::Rip)).is_some() =>
            {
                Stop::Unmapped {
                    addr: self.cpu.reg(Reg::Rip),
                    access: Access::Execute,
                }
            }
            Exit::UnmappedMemory { addr, access } => Stop::Unmapped {
                addr,
                access: access.into(),
            },
            // Not finished: rip is still on it, and its depth effect lands when it is resumed.
            Exit::MmioRead { addr, size } => {
                self.resuming_flow = flow;
                self.note_access(addr);
                self.begin_rmw(addr, size)
                    .unwrap_or(Stop::ProbeRead { addr, size })
            }
            Exit::MmioWrite { addr, size, value } => {
                self.resuming_flow = flow;
                self.note_access(addr);
                self.begin_rmw(addr, size)
                    .unwrap_or(Stop::ProbeWrite { addr, size, value })
            }
            Exit::UnknownInstruction { addr, bytes, len } => Stop::UnknownInstruction {
                addr,
                bytes: bytes[..len as usize].to_vec(),
            },
            Exit::Exception { addr, vector } => Stop::Exception { addr, vector },
            Exit::BudgetExhausted => Stop::Budget,
            Exit::Hlt | Exit::PortIo { .. } => Stop::Privileged {
                addr: self.cpu.reg(Reg::Rip),
            },
        }
    }
}

impl Sandbox {
    /// The value of guest register `r`, as iced names it; a segment other than `fs` and `gs` has
    /// base 0.
    fn iced_reg(&self, r: iced_x86::Register) -> Option<u64> {
        use iced_x86::Register as R;
        match r {
            R::ES | R::CS | R::SS | R::DS => Some(0),
            R::FS => Some(self.cpu.reg(Reg::FsBase)),
            R::GS => Some(self.cpu.reg(Reg::GsBase)),
            r => crate::trace::gpr(r).map(|g| self.cpu.reg(g)),
        }
    }

    /// The memory operand of `insn` a trap at `addr` belongs to: the one whose address contains
    /// it, else the nearest (a bit test with a register offset reaches past its operand).
    fn operand_at(&self, insn: &iced_x86::Instruction, addr: u64) -> Option<UsedMemory> {
        let mut info = InstructionInfoFactory::new();
        info.info(insn)
            .used_memory()
            .iter()
            .filter_map(|m| {
                let ea = m.virtual_address(0, |r, _, _| self.iced_reg(r))?;
                let size = (m.memory_size().size() as u64).max(1);
                let distance = if addr >= ea && addr - ea < size {
                    0
                } else {
                    addr.abs_diff(ea)
                };
                Some((distance, *m))
            })
            .min_by_key(|&(d, _)| d)
            .map(|(_, m)| m)
    }

    /// Record the instruction a trap access belongs to, and the registers its address came from.
    fn note_access(&mut self, addr: u64) {
        use iced_x86::Register as R;
        let rip = self.cpu.reg(Reg::Rip);
        let reg = |r: R| {
            (r.is_gpr64() && r != R::RIP)
                .then(|| self.iced_reg(r))
                .flatten()
        };
        let from = self
            .decode(rip)
            .and_then(|insn| self.operand_at(&insn, addr))
            .filter(|m| !matches!(m.segment(), R::FS | R::GS))
            .map_or([None; 2], |m| {
                [
                    reg(m.base()),
                    (m.scale() == 1).then(|| reg(m.index())).flatten(),
                ]
            });
        self.access = AccessSite { rip, from };
    }

    /// When the trapped instruction reads and writes the trap operand, run it as a read-modify-write,
    /// reporting the read first: x86jit would re-trap it forever (ps4-abi ABI-101).
    fn begin_rmw(&mut self, addr: u64, size: u8) -> Option<Stop> {
        let rip = self.cpu.reg(Reg::Rip);
        let insn = self.decode(rip)?;
        let m = self.operand_at(&insn, addr)?;
        if !matches!(m.access(), OpAccess::ReadWrite | OpAccess::ReadCondWrite) {
            return None;
        }
        if size > 8 || m.memory_size().size() > 8 {
            return Some(Stop::ReadModifyWrite { addr: rip });
        }
        self.rmw = Some(Rmw {
            addr,
            size,
            read: None,
            written: false,
        });
        Some(Stop::ProbeRead { addr, size })
    }

    /// Run the read-modify-write with its operand moved into the scratch, holding `value`: the
    /// register its address comes from is shifted for one step, then put back. `Some(Some(v))` when
    /// the instruction wrote `v`, `Some(None)` when it wrote nothing (a `cmpxchg` that failed),
    /// `None` when it cannot be run this way.
    fn emulate_rmw(&mut self, rmw: &Rmw, value: u64) -> Option<Option<u64>> {
        use iced_x86::Register as R;
        let rip = self.cpu.reg(Reg::Rip);
        let insn = self.decode(rip)?;
        let m = self.operand_at(&insn, rmw.addr)?;
        let mut info = InstructionInfoFactory::new();
        let used = info.info(&insn).used_registers();
        let written: Vec<R> = used
            .iter()
            .filter(|u| {
                matches!(
                    u.access(),
                    OpAccess::Write
                        | OpAccess::CondWrite
                        | OpAccess::ReadWrite
                        | OpAccess::ReadCondWrite
                )
            })
            .map(|u| u.register().full_register())
            .collect();
        // A register the instruction reads as a value, not only as the operand's address: an
        // explicit register operand (`add [rdi], rdi`), or one it uses implicitly. Moving it would
        // change the value computed, and the write recorded would be wrong (ps4-abi ABI-111).
        let address = [m.base().full_register(), m.index().full_register()];
        let explicit = (0..insn.op_count())
            .filter(|&i| insn.op_kind(i) == iced_x86::OpKind::Register)
            .map(|i| insn.op_register(i).full_register());
        let values: Vec<R> = used
            .iter()
            .map(|u| u.register().full_register())
            .filter(|r| !address.contains(r))
            .chain(explicit)
            .collect();
        let movable =
            |r: R| r.is_gpr64() && r != R::RSP && !written.contains(&r) && !values.contains(&r);
        let reg = match m.segment() {
            R::FS => Reg::FsBase,
            R::GS => Reg::GsBase,
            _ if movable(m.base()) => crate::trace::gpr(m.base())?,
            _ if m.scale() == 1 && movable(m.index()) => crate::trace::gpr(m.index())?,
            _ => return None,
        };
        let size = rmw.size as usize;
        self.vm
            .write_bytes(SCRATCH, &value.to_le_bytes()[..size])
            .ok()?;
        let before = self.cpu.reg(reg);
        self.cpu
            .set_reg(reg, before.wrapping_add(SCRATCH.wrapping_sub(rmw.addr)));
        let step = self.cpu.step_instruction(&self.vm);
        self.cpu.set_reg(reg, before);
        if !matches!(step, StepResult::Continue) {
            // Not run: rip back on it, so the end names it.
            self.cpu.set_reg(Reg::Rip, rip);
            return None;
        }
        let mut after = [0u8; 8];
        self.vm.read_bytes(SCRATCH, &mut after[..size]).ok()?;
        let stored = if matches!(
            insn.mnemonic(),
            Mnemonic::Cmpxchg | Mnemonic::Cmpxchg8b | Mnemonic::Cmpxchg16b
        ) {
            self.cpu.flags().zf
        } else {
            m.access() == OpAccess::ReadWrite
        };
        Some(stored.then_some(u64::from_le_bytes(after)))
    }
}

fn map(vm: &mut Vm, start: u64, size: u64, kind: RegionKind) -> Result<(), SandboxError> {
    vm.map(start, size as usize, Prot::RWX, kind)
        .map_err(|e| SandboxError::Map {
            vaddr: start,
            why: format!("{e:?}"),
        })
}

/// Map `[start, end)`, skipping pages an earlier segment already mapped: adjacent segments share
/// a page in most real modules.
fn map_union(
    vm: &mut Vm,
    start: u64,
    end: u64,
    kind: RegionKind,
    vaddr: u64,
) -> Result<(), SandboxError> {
    let mut page = start;
    while page < end {
        let mut buf = [0u8; 1];
        if vm.read_bytes(page, &mut buf).is_ok() {
            page += 0x1000;
            continue;
        }
        let mut run_end = page + 0x1000;
        while run_end < end && vm.read_bytes(run_end, &mut buf).is_err() {
            run_end += 0x1000;
        }
        vm.map(page, (run_end - page) as usize, Prot::RWX, kind)
            .map_err(|e| SandboxError::Map {
                vaddr,
                why: format!("{e:?}"),
            })?;
        page = run_end;
    }
    Ok(())
}

/// `data`, cut wherever the guest address starting at `at` crosses a page boundary.
fn split_at_pages(at: u64, data: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut rest = data;
    let mut addr = at;
    while !rest.is_empty() {
        let room = (0x1000 - (addr & 0xfff)) as usize;
        let (head, tail) = rest.split_at(room.min(rest.len()));
        out.push(head);
        rest = tail;
        addr += head.len() as u64;
    }
    out
}

/// What applying a module's relocations did. Counted, so a report can say how much of the image
/// is as a loader would leave it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RelocSummary {
    /// `R_X86_64_RELATIVE` applied: load base plus addend.
    pub relative: usize,
    /// Symbol relocations pointed at their import placeholder.
    pub imports: usize,
    /// Not applied: another type, a symbol past the import region, or a target nothing maps.
    pub unapplied: usize,
}

/// What applying the relocations did, and the module address of each one not applied.
fn apply_relocations(vm: &Vm, module: &Module, bias: u64) -> (RelocSummary, Vec<u64>) {
    let mut summary = RelocSummary::default();
    let mut unapplied = Vec::new();
    for r in &module.relocations {
        let value = match r.kind {
            RelocKind::Relative { addend } => Some(bias.wrapping_add_signed(addend)),
            RelocKind::Symbol { symbol, addend } => {
                Sandbox::import_pointer(symbol).map(|p| p.wrapping_add_signed(addend))
            }
            RelocKind::Other { .. } => None,
        };
        let written = value.is_some_and(|v| {
            vm.write_bytes(r.offset.wrapping_add(bias), &v.to_le_bytes())
                .is_ok()
        });
        match (written, r.kind) {
            (true, RelocKind::Relative { .. }) => summary.relative += 1,
            (true, _) => summary.imports += 1,
            (false, _) => {
                summary.unapplied += 1;
                unapplied.push(r.offset);
            }
        }
    }
    unapplied.sort_unstable();
    unapplied.dedup();
    (summary, unapplied)
}

/// How an instruction moves the call depth: +1 for a call, -1 for a return, and a direct call's
/// target.
fn flow_of(insn: &iced_x86::Instruction) -> (i64, Option<u64>) {
    // By mnemonic, not flow control: iced classes `syscall` as a call.
    match (insn.mnemonic(), insn.flow_control()) {
        (Mnemonic::Call, FlowControl::Call) => (1, Some(insn.near_branch_target())),
        (Mnemonic::Call, _) => (1, None),
        (Mnemonic::Ret, _) => (-1, None),
        _ => (0, None),
    }
}

/// Where a pointer points, when it points at memory the function could have written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Region {
    /// The run's stack: a local of the function or of one it was called from.
    Stack,
    /// One of the module's own segments: a global.
    Module,
}
