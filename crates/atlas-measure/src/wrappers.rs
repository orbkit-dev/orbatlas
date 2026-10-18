// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! SCE errno wrappers, read from the instruction stream (ps4-abi ABI-43). 73 `sce*` exports of libkernel at
//! firmware 11.00 are one template:
//!
//! ```text
//!     push rbp ; mov rbp, rsp ; call F      every argument register untouched
//!     test eax, eax ; js fail ; pop rbp ; ret
//! fail:
//!     call E ; mov ecx, [rax]               E is __error, by its NID (ps4-abi ABI-92): rcx = errno
//!     lea eax, [rcx - 0x7ffe0000]           0x80020000 | errno
//!     test ecx, ecx ; cmove eax, ecx ; pop rbp ; ret
//! ```
//!
//! Nothing between entry and the call touches an argument register, so the wrapper's parameters are
//! F's. Only this exact shape is recognised: a function that moves an argument first is not a
//! wrapper of F, whatever it returns.
//!
//! [`forwarder`] recognises the plainer case of ps4-abi ABI-71: a function that hands every argument to F
//! and converts nothing (`call F; ud2`, `call F` and `ret`, or `jmp F`).
//!
//! [`stub_calls`] reads the direct calls a function makes to a syscall stub, and which argument
//! registers reach each unchanged (ps4-abi ABI-85, decision-27).

use atlas_probe::{Insn, Module};
use iced_x86::{
    Code, Decoder, DecoderOptions, FlowControl, Formatter, Instruction, InstructionInfoFactory,
    IntelFormatter, OpAccess, OpKind, Register,
};

/// The first `n` instructions at `address`, formatted as probe-core's listing formats them. A fixed
/// count, not a listing to the function's end: the template is seven instructions on each path.
fn first(module: &Module, address: u64, n: usize) -> Option<Vec<Insn>> {
    let bytes = module.bytes_from(address).ok()?;
    let mut decoder = Decoder::with_ip(64, &bytes, address, DecoderOptions::NONE);
    let mut formatter = IntelFormatter::new();
    formatter.options_mut().set_hex_prefix("0x");
    formatter.options_mut().set_hex_suffix("");
    formatter.options_mut().set_uppercase_hex(false);
    let mut out = Vec::with_capacity(n);
    while out.len() < n && decoder.can_decode() {
        let insn = decoder.decode();
        if insn.is_invalid() {
            return None;
        }
        let mut text = String::new();
        formatter.format(&insn, &mut text);
        let offset = (insn.ip() - address) as usize;
        out.push(Insn {
            address: insn.ip(),
            bytes: bytes.get(offset..offset + insn.len())?.to_vec(),
            text,
        });
    }
    (out.len() == n).then_some(out)
}

/// What the template says about one function.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ErrnoWrapper {
    /// The function every argument is passed to, by module address.
    pub callee: u64,
    /// The function the failure path reads errno through.
    pub errno_function: u64,
    /// What a success returns: the callee's own result (`js` after the test: a negative result is
    /// the failure), or 0 (`je`: any result but 0 is the failure).
    pub success: Success,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Success {
    CalleeResult,
    Zero,
}

/// The target of a direct `call rel32` or a conditional jump of either width, from its bytes.
fn target(insn: &Insn) -> Option<u64> {
    let b = &insn.bytes;
    let (rel, len) = match b.as_slice() {
        [0xe8, r @ ..] if r.len() == 4 => (i32::from_le_bytes(r.try_into().ok()?) as i64, 5),
        [0x70..=0x7f, r] => (*r as i8 as i64, 2),
        [0x0f, 0x80..=0x8f, r @ ..] if r.len() == 4 => {
            (i32::from_le_bytes(r.try_into().ok()?) as i64, 6)
        }
        _ => return None,
    };
    Some((insn.address as i64 + len + rel) as u64)
}

