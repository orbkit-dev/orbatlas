// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A function's body (ATL-100.2, decision-31 points 2 and 4; the plan's 2.1 and 3.1): its
//! `.eh_frame` extent decoded straight through, as [`atlas_probe::disasm::decode_extent`] decodes
//! one (every instruction from its start to its end, none invalid), each instruction's bytes with
//! what only an address makes different set to zero, its references, and whether it is only a jump.
//!
//! - **Masked:** a near branch's displacement (`jmp`, `jcc`, `call`, `loop`, rel8 or rel32; which
//!   of the two is in the opcode and kept), and a rip-relative operand's disp32. Opcodes, prefixes,
//!   registers, immediates and every other displacement are kept. Where each lies in the
//!   instruction is iced's own account of it (`Decoder::get_constant_offsets`).
//! - **A reference** is each masked field's target: inside the extent, its offset from the start,
//!   which is part of the shape; outside it, a [`Reference`] whose [`Target`] says what the image
//!   names there ([`Code::target`]): an import (its PLT entry, or its GOT slot or a data word its
//!   relocation fills), an export of the image (every NID exported at the address), a function
//!   start nothing exports, a read-only C string (atlas-image's [`strings::c_string`], the one
//!   reader of an image's strings; its text kept in memory to be compared by content, never
//!   written), or any other address.
//! - **The shape** is the sha256 of the masked instructions and their inside offsets: two bodies
//!   with one shape are the same instructions. It stays in memory, never in measured/: a hash of a
//!   short body can be enumerated back into its code (the plan's section 6).
//! - **Only a jump** ([`JumpOnly`]): one instruction, a direct `jmp` ([`form::flow`]'s
//!   `Flow::Jump`), or a `jmp` through an import's GOT slot or data word, which leaves the
//!   function as a jump to its PLT entry does (decision-29 point 2). A `jmp` through a register or
//!   any other memory is not.
//! - **The floor** ([`MIN_BYTES`], [`MIN_INSTRUCTIONS`], decision-31 point 2): a body shorter in
//!   either is read, and its class known, but it is not listed.
//!
//! ⚠ The extent's bytes are borrowed from the segment, never copied: `decode_extent` copies the
//! segment's rest for each function, and an image is read whole here (as `kernel::sites::function`
//! reads one, for the same reason).

use atlas_image::image::Image;
use atlas_image::strings;
use atlas_probe::values::form::{self, Flow};
use iced_x86::{Decoder, DecoderOptions, Instruction, OpKind};

/// The floor in bytes: a body shorter than this is counted, not listed (decision-31 point 2).
pub const MIN_BYTES: u64 = 16;

/// The floor in instructions: a body of fewer is counted, not listed (decision-31 point 2).
pub const MIN_INSTRUCTIONS: u32 = 4;

/// What an outside target of a body names, as far as one image says.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Target {
    /// An import, by NID and library, through its PLT entry, its GOT slot or a data word its
    /// relocation fills.
    Import {
        nid: String,
        library: Option<String>,
    },
    /// A function export of the same image: every NID exported at that address, sorted.
    Export { nids: Vec<String>, address: u64 },
    /// An `.eh_frame` function start nothing exports.
    Function(u64),
    /// A C string of a segment that is not writable, with its text (in memory only: compared by
    /// content, never written, decision-31 point 4).
    String { address: u64, text: String },
    /// Any other address: a global, a table, a constant pool.
    Data(u64),
}

impl Target {
    /// The NIDs the target names: an import's, or every one an export carries. Empty for any
    /// other target.
    pub fn nids(&self) -> Vec<&str> {
        match self {
            Target::Import { nid, .. } => vec![nid.as_str()],
            Target::Export { nids, .. } => nids.iter().map(String::as_str).collect(),
            _ => Vec::new(),
        }
    }

    /// Whether the target names an import or an export.
    pub fn named(&self) -> bool {
        matches!(self, Target::Import { .. } | Target::Export { .. })
    }
}

/// One outside reference of a body: the offset of its instruction from the function's start, and
/// its target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    pub offset: u32,
    pub target: Target,
}

/// A function that is only a jump: through an import's GOT slot or data word (`slot`), or direct,
/// and what it jumps to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JumpOnly {
    pub slot: bool,
    pub to: Target,
}

