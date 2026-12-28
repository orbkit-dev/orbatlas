// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Plant recognisable values in the argument registers, run, and report which came back and how.
//!
//! Arity comes from observation, never inference; see sigprobe's doc-1 for the values and ps4-abi decision-4 (sigprobe's decision-1) for
//! what a syscall does and does not establish.

use std::collections::BTreeMap;
use std::fmt;

use x86jit_core::Reg;

use crate::disasm::decode;
use crate::module::Module;
use crate::patterns;
use crate::poison::{self, Match, FLOAT_ARGS, INT_ARGS};
use crate::sandbox::{Access, Sandbox, SandboxError, Stop};
use crate::signature::{
    Arg, ArgClass, Arity, Assumptions, CallSeen, End, Evidence, Field, FieldCarried, FieldEvidence,
    ImportUse, Receiver, Signature, SyscallSeen,
};

const INT_REGS: [Reg; INT_ARGS] = [Reg::Rdi, Reg::Rsi, Reg::Rdx, Reg::Rcx, Reg::R8, Reg::R9];
/// The syscall convention's argument registers: `rcx` is replaced by `r10`.
const SYSCALL_REGS: [Reg; 6] = [Reg::Rdi, Reg::Rsi, Reg::Rdx, Reg::R10, Reg::R8, Reg::R9];
const NOISE_REGS: [Reg; 9] = [
    Reg::Rax,
    Reg::Rbx,
    Reg::Rbp,
    Reg::R10,
    Reg::R11,
    Reg::R12,
    Reg::R13,
    Reg::R14,
    Reg::R15,
];

#[derive(Debug, Clone)]
pub struct ProbeConfig {
    /// Guest instructions per run.
    pub budget: u64,
    /// How many arguments the kernel reads, per syscall number. Supplied by the caller; empty means
    /// a syscall establishes nothing (ps4-abi decision-4, sigprobe's decision-1).
    pub kernel_arity: BTreeMap<u64, usize>,
    /// What a read from a probe region returns.
    pub probe_read_value: u64,
    /// What a call through an import leaves in `rax`. Neither choice is a value anyone chose;
    /// the report names the one used, so a reader knows which arm a caller took.
    pub import_return: ImportReturn,
    /// Overwrite the argument registers with [`poison::clobbered`] after every emulated call, as a
    /// SysV callee may (ps4-abi decision-7). On by default; off only to compare a run with and without.
    pub clobber_argument_registers: bool,
    /// Record, at every call, which instruction last wrote each argument register and what was
    /// written where a pointer argument points (ps4-abi ABI-24). Off by default: it decodes every
    /// instruction's operands, and a callee probe does not read its calls this closely.
    pub trace_calls: bool,
    /// A value to plant in an integer argument register instead of its poison, per position (ps4-abi ABI-30):
    /// a path the function takes only when that argument is, say, 0. An overridden register is
    /// never recognised where its value turns up, since a 0 or a 1 is everywhere; the other
    /// registers still are. `[None; 6]` is the ordinary run.
    pub plant: [Option<u64>; INT_ARGS],
    /// Functions the run does not enter, by module address: when execution arrives at one of these
    /// addresses (other than the entry), the probe answers the call as [`Answer`] says and returns
    /// to the caller (ps4-abi ABI-112). Empty is the ordinary run. What an address is, and why its answer is
    /// chosen, is the caller's knowledge, never this crate's.
    pub answers: BTreeMap<u64, Answer>,
    /// Point `fs` at a thread block (ps4-abi ABI-34). On by default; off only to compare a run with and
    /// without, as a function that reads the thread pointer then faults in the null guard.
    pub thread_block: bool,
    /// End a run before the instruction that reads the word of a relocation the sandbox does not
    /// apply, as [`End::UnappliedRead`] (atl-107.79), so that nothing observed rests on what the file
    /// has there. Off by default: the run goes on over the file's bytes, and
    /// [`Signature::unapplied_reads`] says which words it read.
    pub stop_at_unapplied: bool,
}

/// How the probe answers a call to an address in [`ProbeConfig::answers`] instead of running it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Answer {
    /// `(width in bytes, value)` stored, little-endian, at the address the first integer argument
    /// register holds; `None` stores nothing.
    pub store: Option<(u8, u64)>,
    /// What the answered call leaves in `rax`.
    pub rax: u64,
}

/// What a call through an import returns (ps4-abi decision-5, sigprobe's decision-2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ImportReturn {
    /// The import's own placeholder: nonzero, and recognisable wherever it flows. A 0-on-success
    /// caller testing for 0 takes its failure arm.
    #[default]
    Placeholder,
    /// Zero: such a caller takes its success arm, and the value is no longer recognisable.
    Zero,
    /// All ones, -1 at any width: a caller testing for a negative result takes its failure arm,
    /// where it logs (ps4-abi ABI-42).
    Negative,
}

