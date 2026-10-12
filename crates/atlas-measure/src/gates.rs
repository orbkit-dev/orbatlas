// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! SDK gates, read from the instruction stream (ps4-abi ABI-112, decision-29 §5): a function that asks
//! `sceKernelGetCompiledSdkVersion` for the SDK the calling process was built with, compares the
//! answer with a constant and branches on it. Like `stub_calls` (ps4-abi decision-27), only one exact shape
//! is read:
//!
//! ```text
//!     lea rdi, [slot]              slot: [rbp+d], [rsp+d] or a rip-relative word
//!     call <the SDK function>      its export, or the PLT entry of its import
//!     ...                          nothing on a path to the compare writes the slot, takes its
//!                                  address again or moves the frame register; a store of an
//!                                  immediate is kept as a substituted value
//!     cmp dword [slot], imm        or  mov r32, dword [slot] ; cmp r32, imm
//!     jb | jae | ja | jbe          the next instruction, and no path enters between
//! ```
//!
//! and the compare is reached only through that call. Anything else, a `setcc` or a `cmovcc` on the
//! same compare included, is not a gate here: incomplete, never wrong. Which facts differ between
//! the arms is the run's, not this reading's (ingest).

use atlas_shared::sce::PT_SCE_PROCPARAM;
use std::collections::{BTreeMap, BTreeSet};

use atlas_probe::Module;
use iced_x86::{
    Code, ConditionCode, Decoder, DecoderOptions, FlowControl, Instruction, InstructionInfoFactory,
    OpAccess, OpKind, Register,
};

/// The export whose answer a gate compares (ps4-abi decision-29 §5), by name; its NID is the hash.
pub const SDK_FUNCTION: &str = "sceKernelGetCompiledSdkVersion";

/// Where the SDK value is held between the call and the compare.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Slot {
    Frame(Register, i64),
    Absolute(u64),
}

/// One gate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gate {
    /// The function whose code holds it.
    pub function: u64,
    /// The call to the SDK function, and its target.
    pub call: u64,
    pub callee: u64,
    /// The instruction that reads the value (the compare, or the load before it), and the branch.
    pub compare: u64,
    pub branch: u64,
    /// The constant as the instruction holds it, and the branch's mnemonic.
    pub constant: u32,
    pub condition: &'static str,
    /// The raw value at and above which the SDK selects the upper arm: `constant` for `jb`/`jae`,
    /// `constant + 1` for `ja`/`jbe`.
    pub threshold: u32,
    /// The branch's target, and where it falls through: which is the upper arm's.
    pub upper: u64,
    pub lower: u64,
    /// Immediates stored into the slot on a path from the call to the compare (a failure's default),
    /// with where: the compare may read one of these instead of the SDK value.
    pub substituted: Vec<(u64, u32)>,
}

fn decode(module: &Module, address: u64, size: u64) -> Option<Vec<Instruction>> {
    if size == 0 {
        return None;
    }
    let bytes = module.bytes_from(address).ok()?;
    let bytes = bytes.get(..usize::try_from(size).ok()?)?;
    let mut decoder = Decoder::with_ip(64, bytes, address, DecoderOptions::NONE);
    let mut insns = Vec::new();
    while decoder.can_decode() {
        let insn = decoder.decode();
        if insn.is_invalid() {
            return None;
        }
        insns.push(insn);
    }
    Some(insns)
}

/// The function's control flow, over instruction indices. `None` with an indirect jump, whose
/// targets are not read.
struct Flow {
    insns: Vec<Instruction>,
    index: BTreeMap<u64, usize>,
    succ: Vec<Vec<usize>>,
    targets: BTreeSet<usize>,
}

