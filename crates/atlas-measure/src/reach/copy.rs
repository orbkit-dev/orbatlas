// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The moves of a function that take a value from one place in memory to another unchanged
//! (atl-107.87), and which of them are the copy of one object. A compiler copies a structure so: in
//! one straight run of code, a load and a store for each piece, every piece as far from the copy as
//! it is from the original.
//!
//! [`moves`] pairs each store with the load of its value from the instructions alone. What the
//! places are to an argument is the reading's ([`super::walk`]), and what they are to the image's
//! data the one of its indexed accesses; [`made`] says which moves are the pieces of one copy, and
//! [`joined`] which pieces at one distance make one without a gap.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use atlas_format::reach::Direction;
use iced_x86::{
    FlowControl, Instruction, InstructionInfoFactory, MemorySize, Mnemonic, OpAccess, OpKind,
    Register,
};

/// The widest a single field is: a wider piece was made for an object.
pub const FIELD: u64 = 8;

/// What the address of a memory operand is counted from: the run of code, and its two registers
/// with how often the run wrote each before, and the scale. Two operands of one origin are as far
/// apart as their displacements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Origin {
    run: u64,
    base: (usize, u32),
    index: (usize, u32),
    scale: u32,
}

/// A memory operand of a move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct End {
    /// The instruction.
    pub at: u64,
    pub origin: Origin,
    pub displacement: i64,
}

/// A value loaded and stored as it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Move {
    pub from: End,
    pub to: End,
    pub width: u64,
}

/// Whether `i` moves its second operand to its first whole, and nothing else. A load may widen it:
/// the store then writes the bytes loaded.
fn is_plain(i: &Instruction, load: bool) -> bool {
    use Mnemonic as M;
    i.op_count() == 2
        && matches!(
            i.mnemonic(),
            M::Mov
                | M::Movaps
                | M::Movups
                | M::Movapd
                | M::Movupd
                | M::Movdqa
                | M::Movdqu
                | M::Movd
                | M::Movq
                | M::Movss
                | M::Movsd
                | M::Movlps
                | M::Movlpd
                | M::Vmovaps
                | M::Vmovups
                | M::Vmovapd
                | M::Vmovupd
                | M::Vmovdqa
                | M::Vmovdqu
                | M::Vmovd
                | M::Vmovq
                | M::Vmovss
                | M::Vmovsd
                | M::Vmovlps
                | M::Vmovlpd
        )
        || load && i.op_count() == 2 && matches!(i.mnemonic(), M::Movzx | M::Movsx | M::Movsxd)
}

/// A general or a vector register, whichever part of it `r` names; none for one that holds the
/// second byte of another.
fn whole(r: Register) -> Option<Register> {
    let second = matches!(r, Register::AH | Register::BH | Register::CH | Register::DH);
    ((r.is_gpr() || r.is_vector_register()) && !second).then(|| r.full_register())
}

