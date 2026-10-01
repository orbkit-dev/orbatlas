// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A module's global state, read out of its instruction stream (ps4-abi ABI-152): every instruction of the
//! code ranges the caller names whose memory operand lands in a writable segment, with its width and
//! direction. Nothing here is run: this is a listing read, `Static` evidence like
//! [`crate::patterns`], never an observation.
//!
//! An operand counts when its address is known without running anything:
//! - RIP-relative (`mov eax, [rip+0x3c090]`), or
//! - based on a register the same range just loaded from a slot the module's own relocations fill
//!   with an address in writable data (`mov rax, [rip+slot]; mov [rax+8], ecx`), or set by an `lea`
//!   of such an address (`lea rax, [rip+x]; inc dword [rax]`), until that register is written
//!   again or control flow joins (a branch target, a call).
//!
//! ⚠ A linear read of each range: a register loaded on one path and used on another is not
//! followed, and an address computed any other way (an index, a pointer read from memory) is not
//! seen. What is listed was read; what is absent may still be accessed.

use std::collections::{BTreeMap, BTreeSet};

use iced_x86::{
    Decoder, DecoderOptions, FlowControl, Instruction, InstructionInfoFactory, Mnemonic, OpAccess,
    Register,
};

use crate::module::{Module, RelocKind};

/// What an instruction did at a data address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DataAccess {
    Read,
    Write,
    /// A read and a write by one instruction (`add [rip+x], 1`, `lock xadd`).
    ReadWrite,
    /// The address itself was taken (`lea`), nothing read or written through it here.
    Address,
}

impl DataAccess {
    pub fn name(self) -> &'static str {
        match self {
            DataAccess::Read => "read",
            DataAccess::Write => "write",
            DataAccess::ReadWrite => "read-write",
            DataAccess::Address => "address",
        }
    }
}

/// How the address was known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Via {
    RipRelative,
    /// Through a register loaded from `slot`, which a relocation of the module fills.
    Relocated {
        slot: u64,
    },
    /// Through a register the `lea` at `at` set to the address (a GOT load a linker relaxed is one).
    Lea {
        at: u64,
    },
}

/// One instruction's access to writable data.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct GlobalAccess {
    /// Module address of the first byte accessed.
    pub target: u64,
    /// Bytes accessed; `None` for [`DataAccess::Address`].
    pub width: Option<u64>,
    pub access: DataAccess,
    /// The instruction.
    pub at: u64,
    /// The start of the range the instruction lies in.
    pub function: u64,
    pub via: Via,
}

/// What [`scan`] read, and where a range stopped decoding.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Scan {
    pub accesses: Vec<GlobalAccess>,
    /// `(range start, address)` where bytes did not decode, so the rest of that range is unread.
    pub undecoded: Vec<(u64, u64)>,
}

fn writable(module: &Module, addr: u64) -> bool {
    module
        .segments
        .iter()
        .any(|s| s.writable && s.contains(addr))
}

/// Every access to writable data in `ranges`, each `[start, end)` of code.
pub fn scan(module: &Module, ranges: &[(u64, u64)]) -> Scan {
    // A slot a relocation fills with an address of the module's own writable data.
    let slots: BTreeMap<u64, u64> = module
        .relocations
        .iter()
        .filter_map(|r| match r.kind {
            RelocKind::Relative { addend } => u64::try_from(addend)
                .ok()
                .filter(|a| writable(module, *a))
                .map(|a| (r.offset, a)),
            _ => None,
        })
        .collect();
    let mut info = InstructionInfoFactory::new();
    let mut out = Scan::default();
    for &(start, end) in ranges {
        let Ok(bytes) = module.bytes_from(start) else {
            out.undecoded.push((start, start));
            continue;
        };
        let len = usize::try_from(end.saturating_sub(start))
            .unwrap_or(usize::MAX)
            .min(bytes.len());
        let listing = decode(&bytes[..len], start);
        // Branch targets inside the range: a register's value from before one is not known after.
        let joins: BTreeSet<u64> = listing
            .iter()
            .filter(|i| {
                matches!(
                    i.flow_control(),
                    FlowControl::ConditionalBranch | FlowControl::UnconditionalBranch
                )
            })
            .map(Instruction::near_branch_target)
            .filter(|t| (start..end).contains(t))
            .collect();
        let mut loaded: BTreeMap<Register, (u64, Via)> = BTreeMap::new();
        for insn in &listing {
            if insn.is_invalid() {
                out.undecoded.push((start, insn.ip()));
                break;
            }
            if joins.contains(&insn.ip()) {
                loaded.clear();
            }
            // The one explicit memory operand's address, where it is known: iced gives a
            // RIP-relative operand's target as its displacement.
            let rip = insn.memory_base() == Register::RIP;
            let facts = info.info(insn);
            let mut taken = None;
            let seen = {
                let known = |base: Register, index: Register, displacement: u64| {
                    if index != Register::None {
                        return None;
                    }
                    match base {
                        Register::None if rip => Some((displacement, Via::RipRelative)),
                        Register::RIP => Some((displacement, Via::RipRelative)),
                        Register::None => None,
                        base => loaded
                            .get(&base.full_register())
                            .map(|&(value, via)| (value.wrapping_add(displacement), via)),
                    }
                };
                let mut seen = Vec::new();
                if insn.mnemonic() == Mnemonic::Lea {
                    // lea reads nothing, so it has no memory usage: the address is taken.
                    if let Some(k) = known(
                        insn.memory_base(),
                        insn.memory_index(),
                        insn.memory_displacement64(),
                    ) {
                        taken = Some(k);
                        seen.push((k, DataAccess::Address, None));
                    }
                }
                for mem in facts.used_memory() {
                    let Some(k) = known(mem.base(), mem.index(), mem.displacement()) else {
                        continue;
                    };
                    let access = match mem.access() {
                        OpAccess::Read | OpAccess::CondRead => DataAccess::Read,
                        OpAccess::Write | OpAccess::CondWrite => DataAccess::Write,
                        OpAccess::ReadWrite | OpAccess::ReadCondWrite => DataAccess::ReadWrite,
                        _ => continue,
                    };
                    let width = Some(mem.memory_size().size() as u64).filter(|w| *w > 0);
                    seen.push((k, access, width));
                }
                seen
            };
            for ((target, via), access, width) in seen {
                if writable(module, target) {
                    out.accesses.push(GlobalAccess {
                        target,
                        width,
                        access,
                        at: insn.ip(),
                        function: start,
                        via,
                    });
                }
            }
            // What this instruction wrote is no longer what a slot held.
            for used in facts.used_registers() {
                if matches!(
                    used.access(),
                    OpAccess::Write
                        | OpAccess::CondWrite
                        | OpAccess::ReadWrite
                        | OpAccess::ReadCondWrite
                ) {
                    loaded.remove(&used.register().full_register());
                }
            }
            if matches!(
                insn.flow_control(),
                FlowControl::Call | FlowControl::IndirectCall
            ) {
                loaded.clear();
            }
            // `mov reg, [rip+slot]` of a relocated slot: the register holds that address now.
            if insn.mnemonic() == Mnemonic::Mov
                && insn.op_count() == 2
                && insn.op0_kind() == iced_x86::OpKind::Register
                && insn.memory_base() == Register::RIP
                && insn.op0_register().size() == 8
            {
                let slot = insn.memory_displacement64();
                if let Some(&value) = slots.get(&slot) {
                    loaded.insert(
                        insn.op0_register().full_register(),
                        (value, Via::Relocated { slot }),
                    );
                }
            }
            // `lea reg, [rip+x]` of writable data: the register holds that address now; an lea
            // from a register known so keeps where the address came from.
            if let Some((target, via)) = taken {
                if insn.op0_kind() == iced_x86::OpKind::Register
                    && insn.op0_register().size() == 8
                    && writable(module, target)
                {
                    let via = match via {
                        Via::RipRelative => Via::Lea { at: insn.ip() },
                        other => other,
                    };
                    loaded.insert(insn.op0_register().full_register(), (target, via));
                }
            }
        }
    }
    out.accesses.sort();
    out
}