impl Flow {
    fn of(insns: Vec<Instruction>) -> Option<Flow> {
        let index: BTreeMap<u64, usize> =
            insns.iter().enumerate().map(|(i, x)| (x.ip(), i)).collect();
        let mut succ = Vec::with_capacity(insns.len());
        let mut targets = BTreeSet::new();
        for (i, insn) in insns.iter().enumerate() {
            let next = (i + 1 < insns.len()).then_some(i + 1);
            let target = || index.get(&insn.near_branch_target()).copied();
            let s: Vec<usize> = match insn.flow_control() {
                FlowControl::IndirectBranch => return None,
                FlowControl::Return | FlowControl::Exception | FlowControl::Interrupt => vec![],
                FlowControl::UnconditionalBranch => target().into_iter().collect(),
                FlowControl::ConditionalBranch => target().into_iter().chain(next).collect(),
                _ => next.into_iter().collect(),
            };
            if matches!(
                insn.flow_control(),
                FlowControl::UnconditionalBranch | FlowControl::ConditionalBranch
            ) {
                targets.extend(target());
            }
            succ.push(s);
        }
        Some(Flow {
            insns,
            index,
            succ,
            targets,
        })
    }

    /// Every instruction reachable from `from` without passing through `avoid`.
    fn reach(&self, from: usize, avoid: Option<usize>) -> BTreeSet<usize> {
        let mut seen = BTreeSet::new();
        let mut stack = vec![from];
        while let Some(i) = stack.pop() {
            if Some(i) == avoid || !seen.insert(i) {
                continue;
            }
            stack.extend(self.succ[i].iter().copied());
        }
        seen
    }

    /// Every instruction from which `to` is reachable without passing through `avoid`.
    fn reaching(&self, to: usize, avoid: usize) -> BTreeSet<usize> {
        let mut pred: Vec<Vec<usize>> = vec![Vec::new(); self.insns.len()];
        for (i, s) in self.succ.iter().enumerate() {
            for &j in s {
                pred[j].push(i);
            }
        }
        let mut seen = BTreeSet::new();
        let mut stack = vec![to];
        while let Some(i) = stack.pop() {
            if (i == avoid && i != to) || !seen.insert(i) {
                continue;
            }
            stack.extend(pred[i].iter().copied());
        }
        seen
    }
}

/// The slot a memory operand names, when it is one of the forms read here.
fn slot_of(insn: &Instruction, operand: u32) -> Option<Slot> {
    if insn.op_kind(operand) != OpKind::Memory || insn.memory_index() != Register::None {
        return None;
    }
    match insn.memory_base() {
        Register::RIP => Some(Slot::Absolute(insn.ip_rel_memory_address())),
        r @ (Register::RBP | Register::RSP) => {
            Some(Slot::Frame(r, insn.memory_displacement64() as i64))
        }
        _ => None,
    }
}

/// Whether the instruction writes memory overlapping the slot's four bytes.
fn writes_slot(info: &mut InstructionInfoFactory, insn: &Instruction, slot: Slot) -> bool {
    info.info(insn).used_memory().iter().any(|m| {
        let write = matches!(
            m.access(),
            OpAccess::Write | OpAccess::CondWrite | OpAccess::ReadWrite | OpAccess::ReadCondWrite
        );
        if !write || m.index() != Register::None {
            return false;
        }
        let size = m.memory_size().size().max(1) as i64;
        let (lo, want) = match (slot, m.base()) {
            (Slot::Frame(r, d), b) if b == r => (m.displacement() as i64, d),
            (Slot::Absolute(a), Register::None) => (m.displacement() as i64, a as i64),
            _ => return false,
        };
        lo < want + 4 && want < lo + size
    })
}

fn writes_register(info: &mut InstructionInfoFactory, insn: &Instruction, reg: Register) -> bool {
    info.info(insn).used_registers().iter().any(|u| {
        u.register().full_register() == reg
            && matches!(
                u.access(),
                OpAccess::Write
                    | OpAccess::CondWrite
                    | OpAccess::ReadWrite
                    | OpAccess::ReadCondWrite
            )
    })
}

