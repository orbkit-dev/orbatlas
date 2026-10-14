// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Decode a function forward from its address. No analysis: this is the part that has to agree
//! with `llvm-objdump` byte for byte before anything is built on it.

use iced_x86::{Decoder, DecoderOptions, FlowControl, Formatter, Instruction, IntelFormatter};

use crate::module::{Module, ModuleError};

/// One decoded instruction, as a disassembler would list it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Insn {
    pub address: u64,
    pub bytes: Vec<u8>,
    /// Intel syntax, iced's formatting.
    pub text: String,
}

impl Insn {
    /// The mnemonic alone, lower case, without prefixes such as `rep` or `lock`.
    pub fn mnemonic(&self) -> &str {
        self.text
            .split_whitespace()
            .find(|w| !matches!(*w, "rep" | "repe" | "repne" | "lock" | "notrack" | "bnd"))
            .unwrap_or("")
    }
}

/// Why a disassembly stopped short of a return.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DisasmError {
    Module(ModuleError),
    /// Bytes at this address do not decode.
    Invalid {
        address: u64,
    },
    /// The segment ended before a terminating instruction.
    RanOffSegment {
        address: u64,
    },
    /// More than the caller's limit of instructions without reaching an end.
    TooLong {
        limit: usize,
    },
}

impl std::fmt::Display for DisasmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DisasmError::Module(e) => e.fmt(f),
            DisasmError::Invalid { address } => write!(f, "invalid instruction at {address:#x}"),
            DisasmError::RanOffSegment { address } => {
                write!(f, "segment ends at {address:#x} before the function does")
            }
            DisasmError::TooLong { limit } => {
                write!(f, "no end within {limit} instructions")
            }
        }
    }
}

impl std::error::Error for DisasmError {}

impl From<ModuleError> for DisasmError {
    fn from(e: ModuleError) -> Self {
        DisasmError::Module(e)
    }
}

/// Decode from `address` until an instruction that does not fall through (`ret`, `jmp`, `hlt`,
/// `ud2`), unless an earlier conditional branch in the run targets an address past it — a function
/// with an early return keeps going to its last one. This is a listing rule, not an analysis: nothing
/// downstream takes its extent as a fact about the function.
pub fn disassemble(module: &Module, address: u64, limit: usize) -> Result<Vec<Insn>, DisasmError> {
    let bytes = module.bytes_from(address)?;
    let mut formatter = IntelFormatter::new();
    formatter.options_mut().set_hex_prefix("0x");
    formatter.options_mut().set_hex_suffix("");
    formatter.options_mut().set_uppercase_hex(false);
    Ok(decode(module, address, limit)?
        .iter()
        .map(|insn| {
            let mut text = String::new();
            formatter.format(insn, &mut text);
            let offset = (insn.ip() - address) as usize;
            Insn {
                address: insn.ip(),
                bytes: bytes[offset..offset + insn.len()].to_vec(),
                text,
            }
        })
        .collect())
}

/// Every instruction of the function `[address, address + size)`, decoded straight through its
/// extent. `None` with no extent (`size` 0), an extent the module does not hold, or bytes that do
/// not decode.
pub fn decode_extent(module: &Module, address: u64, size: u64) -> Option<Vec<Instruction>> {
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

/// The same listing as [`disassemble`], as iced's decoded instructions.
pub fn decode(
    module: &Module,
    address: u64,
    limit: usize,
) -> Result<Vec<Instruction>, DisasmError> {
    let bytes = module.bytes_from(address)?;
    let mut decoder = Decoder::with_ip(64, &bytes, address, DecoderOptions::NONE);
    let end = address + bytes.len() as u64;
    let mut furthest_target = address;
    let mut out = Vec::new();
    let mut insn = Instruction::default();
    while out.len() < limit {
        if !decoder.can_decode() {
            return Err(DisasmError::RanOffSegment { address: end });
        }
        decoder.decode_out(&mut insn);
        if insn.is_invalid() {
            return Err(DisasmError::Invalid { address: insn.ip() });
        }
        out.push(insn);

        // Only a conditional branch extends the listing: a forward `jmp` is as often a tail call
        // into another function as a jump within this one.
        if insn.flow_control() == FlowControl::ConditionalBranch {
            let target = insn.near_branch_target();
            if target > furthest_target && target < end {
                furthest_target = target;
            }
        }
        let stops = matches!(
            insn.flow_control(),
            FlowControl::Return
                | FlowControl::UnconditionalBranch
                | FlowControl::IndirectBranch
                | FlowControl::Exception
        ) || insn.mnemonic() == iced_x86::Mnemonic::Hlt;
        if stops && insn.next_ip() > furthest_target {
            return Ok(out);
        }
    }
    Err(DisasmError::TooLong { limit })
}