/// The instruction texts, as iced formats them, with the whitespace normalised.
fn texts(insns: &[Insn]) -> Vec<String> {
    insns
        .iter()
        .map(|i| i.text.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect()
}

/// The failure path: errno read through a call, and `0x80020000 | errno` returned.
fn failure(insns: &[Insn]) -> Option<u64> {
    let f = texts(insns);
    let shape = [
        None,
        Some("mov ecx,[rax]"),
        Some("lea eax,[rcx-0x7ffe0000]"),
        Some("test ecx,ecx"),
        Some("cmove eax,ecx"),
        Some("pop rbp"),
        Some("ret"),
    ];
    if f.len() != shape.len()
        || insns[0].mnemonic() != "call"
        || shape
            .iter()
            .zip(&f)
            .any(|(want, got)| want.is_some_and(|w| w != got))
    {
        return None;
    }
    target(&insns[0])
}

/// The template at `address`, in either of its two forms, if the function is exactly it:
///
/// ```text
///     push rbp ; mov rbp,rsp ; call F ; test eax,eax
///     js fail ; pop rbp ; ret        | je ok ; <failure, inline>
/// fail: <failure>                    | ok: xor eax,eax ; pop rbp ; ret
/// ```
pub fn recognise(module: &Module, address: u64) -> Option<ErrnoWrapper> {
    let entry = first(module, address, 12)?;
    let t = texts(&entry);
    if t[0] != "push rbp"
        || t[1] != "mov rbp,rsp"
        || entry[2].mnemonic() != "call"
        || t[3] != "test eax,eax"
    {
        return None;
    }
    let callee = target(&entry[2])?;
    let (errno_function, success) = match entry[4].mnemonic() {
        "js" if t[5] == "pop rbp" && t[6] == "ret" => {
            let fail = first(module, target(&entry[4])?, 7)?;
            (failure(&fail)?, Success::CalleeResult)
        }
        "je" => {
            let ok = texts(&first(module, target(&entry[4])?, 3)?);
            if ok != ["xor eax,eax", "pop rbp", "ret"] {
                return None;
            }
            (failure(&entry[5..12])?, Success::Zero)
        }
        _ => return None,
    };
    Some(ErrnoWrapper {
        callee,
        errno_function,
        success,
    })
}

// The function the template's failure path must call: `__error`, which returns the address of the
// calling thread's errno. Checked by its NID, the hash of this name (ps4-abi decision-8), so an export that
// merely sits at the address and hashes from another name is refused (ps4-abi ABI-92).
use atlas_format::schema::ERRNO_FUNCTION;

/// `__error`'s NID, if it is among `nids_at`, the NIDs exported at the address the failure path
/// calls. Anything else, no export included, is not the template: what it returns would not be
/// `0x80020000 | errno`.
pub fn errno_function_nid(nids_at: &[&str]) -> Option<String> {
    let want = atlas_image::sce::nid(ERRNO_FUNCTION);
    nids_at.contains(&want.as_str()).then_some(want)
}

/// How a forwarder hands over to its callee (ps4-abi ABI-71).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// `call F ; ud2`: F does not return, and neither does the forwarder.
    CallUd2,
    /// `call F`, then only the frame undone and `ret`: rax is F's result, unchanged.
    CallReturn,
    /// `jmp F` with the stack as the forwarder received it: F returns to the forwarder's caller.
    TailJmp,
    /// `call F`, then `lea ecx,[rax-0x7ffe0000] ; test eax,eax ; cmovne eax,ecx`, the frame undone
    /// and `ret`: F returns an errno value itself, and a non-zero one becomes 0x80020000 | errno.
    ErrnoReturn,
}

impl Shape {
    pub fn as_str(self) -> &'static str {
        match self {
            Shape::CallUd2 => "call-ud2",
            Shape::CallReturn => "call-return",
            Shape::TailJmp => "tail-jmp",
            Shape::ErrnoReturn => "errno-return",
        }
    }
}

/// `lea ecx,[rax-0x7ffe0000]`: ecx = 0x80020000 | eax for an errno value.
fn sce_bias(insn: &Instruction) -> bool {
    insn.code() == Code::Lea_r32_m
        && insn.op0_register() == Register::ECX
        && insn.memory_base() == Register::RAX
        && insn.memory_index() == Register::None
        && insn.memory_displacement64() == (-0x7ffe_0000i64) as u64
}

/// `test eax,eax`.
fn test_eax(insn: &Instruction) -> bool {
    insn.code() == Code::Test_rm32_r32
        && insn.op0_kind() == OpKind::Register
        && insn.op0_register() == Register::EAX
        && insn.op1_register() == Register::EAX
}

/// `cmovne eax,ecx`.
fn cmovne_eax_ecx(insn: &Instruction) -> bool {
    insn.code() == Code::Cmovne_r32_rm32
        && insn.op1_kind() == OpKind::Register
        && insn.op0_register() == Register::EAX
        && insn.op1_register() == Register::ECX
}

