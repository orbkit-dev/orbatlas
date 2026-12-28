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
//!   which is part of the shape; outside it, a [`Reference`] whose [`Target`] (atlas-format's, the
//!   identity kind's) says what the image names there ([`Names::target`]): an import (its PLT
//!   entry, or its GOT slot or a data word its relocation fills), an export of the image (every NID
//!   exported at the address), a function start nothing exports, a read-only C string (atlas-image's
//!   [`Strings::c_string`], the one reader of an image's strings), or any other address. A string's
//!   text is kept beside the body ([`Body::strings`]), in memory only, to be compared by content;
//!   it is never written (decision-31 point 4).
//! - **The shape** is the sha256 of the masked instructions and their inside offsets: two bodies
//!   with one shape are the same instructions. It stays in memory, never in measured/: a hash of a
//!   short body can be enumerated back into its code (the plan's section 6).
//! - **Only a jump** ([`Body::jump_only`]): one instruction, a direct `jmp` out of the extent
//!   ([`form::flow`]'s `Flow::Jump`) to a function start, an export or an import, or a `jmp` through an import's GOT slot or data word, which
//!   leaves the function as a jump to its PLT entry does (decision-29 point 2). A `jmp` through a
//!   register or any other memory is not.
//! - **The floor** (atlas-format's [`MIN_BYTES`] and [`MIN_INSTRUCTIONS`], decision-31 point 2): a
//!   body shorter in either is read, and its class known, but it is not listed.
//!
//! ⚠ The extent's bytes are borrowed from the segment, never copied: `decode_extent` copies the
//! segment's rest for each function, and an image is read whole here (as `kernel::sites::function`
//! reads one, for the same reason).

use std::collections::BTreeMap;

use atlas_format::identity::{at_floor, Address};
pub use atlas_format::identity::{Target, MIN_BYTES, MIN_INSTRUCTIONS};
use atlas_image::image::Image;
use atlas_image::strings::Strings;
use atlas_probe::values::form::{self, Flow};
use iced_x86::{Decoder, DecoderOptions, Instruction, OpKind};

/// One outside reference of a body: the offset of its instruction from the function's start, and
/// its target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    pub offset: u32,
    pub target: Target,
}

/// A function's body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Body {
    pub start: u64,
    pub end: u64,
    pub instructions: u64,
    /// The sha256 of the masked instructions and their inside offsets (in memory only).
    pub shape: [u8; 32],
    /// Every outside reference, in the order of the instructions.
    pub references: Vec<Reference>,
    /// The text of each string a reference names, by its address (in memory only, never written).
    pub strings: BTreeMap<u64, String>,
    /// Where the function goes, when it is only a jump.
    pub jump_only: Option<Target>,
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
        !at_floor(self.len(), self.instructions)
    }

    /// The text of the string `target` names, where it is one.
    pub fn text(&self, target: &Target) -> Option<&str> {
        match target {
            Target::String(a) => self.strings.get(&a.0).map(String::as_str),
            _ => None,
        }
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
    /// (`memory` true), and a string's text where it is one.
    fn target(&self, address: u64, memory: bool) -> (Target, Option<String>);
    /// Whether `address` is an import's GOT slot or a data word its relocation fills: a `jmp`
    /// through it is a tail call (decision-29 point 2).
    fn import_slot(&self, address: u64) -> bool;
}

/// What names the code of one image: its exports, imports and function starts.
pub struct Code<'a> {
    pub image: &'a Image,
    strings: Strings<'a>,
}

impl<'a> Code<'a> {
    pub fn new(image: &'a Image) -> Code<'a> {
        Code {
            image,
            strings: Strings::of(image),
        }
    }
}

impl Names for Code<'_> {
    /// The import of a PLT entry; through memory, the import of a GOT slot or data word; an
    /// export; a function start nothing exports; through memory, a read-only C string; else data.
    fn target(&self, address: u64, memory: bool) -> (Target, Option<String>) {
        let image = self.image;
        let import = |(nid, library): &(String, Option<String>)| Target::Import {
            nid: nid.clone(),
            library: library.clone(),
        };
        if let Some(i) = image.plt().get(&address) {
            return (import(i), None);
        }
        if memory {
            if let Some(i) = image.got().get(&address) {
                return (import(i), None);
            }
        }
        if let Some(nids) = image.exports().get(&address) {
            let target = Target::Export {
                nids: nids.clone(),
                address: Address(address),
            };
            return (target, None);
        }
        if image.unexported(address).is_some() {
            return (Target::Function(Address(address)), None);
        }
        if memory {
            if let Ok(text) = self.strings.c_string(address) {
                return (Target::String(Address(address)), Some(text));
            }
        }
        (Target::Data(Address(address)), None)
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
    let mut strings = BTreeMap::new();
    let mut first: Option<Instruction> = None;
    let mut instructions = 0u64;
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
                let (target, text) = names.target(t, memory);
                if let Some(text) = text {
                    strings.insert(t, text);
                }
                references.push(Reference {
                    offset: at as u32,
                    target,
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
        strings,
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
/// direct `jmp` out of the extent to a function, an export or an import (a jump to any other
/// address goes nowhere the image names), or one through an import's slot.
fn jump_only(names: &dyn Names, insn: &Instruction, start: u64, end: u64) -> Option<Target> {
    match form::flow(insn) {
        Flow::Jump(t) if !(start..end).contains(&t) => {
            Some(names.target(t, false).0).filter(|to| {
                matches!(
                    to,
                    Target::Function(_) | Target::Export { .. } | Target::Import { .. }
                )
            })
        }
        Flow::IndirectJump if insn.is_ip_rel_memory_operand() => {
            let slot = insn.ip_rel_memory_address();
            names.import_slot(slot).then(|| names.target(slot, true).0)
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