/// The branch's condition, when it is one this reading keeps: the unsigned ones.
fn condition(insn: &Instruction) -> Option<(&'static str, ConditionCode)> {
    if insn.flow_control() != FlowControl::ConditionalBranch {
        return None;
    }
    match insn.condition_code() {
        ConditionCode::b => Some(("jb", ConditionCode::b)),
        ConditionCode::ae => Some(("jae", ConditionCode::ae)),
        ConditionCode::a => Some(("ja", ConditionCode::a)),
        ConditionCode::be => Some(("jbe", ConditionCode::be)),
        _ => None,
    }
}

/// Every SDK gate in the function `[address, address + size)`, calls to any of `sdk` (module
/// addresses: the SDK function's export or its PLT entries). `None` when the function cannot be
/// read: no `st_size`, an undecodable instruction or an indirect jump.
pub fn gates(module: &Module, address: u64, size: u64, sdk: &BTreeSet<u64>) -> Option<Vec<Gate>> {
    let flow = Flow::of(decode(module, address, size)?)?;
    let insns = &flow.insns;
    let mut info = InstructionInfoFactory::new();
    let mut out = Vec::new();
    for (c, call) in insns.iter().enumerate() {
        if call.code() != Code::Call_rel32_64 || !sdk.contains(&call.near_branch_target()) {
            continue;
        }
        // The last write of rdi before the call, with nothing entering or leaving between.
        let mut slot = None;
        for k in (0..c).rev() {
            let i = &insns[k];
            if flow.targets.contains(&(k + 1)) || i.flow_control() != FlowControl::Next {
                break;
            }
            if writes_register(&mut info, i, Register::RDI) {
                if i.code() == Code::Lea_r64_m && i.op0_register() == Register::RDI {
                    slot = slot_of(i, 1);
                }
                break;
            }
        }
        let Some(slot) = slot else { continue };
        let entry = flow.reach(0, Some(c));
        let after = flow.reach(c + 1, Some(c));
        for (r, read) in insns.iter().enumerate() {
            // The two forms of the read, each with its compare and branch as the next instructions.
            let (cmp, branch) = match read.code() {
                Code::Cmp_rm32_imm32 | Code::Cmp_rm32_imm8 if slot_of(read, 0) == Some(slot) => {
                    (r, r + 1)
                }
                Code::Mov_r32_rm32 if slot_of(read, 1) == Some(slot) => {
                    let Some(next) = insns.get(r + 1) else {
                        continue;
                    };
                    let same = matches!(
                        next.code(),
                        Code::Cmp_rm32_imm32 | Code::Cmp_rm32_imm8 | Code::Cmp_EAX_imm32
                    ) && next.op0_kind() == OpKind::Register
                        && next.op0_register() == read.op0_register();
                    if !same || flow.targets.contains(&(r + 1)) {
                        continue;
                    }
                    (r + 1, r + 2)
                }
                _ => continue,
            };
            let Some(jcc) = insns.get(branch) else {
                continue;
            };
            let Some((name, cc)) = condition(jcc) else {
                continue;
            };
            if flow.targets.contains(&branch) || !after.contains(&r) || entry.contains(&r) {
                continue;
            }
            // Every instruction on a path from the call to the read.
            let on_path: BTreeSet<usize> = after
                .intersection(&flow.reaching(r, c))
                .copied()
                .filter(|&k| k != r)
                .collect();
            let mut substituted = Vec::new();
            let mut clean = true;
            for &k in &on_path {
                let i = &insns[k];
                let takes_address = i.code() == Code::Lea_r64_m && slot_of(i, 1) == Some(slot);
                let moves_frame = match slot {
                    Slot::Frame(base, _) => {
                        !matches!(
                            i.flow_control(),
                            FlowControl::Call | FlowControl::IndirectCall
                        ) && writes_register(&mut info, i, base)
                    }
                    Slot::Absolute(_) => {
                        matches!(
                            i.flow_control(),
                            FlowControl::Call | FlowControl::IndirectCall
                        )
                    }
                };
                if takes_address || moves_frame {
                    clean = false;
                    break;
                }
                if writes_slot(&mut info, i, slot) {
                    if i.code() == Code::Mov_rm32_imm32 && slot_of(i, 0) == Some(slot) {
                        substituted.push((i.ip(), i.immediate(1) as u32));
                    } else {
                        clean = false;
                        break;
                    }
                }
            }
            if !clean {
                continue;
            }
            let constant = insns[cmp].immediate(1) as u32;
            let (threshold, taken_upper) = match cc {
                ConditionCode::b => (Some(constant), false),
                ConditionCode::ae => (Some(constant), true),
                ConditionCode::a => (constant.checked_add(1), true),
                _ => (constant.checked_add(1), false),
            };
            let Some(threshold) = threshold.filter(|&t| t != 0) else {
                continue;
            };
            let target = jcc.near_branch_target();
            let fall = jcc.next_ip();
            let (upper, lower) = if taken_upper {
                (target, fall)
            } else {
                (fall, target)
            };
            substituted.sort_unstable();
            out.push(Gate {
                function: address,
                call: call.ip(),
                callee: call.near_branch_target(),
                compare: read.ip(),
                branch: jcc.ip(),
                constant,
                condition: name,
                threshold,
                upper,
                lower,
                substituted,
            });
        }
    }
    out.sort_by_key(|g| (g.compare, g.call));
    Some(out)
}

