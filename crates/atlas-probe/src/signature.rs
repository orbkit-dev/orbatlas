// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What a probe reports, and how each part of it was learned.

use crate::sandbox::Access;

/// How an argument was learned. ⚠ Not decoration: a caller deciding whether to trust an answer
/// needs to know whether it came from the function's own behaviour, from a table the caller
/// supplied, or from the calling convention, and those must not collapse into one field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Evidence {
    /// The register, pointed at a probe region, was used as an address at `offset`, `width` bytes
    /// wide.
    Dereferenced {
        offset: i64,
        width: u8,
        access: Access,
    },
    /// The planted value, plus `offset`, was used as an address and faulted, since nothing is mapped
    /// there. The width of the access is not reported by the fault; the run that follows, with the
    /// register pointed at a probe region, observes it.
    Faulted {
        offset: i64,
        access: Access,
        bits: u8,
    },
    /// Control was transferred to the planted value.
    Called,
    /// The planted value, or `bits` of it, was written into memory the probe watches.
    Stored { bits: u8 },
    /// The planted value, or `bits` of it, came back as the return value.
    Returned { bits: u8 },
    /// At a call the function made from its own code (depth 0), before the callee ran, the planted
    /// value — or `bits` of it — was in argument register `position`, not its own: the function read
    /// it to put it there. See ps4-abi decision-4 (sigprobe's decision-1) for why depth 0 and not wherever a value arrives.
    MovedBeforeCall { at: u64, position: u8, bits: u8 },
    /// The planted value reached syscall `nr` in argument position `position`, and the caller's
    /// kernel table says that syscall reads that position. Established by the table as much as by
    /// the run; see ps4-abi decision-4 (sigprobe's decision-1).
    PassedToSyscall { nr: u64, position: u8 },
    /// The planted value, or `bits` of it, was written by the function's own code (the store at
    /// `store_at`) into memory whose address argument position `position` of `to` then held:
    /// `offset` bytes past it, within the bytes the function wrote there contiguously (ps4-abi ABI-125).
    /// A use through memory, never merged with a use in a register.
    StoredAndPassed {
        store_at: u64,
        offset: u64,
        position: u8,
        bits: u8,
        to: Receiver,
    },
    /// The vector register was read before anything wrote it (ps4-abi ABI-38): by the function's own code,
    /// or by a callee it ran for real (`in_callee`) and passed it on to. Floats only.
    ReadBeforeWrite { at: u64, in_callee: bool },
    /// The integer register's value, before anything wrote the register, was read by an instruction
    /// of the function's own code that does more than move it — an operand of arithmetic or of a
    /// compare, or an address (ps4-abi ABI-130). `bits` of it were read; `copied_at` is the move that copied
    /// it into the register read, when it was not read in its own. A move alone is not this.
    ReadAsOperand {
        at: u64,
        bits: u8,
        copied_at: Option<u64>,
    },
    /// Not observed: a higher-numbered integer register was, and the calling convention assigns
    /// integer registers in order. Weaker than every variant above.
    ImpliedByPosition,
}

impl Evidence {
    /// Whether the function itself was seen using the value — as opposed to a table or the ABI.
    pub fn is_observed_use(&self) -> bool {
        !matches!(
            self,
            Evidence::PassedToSyscall { .. } | Evidence::ImpliedByPosition
        )
    }
}

/// What received a pointer to memory a planted value was stored in (ps4-abi ABI-125).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Receiver {
    /// A call the function made from its own code, at `at`, to `target` (`None` when indirect).
    Call { at: u64, target: Option<u64> },
    /// Syscall `nr`, made at `at` by the function or by a callee it ran for real.
    Syscall { at: u64, nr: u64 },
}

/// What an argument turned out to be. Deliberately the machine representation and nothing more:
/// whether a pointer points at a `struct stat` is the caller's knowledge, not this crate's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArgClass {
    /// Used as an address.
    Pointer,
    /// Used at a width narrower than its register.
    Int,
    /// Arrived from a vector register.
    Float,
    /// Present, but nothing it did established a class.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arg {
    /// Register index within its file: `rdi` = 0 … `r9` = 5, or `xmm0` = 0 … `xmm7` = 7.
    pub index: usize,
    pub class: ArgClass,
    /// The width a use showed, where one did.
    pub bits: Option<u8>,
    pub evidence: Vec<Evidence>,
}

