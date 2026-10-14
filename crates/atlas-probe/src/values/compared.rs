// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The constants a caller compares a callee's result with (ATL-86): read along the path after the
//! call site, the result held in `rax` and in every register it is moved into, until the result
//! and every copy of it are overwritten, a call takes them, or the function returns. A
//! `cmp` of a copy with an immediate, a `test` of one with itself, and an `add`, `sub`, `inc` or
//! `dec` of one whose flags a conditional jump reads are each a compare, with the jump that
//! uses it.
//!
//! ⚠ What it assumes: the path is the way the code went (the caller chose it at each branch). A
//! compare says which constant the result equals when the compare's zero flag is set; what an
//! ordering condition (`jl`, `ja`) makes of it is the jump's, kept beside it, not read here. A
//! table the result indexes (a switch's jump table, or an array) is not followed.

use super::{Cond, Reg, Step};

/// A conditional jump that reads a compare's flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Branch {
    /// The jump's module address.
    pub at: u64,
    pub cond: Cond,
    pub target: u64,
}

/// One compare of the result with a constant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Compared {
    /// The module address of the comparing instruction (`cmp`, `test`, `add`, `sub`, `inc`,
    /// `dec`).
    pub at: u64,
    /// The register compared as the instruction names it: `eax`, `al`, or a copy (`ecx`).
    pub reg: Reg,
    /// The constant the result equals when the compare's zero flag is set, the low `reg.bits`
    /// bits, zero above: `cmp eax, 1` gives 1, `test eax, eax` 0, `dec eax` 1.
    pub value: u64,
    /// `value` read as a signed integer of `reg.bits` bits (`cmp eax, -1` gives -1).
    pub signed: i64,
    /// What `add`, `sub`, `inc` and `dec` before this compare took off the result in the register
    /// compared, the low `reg.bits` bits: 0 when the register holds the result as it was returned.
    /// `dec eax; cmp eax, 4` compares with 5, `offset` 1.
    pub offset: u64,
    /// The conditional jump that reads this compare's flags, where the next instruction after it
    /// that reads or writes the flags is one.
    pub jcc: Option<Branch>,
}

/// Where reading the result stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum End {
    /// The instruction that overwrote the last register holding the result.
    Overwritten { at: u64 },
    /// A call, which takes the result with it.
    Call { at: u64 },
    /// A switch: an indirect jump, or a memory operand or `lea` indexed by the result
    /// (`[rcx + rax*4]`), as a switch reads its jump table. An array the result indexes ends it
    /// the same way: the two are not told apart here.
    Switch { at: u64 },
    /// A `ret`: the result, or what is left of it, is passed to the function's own caller.
    Returned { at: u64 },
    /// The path ran out with the result still held.
    PathEnds,
}

/// Every compare of the result on a path, in path order, and where reading stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Compares {
    pub compared: Vec<Compared>,
    pub end: End,
}

/// The constants the result of a call is compared with on `after`: the instructions after the
/// call site, in the order the code runs them, the result in `rax` as the first one runs.
pub fn compared_constants(after: &[Step]) -> Compares {
    let _ = after;
    todo!("contract atl-86b")
}