/// Of the instructions at `sites` in the function `[address, address + size)`, those an arm of the
/// gates `gates` (this function's own) can reach: for each gate, a site reachable from the gate's
/// branch only through the other arm's side is left out. `upper[i]` says which side of `gates[i]`
/// the arm takes. `None` when the function cannot be read.
pub fn on_arm(
    module: &Module,
    address: u64,
    size: u64,
    gates: &[&Gate],
    upper: &[bool],
    sites: &[u64],
) -> Option<Vec<u64>> {
    let flow = Flow::of(decode(module, address, size)?)?;
    let mut out = Vec::new();
    'sites: for &site in sites {
        let Some(&s) = flow.index.get(&site) else {
            continue;
        };
        for (g, &up) in gates.iter().zip(upper) {
            let (Some(&b), Some(&taken), Some(&other)) = (
                flow.index.get(&g.branch),
                flow.index.get(if up { &g.upper } else { &g.lower }),
                flow.index.get(if up { &g.lower } else { &g.upper }),
            ) else {
                continue;
            };
            let from_branch = flow.reach(b, None).contains(&s);
            if from_branch
                && !flow.reach(taken, None).contains(&s)
                && flow.reach(other, None).contains(&s)
            {
                continue 'sites;
            }
        }
        out.push(site);
    }
    Some(out)
}

/// The half-open intervals of the raw 32-bit SDK value the thresholds cut, lowest first:
/// `(from, below)`, `None` for an open end (ps4-abi decision-29 §5).
pub fn arms(thresholds: &BTreeSet<u32>) -> Vec<(Option<u32>, Option<u32>)> {
    let mut out = Vec::new();
    let mut from = None;
    for &t in thresholds {
        out.push((from, Some(t)));
        from = Some(t);
    }
    out.push((from, None));
    out
}

/// The value planted for an arm: its lower bound, or one below its upper bound for the lowest.
pub fn planted(arm: (Option<u32>, Option<u32>)) -> u32 {
    match arm {
        (Some(from), _) => from,
        (None, Some(below)) => below - 1,
        (None, None) => 0,
    }
}

/// The magic libkernel's `sceKernelGetCompiledSdkVersion` (0x1a920 at 11.00) requires at +8: `ORBI`.
const PROCPARAM_MAGIC: u32 = 0x4942_524f;