/// ⚠ `Unknown` is a RESULT, not a failure. A caller can measure differently, or declare the
/// function by hand; what it cannot do is recover from a confident wrong number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arity {
    /// At least this many integer arguments: the highest register seen in use, plus one. A register
    /// not seen is not claimed absent — the run follows one path.
    AtLeast(usize),
    Unknown,
}

/// How a field was learned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldEvidence {
    /// An access to this offset was observed while the function ran.
    Observed,
    /// Read out of the instruction stream — a compare against a size field, a clear of a known
    /// length. A pattern, not an observation; never merged with one.
    Static,
}

/// One access through a pointer argument.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub arg: usize,
    pub offset: i64,
    pub width: u8,
    pub access: Access,
    /// Module address of the instruction that made the access.
    pub at: u64,
    /// For a write: whether every byte written was zero. `None` for a read. An unrolled clear
    /// shows as a run of zero writes; whether those are fields or a `memset` is the reader's call.
    pub zero: Option<bool>,
    pub evidence: FieldEvidence,
}

/// A `sizeof` read out of the instruction stream: a compare of a pointer argument's first field
/// against a constant. ⚠ Always [`FieldEvidence::Static`], and kept out of [`Signature::fields`],
/// which holds only what was observed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaticSize {
    pub arg: usize,
    /// The constant compared against.
    pub size: u64,
    /// Width of the field compared, in bytes.
    pub width: u8,
    /// Module address of the compare.
    pub at: u64,
    pub evidence: FieldEvidence,
}

/// A syscall the run reached, and what arrived at it. Recorded whether or not it established
/// anything, because the syscall number is a fact on its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyscallSeen {
    pub nr: u64,
    /// Module address of the `syscall` instruction.
    pub at: u64,
    /// For each syscall argument position (`rdi rsi rdx r10 r8 r9`), which integer argument's
    /// planted value arrived there whole, if any.
    pub carried: [Option<usize>; 6],
    /// The kernel's arity for `nr`, if the caller supplied one.
    pub kernel_arity: Option<usize>,
    /// Per syscall argument position: the field of a pointer argument whose contents are there.
    pub fields: [Option<FieldCarried>; 6],
    /// Per syscall argument position: which integer arguments its value derives from (ps4-abi ABI-144).
    pub taint: [Option<crate::taint::Taint>; 6],
}

/// A register holding what a load read through a pointer argument, unchanged since but for
/// narrowing moves (ps4-abi ABI-77): the field's contents, arriving at a call or a syscall.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FieldCarried {
    /// The pointer argument read through.
    pub arg: usize,
    pub offset: i64,
    /// Bytes the load read.
    pub width: u8,
    /// The low bits of it that arrive: the narrowest width it was held at on the way.
    pub bits: u8,
    /// Module address of the load.
    pub read_at: u64,
}

