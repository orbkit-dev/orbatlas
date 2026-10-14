// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The constant one return path leaves in `rax` (ATL-86): read along the path from the function's
//! entry to its `ret`, each general register held as a constant where the path's own instructions
//! put one there, or unknown with the reason. What the return is, is `rax` at the `ret`.
//!
//! ⚠ What it assumes: the path is the way the code went (the caller chose it at each branch); a
//! register the path does not write holds what the function was entered with, which is not known;
//! a call leaves every caller-saved register as the callee chose (SysV), and keeps the others.
//! Memory is never followed: a value read from it is unknown, whatever was stored there before.

use super::Step;

/// The constant a return path leaves in `rax`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Returned {
    /// The module address of the last instruction on the path that wrote `rax` (any part of it).
    pub at: u64,
    /// The width that instruction wrote, as written: 8, 16, 32 or 64 (`mov al, 1` 8, `mov eax, 1`
    /// 32, `mov rax, 1` 64).
    pub bits: u8,
    /// `rax`'s low `bits` bits at the `ret`, zero above.
    pub value: u64,
    /// `value` read as a signed integer of `bits` bits (`or eax, -1` gives -1).
    pub signed: i64,
    /// All 64 bits of `rax`, where the path set every one of them: a 32-bit write zeroes the upper
    /// half, so `mov eax, -1` gives `Some(0xffff_ffff)`; a narrower write keeps the bits above it,
    /// so `mov al, 1` gives `None` unless the path set the rest before.
    pub rax: Option<u64>,
}

/// Why a return path leaves no constant in `rax`, with the address of the instruction the reason
/// is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NoConstant {
    /// The path has no `ret`.
    NoRet,
    /// `rax` holds, or was copied from, a value the path did not set: what the function was
    /// entered with (an argument, or what its caller left).
    Entry,
    /// A call wrote it: what the callee returned, or left in a caller-saved register.
    Call { at: u64 },
    /// An instruction read it from memory.
    Load { at: u64 },
    /// A `lea` of an address in the image (`lea rax, [rip + x]`): an address, not a constant.
    Address { at: u64 },
    /// An instruction computed it from a value that is not known (`add eax, 1` where `eax` is
    /// not, `lea eax, [rdi + 1]`).
    Computed { at: u64 },
    /// An instruction the form does not follow ([`super::Op::Other`]) wrote it.
    Other { at: u64 },
}

/// The constant `path` leaves in `rax` at its first `ret`, or why there is none. `path` is the
/// instructions in the order the code runs them, from the function's entry; the instructions
/// after the first `ret` are not read.
pub fn returned_constant(path: &[Step]) -> Result<Returned, NoConstant> {
    let _ = path;
    todo!("contract atl-86a")
}