/// A function that passes every argument register untouched to one callee (ps4-abi ABI-71).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Forwarder {
    pub callee: u64,
    pub shape: Shape,
}

/// What a frame slot holds, in the order the prologue made it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Slot {
    Saved(Register),
    Space(u64),
}

/// The registers a prologue may save: rbp and the callee-saved ones, none an argument register.
fn saved(r: Register) -> bool {
    matches!(
        r,
        Register::RBP
            | Register::RBX
            | Register::R12
            | Register::R13
            | Register::R14
            | Register::R15
    )
}

/// Whether `insn` is `mov to,from` between two 64-bit registers.
fn mov_reg(insn: &Instruction, to: Register, from: Register) -> bool {
    matches!(insn.code(), Code::Mov_r64_rm64 | Code::Mov_rm64_r64)
        && insn.op0_kind() == OpKind::Register
        && insn.op1_kind() == OpKind::Register
        && insn.op0_register() == to
        && insn.op1_register() == from
}

/// The forwarder at `address`, if the function is exactly one: before its only direct `call` or
/// `jmp`, nothing but a frame (`push` of rbp or a callee-saved register, `mov rbp,rsp`, `sub rsp`)
/// and that frame's undoing; after a call, `ud2`, or the frame undone and `ret`. No instruction of
/// that set writes an argument register (integer or vector) or rax, so the callee receives every
/// argument register as the forwarder did, and a `ret` returns its result. A jump must leave the
/// stack as it found it. One conversion is allowed right after a call: SCE's errno return
/// ([`Shape::ErrnoReturn`]). Anything else, the errno template included, is not a forwarder.
pub fn forwarder(module: &Module, address: u64) -> Option<Forwarder> {
    const LIMIT: usize = 32;
    let bytes = module.bytes_from(address).ok()?;
    let mut decoder = Decoder::with_ip(64, &bytes, address, DecoderOptions::NONE);
    let mut frame: Vec<Slot> = Vec::new();
    let mut rbp_at: Option<usize> = None;
    let mut called: Option<u64> = None;
    // How many instructions after the call this one is, and whether the errno conversion was read.
    let (mut after_call, mut converted) = (0usize, false);
    for _ in 0..LIMIT {
        if !decoder.can_decode() {
            return None;
        }
        if called.is_some() {
            after_call += 1;
        }
        let insn = decoder.decode();
        let reg0 = (insn.op_count() > 0 && insn.op0_kind() == OpKind::Register)
            .then(|| insn.op0_register());
        let imm = || (insn.op_count() > 1).then(|| insn.immediate(1));
        match (insn.code(), called) {
            (Code::Push_r64, None) if reg0.is_some_and(saved) => {
                frame.push(Slot::Saved(insn.op0_register()))
            }
            (_, None)
                if mov_reg(&insn, Register::RBP, Register::RSP)
                    && frame.last() == Some(&Slot::Saved(Register::RBP)) =>
            {
                rbp_at = Some(frame.len());
            }
            (Code::Sub_rm64_imm8 | Code::Sub_rm64_imm32, None) if reg0 == Some(Register::RSP) => {
                frame.push(Slot::Space(imm()?))
            }
            (Code::Pop_r64, _) => {
                if frame.pop() != Some(Slot::Saved(reg0?)) {
                    return None;
                }
                if rbp_at.is_some_and(|at| at > frame.len()) {
                    rbp_at = None;
                }
            }
            (Code::Add_rm64_imm8 | Code::Add_rm64_imm32, _) if reg0 == Some(Register::RSP) => {
                if frame.pop() != Some(Slot::Space(imm()?)) {
                    return None;
                }
            }
            _ if mov_reg(&insn, Register::RSP, Register::RBP) => frame.truncate(rbp_at?),
            (Code::Leaveq, _) => {
                frame.truncate(rbp_at?);
                if frame.pop() != Some(Slot::Saved(Register::RBP)) {
                    return None;
                }
                rbp_at = None;
            }
            (Code::Nopd | Code::Nopq | Code::Nopw | Code::Nop_rm16 | Code::Nop_rm32, _) => {}
            (Code::Call_rel32_64, None) => called = Some(insn.near_branch_target()),
            // SCE's conversion of a returned errno (ps4-abi ABI-71): the three instructions, lea and test
            // in either order, once, right after the call.
            (_, Some(_)) if after_call == 1 && (sce_bias(&insn) || test_eax(&insn)) => {
                let (second, third) = (decoder.decode(), decoder.decode());
                let pair = (sce_bias(&insn) && test_eax(&second))
                    || (test_eax(&insn) && sce_bias(&second));
                if !pair || !cmovne_eax_ecx(&third) {
                    return None;
                }
                converted = true;
            }
            (Code::Ud2, Some(callee)) if !converted => {
                return Some(Forwarder {
                    callee,
                    shape: Shape::CallUd2,
                })
            }
            (Code::Retnq, Some(callee)) if frame.is_empty() => {
                return Some(Forwarder {
                    callee,
                    shape: if converted {
                        Shape::ErrnoReturn
                    } else {
                        Shape::CallReturn
                    },
                })
            }
            (Code::Jmp_rel32_64 | Code::Jmp_rel8_64, None) if frame.is_empty() => {
                return Some(Forwarder {
                    callee: insn.near_branch_target(),
                    shape: Shape::TailJmp,
                })
            }
            _ => return None,
        }
    }
    None
}