impl Default for ProbeConfig {
    fn default() -> Self {
        ProbeConfig {
            budget: 100_000,
            kernel_arity: BTreeMap::new(),
            probe_read_value: 0,
            import_return: ImportReturn::Placeholder,
            clobber_argument_registers: true,
            trace_calls: false,
            plant: [None; INT_ARGS],
            answers: BTreeMap::new(),
            thread_block: true,
            stop_at_unapplied: false,
        }
    }
}

/// The module could not be set up to run. Distinct from a run that observed nothing, which is a
/// [`Signature`] with [`Arity::Unknown`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeError {
    Sandbox(SandboxError),
}

impl fmt::Display for ProbeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProbeError::Sandbox(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for ProbeError {}

impl From<SandboxError> for ProbeError {
    fn from(e: SandboxError) -> Self {
        ProbeError::Sandbox(e)
    }
}

/// Everything observed across the runs of one probe.
#[derive(Default)]
struct Seen {
    ints: [Vec<Evidence>; INT_ARGS],
    floats: [Vec<Evidence>; FLOAT_ARGS],
    floats_forwarded: [bool; FLOAT_ARGS],
    stack_reads: [Option<u8>; crate::trace::STACK_SLOTS],
    fields: Vec<Field>,
    syscalls: Vec<SyscallSeen>,
    calls: Vec<CallSeen>,
    imports: Vec<ImportUse>,
    returns: Vec<crate::trace::ReturnSeen>,
    call_results: Vec<crate::trace::CallResult>,
    unapplied_reads: std::collections::BTreeSet<u64>,
}

impl Seen {
    fn note(&mut self, m: Match, e: Evidence) {
        let list = if m.float {
            &mut self.floats[m.index]
        } else {
            &mut self.ints[m.index]
        };
        if !list.contains(&e) {
            list.push(e);
        }
    }

    /// One whole access by one instruction: the field, and the dereference that shows the
    /// argument is a pointer.
    fn access(&mut self, a: &Pending) {
        let arg = match a.target {
            Target::Arg(arg) => arg,
            Target::Import(symbol) => {
                let u = ImportUse {
                    symbol,
                    offset: a.offset,
                    width: a.got,
                    access: a.access,
                    at: a.at,
                };
                if !self.imports.contains(&u) {
                    self.imports.push(u);
                }
                return;
            }
        };
        let f = Field {
            arg,
            offset: a.offset,
            width: a.got,
            access: a.access,
            at: a.at,
            zero: (a.access == Access::Write).then_some(a.zero),
            evidence: FieldEvidence::Observed,
        };
        if !self.fields.contains(&f) {
            self.fields.push(f);
        }
        self.note(
            int_match(arg),
            Evidence::Dereferenced {
                offset: a.offset,
                width: a.got,
                access: a.access,
            },
        );
    }
}

/// An access through a probe region, being put back together. x86jit delivers an access wider
/// than 8 bytes — a 32-byte `vmovups` — as several 8-byte trap exits with `rip` still on the
/// instruction; recording each exit as a field would report a width the instruction does not
/// have. The chunks are joined while they come from the same instruction and are contiguous, up
/// to the instruction's memory operand size.
struct Pending {
    rip: u64,
    at: u64,
    target: Target,
    offset: i64,
    access: Access,
    /// The operand size the instruction declares.
    want: u8,
    got: u8,
    zero: bool,
}

/// Whose trap region an access landed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    Arg(usize),
    Import(u32),
}

/// Whose trap region `addr` lies in, by the address alone. Enough for an import or the thread block;
/// an argument's also needs [`from_pointer`].
fn target_of(addr: u64) -> Option<(Target, i64)> {
    if let Some((slot, offset)) = Sandbox::probe_slot(addr) {
        // Only the first INT_ARGS regions are ever planted. An access that lands in another — a
        // pointer argument plus more than half a region — belongs to no argument we can name.
        return (slot < INT_ARGS as u64).then_some((Target::Arg(slot as usize), offset));
    }
    Sandbox::import_slot(addr).map(|(symbol, offset)| (Target::Import(symbol), offset))
}

/// Whether the access the sandbox last stopped for was computed from a register pointing into
/// probe slot `slot`. One more than half a region from its pointer lands in a neighbour's region,
/// and by the address alone would be credited to that neighbour (ps4-abi ABI-101); a pointer derived that
/// far from its argument's is indistinguishable from the neighbour's own, so is not credited either.
fn from_pointer(sandbox: &Sandbox, slot: usize) -> bool {
    sandbox
        .access_from()
        .iter()
        .flatten()
        .any(|&v| Sandbox::probe_slot(v).is_some_and(|(s, _)| s == slot as u64))
}