/// The SDK an executable was built with, read from its process param as libkernel's own
/// `sceKernelGetCompiledSdkVersion` reads it (ps4-abi ABI-85, ABI-121): the block `PT_SCE_PROCPARAM` maps,
/// a u64 size of at least 0x14 at +0, `ORBI` at +8, a word other than 0 at +0xc, and the SDK, a
/// u32, at +0x10. `None` for an image with no such block, or one failing any check: libkernel
/// answers such a process with an error, not a version.
pub fn process_param_sdk(elf: &[u8]) -> Option<u32> {
    let u16_at = |at: usize| Some(u16::from_le_bytes(elf.get(at..at + 2)?.try_into().ok()?));
    let u32_at = |at: usize| Some(u32::from_le_bytes(elf.get(at..at + 4)?.try_into().ok()?));
    let u64_at = |at: usize| Some(u64::from_le_bytes(elf.get(at..at + 8)?.try_into().ok()?));
    if elf.get(..4)? != b"\x7fELF" || *elf.get(4)? != 2 {
        return None;
    }
    let phoff = usize::try_from(u64_at(0x20)?).ok()?;
    let (phentsize, phnum) = (usize::from(u16_at(0x36)?), usize::from(u16_at(0x38)?));
    let param = (0..phnum)
        .map(|i| phoff + i * phentsize)
        .find(|&at| u32_at(at) == Some(PT_SCE_PROCPARAM))?;
    let (offset, filesz) = (
        usize::try_from(u64_at(param + 8)?).ok()?,
        usize::try_from(u64_at(param + 0x20)?).ok()?,
    );
    let block = elf.get(offset..offset.checked_add(filesz)?)?;
    let field = |at: usize| Some(u32::from_le_bytes(block.get(at..at + 4)?.try_into().ok()?));
    let size = u64::from_le_bytes(block.get(..8)?.try_into().ok()?);
    (size >= 0x14 && field(8)? == PROCPARAM_MAGIC && field(0xc)? != 0).then_some(())?;
    field(0x10)
}

/// The addresses a call to the SDK function goes to in this image: every export whose NID is
/// [`SDK_FUNCTION`]'s, and the PLT entry of every import of that NID.
pub fn sdk_entries(
    image: &atlas_image::sce::SceImage,
    parsed: &atlas_image::callsites::Image,
) -> BTreeSet<u64> {
    let nid = atlas_image::sce::nid(SDK_FUNCTION);
    let mut out: BTreeSet<u64> = image
        .exports
        .iter()
        .filter(|e| e.is_function && e.nid == nid)
        .map(|e| e.address)
        .collect();
    let plt = parsed.plt_entries();
    for import in parsed.imports.iter().filter(|i| i.nid == nid) {
        for slot in &import.slots {
            out.extend(plt.get(slot).into_iter().flatten().copied());
        }
    }
    out
}

/// A direct transfer out of a function (ATL-60.1): a `call rel32`, or a `jmp` whose target lies
/// outside the function's extent (a tail jump when it lands where another function starts).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Transfer {
    /// The instruction, and its target.
    pub from: u64,
    pub to: u64,
    /// A `jmp`, not a `call`.
    pub jump: bool,
}

/// Every direct call and every direct jump out of the function `[address, address + size)`, in
/// order. `None` when the function cannot be decoded. An indirect call or jump is not read.
pub fn transfers(module: &Module, address: u64, size: u64) -> Option<Vec<Transfer>> {
    let end = address.checked_add(size)?;
    let insns = decode(module, address, size)?;
    Some(
        insns
            .iter()
            .filter_map(|i| {
                let to = i.near_branch_target();
                let jump = match i.code() {
                    Code::Call_rel32_64 => false,
                    Code::Jmp_rel32_64 | Code::Jmp_rel8_64 if !(address..end).contains(&to) => true,
                    _ => return None,
                };
                Some(Transfer {
                    from: i.ip(),
                    to,
                    jump,
                })
            })
            .collect(),
    )
}