fn decode(bytes: &[u8], ip: u64) -> Vec<Instruction> {
    let mut decoder = Decoder::with_ip(64, bytes, ip, DecoderOptions::NONE);
    let mut out = Vec::new();
    while decoder.can_decode() {
        let insn = decoder.decode();
        let invalid = insn.is_invalid();
        out.push(insn);
        if invalid {
            break;
        }
    }
    out
}

/// A candidate range: data addresses close together that the same functions access. ⚠ A proposal
/// for a person, never a structure: two globals the compiler placed side by side and one function
/// uses both look exactly like this.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// `[start, end)`: from the first byte accessed to past the last.
    pub start: u64,
    pub end: u64,
    /// The ranges ([`GlobalAccess::function`]) that access it.
    pub functions: BTreeSet<u64>,
    /// How many distinct addresses it holds.
    pub addresses: usize,
}

/// The largest gap, in bytes, between two accessed spans that [`candidates`] joins.
pub const GAP: u64 = 32;

/// Accessed spans, sorted, joined into one candidate when the gap between them is at most [`GAP`]
/// bytes and a function accesses both; a lone address is no candidate. `lea` alone gives a start
/// and no width, so it spans one byte.
pub fn candidates(accesses: &[GlobalAccess]) -> Vec<Candidate> {
    let mut spans: BTreeMap<u64, (u64, BTreeSet<u64>)> = BTreeMap::new();
    for a in accesses {
        let end = a.target.saturating_add(a.width.unwrap_or(1));
        let slot = spans.entry(a.target).or_insert((end, BTreeSet::new()));
        slot.0 = slot.0.max(end);
        slot.1.insert(a.function);
    }
    let mut out: Vec<Candidate> = Vec::new();
    for (start, (end, functions)) in spans {
        if let Some(last) = out.last_mut() {
            if start <= last.end.saturating_add(GAP) && !last.functions.is_disjoint(&functions) {
                last.end = last.end.max(end);
                last.functions.extend(functions);
                last.addresses += 1;
                continue;
            }
        }
        out.push(Candidate {
            start,
            end,
            functions,
            addresses: 1,
        });
    }
    out.retain(|c| c.addresses > 1);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn access(target: u64, width: u64, function: u64) -> GlobalAccess {
        GlobalAccess {
            target,
            width: Some(width),
            access: DataAccess::Read,
            at: function,
            function,
            via: Via::RipRelative,
        }
    }

    #[test]
    fn fields_one_function_shares_are_one_candidate_and_strangers_are_not() {
        let near = [
            access(0x100, 4, 1),
            access(0x108, 8, 1),
            access(0x110, 4, 2),
        ];
        let got = candidates(&near);
        assert_eq!(1, got.len());
        assert_eq!((0x100, 0x110), (got[0].start, got[0].end));
        // The control: the same addresses, each used by a function of its own.
        let apart = [
            access(0x100, 4, 1),
            access(0x108, 8, 2),
            access(0x110, 4, 3),
        ];
        assert!(candidates(&apart).is_empty());
    }
}