/// Every move of `body`, a function's instructions by address.
pub fn moves(body: &BTreeMap<u64, Instruction>) -> Vec<Move> {
    let entered: BTreeSet<u64> = body
        .values()
        .map(|i| i.near_branch_target())
        .filter(|to| *to != 0)
        .collect();
    let mut info = InstructionInfoFactory::new();
    let mut out = Vec::new();
    let mut run = None;
    let mut written: HashMap<usize, u32> = HashMap::new();
    // What a register holds as it was loaded.
    let mut loaded: HashMap<Register, (End, u64)> = HashMap::new();
    for (at, i) in body {
        if run.is_none() || entered.contains(at) {
            run = Some(*at);
            written.clear();
            loaded.clear();
        }
        let end = || {
            let part = |r: Register| match r {
                Register::None => Some((usize::MAX, 0)),
                r if r.is_gpr64() => {
                    Some((r.number(), written.get(&r.number()).copied().unwrap_or(0)))
                }
                _ => None,
            };
            if matches!(i.memory_segment(), Register::FS | Register::GS)
                || i.memory_size() == MemorySize::Unknown
            {
                return None;
            }
            let displacement = i.memory_displacement64() as i64;
            let (base, index) = if i.is_ip_rel_memory_operand() {
                ((usize::MAX, 0), (usize::MAX, 0))
            } else {
                (part(i.memory_base())?, part(i.memory_index())?)
            };
            let origin = Origin {
                run: run?,
                base,
                index,
                scale: i.memory_index_scale(),
            };
            Some(End {
                at: *at,
                origin,
                displacement,
            })
        };
        let width = i.memory_size().size() as u64;
        let (a, b) = (i.op0_kind(), i.op1_kind());
        let mut load = None;
        if a == OpKind::Memory && b == OpKind::Register && is_plain(i, false) {
            let held = whole(i.op1_register()).and_then(|r| loaded.get(&r));
            if let Some((from, _)) = held.filter(|(_, w)| *w == width) {
                out.extend(end().map(|to| Move {
                    from: *from,
                    to,
                    width,
                }));
            }
        } else if a == OpKind::Register && b == OpKind::Memory && is_plain(i, true) {
            // One that leaves part of the register as it was moves no less.
            load = whole(i.op0_register()).zip(end().map(|e| (e, width)));
        }
        for used in info.info(i).used_registers() {
            if matches!(
                used.access(),
                OpAccess::Read | OpAccess::CondRead | OpAccess::None | OpAccess::NoMemAccess
            ) {
                continue;
            }
            let r = used.register().full_register();
            loaded.remove(&r);
            if r.is_gpr() {
                *written.entry(r.number()).or_default() += 1;
            }
        }
        loaded.extend(load);
        if i.flow_control() != FlowControl::Next {
            run = None;
        }
    }
    out
}

/// A piece of a copy at `offset` of an argument, `width` bytes, by the argument's instruction `at`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Piece {
    pub offset: i64,
    pub width: u64,
    pub at: u64,
}

/// Where `pieces`, all at one distance from one object, are its copy: where it starts, how long it
/// is, and its instructions by offset. None where a gap is between two of them, whatever stands in
/// front of it; nor where every piece is as narrow as a field, which one field after the other
/// moved by hand looks like too.
pub fn joined(mut pieces: Vec<Piece>) -> Option<(i64, u64, Vec<u64>)> {
    pieces.sort_unstable();
    // The same bytes moved again are no other piece.
    pieces.dedup_by_key(|p| (p.offset, p.width));
    let start = pieces.first()?.offset;
    let mut end = start;
    for p in &pieces {
        if p.offset > end {
            return None;
        }
        end = end.max(p.offset.checked_add_unsigned(p.width)?);
    }
    pieces.iter().any(|p| p.width > FIELD).then(|| {
        let at = pieces.iter().map(|p| p.at).collect();
        (start, end.abs_diff(start), at)
    })
}

/// A copy of one object that moves make: of the object `of`, whose bytes are read or written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Made<K> {
    pub of: K,
    pub direction: Direction,
    pub offset: i64,
    pub bytes: u64,
    /// The instruction of each piece at this end, by its offset.
    pub at: Vec<u64>,
}

/// The copies `moves` make of the objects `place` puts their ends in, each end at an offset of one:
/// the moves whose place in the object is one distance from their place at the other end, all
/// counted from one origin there. ⚠ Two ends of an object at an index are at the same index only
/// where `place` says one object of them.
pub fn made<K: Ord + Clone>(
    moves: &[Move],
    place: impl Fn(&End) -> Option<(K, i64)>,
) -> Vec<Made<K>> {
    let mut found: BTreeMap<_, Vec<Piece>> = BTreeMap::new();
    for m in moves {
        for (direction, end, other) in [
            (Direction::Read, m.from, m.to),
            (Direction::Write, m.to, m.from),
        ] {
            let Some((of, offset)) = place(&end) else {
                continue;
            };
            let apart = offset.wrapping_sub(other.displacement);
            let piece = Piece {
                offset,
                width: m.width,
                at: end.at,
            };
            let object = (of, direction, other.origin, apart);
            found.entry(object).or_default().push(piece);
        }
    }
    let copies = found.into_iter().filter_map(|(object, pieces)| {
        let (of, direction, ..) = object;
        let (offset, bytes, at) = joined(pieces)?;
        Some(Made {
            of,
            direction,
            offset,
            bytes,
            at,
        })
    });
    copies.collect()
}