/// A function's body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Body {
    pub start: u64,
    pub end: u64,
    pub instructions: u32,
    /// The sha256 of the masked instructions and their inside offsets (in memory only).
    pub shape: [u8; 32],
    /// Every outside reference, in the order of the instructions.
    pub references: Vec<Reference>,
    pub jump_only: Option<JumpOnly>,
}

impl Body {
    /// Its length in bytes.
    pub fn len(&self) -> u64 {
        self.end - self.start
    }

    /// Whether it is empty (an extent of no byte reads as no body, so never).
    pub fn is_empty(&self) -> bool {
        self.start == self.end
    }

    /// Whether it is shorter than the floor, in bytes or in instructions.
    pub fn under_floor(&self) -> bool {
        self.len() < MIN_BYTES || self.instructions < MIN_INSTRUCTIONS
    }
}

/// Why an extent gives no body.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NotRead {
    /// The extent holds a PLT entry: the PLT, not a function.
    Plt,
    /// Its bytes are not all in one segment's file bytes, or one does not decode.
    Undecodable,
}

/// What a body's outside targets name: one image's account of its addresses.
pub trait Names {
    /// What is at `address`, reached by a branch (`memory` false) or a rip-relative operand
    /// (`memory` true).
    fn target(&self, address: u64, memory: bool) -> Target;
    /// Whether `address` is an import's GOT slot or a data word its relocation fills: a `jmp`
    /// through it is a tail call (decision-29 point 2).
    fn import_slot(&self, address: u64) -> bool;
}

/// What names the code of one image: its exports, imports and function starts.
pub struct Code<'a> {
    pub image: &'a Image,
}

impl<'a> Code<'a> {
    pub fn new(image: &'a Image) -> Code<'a> {
        Code { image }
    }
}

impl Names for Code<'_> {
    /// The import of a PLT entry; through memory, the import of a GOT slot or data word; an
    /// export; a function start nothing exports; through memory, a read-only C string; else data.
    fn target(&self, address: u64, memory: bool) -> Target {
        let image = self.image;
        let import = |(nid, library): &(String, Option<String>)| Target::Import {
            nid: nid.clone(),
            library: library.clone(),
        };
        if let Some(i) = image.plt().get(&address) {
            return import(i);
        }
        if memory {
            if let Some(i) = image.got().get(&address) {
                return import(i);
            }
        }
        if let Some(nids) = image.exports().get(&address) {
            return Target::Export {
                nids: nids.clone(),
                address,
            };
        }
        if image.unexported(address).is_some() {
            return Target::Function(address);
        }
        if memory {
            if let Ok(text) = strings::c_string(image.module(), address) {
                return Target::String { address, text };
            }
        }
        Target::Data(address)
    }

    fn import_slot(&self, address: u64) -> bool {
        self.image.got().contains_key(&address)
    }
}

/// The bytes of `[start, end)` in the file bytes of one segment, borrowed.
fn extent(image: &Image, start: u64, end: u64) -> Option<&[u8]> {
    let seg = image.module().segment_at(start).ok()?;
    let from = usize::try_from(start.checked_sub(seg.vaddr)?).ok()?;
    let len = usize::try_from(end.checked_sub(start)?).ok()?;
    seg.data.get(from..from.checked_add(len)?)
}

/// The body of the function `[start, end)` of the image `code` names. An extent holding a PLT
/// entry is the PLT.
pub fn read(code: &Code, start: u64, end: u64) -> Result<Body, NotRead> {
    if code.image.plt().range(start..end).next().is_some() {
        return Err(NotRead::Plt);
    }
    let bytes = extent(code.image, start, end).ok_or(NotRead::Undecodable)?;
    of_bytes(bytes, start, code)
}

/// The tag after each instruction in the shape's stream: no masked field, a target inside the
/// extent (then its offset), or one outside it.
const NO_TARGET: u8 = 0;
const INSIDE: u8 = 1;
const OUTSIDE: u8 = 2;