/// The number of a syscall stub at `address`, when the code there starts with `mov rax, imm32 ;
/// mov r10, rcx ; syscall` (ps4-abi ABI-85), the shape of every one of libkernel's `__sys_*` exports,
/// read by [`crate::syscall_stub::syscall_stub`] (ATL-68: one reading for PS4's stub calls and PS5's
/// stubs). Any other code is not a stub, and gives nothing.
pub fn stub_number(module: &Module, address: u64) -> Option<u64> {
    let code = loaded(module, address, crate::syscall_stub::STUB_LEN)?;
    crate::syscall_stub::syscall_stub(&code).map(u64::from)
}

/// The first `len` loaded bytes of `module` at `address`, zero fill included, as
/// `Module::bytes_from` gives them, or `None` where fewer lie between it and its segment's end:
/// borrowed where they lie in the segment's data, so a reading of one function at a time copies
/// none of the rest of its segment (ATL-88 stage 2 reads every function of images of 60 MB).
fn loaded(module: &Module, address: u64, len: usize) -> Option<std::borrow::Cow<'_, [u8]>> {
    let seg = module.segment_at(address).ok()?;
    let start = address - seg.vaddr;
    if u64::try_from(len).ok()? > seg.memsz - start {
        return None;
    }
    let data = seg
        .data
        .get(usize::try_from(start).ok()?..)
        .unwrap_or_default();
    if let Some(bytes) = data.get(..len) {
        return Some(std::borrow::Cow::Borrowed(bytes));
    }
    let mut bytes = data.to_vec();
    bytes.resize(len, 0);
    Some(std::borrow::Cow::Owned(bytes))
}

/// The integer argument registers, in the order of the System V convention and of a syscall's
/// arguments (the stub moves rcx to r10).
pub const ARGUMENT_REGISTERS: [Register; 6] = [
    Register::RDI,
    Register::RSI,
    Register::RDX,
    Register::RCX,
    Register::R8,
    Register::R9,
];

/// One direct call to a syscall stub (ps4-abi ABI-85).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StubCall {
    /// The `call` instruction.
    pub at: u64,
    /// The stub it calls.
    pub stub: u64,
    /// The syscall number the stub puts in rax.
    pub nr: u64,
    /// The argument registers that reach the stub holding the value the function was entered with,
    /// by one of the two exact forms [`stub_calls`] reads; in [`ARGUMENT_REGISTERS`] order.
    pub unchanged: Vec<Register>,
}

fn written(info: &mut InstructionInfoFactory, insn: &Instruction) -> Vec<Register> {
    info.info(insn)
        .used_registers()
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
        .collect()
}

fn is_callee_saved(r: Register) -> bool {
    saved(r) && r != Register::RBP
}