/// Fold one trap exit into the pending access, flushing whatever it does not continue.
fn chunk(
    sandbox: &Sandbox,
    seen: &mut Seen,
    pending: &mut Option<Pending>,
    addr: u64,
    size: u8,
    access: Access,
    value: u64,
) {
    let Some((target, offset)) = target_of(addr) else {
        return;
    };
    if let Target::Arg(slot) = target {
        if !from_pointer(sandbox, slot) {
            return;
        }
    }
    let rip = sandbox.access_rip();
    let continues = pending.as_ref().is_some_and(|p| {
        p.rip == rip
            && p.target == target
            && p.access == access
            && p.offset + p.got as i64 == offset
            && p.got < p.want
    });
    if continues {
        if let Some(p) = pending.as_mut() {
            p.got += size;
            p.zero &= value == 0;
        }
    } else {
        flush(seen, pending);
        let want = sandbox
            .operand_size(rip)
            .filter(|&w| w > size)
            .unwrap_or(size);
        *pending = Some(Pending {
            rip,
            at: sandbox.module_addr(rip),
            target,
            offset,
            access,
            want,
            got: size,
            zero: value == 0,
        });
    }
    if pending.as_ref().is_some_and(|p| p.got >= p.want) {
        flush(seen, pending);
    }
}

fn flush(seen: &mut Seen, pending: &mut Option<Pending>) {
    if let Some(p) = pending.take() {
        seen.access(&p);
    }
}

/// How one run ended: finished, or a planted value turned out to be a pointer the run could not
/// continue through, and the run must be repeated with that register pointed at a probe region.
enum RunEnd {
    Done(End),
    Repoint(usize),
}

/// Probe the function at `address` (a module address) in `module`.
pub fn probe(module: &Module, address: u64, config: &ProbeConfig) -> Result<Signature, ProbeError> {
    Prober::new(module).probe(address, config)
}

/// Probes many functions of one module in one sandbox, reset between runs rather than rebuilt:
/// building one costs a 1 GiB guest address space, and a run of a short function costs almost
/// nothing (ps4-abi ABI-21). Every run starts from exactly the state a new sandbox has.
pub struct Prober<'m> {
    module: &'m Module,
    sandbox: Option<Sandbox>,
}