/// The body of the function whose bytes are `bytes`, from `start`, its targets named by `names`.
pub fn of_bytes(bytes: &[u8], start: u64, names: &dyn Names) -> Result<Body, NotRead> {
    if bytes.is_empty() {
        return Err(NotRead::Undecodable);
    }
    let end = start + bytes.len() as u64;
    let mut decoder = Decoder::with_ip(64, bytes, start, DecoderOptions::NONE);
    let mut stream: Vec<u8> = Vec::with_capacity(bytes.len() + bytes.len() / 2);
    let mut references = Vec::new();
    let mut first: Option<Instruction> = None;
    let mut instructions = 0u32;
    let mut insn = Instruction::default();
    while decoder.can_decode() {
        decoder.decode_out(&mut insn);
        if insn.is_invalid() {
            return Err(NotRead::Undecodable);
        }
        let at = usize::try_from(insn.ip() - start).map_err(|_| NotRead::Undecodable)?;
        let (masked, target) = masked(&decoder, &insn, &bytes[at..at + insn.len()]);
        stream.push(u8::try_from(masked.len()).unwrap_or(u8::MAX));
        stream.extend_from_slice(&masked);
        match target {
            None => stream.push(NO_TARGET),
            Some((t, _)) if (start..end).contains(&t) => {
                stream.push(INSIDE);
                stream.extend_from_slice(&((t - start) as u32).to_le_bytes());
            }
            Some((t, memory)) => {
                stream.push(OUTSIDE);
                references.push(Reference {
                    offset: at as u32,
                    target: names.target(t, memory),
                });
            }
        }
        if instructions == 0 {
            first = Some(insn);
        }
        instructions += 1;
    }
    let jump_only = first
        .filter(|_| instructions == 1)
        .and_then(|i| jump_only(names, &i, start, end));
    Ok(Body {
        start,
        end,
        instructions,
        shape: digest(&stream),
        references,
        jump_only,
    })
}

/// The instruction's `bytes` with its near branch's displacement (iced's immediate of it) or its
/// rip-relative operand's displacement set to zero, and that field's target, `true` for a memory
/// operand. An instruction has at most one of the two.
fn masked(decoder: &Decoder, insn: &Instruction, bytes: &[u8]) -> (Vec<u8>, Option<(u64, bool)>) {
    let mut out = bytes.to_vec();
    let offsets = decoder.get_constant_offsets(insn);
    let mut zero = |at: usize, size: usize| {
        if let Some(field) = out.get_mut(at..at + size) {
            field.fill(0);
        }
    };
    let target = if is_near_branch(insn) {
        zero(offsets.immediate_offset(), offsets.immediate_size());
        Some((insn.near_branch_target(), false))
    } else if insn.is_ip_rel_memory_operand() {
        zero(offsets.displacement_offset(), offsets.displacement_size());
        Some((insn.ip_rel_memory_address(), true))
    } else {
        None
    };
    (out, target)
}

/// Whether the instruction's operand is a near branch target (`jmp`, `jcc`, `call`, `loop`,
/// `jrcxz`, `xbegin`).
fn is_near_branch(insn: &Instruction) -> bool {
    (0..insn.op_count()).any(|n| {
        matches!(
            insn.op_kind(n),
            OpKind::NearBranch16 | OpKind::NearBranch32 | OpKind::NearBranch64
        )
    })
}

/// What the single instruction `insn` of `[start, end)` jumps to, where it is only a jump: a
/// direct `jmp` out of the extent, or one through an import's slot.
fn jump_only(names: &dyn Names, insn: &Instruction, start: u64, end: u64) -> Option<JumpOnly> {
    match form::flow(insn) {
        Flow::Jump(t) if !(start..end).contains(&t) => Some(JumpOnly {
            slot: false,
            to: names.target(t, false),
        }),
        Flow::IndirectJump if insn.is_ip_rel_memory_operand() => {
            let slot = insn.ip_rel_memory_address();
            names.import_slot(slot).then(|| JumpOnly {
                slot: true,
                to: names.target(slot, true),
            })
        }
        _ => None,
    }
}

/// The sha256 of `stream`, as bytes.
fn digest(stream: &[u8]) -> [u8; 32] {
    let hex = atlas_shared::sha256(stream);
    let mut out = [0u8; 32];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap_or(0);
    }
    out
}