/// Every direct `call` to a syscall stub (see [`stub_number`]) in the function at `address`, read
/// from the instruction stream over its `st_size` bytes, and which argument registers each passes
/// unchanged (ps4-abi ABI-85). `None` when the function cannot be read under these rules: no `st_size`, an
/// undecodable instruction, a backward branch (so a loop) or an indirect jump.
///
/// With no backward branch, every path from the entry to a call runs through lower addresses only,
/// so what the lower addresses do not do, no path does. An argument register reaches a stub call
/// unchanged in exactly one of two forms:
///
/// - **untouched**: no instruction and no call before the stub call writes it;
/// - **saved and restored**: before the function's first branch, call or return, `mov S, A` with S
///   callee-saved (rbx, r12-r15) and A not yet written; nothing between that save and the stub call
///   writes S; and the call is preceded immediately by a run of `mov <argument>, <callee-saved>`
///   holding `mov A, S`, no instruction of it after the first nor the call itself a branch target.
///
/// Anything else, a 32-bit move included, is not unchanged.
pub fn stub_calls(module: &Module, address: u64, size: u64) -> Option<Vec<StubCall>> {
    read_stub_calls(module, address, size).ok()
}

/// Why [`stub_calls`] does not read a function: the first of its rules the function fails, in the
/// order it checks them (ATL-88.10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NotRead {
    /// No size: 0 bytes.
    NoSize,
    /// An instruction of its extent that does not decode, or an extent outside the image.
    Undecodable,
    /// A branch back to an address at or before its own, the first such branch or indirect jump in
    /// address order.
    BackwardBranch,
    /// An indirect jump, the first such jump or backward branch in address order.
    IndirectJump,
}

impl NotRead {
    /// The word a file writes it as: `no-size`, `undecodable`, `backward-branch`, `indirect-jump`.
    pub fn word(self) -> &'static str {
        match self {
            NotRead::NoSize => "no-size",
            NotRead::Undecodable => "undecodable",
            NotRead::BackwardBranch => "backward-branch",
            NotRead::IndirectJump => "indirect-jump",
        }
    }
}

/// [`stub_calls`], and where it gives `None`, why: the one reading of a function's stub calls.
pub fn read_stub_calls(module: &Module, address: u64, size: u64) -> Result<Vec<StubCall>, NotRead> {
    if size == 0 {
        return Err(NotRead::NoSize);
    }
    let bytes = usize::try_from(size)
        .ok()
        .and_then(|n| loaded(module, address, n))
        .ok_or(NotRead::Undecodable)?;
    let bytes: &[u8] = &bytes;
    let mut insns = Vec::new();
    let mut decoder = Decoder::with_ip(64, bytes, address, DecoderOptions::NONE);
    while decoder.can_decode() {
        let insn = decoder.decode();
        if insn.is_invalid() {
            return Err(NotRead::Undecodable);
        }
        insns.push(insn);
    }
    let mut targets = std::collections::BTreeSet::new();
    for insn in &insns {
        match insn.flow_control() {
            FlowControl::IndirectBranch => return Err(NotRead::IndirectJump),
            FlowControl::ConditionalBranch | FlowControl::UnconditionalBranch => {
                let t = insn.near_branch_target();
                if t <= insn.ip() {
                    return Err(NotRead::BackwardBranch);
                }
                targets.insert(t);
            }
            _ => {}
        }
    }
    let mut info = InstructionInfoFactory::new();
    let writes: Vec<Vec<Register>> = insns.iter().map(|i| written(&mut info, i)).collect();
    // The saves: S -> (A, index of the save).
    let mut saves: Vec<(Register, Register, usize)> = Vec::new();
    let mut prologue_written: Vec<Register> = Vec::new();
    for (k, insn) in insns.iter().enumerate() {
        if insn.flow_control() != FlowControl::Next {
            break;
        }
        if let (Code::Mov_r64_rm64 | Code::Mov_rm64_r64, OpKind::Register, OpKind::Register) =
            (insn.code(), insn.op0_kind(), insn.op1_kind())
        {
            let (s, a) = (insn.op0_register(), insn.op1_register());
            if is_callee_saved(s)
                && ARGUMENT_REGISTERS.contains(&a)
                && !prologue_written.contains(&a)
                && !saves.iter().any(|(x, _, _)| *x == s)
            {
                saves.push((s, a, k));
            }
        }
        prologue_written.extend(writes[k].iter().copied());
    }
    let mut out = Vec::new();
    for (c, insn) in insns.iter().enumerate() {
        if insn.code() != Code::Call_rel32_64 {
            continue;
        }
        let stub = insn.near_branch_target();
        let Some(nr) = stub_number(module, stub) else {
            continue;
        };
        let before = &insns[..c];
        let called_before = before.iter().any(|i| {
            matches!(
                i.flow_control(),
                FlowControl::Call | FlowControl::IndirectCall
            )
        });
        // The run of restores right before the call, and whether a path can enter it past its start.
        let mut first = c;
        while first > 0 {
            let i = &insns[first - 1];
            let restore = matches!(i.code(), Code::Mov_r64_rm64 | Code::Mov_rm64_r64)
                && i.op0_kind() == OpKind::Register
                && i.op1_kind() == OpKind::Register
                && ARGUMENT_REGISTERS.contains(&i.op0_register())
                && is_callee_saved(i.op1_register());
            if !restore {
                break;
            }
            first -= 1;
        }
        let entered = insns[first + 1..=c]
            .iter()
            .any(|i| targets.contains(&i.ip()));
        let mut unchanged = Vec::new();
        for a in ARGUMENT_REGISTERS {
            let untouched = !called_before && !writes[..c].iter().flatten().any(|r| *r == a);
            let restored = !entered
                && insns[first..c]
                    .iter()
                    .rev()
                    .find(|i| i.op0_register() == a)
                    .is_some_and(|i| {
                        let s = i.op1_register();
                        saves.iter().any(|(x, from, at)| {
                            *x == s
                                && *from == a
                                && !writes[at + 1..first].iter().flatten().any(|r| *r == s)
                        })
                    });
            if untouched || restored {
                unchanged.push(a);
            }
        }
        out.push(StubCall {
            at: insn.ip(),
            stub,
            nr,
            unchanged,
        });
    }
    Ok(out)
}