/// A call the function made from its own code, with what it had put in the argument registers.
/// Raw data: a callee's arity can be bounded by aggregating what many callers set up for it, which
/// is the consumer's job, not one probe's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallSeen {
    /// Module address of the call instruction.
    pub at: u64,
    /// Module address of a direct call's target; `None` for an indirect call.
    pub target: Option<u64>,
    /// Per argument position `rdi`…`r9`: whose planted value is there, and at what width.
    pub carried: [Option<(usize, u8)>; 6],
    /// Per position: whether it no longer holds its own planted value — written by the function,
    /// for an argument or as scratch alike. Never true where `clobbered` is.
    pub set: [bool; 6],
    /// Per position: whether it still holds the marker an earlier emulated call left there, so the
    /// function provably did not set it for this call (ps4-abi decision-7).
    pub clobbered: [bool; 6],
    /// Whether a call the probe emulated returned earlier in this run: an import, or a call into a
    /// planted value or a probe region, answered by returning (`Sandbox::emulate_return`). ⚠ Only
    /// those: a value a probe read answered, or a syscall's result, may have steered the function
    /// too and is not counted here (ps4-abi ABI-111).
    pub after_emulated: bool,
    /// Per position: whether it held an address of the run's stack, of the module, or of a probe
    /// region the function was given — memory a pointer points at (ps4-abi ABI-41).
    pub address: [bool; 6],
    /// Per position: whether it held a value read from the thread block, or a pointer into it: the
    /// thread's, not an argument the function computed (ps4-abi ABI-34).
    pub thread: [bool; 6],
    /// Per position: the value the register held (ps4-abi ABI-42), to compare one call's arguments with
    /// another's in the same run.
    pub values: [u64; 6],
    /// Per position: the NUL-terminated text it pointed at, when it pointed into the module at up
    /// to 512 printable bytes (ps4-abi ABI-42): a format string, a name.
    pub strings: [Option<String>; 6],
    /// Per position: the field of a pointer argument whose contents it holds (ps4-abi ABI-77).
    pub fields: [Option<FieldCarried>; 6],
    /// Per position: whether it held zero, which a NULL pointer and an integer 0 both are.
    pub zero: [bool; 6],
    /// Per vector argument register `xmm0`…`xmm7`: whether it still holds the marker an earlier
    /// emulated call left there (ps4-abi ABI-38).
    pub xmm_clobbered: [bool; 8],
    /// How many eightbytes above `rsp` the function's own code wrote since its previous call, pushes
    /// included: 1 + the highest, or 0. Outgoing stack arguments are among them (ps4-abi ABI-31).
    pub stack_written: usize,
    /// Per position: the imported symbol whose placeholder, or a value read through it, is there.
    /// Not an argument, and not real data: another module's.
    pub imports: [Option<u32>; 6],
    /// Per position: which instruction last wrote it before the call, when the probe traced calls
    /// (`ProbeConfig::trace_calls`); `None` for one nothing wrote since entry, or when not traced.
    pub writers: [Option<crate::trace::RegWriter>; 6],
    /// Per position: the constant the function's own code loaded there, the value being
    /// [`Self::values`]'; `None` for anything else, a value computed, read or passed on (ps4-abi ABI-160).
    pub constants: [Option<crate::trace::Constant>; 6],
    /// Per position holding a pointer to the stack or the module: the bytes written there before
    /// the call, and by which instruction. Empty when not traced.
    pub buffers: Vec<CallBuffer>,
    /// Per position: which integer arguments its value derives from, and whether it is one of them
    /// unchanged or computed from them (ps4-abi ABI-144). On every run.
    pub taint: [Option<crate::taint::Taint>; 6],
}

/// An access to something this module imports: the placeholder a relocation put in its slot, read,
/// written or called through. The symbol is the relocation's index into the module's symbol table;
/// naming it is the caller's job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportUse {
    pub symbol: u32,
    pub offset: i64,
    /// Bytes; 0 for a call.
    pub width: u8,
    pub access: Access,
    /// Module address of the instruction, or for a call, of the placeholder called.
    pub at: u64,
}