impl<'m> Prober<'m> {
    pub fn new(module: &'m Module) -> Prober<'m> {
        Prober {
            module,
            sandbox: None,
        }
    }

    fn fresh(&mut self, budget: u64) -> Result<&mut Sandbox, ProbeError> {
        let sandbox = match self.sandbox.take() {
            Some(mut sandbox) => {
                sandbox.reset(budget)?;
                sandbox
            }
            None => Sandbox::new(self.module, budget)?,
        };
        Ok(self.sandbox.insert(sandbox))
    }

    /// Probe the function at `address`, as [`probe`] does.
    pub fn probe(&mut self, address: u64, config: &ProbeConfig) -> Result<Signature, ProbeError> {
        let module = self.module;
        let mut seen = Seen::default();
        let mut pointers = [false; INT_ARGS];
        let mut runs = 0;
        loop {
            runs += 1;
            let sandbox = self.fresh(config.budget)?;
            sandbox.trace_calls(config.trace_calls);
            sandbox.stop_at_unapplied(config.stop_at_unapplied);
            sandbox.answer_at(config.answers.keys().copied());
            let planted = plant(sandbox, address, &pointers, &config.plant);
            if !config.thread_block {
                sandbox.set_reg(Reg::FsBase, 0);
            }
            match run(sandbox, &planted, config, &mut seen) {
                RunEnd::Repoint(i) if !pointers[i] => {
                    pointers[i] = true;
                }
                RunEnd::Repoint(_) => {
                    return Ok(finish(
                        module,
                        config,
                        address,
                        seen,
                        End::Budget,
                        runs,
                        sandbox,
                    ));
                }
                RunEnd::Done(end) => {
                    return Ok(finish(module, config, address, seen, end, runs, sandbox));
                }
            }
        }
    }
}

/// Fresh call frame, every argument register planted. Returns the integer values planted.
/// Returns what each register is recognised by: its planted value, or for an overridden one a value
/// nothing produces, so that an override is never mistaken for evidence.
fn plant(
    sandbox: &mut Sandbox,
    address: u64,
    pointers: &[bool; INT_ARGS],
    overrides: &[Option<u64>; INT_ARGS],
) -> [u64; INT_ARGS] {
    sandbox.enter(address);
    for r in NOISE_REGS {
        sandbox.set_reg(r, poison::NOISE);
    }
    let planted: [u64; INT_ARGS] = std::array::from_fn(|i| {
        if pointers[i] {
            Sandbox::probe_pointer(i as u64)
        } else {
            poison::int(i)
        }
    });
    for (i, (reg, value)) in INT_REGS.iter().zip(planted).enumerate() {
        sandbox.set_reg(*reg, overrides[i].unwrap_or(value));
    }
    for j in 0..FLOAT_ARGS {
        sandbox.set_xmm(j, poison::float(j) as u128);
    }
    std::array::from_fn(|i| {
        if overrides[i].is_some() {
            poison::unrecognisable(i)
        } else {
            planted[i]
        }
    })
}

fn run(
    sandbox: &mut Sandbox,
    planted: &[u64; INT_ARGS],
    config: &ProbeConfig,
    seen: &mut Seen,
) -> RunEnd {
    let mut pending = None;
    let end = run_stops(sandbox, planted, config, seen, &mut pending);
    flush(seen, &mut pending);
    for (j, first) in sandbox.xmm_first().into_iter().enumerate() {
        match first {
            Some(crate::trace::XmmFirst::Read { at, in_callee }) => seen.note(
                Match {
                    index: j,
                    float: true,
                    bits: 64,
                },
                Evidence::ReadBeforeWrite { at, in_callee },
            ),
            Some(crate::trace::XmmFirst::Forwarded) => seen.floats_forwarded[j] = true,
            _ => {}
        }
    }
    for (i, read) in sandbox.operand_reads().into_iter().enumerate() {
        if let Some(r) = read {
            seen.note(
                int_match(i),
                Evidence::ReadAsOperand {
                    at: r.at,
                    bits: r.bits,
                    copied_at: r.copied_at,
                },
            );
        }
    }
    for (k, bits) in sandbox.stack_reads().into_iter().enumerate() {
        if let Some(bits) = bits {
            let slot = &mut seen.stack_reads[k];
            *slot = Some(slot.map_or(bits, |b| b.max(bits)));
        }
    }
    for r in sandbox.call_results() {
        if !seen.call_results.contains(r) {
            seen.call_results.push(*r);
        }
    }
    seen.unapplied_reads.extend(sandbox.unapplied_reads());
    end
}

fn run_stops(
    sandbox: &mut Sandbox,
    planted: &[u64; INT_ARGS],
    config: &ProbeConfig,
    seen: &mut Seen,
    pending: &mut Option<Pending>,
) -> RunEnd {
    loop {
        let stop = sandbox.run();
        if !matches!(stop, Stop::ProbeRead { .. } | Stop::ProbeWrite { .. }) {
            flush(seen, pending);
        }
        match stop {
            Stop::ProbeRead { addr, size } => {
                chunk(sandbox, seen, pending, addr, size, Access::Read, 0);
                // A read through an import returns that import's own placeholder, so whatever is
                // computed from it stays recognisable as the import's, never passes as real data.
                // A read of the thread block returns the thread pointer: at fs:0 that is what
                // TLS requires, and elsewhere it keeps the value recognisable as the thread's
                // and dereferenceable (ps4-abi ABI-34).
                let value = Sandbox::import_slot(addr)
                    .and_then(|(symbol, _)| Sandbox::import_pointer(symbol))
                    .or_else(|| Sandbox::thread_slot(addr).map(|_| crate::sandbox::THREAD_POINTER))
                    .unwrap_or(config.probe_read_value);
                sandbox.complete_read(value);
            }
            Stop::ProbeWrite { addr, size, value } => {
                chunk(sandbox, seen, pending, addr, size, Access::Write, value);
                if let Some(m) = poison::recognise(value, size, planted) {
                    seen.note(m, Evidence::Stored { bits: m.bits });
                }
                sandbox.complete_write();
            }
            Stop::Syscall => {
                syscall(sandbox, planted, config, seen);
            }
            Stop::Call { addr, target } => {
                call(sandbox, planted, seen, addr, target);
            }
            Stop::Answer { addr } => {
                let Some(answer) = config.answers.get(&addr) else {
                    return RunEnd::Done(End::Fault {
                        addr: sandbox.guest(addr),
                        access: Access::Execute,
                        at: Some(addr),
                    });
                };
                if let Some((width, value)) = answer.store {
                    let to = sandbox.reg(Reg::Rdi);
                    let bytes = value.to_le_bytes();
                    let bytes = &bytes[..usize::from(width).min(8)];
                    if sandbox.write(to, bytes).is_none() {
                        return RunEnd::Done(End::Fault {
                            addr: to,
                            access: Access::Write,
                            at: Some(addr),
                        });
                    }
                }
                if sandbox.emulate_return(answer.rax).is_none() {
                    return RunEnd::Done(End::Fault {
                        addr: sandbox.guest(addr),
                        access: Access::Execute,
                        at: Some(addr),
                    });
                }
                clobber(sandbox, config);
            }
            Stop::Returned => {
                if let Some(r) = sandbox.returned() {
                    if !seen.returns.contains(&r) {
                        seen.returns.push(r);
                    }
                }
                if let Some(m) = poison::recognise(sandbox.reg(Reg::Rax), 8, planted) {
                    if !m.float {
                        seen.note(m, Evidence::Returned { bits: m.bits });
                    }
                }
                // xmm0 is not read back: an untouched xmm0 still holds its planted value at the
                // return, so its presence there shows nothing. rax starts as noise, so it does.
                return RunEnd::Done(End::Returned);
            }
            Stop::Unmapped {
                addr,
                access: Access::Execute,
            } if target_of(addr).is_some() => {
                let rax = match target_of(addr) {
                    Some((Target::Arg(i), _)) => {
                        seen.note(int_match(i), Evidence::Called);
                        0
                    }
                    Some((Target::Import(symbol), offset)) => {
                        let u = ImportUse {
                            symbol,
                            offset,
                            width: 0,
                            access: Access::Execute,
                            at: sandbox.module_addr(addr),
                        };
                        if !seen.imports.contains(&u) {
                            seen.imports.push(u);
                        }
                        match config.import_return {
                            ImportReturn::Placeholder => {
                                Sandbox::import_pointer(symbol).unwrap_or(0)
                            }
                            ImportReturn::Zero => 0,
                            ImportReturn::Negative => u64::MAX,
                        }
                    }
                    None => 0,
                };
                if sandbox.emulate_return(rax).is_none() {
                    return RunEnd::Done(End::Fault {
                        addr,
                        access: Access::Execute,
                        at: sandbox.in_module(addr),
                    });
                }
                clobber(sandbox, config);
            }
            // A call into a probe region no argument was planted in: a method of an object a read
            // returned (ps4-abi ABI-40). Answered as a call the probe does not run, like an import's.
            Stop::Unmapped {
                addr,
                access: Access::Execute,
            } if Sandbox::probe_slot(addr).is_some_and(|(slot, _)| slot >= INT_ARGS as u64)
                || Sandbox::thread_slot(addr).is_some() =>
            {
                if sandbox.emulate_return(0).is_none() {
                    return RunEnd::Done(End::Fault {
                        addr,
                        access: Access::Execute,
                        at: sandbox.in_module(addr),
                    });
                }
                clobber(sandbox, config);
            }
            Stop::Unmapped { addr, access } => {
                let at = sandbox.in_module(sandbox.reg(Reg::Rip));
                let Some((i, offset, bits)) = poison::recognise_address(addr) else {
                    return RunEnd::Done(End::Fault { addr, access, at });
                };
                if access == Access::Execute && offset == 0 && bits == 64 {
                    seen.note(int_match(i), Evidence::Called);
                    // Return from the call as if the callee had done nothing; a jump rather than a
                    // call returns to the sentinel and ends the run.
                    if sandbox.emulate_return(0).is_none() {
                        return RunEnd::Done(End::Fault { addr, access, at });
                    }
                    clobber(sandbox, config);
                    continue;
                }
                seen.note(
                    int_match(i),
                    Evidence::Faulted {
                        offset,
                        access,
                        bits,
                    },
                );
                return RunEnd::Repoint(i);
            }
            Stop::UnknownInstruction { addr, bytes } => {
                return RunEnd::Done(End::UnknownInstruction {
                    addr: sandbox.module_addr(addr),
                    bytes,
                })
            }
            Stop::Exception { addr, vector } => {
                return RunEnd::Done(End::Exception {
                    addr: sandbox.module_addr(addr),
                    vector,
                })
            }
            Stop::Privileged { addr } => {
                return RunEnd::Done(End::Privileged {
                    addr: sandbox.module_addr(addr),
                })
            }
            Stop::ReadModifyWrite { addr } => {
                return RunEnd::Done(End::ReadModifyWrite {
                    addr: sandbox.module_addr(addr),
                })
            }
            Stop::UnappliedRead { addr, word } => {
                return RunEnd::Done(End::UnappliedRead {
                    addr: sandbox.module_addr(addr),
                    word,
                })
            }
            Stop::Budget => return RunEnd::Done(End::Budget),
        }
    }
}

/// After a call the probe answered instead of running: the argument registers overwritten, as a
/// SysV callee may (ps4-abi decision-7), unless the configuration turned that off.
fn clobber(sandbox: &mut Sandbox, config: &ProbeConfig) {
    if config.clobber_argument_registers {
        for (i, reg) in INT_REGS.iter().enumerate() {
            sandbox.set_reg(*reg, poison::clobbered(i));
        }
        for j in 0..FLOAT_ARGS {
            sandbox.set_xmm(j, poison::clobbered_float(j) as u128);
        }
        sandbox.trace_clobbered();
    }
}

/// Record what reached the syscall, count it against the caller's kernel table if there is one,
/// then resume as if the kernel had returned success.
fn syscall(
    sandbox: &mut Sandbox,
    planted: &[u64; INT_ARGS],
    config: &ProbeConfig,
    seen: &mut Seen,
) {
    let nr = sandbox.reg(Reg::Rax);
    let rip = sandbox.reg(Reg::Rip);
    let carried: [Option<usize>; 6] = std::array::from_fn(|p| {
        let v = sandbox.reg(SYSCALL_REGS[p]);
        planted.iter().position(|&x| x == v)
    });
    let kernel_arity = config.kernel_arity.get(&nr).copied();
    if let Some(k) = kernel_arity {
        for (position, arg) in carried.iter().enumerate().take(k.min(6)) {
            if let Some(i) = arg {
                seen.note(
                    int_match(*i),
                    Evidence::PassedToSyscall {
                        nr,
                        position: position as u8,
                    },
                );
            }
        }
    }
    let at = sandbox.module_addr(rip.wrapping_sub(2));
    stored_and_passed(
        sandbox,
        planted,
        seen,
        &SYSCALL_REGS,
        Receiver::Syscall { at, nr },
    );
    let s = SyscallSeen {
        nr,
        at,
        carried,
        kernel_arity,
        fields: std::array::from_fn(|p| field_carried(sandbox, seen, SYSCALL_REGS[p])),
        taint: std::array::from_fn(|p| sandbox.taint(SYSCALL_REGS[p])),
    };
    if !seen.syscalls.contains(&s) {
        seen.syscalls.push(s);
    }
    // What the instruction itself does to rcx and r11, then a successful return. The kernel returns
    // in rax and, for a syscall with two results, rdx (ps4-abi ABI-147): which syscalls those are is the
    // kernel's knowledge, so rdx is the kernel's after every one, and a read of it after the syscall
    // is never taken for the caller's argument. That can lose a use, never invent one.
    sandbox.set_reg(Reg::Rcx, rip);
    sandbox.set_reg(Reg::R11, 0x202);
    sandbox.set_reg(Reg::Rax, 0);
    sandbox.set_reg(Reg::Rdx, poison::clobbered(2));
    sandbox.taint_syscall_returned();
    sandbox.clear_carry();
}

/// The function is about to call something from its own code. A planted value found in another
/// argument register, or truncated, was read by the function to put it there — before any callee
/// ran, so no shared shim's shuffling is mistaken for it. A value in its own register, whole, shows
/// nothing: it may simply never have been touched.
fn call(
    sandbox: &Sandbox,
    planted: &[u64; INT_ARGS],
    seen: &mut Seen,
    addr: u64,
    target: Option<u64>,
) {
    let at = sandbox.module_addr(addr);
    let mut carried = [None; INT_ARGS];
    let mut set = [false; INT_ARGS];
    let mut imports = [None; INT_ARGS];
    let mut clobbered = [false; INT_ARGS];
    for (position, reg) in INT_REGS.iter().enumerate() {
        let value = sandbox.reg(*reg);
        clobbered[position] = value == poison::clobbered(position);
        set[position] = value != planted[position] && !clobbered[position];
        imports[position] = Sandbox::import_slot(value).map(|(symbol, _)| symbol);
        let Some(m) = poison::recognise(value, 8, planted).filter(|m| !m.float) else {
            continue;
        };
        carried[position] = Some((m.index, m.bits));
        if m.index != position || m.bits < 64 {
            seen.note(
                m,
                Evidence::MovedBeforeCall {
                    at,
                    position: position as u8,
                    bits: m.bits,
                },
            );
        }
    }
    stored_and_passed(
        sandbox,
        planted,
        seen,
        &INT_REGS,
        Receiver::Call {
            at,
            target: target.map(|t| sandbox.module_addr(t)),
        },
    );
    let address = std::array::from_fn(|p| {
        let value = sandbox.reg(INT_REGS[p]);
        sandbox.region_of(value).is_some() || Sandbox::probe_slot(value).is_some()
    });
    let zero = std::array::from_fn(|p| sandbox.reg(INT_REGS[p]) == 0);
    let values = std::array::from_fn(|p| sandbox.reg(INT_REGS[p]));
    let strings = std::array::from_fn(|p| text_at(sandbox, sandbox.reg(INT_REGS[p])));
    let thread = std::array::from_fn(|p| Sandbox::thread_slot(sandbox.reg(INT_REGS[p])).is_some());
    let xmm_clobbered =
        std::array::from_fn(|j| sandbox.xmm(j) == poison::clobbered_float(j) as u128);
    let (writers, buffers) = match sandbox.trace() {
        Some(trace) => (trace.regs(), buffers(sandbox, trace)),
        None => ([None; INT_ARGS], Vec::new()),
    };
    let c = CallSeen {
        at,
        target: target.map(|t| sandbox.module_addr(t)),
        carried,
        set,
        imports,
        clobbered,
        after_emulated: sandbox.emulated_calls() > 0,
        address,
        thread,
        values,
        strings,
        fields: std::array::from_fn(|p| field_carried(sandbox, seen, INT_REGS[p])),
        zero,
        xmm_clobbered,
        stack_written: sandbox.outgoing_slots(),
        writers,
        constants: sandbox.constants(),
        buffers,
        taint: std::array::from_fn(|p| sandbox.taint(INT_REGS[p])),
    };
    if !seen.calls.contains(&c) {
        seen.calls.push(c);
    }
}

/// A planted value the function's own code stored where an argument of `to` points (ps4-abi ABI-125). Only
/// the bytes the function's own code wrote contiguously from the pointer, and still holds, are read:
/// the object as the function built it, so a spill further up its frame is not taken for a field of
/// it. A callee's write, a push and a write of fewer than 4 bytes are never credited.
fn stored_and_passed(
    sandbox: &Sandbox,
    planted: &[u64; INT_ARGS],
    seen: &mut Seen,
    regs: &[Reg; 6],
    to: Receiver,
) {
    const W: usize = BUFFER_WINDOW as usize;
    for (position, reg) in regs.iter().enumerate() {
        let start = sandbox.reg(*reg);
        if sandbox.region_of(start).is_none() {
            continue;
        }
        let writes: Vec<&crate::trace::MemWrite> =
            sandbox.writes_into(start, BUFFER_WINDOW).collect();
        // The newest write holding each byte of the window.
        let mut owner: [Option<usize>; W] = [None; W];
        for (k, w) in writes.iter().enumerate() {
            let lo = w.guest.max(start) - start;
            let hi = (w.guest.saturating_add(w.len) - start).min(BUFFER_WINDOW);
            for b in lo..hi {
                owner[b as usize] = Some(k);
            }
        }
        let own = |b: usize| owner[b].is_some_and(|k| !writes[k].in_callee);
        let end = (0..W).find(|&b| !own(b)).unwrap_or(W);
        let mut b = 0;
        while b < end {
            let Some(k) = owner[b] else { break };
            let w = writes[k];
            let (lo, len) = (w.guest.wrapping_sub(start), w.len);
            let whole = w.guest >= start
                && lo as usize == b
                && lo + len <= end as u64
                && (b..b + len as usize).all(|x| owner[x] == Some(k));
            if !whole {
                b += 1;
                continue;
            }
            let chunks: &[u64] = match len {
                4 | 8 => &[0],
                16 => &[0, 8],
                32 => &[0, 8, 16, 24],
                _ => &[],
            };
            for &c in chunks {
                let size = len.min(8);
                let Some(bytes) = sandbox.read(w.guest + c, size as usize) else {
                    continue;
                };
                let mut word = [0u8; 8];
                word[..bytes.len()].copy_from_slice(&bytes);
                let value = u64::from_le_bytes(word);
                if let Some(m) = poison::recognise(value, size as u8, planted).filter(|m| !m.float)
                {
                    seen.note(
                        m,
                        Evidence::StoredAndPassed {
                            store_at: w.at,
                            offset: lo + c,
                            position: position as u8,
                            bits: m.bits,
                            to,
                        },
                    );
                }
            }
            b += len as usize;
        }
    }
}

/// The field of a pointer argument whose contents `reg` holds: a load through a planted probe
/// region put them there, and only moves touched them since (ps4-abi ABI-77). Only a read the probe
/// credited to the argument as a field counts: a far offset is nobody's (ps4-abi ABI-101).
fn field_carried(sandbox: &Sandbox, seen: &Seen, reg: Reg) -> Option<FieldCarried> {
    let l = sandbox.loaded(reg)?;
    let (Target::Arg(arg), offset) = target_of(l.guest)? else {
        return None;
    };
    if !seen
        .fields
        .iter()
        .any(|f| f.arg == arg && f.offset == offset && f.at == l.at && f.access == Access::Read)
    {
        return None;
    }
    Some(FieldCarried {
        arg,
        offset,
        width: l.width,
        bits: l.bits,
        read_at: l.at,
    })
}

/// The printable, NUL-terminated text at `guest`, when it lies in the module (ps4-abi ABI-42) and no
/// byte of it, the NUL included, is of a word a relocation left unknown (atl-107.79).
fn text_at(sandbox: &Sandbox, guest: u64) -> Option<String> {
    if !matches!(
        sandbox.region_of(guest),
        Some(crate::sandbox::Region::Module)
    ) {
        return None;
    }
    let mut out = Vec::new();
    for i in 0..512 {
        if sandbox.is_unapplied(guest + i) {
            return None;
        }
        let b = *sandbox.read(guest + i, 1)?.first()?;
        match b {
            0 => break,
            b'\t' | b'\n' | b'\r' | 0x20..=0x7e => out.push(b),
            _ => return None,
        }
        if i == 511 {
            return None;
        }
    }
    (out.len() >= 2).then(|| String::from_utf8_lossy(&out).into_owned())
}

fn int_match(index: usize) -> Match {
    Match {
        index,
        float: false,
        bits: 64,
    }
}

fn finish(
    module: &Module,
    config: &ProbeConfig,
    address: u64,
    seen: Seen,
    end: End,
    runs: usize,
    sandbox: &Sandbox,
) -> Signature {
    let executed = sandbox.executed();
    let relocations = sandbox.relocations.clone();
    // A listing that cannot be decoded yields no static facts; it is not a failed probe.
    let static_sizes = decode(module, address, 10_000)
        .map(|listing| patterns::size_checks(&listing))
        .unwrap_or_default();
    let highest = seen.ints.iter().rposition(|e| !e.is_empty());
    let ints = match highest {
        None => Vec::new(),
        Some(h) => (0..=h)
            .map(|i| {
                if seen.ints[i].is_empty() {
                    Arg {
                        index: i,
                        class: ArgClass::Unknown,
                        bits: None,
                        evidence: vec![Evidence::ImpliedByPosition],
                    }
                } else {
                    classify(i, seen.ints[i].clone(), false)
                }
            })
            .collect(),
    };
    let floats = (0..FLOAT_ARGS)
        .filter(|&j| !seen.floats[j].is_empty())
        .map(|j| classify(j, seen.floats[j].clone(), true))
        .collect();
    Signature {
        address,
        arity: highest.map_or(Arity::Unknown, |h| Arity::AtLeast(h + 1)),
        ints,
        floats,
        stack_reads: seen
            .stack_reads
            .iter()
            .enumerate()
            .filter_map(|(k, b)| Some((k, (*b)?)))
            .collect(),
        floats_forwarded: (0..FLOAT_ARGS)
            .filter(|&j| seen.floats_forwarded[j] && seen.floats[j].is_empty())
            .collect(),
        fields: seen.fields,
        static_sizes,
        syscalls: seen.syscalls,
        calls: seen.calls,
        imports: seen.imports,
        returns: seen.returns,
        call_results: seen.call_results,
        relocations,
        unapplied_reads: seen.unapplied_reads.into_iter().collect(),
        assumptions: Assumptions {
            probe_read_value: config.probe_read_value,
            import_return: config.import_return,
            clobber_argument_registers: config.clobber_argument_registers,
            thread_block: config.thread_block,
        },
        ended_in_call: (end != End::Returned)
            .then(|| sandbox.in_call())
            .flatten()
            .map(|(at, target)| crate::signature::EndedInCall { at, target }),
        end,
        runs,
        executed,
    }
}

/// The class an argument's evidence establishes, and no more.
fn classify(index: usize, mut evidence: Vec<Evidence>, float: bool) -> Arg {
    evidence.sort();
    let width = |e: &Evidence| match e {
        Evidence::Stored { bits } | Evidence::Returned { bits } => Some(*bits),
        // A whole register moved to another says nothing about width; a truncated one does.
        Evidence::MovedBeforeCall { bits, .. } | Evidence::ReadAsOperand { bits, .. }
            if *bits < 64 =>
        {
            Some(*bits)
        }
        _ => None,
    };
    let narrow = evidence.iter().filter_map(width).filter(|&b| b < 64).max();
    let whole = evidence.iter().filter_map(width).any(|b| b == 64);
    let pointer = evidence.iter().any(|e| {
        matches!(
            e,
            Evidence::Dereferenced { .. } | Evidence::Faulted { .. } | Evidence::Called
        )
    });
    let (class, bits) = if float {
        (ArgClass::Float, whole.then_some(64).or(narrow))
    } else if pointer {
        (ArgClass::Pointer, Some(64))
    } else if let Some(b) = narrow {
        (ArgClass::Int, Some(b))
    } else if whole {
        (ArgClass::Unknown, Some(64))
    } else {
        (ArgClass::Unknown, None)
    };
    Arg {
        index,
        class,
        bits,
        evidence,
    }
}

/// How far past a pointer argument its bytes are read (ps4-abi ABI-24). A write beyond it is not reported,
/// which bounds the output, not the object.
pub const BUFFER_WINDOW: u64 = 512;

/// For each argument register pointing at the stack or the module, the writes the run made into the
/// window after it, as the bytes held them when the call was made. A write every byte of which a
/// later write covered is dropped: it is not what the callee receives.
fn buffers(sandbox: &Sandbox, trace: &crate::trace::Trace) -> Vec<crate::signature::CallBuffer> {
    let mut out = Vec::new();
    for (position, reg) in INT_REGS.iter().enumerate() {
        // Only a register the function itself set for this call is an argument it passes; one a
        // callee or an emulated call left is not.
        if !matches!(
            trace.regs()[position],
            Some(crate::trace::RegWriter::Instruction { .. })
        ) {
            continue;
        }
        let start = sandbox.reg(*reg);
        let Some(region) = sandbox.region_of(start) else {
            continue;
        };
        let found: Vec<&crate::trace::MemWrite> = trace.writes_into(start, BUFFER_WINDOW).collect();
        if found.is_empty() {
            continue;
        }
        let mut covered = [false; BUFFER_WINDOW as usize];
        let mut kept = Vec::new();
        for w in found.iter().rev() {
            let lo = w.guest.max(start) - start;
            let hi = (w.guest.saturating_add(w.len) - start).min(BUFFER_WINDOW);
            let fresh = (lo..hi).any(|b| !covered[b as usize]);
            for b in lo..hi {
                covered[b as usize] = true;
            }
            if !fresh {
                continue;
            }
            let Some(bytes) = sandbox.read(start + lo, (hi - lo) as usize) else {
                continue;
            };
            let import = bytes.len() == 8
                && Sandbox::import_slot(u64::from_le_bytes(bytes[..].try_into().unwrap_or([0; 8])))
                    .is_some();
            kept.push(crate::signature::BufferWrite {
                offset: lo,
                import,
                bytes,
                at: w.at,
                in_callee: w.in_callee,
            });
        }
        kept.reverse();
        out.push(crate::signature::CallBuffer {
            position: position as u8,
            region,
            writes: kept,
            incomplete: trace.dropped(),
        });
    }
    out
}