/// SCE's conversion of errno, found wherever it is (ps4-abi ABI-130): after a call to the errno function,
/// errno read through the pointer it returned, `0x80020000 | errno` made of it, and returned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ErrnoConversion {
    /// The errno function, by module address, and the call to it.
    pub errno_function: u64,
    pub call_at: u64,
    /// The load of errno through the returned pointer, the instruction that made
    /// `0x80020000 | errno` of it, and the `ret` that returned it.
    pub read_at: u64,
    pub convert_at: u64,
    pub ret_at: u64,
}

/// What a register holds on the way from a call to the errno function to a `ret`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Held {
    /// The pointer the errno function returned.
    Pointer,
    /// errno, read through it at `read`.
    Errno { read: u64 },
    /// `0x80020000 | errno`, made at `convert`.
    Converted { read: u64, convert: u64 },
}

/// SCE's error base: `0x80020000 | errno`, or `errno - 0x7ffe0000` in 32 bits.
const SCE_ERRNO_BASE: u32 = 0x8002_0000;

/// The first path in the function at `address`, `size` bytes long, from a direct call to a function
/// `is_errno_function` accepts to a `ret` that returns `0x80020000 | errno`, errno being a 32-bit load
/// through the pointer that call returned. Every path within the extent is followed: an
/// unconditional jump is taken, a conditional branch both ways, and any other call, jump or trap
/// ends a path unrecognised. The conversion is `lea r32,[e - 0x7ffe0000]` or `or r32, 0x80020000` of
/// errno; a 32-bit register move carries each value, a `cmov` of errno into a converted register
/// keeps it converted (errno 0 returns 0), and any other write forgets what a register held.
/// Nothing else about the shape is required.
pub fn errno_conversion(
    module: &Module,
    address: u64,
    size: u64,
    is_errno_function: impl Fn(u64) -> bool,
) -> Option<ErrnoConversion> {
    // Instructions stepped from one call, over all its paths.
    const STEPS: usize = 1024;
    if size == 0 {
        return None;
    }
    let bytes = module.bytes_from(address).ok()?;
    let bytes = bytes.get(..usize::try_from(size).ok()?)?;
    let mut insns = std::collections::BTreeMap::new();
    let mut decoder = Decoder::with_ip(64, bytes, address, DecoderOptions::NONE);
    while decoder.can_decode() {
        let insn = decoder.decode();
        if insn.is_invalid() {
            return None;
        }
        insns.insert(insn.ip(), insn);
    }
    let mut info = InstructionInfoFactory::new();
    let slot = |r: Register| {
        let full = r.full_register();
        full.is_gpr64()
            .then(|| full as usize - Register::RAX as usize)
    };
    for call in insns.values() {
        if call.code() != Code::Call_rel32_64 || !is_errno_function(call.near_branch_target()) {
            continue;
        }
        let mut entry: [Option<Held>; 16] = [None; 16];
        entry[0] = Some(Held::Pointer);
        let mut pending = vec![(call.next_ip(), entry)];
        let mut seen = std::collections::HashSet::new();
        let mut steps = 0;
        while let Some((ip, mut held)) = pending.pop() {
            steps += 1;
            if steps > STEPS {
                break;
            }
            if !seen.insert((ip, held)) {
                continue;
            }
            let Some(insn) = insns.get(&ip) else { continue };
            match insn.flow_control() {
                FlowControl::Return => {
                    if let Some(Held::Converted { read, convert }) = held[0] {
                        return Some(ErrnoConversion {
                            errno_function: call.near_branch_target(),
                            call_at: call.ip(),
                            read_at: read,
                            convert_at: convert,
                            ret_at: insn.ip(),
                        });
                    }
                    continue;
                }
                FlowControl::UnconditionalBranch if insn.op0_kind() == OpKind::NearBranch64 => {
                    pending.push((insn.near_branch_target(), held));
                    continue;
                }
                // A flag test writes no register: the held values go both ways unchanged.
                FlowControl::ConditionalBranch if insn.op0_kind() == OpKind::NearBranch64 => {
                    pending.push((insn.near_branch_target(), held));
                    pending.push((insn.next_ip(), held));
                    continue;
                }
                FlowControl::Next => {}
                _ => continue,
            }
            let reg = |k: u32| (insn.op_kind(k) == OpKind::Register).then(|| insn.op_register(k));
            let of = |r: Option<Register>| r.and_then(slot).and_then(|s| held[s]);
            let dest32 = reg(0).filter(|r| r.is_gpr32());
            let now = match insn.code() {
                // errno: a 32-bit load through the returned pointer.
                Code::Mov_r32_rm32
                    if insn.op1_kind() == OpKind::Memory
                        && insn.memory_index() == Register::None
                        && insn.memory_displacement64() == 0
                        && of(Some(insn.memory_base())) == Some(Held::Pointer) =>
                {
                    Some(Held::Errno { read: insn.ip() })
                }
                Code::Mov_r32_rm32 | Code::Mov_rm32_r32 if insn.op1_kind() == OpKind::Register => {
                    of(reg(1))
                }
                Code::Lea_r32_m
                    if insn.memory_index() == Register::None
                        && insn.memory_displacement64() as u32 == SCE_ERRNO_BASE =>
                {
                    match of(Some(insn.memory_base())) {
                        Some(Held::Errno { read }) => Some(Held::Converted {
                            read,
                            convert: insn.ip(),
                        }),
                        _ => None,
                    }
                }
                Code::Or_rm32_imm32 | Code::Or_EAX_imm32
                    if insn.immediate(1) as u32 == SCE_ERRNO_BASE =>
                {
                    match of(dest32) {
                        Some(Held::Errno { read }) => Some(Held::Converted {
                            read,
                            convert: insn.ip(),
                        }),
                        _ => None,
                    }
                }
                _ if cmov32(insn) => match (of(dest32), of(reg(1))) {
                    (Some(c @ Held::Converted { read, .. }), Some(Held::Errno { read: r }))
                        if r == read =>
                    {
                        Some(c)
                    }
                    _ => None,
                },
                _ => None,
            };
            for r in written(&mut info, insn) {
                if let Some(s) = slot(r) {
                    held[s] = None;
                }
            }
            if let (Some(d), Some(v)) = (dest32.and_then(slot), now) {
                held[d] = Some(v);
            }
            pending.push((insn.next_ip(), held));
        }
    }
    None
}

/// A 32-bit conditional move between registers.
fn cmov32(insn: &Instruction) -> bool {
    use Code::*;
    insn.op1_kind() == OpKind::Register
        && matches!(
            insn.code(),
            Cmovo_r32_rm32
                | Cmovno_r32_rm32
                | Cmovb_r32_rm32
                | Cmovae_r32_rm32
                | Cmove_r32_rm32
                | Cmovne_r32_rm32
                | Cmovbe_r32_rm32
                | Cmova_r32_rm32
                | Cmovs_r32_rm32
                | Cmovns_r32_rm32
                | Cmovp_r32_rm32
                | Cmovnp_r32_rm32
                | Cmovl_r32_rm32
                | Cmovge_r32_rm32
                | Cmovle_r32_rm32
                | Cmovg_r32_rm32
        )
}