/// How the run ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum End {
    /// The function returned.
    Returned,
    /// The instruction budget ran out.
    Budget,
    /// An instruction x86jit does not implement. A finding about the engine, not the function.
    UnknownInstruction { addr: u64, bytes: Vec<u8> },
    /// A CPU exception raised by the guest.
    Exception { addr: u64, vector: u8 },
    /// An access to unmapped memory that no planted value explains: a global the module expects
    /// relocated, thread-local storage, a pointer read out of a probe.
    /// `at` is the module address of the faulting instruction, `None` when execution had left the
    /// module — a jump through an unrelocated slot — and there is none.
    Fault {
        addr: u64,
        access: Access,
        at: Option<u64>,
    },
    /// `hlt` or port I/O.
    Privileged { addr: u64 },
    /// A read-modify-write of a probe, import or thread region the sandbox could not run (ps4-abi ABI-101):
    /// `addr` is the instruction. Never a budget: the run stopped there, not in a loop.
    ReadModifyWrite { addr: u64 },
    /// The instruction at `addr` reads the word at `word`, which a relocation the sandbox does not
    /// apply fills with a value only the loader knows; `None` where what it reads is not known, so
    /// that it may. The run stopped before it (atl-107.79).
    UnappliedRead { addr: u64, word: Option<u64> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signature {
    pub address: u64,
    pub arity: Arity,
    /// Integer arguments below the arity, observed or implied, by index.
    pub ints: Vec<Arg>,
    /// Vector-register arguments observed.
    pub floats: Vec<Arg>,
    /// Stack argument slots above the return address that some run read before writing, as
    /// `(slot, widest read in bits)`: eightbyte `k` is at `[rsp + 8 + 8k]` at entry (ps4-abi ABI-31). Not
    /// integer arguments: a struct passed by value, or a ninth float, arrives there too.
    pub stack_reads: Vec<(usize, u8)>,
    /// Vector argument registers some run left untouched until control passed to something the
    /// probe does not run, which may have read them (ps4-abi ABI-38). Silence about those positions.
    pub floats_forwarded: Vec<usize>,
    /// Accesses observed through pointer arguments. Observations only.
    pub fields: Vec<Field>,
    /// Sizes read out of the instruction stream. Patterns only; never merged into `fields`.
    pub static_sizes: Vec<StaticSize>,
    pub syscalls: Vec<SyscallSeen>,
    /// Calls made from the function's own code.
    pub calls: Vec<CallSeen>,
    /// Accesses to imported symbols' placeholders.
    pub imports: Vec<ImportUse>,
    /// How each run that returned left the function: the `ret`, and who last wrote `rax` before it
    /// (ps4-abi ABI-18). A run that left by a tail call, or never returned, adds nothing.
    pub returns: Vec<crate::trace::ReturnSeen>,
    /// For each call the probe emulated, the function's first use of the value it left in `rax`
    /// (ps4-abi ABI-28). A value still unused when the run ended adds nothing.
    pub call_results: Vec<crate::trace::CallResult>,
    /// What applying the module's relocations did.
    pub relocations: crate::sandbox::RelocSummary,
    /// Module addresses of the words of relocations not applied that any run read (ps4-abi ABI-95): what
    /// was there is the file's bytes, not what a loader would have written.
    pub unapplied_reads: Vec<u64>,
    /// Values the probe chose where the run needed one and nothing observed supplied it.
    pub assumptions: Assumptions,
    pub end: End,
    /// A run that did not return, ended inside the callee of this call of the function's own code
    /// (ps4-abi ABI-144): what a caller may answer instead of running, to reach the code after it.
    pub ended_in_call: Option<EndedInCall>,
    /// Runs made: one, plus one for each argument found to be a pointer by faulting.
    pub runs: usize,
    /// Instructions charged against the budget in the last run (`Sandbox::executed`).
    pub executed: u64,
}

impl Signature {
    /// The size an out-parameter was written up to: the highest `offset + width` over observed
    /// writes through argument `arg` at non-negative offsets. A lower bound on its size — a field the
    /// function never wrote is absent from the evidence, not from the struct.
    pub fn written_extent(&self, arg: usize) -> Option<u64> {
        self.fields
            .iter()
            .filter(|f| f.arg == arg && f.access == Access::Write && f.offset >= 0)
            .map(|f| f.offset as u64 + f.width as u64)
            .max()
    }
}

/// Values the probe supplied where the run needed one: never observations, always reported, so a
/// reader knows which arm of a branch on them the run took.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Assumptions {
    pub probe_read_value: u64,
    pub import_return: crate::probe::ImportReturn,
    pub clobber_argument_registers: bool,
    pub thread_block: bool,
}

/// What a function had written where one of its call's arguments points, when it made the call.
/// ⚠ An observation of this path: the bytes this caller wrote before passing the pointer, which may
/// include a neighbouring variable and never says where the pointed-to object ends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallBuffer {
    /// The argument position, `rdi`…`r9`.
    pub position: u8,
    pub region: crate::sandbox::Region,
    /// Oldest first; a write every byte of which a later one overwrote is left out.
    pub writes: Vec<BufferWrite>,
    /// The run's write log lost its oldest entries, so an earlier write may be missing.
    pub incomplete: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BufferWrite {
    /// From the pointer. A write that began before it is clipped to it.
    pub offset: u64,
    /// What those bytes held when the call was made.
    pub bytes: Vec<u8>,
    /// Module address of the instruction.
    pub at: u64,
    /// Made by a callee the function had called, not by its own code.
    pub in_callee: bool,
    /// The bytes are an import's placeholder address, or a value read through one — a stack
    /// canary loaded from `__stack_chk_guard` looks like this — so not data of the caller's.
    pub import: bool,
}

/// The call of the function's own code whose callee the last run was inside when it ended
/// (ps4-abi ABI-144): a trap, a fault or the budget there, not in the function's own code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndedInCall {
    /// Module address of the call instruction.
    pub at: u64,
    /// Its direct target, by module address; `None` for an indirect call.
    pub target: Option<u64>,
}
