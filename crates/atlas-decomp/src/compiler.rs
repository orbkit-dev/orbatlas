// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Code the compiler inserted, recognised by its exact pattern and folded in the C (ATL-24): the
//! stack protector. The C is a reading aid (ps4-abi decision-25), so the fold is display only: the
//! C keeps every line, and the fold says which it hides and the one line shown in their place.
//!
//! The pattern is decided on facts, never on the C's text, so a person's names do not move it:
//!
//! - the guard is the object whose NID is `__stack_chk_guard`'s, at the address the image exports it
//!   at or through the data words its import's relocations fill;
//! - at entry, before any branch or call, the guard is read and stored to one slot of the frame,
//!   `[rbp-…]` (the slot is the instruction's, and decomp's offset of it is the frame pointer's);
//! - before every return, the guard is read again and compared with that slot, the slot touched by
//!   nothing else, and the branch taken on a difference calls the function whose NID is
//!   `__stack_chk_fail`'s, followed by `ud2`.
//!
//! Any deviation (another global, a return with no compare, the slot read or written elsewhere, the
//! guard read for anything else, a frame without a frame pointer) folds nothing. The C's lines are
//! then held to the instructions: a line folds only where every instruction it prints is the
//! protector's, and every line printing one of them must fold, or nothing does. One line besides:
//! where decomp can tell no pointer reaches the slot (no local's address escapes, or the one that
//! does has a type that ends below it), it keeps the canary as a value of no storage, the slot's
//! store and read printed nowhere, and prints `value = guard;` at the function's entry, which is no
//! instruction's.

use std::collections::{BTreeMap, BTreeSet};

use atlas_choices::annotations::Storage;
use atlas_image::image::Image;
use iced_x86::{
    FlowControl, Instruction, InstructionInfoFactory, Mnemonic, OpAccess, OpKind, Register,
};

use crate::c::{CLine, CToken, Pseudo};
use crate::decomp::TokenKind;
use crate::listing::{decode_range, direct_target, LIMIT};
use crate::objects::Exported;

/// The NID of the stack protector's guard, `__stack_chk_guard`.
pub fn guard_nid() -> String {
    atlas_shared::nid("__stack_chk_guard")
}

/// The NID of the function a failed compare calls, `__stack_chk_fail`.
pub fn fail_nid() -> String {
    atlas_shared::nid("__stack_chk_fail")
}

/// What the frame's locals label the canary's slot.
pub const CANARY: &str = "canary (compiler)";

/// What a fold of it is, as a person reads it beside a measured access to the guard.
pub const STACK_PROTECTOR: &str = "stack protector";

/// Where an image keeps the guard, by its NID.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Guard {
    /// The guard itself, where the image exports it.
    pub at: BTreeSet<u64>,
    /// The data words holding its address, where the image imports it: the GOT slots a load reads
    /// it through.
    pub through: BTreeSet<u64>,
}

impl Guard {
    /// The guard of `image`, whose data objects are `exported` ([`crate::objects::exported`]).
    pub fn of(image: &Image, exported: &[Exported]) -> Guard {
        let nid = guard_nid();
        Guard {
            at: exported
                .iter()
                .filter(|o| o.nids.contains(&nid))
                .map(|o| o.address)
                .collect(),
            through: image
                .got()
                .iter()
                .filter(|(_, (n, _))| *n == nid)
                .map(|(w, _)| *w)
                .collect(),
        }
    }

    fn is_empty(&self) -> bool {
        self.at.is_empty() && self.through.is_empty()
    }
}

/// One function's stack protector, as its instructions show it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackProtector {
    /// The canary's slot as the instructions address it: `rbp-0x10`.
    pub slot: String,
    /// The same slot as decomp keeps a local: its offset from the stack pointer at entry.
    pub offset: i64,
    /// Every instruction of it: the guard read and stored at entry, each compare and its branch,
    /// each failing call and its `ud2`.
    pub instructions: BTreeSet<u64>,
    /// Those of them that read the guard.
    pub reads: BTreeSet<u64>,
}

/// The stack protector of the function at `address` of `image`, by [the pattern](self); `None`
/// where it has none, or one that deviates from it in anything.
pub fn stack_protector(image: &Image, address: u64, guard: &Guard) -> Option<StackProtector> {
    if guard.is_empty() {
        return None;
    }
    let insns = match image.unexported(address) {
        Some((end, _)) => decode_range(image, address, end).ok()?,
        None => image.decode(address, LIMIT).ok()?,
    };
    let fails = fail_nid();
    let calls_fail = |insn: &Instruction| {
        if insn.mnemonic() != Mnemonic::Call {
            return false;
        }
        if let Some(t) = direct_target(insn) {
            return image.plt().get(&t).is_some_and(|(n, _)| *n == fails)
                || image.exports().get(&t).is_some_and(|n| n.contains(&fails));
        }
        insn.op0_kind() == OpKind::Memory
            && insn.is_ip_rel_memory_operand()
            && image
                .got()
                .get(&insn.ip_rel_memory_address())
                .is_some_and(|(n, _)| *n == fails)
    };
    detect(&insns, guard, &calls_fail)
}

/// The registers a call may leave changed (System V AMD64).
const CLOBBERED: [Register; 9] = [
    Register::RAX,
    Register::RCX,
    Register::RDX,
    Register::RSI,
    Register::RDI,
    Register::R8,
    Register::R9,
    Register::R10,
    Register::R11,
];

/// A 64-bit general-purpose register an operand names, as its full register.
fn reg64(insn: &Instruction, op: u32) -> Option<Register> {
    (insn.op_kind(op) == OpKind::Register)
        .then(|| insn.op_register(op))
        .filter(|r| r.is_gpr64())
}

/// The registers `insn` writes, calls' clobbers among them.
pub(crate) fn written(f: &mut InstructionInfoFactory, insn: &Instruction) -> BTreeSet<Register> {
    let mut out: BTreeSet<Register> = f
        .info(insn)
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
        .collect();
    if insn.mnemonic() == Mnemonic::Call {
        out.extend(CLOBBERED);
    }
    out
}

/// The registers `insn` reads, memory operands' among them.
fn read(f: &mut InstructionInfoFactory, insn: &Instruction) -> BTreeSet<Register> {
    f.info(insn)
        .used_registers()
        .iter()
        .filter(|u| {
            matches!(
                u.access(),
                OpAccess::Read | OpAccess::CondRead | OpAccess::ReadWrite | OpAccess::ReadCondWrite
            )
        })
        .map(|u| u.register().full_register())
        .collect()
}

/// The rip-relative address `insn` names, where it names one.
pub(crate) fn rip(insn: &Instruction) -> Option<u64> {
    (0..insn.op_count())
        .any(|i| insn.op_kind(i) == OpKind::Memory)
        .then_some(())
        .filter(|_| insn.is_ip_rel_memory_operand())
        .map(|_| insn.ip_rel_memory_address())
}

/// `[rbp+d]`'s displacement, where operand `op` is that memory and nothing else (no index).
fn frame_slot(insn: &Instruction, op: u32) -> Option<i64> {
    (insn.op_kind(op) == OpKind::Memory
        && insn.memory_base() == Register::RBP
        && insn.memory_index() == Register::None)
        .then(|| insn.memory_displacement64() as i64)
}

/// The register `insn` loads the guard's address into: `lea r, [guard]`, or `mov r, [slot]` of a
/// word holding it.
fn loads_address(insn: &Instruction, guard: &Guard) -> Option<Register> {
    let r = reg64(insn, 0)?;
    let at = rip(insn)?;
    match insn.mnemonic() {
        Mnemonic::Lea if guard.at.contains(&at) => Some(r),
        Mnemonic::Mov if guard.through.contains(&at) => Some(r),
        _ => None,
    }
}

/// The register `insn` loads the guard into, and the register holding its address it reads it
/// through (`None` for a read of the exported guard itself): `mov r, [guard]` or `mov r, [a]`.
fn loads_guard(
    insn: &Instruction,
    guard: &Guard,
    holds_address: &dyn Fn(Register) -> bool,
) -> Option<(Register, Option<Register>)> {
    if insn.mnemonic() != Mnemonic::Mov || insn.op_kind(1) != OpKind::Memory {
        return None;
    }
    let r = reg64(insn, 0)?;
    if insn.memory_size().size() != 8 {
        return None;
    }
    if let Some(at) = rip(insn) {
        return guard.at.contains(&at).then_some((r, None));
    }
    let base = insn.memory_base();
    (insn.memory_index() == Register::None
        && insn.memory_displacement64() == 0
        && base.is_gpr64()
        && holds_address(base))
    .then_some((r, Some(base)))
}

/// The last instruction before `at` writing `r`, on the straight path to it: no branch, call or
/// return, and no branch target, between them. `None` where the path ends first.
fn last_write(
    insns: &[Instruction],
    into: &BTreeMap<usize, Vec<usize>>,
    info: &mut InstructionInfoFactory,
    at: usize,
    r: Register,
) -> Option<usize> {
    let mut k = at;
    loop {
        if into.contains_key(&k) {
            return None;
        }
        k = k.checked_sub(1)?;
        let x = &insns[k];
        if x.flow_control() != FlowControl::Next {
            return None;
        }
        if written(info, x).contains(&r) {
            return Some(k);
        }
    }
}

/// Whether nothing on the straight path back from `at` writes `r` (an entry's load of it holding
/// it there is then held to the whole function: [`detect`]).
fn straight_unwritten(
    insns: &[Instruction],
    into: &BTreeMap<usize, Vec<usize>>,
    at: usize,
    r: Register,
) -> bool {
    last_write(insns, into, &mut InstructionInfoFactory::new(), at, r).is_none()
}

/// One compare of the guard with the slot before a return.
#[derive(Debug, Clone)]
struct Check {
    /// The instructions of it, by index: the address reloaded, the guard read, the compare, the
    /// branch.
    parts: Vec<usize>,
    /// The guard's read.
    read: usize,
    /// The register holding the guard's address it reads through where that is the entry's.
    through_entry: Option<Register>,
    /// The failing call, by index.
    fail: usize,
    /// Where the path on equality begins, and the branch that reaches it where it is taken there
    /// (`je`).
    cont: usize,
    taken: Option<usize>,
}

/// [`stack_protector`] over a function's instructions, `calls_fail` telling a call of
/// `__stack_chk_fail`.
fn detect(
    insns: &[Instruction],
    guard: &Guard,
    calls_fail: &dyn Fn(&Instruction) -> bool,
) -> Option<StackProtector> {
    let start = insns.first()?.ip();
    let end = insns.last()?.next_ip();
    let index: BTreeMap<u64, usize> = insns.iter().enumerate().map(|(i, x)| (x.ip(), i)).collect();
    // Every branch into the function, by its target.
    let mut into: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, insn) in insns.iter().enumerate() {
        if let Some(t) = direct_target(insn).filter(|t| (start..end).contains(t)) {
            into.entry(*index.get(&t)?).or_default().push(i);
        }
    }
    let mut info = InstructionInfoFactory::new();

    // The entry: up to its first branch, call or return, the frame laid out and the canary stored.
    let (mut rsp, mut rbp) = (0i64, None::<i64>);
    let mut address: BTreeMap<Register, usize> = BTreeMap::new();
    let mut value: BTreeMap<Register, (usize, Option<usize>)> = BTreeMap::new();
    let mut store: Option<(usize, i64, usize, Option<usize>)> = None;
    let mut entry_end = 0;
    for (i, insn) in insns.iter().enumerate() {
        if insn.flow_control() != FlowControl::Next || (i > 0 && into.contains_key(&i)) {
            entry_end = i;
            break;
        }
        let writes = written(&mut info, insn);
        let frame = match insn.mnemonic() {
            Mnemonic::Push if insn.op0_kind() == OpKind::Register => {
                rsp -= 8;
                true
            }
            Mnemonic::Mov
                if reg64(insn, 0) == Some(Register::RBP)
                    && reg64(insn, 1) == Some(Register::RSP) =>
            {
                rbp = Some(rsp);
                true
            }
            Mnemonic::Sub
                if reg64(insn, 0) == Some(Register::RSP)
                    && matches!(
                        insn.op1_kind(),
                        OpKind::Immediate8to64 | OpKind::Immediate32to64
                    ) =>
            {
                rsp -= insn.immediate(1) as i64;
                true
            }
            _ => false,
        };
        // The frame is laid out by these alone; anything else moving rsp or rbp is no frame here.
        if !frame && (writes.contains(&Register::RSP) || writes.contains(&Register::RBP)) {
            return None;
        }
        let def = loads_address(insn, guard);
        let load = loads_guard(insn, guard, &|r| address.contains_key(&r));
        let stored = (insn.mnemonic() == Mnemonic::Mov && insn.memory_size().size() == 8)
            .then(|| frame_slot(insn, 0))
            .flatten()
            .zip(reg64(insn, 1))
            .and_then(|(d, r)| value.get(&r).map(|v| (d, *v)));
        if let Some((d, (read, through))) = stored {
            if store.is_some() {
                return None;
            }
            store = Some((i, d, read, through));
        }
        for r in &writes {
            address.remove(r);
            value.remove(r);
        }
        if let Some(r) = def {
            address.insert(r, i);
        }
        if let Some((r, through)) = load {
            value.insert(r, (i, through.and_then(|b| address.get(&b).copied())));
        }
    }
    let (store_at, disp, entry_read, entry_def) = store?;
    let frame = rbp?;
    let offset = frame.checked_add(disp)?;
    let slot = (disp, disp + 8);
    let overlaps = |insn: &Instruction, op: u32| {
        frame_slot(insn, op).is_some_and(|d| {
            let size = (insn.memory_size().size() as i64).max(1);
            d < slot.1 && slot.0 < d + size
        })
    };
    // The entry's registers holding the guard's address, from their load.
    let entry_address: BTreeMap<Register, usize> = address
        .into_iter()
        .filter(|(_, at)| *at < entry_end)
        .collect();

    // Each compare of the guard with the slot, with its branch and its failing call.
    let mut checks: Vec<Check> = Vec::new();
    for (i, insn) in insns.iter().enumerate() {
        if insn.mnemonic() != Mnemonic::Cmp || i == 0 {
            continue;
        }
        let (r, d) = match (reg64(insn, 0), reg64(insn, 1)) {
            (Some(r), None) => (r, frame_slot(insn, 1)),
            (None, Some(r)) => (r, frame_slot(insn, 0)),
            _ => continue,
        };
        if d != Some(disp) || insn.memory_size().size() != 8 {
            continue;
        }
        // The guard's read into the compared register: the last instruction writing it, on the
        // straight path to the compare, which an instruction scheduled between does not move.
        let load = last_write(insns, &into, &mut info, i, r)?;
        let def = |b: Register| {
            last_write(insns, &into, &mut InstructionInfoFactory::new(), load, b)
                .filter(|k| loads_address(&insns[*k], guard) == Some(b))
        };
        let holds = |b: Register| def(b).is_some() || entry_address.contains_key(&b);
        let (loaded, through) = loads_guard(&insns[load], guard, &holds)?;
        if loaded != r {
            return None;
        }
        let mut parts = Vec::new();
        let mut through_entry = None;
        if let Some(b) = through {
            match def(b) {
                Some(k) => parts.push(k),
                // Nothing on the straight path writes it: the entry's load must hold still.
                None if straight_unwritten(insns, &into, load, b) => through_entry = Some(b),
                None => return None,
            }
        }
        parts.extend([load, i, i + 1]);
        let branch = insns.get(i + 1)?;
        let target = direct_target(branch).and_then(|t| index.get(&t).copied());
        let (fail, cont, taken) = match (branch.mnemonic(), target) {
            (Mnemonic::Jne, Some(t)) => (t, i + 2, None),
            (Mnemonic::Je, Some(t)) => (i + 2, t, Some(i + 1)),
            _ => return None,
        };
        checks.push(Check {
            parts,
            read: load,
            through_entry,
            fail,
            cont,
            taken,
        });
    }
    if checks.is_empty() {
        return None;
    }

    // Each failing branch calls __stack_chk_fail, then `ud2`; nothing falls or branches into it
    // but the compares.
    let mut fails = BTreeSet::new();
    for c in &checks {
        let (call, trap) = (insns.get(c.fail)?, insns.get(c.fail + 1)?);
        if !calls_fail(call) || trap.mnemonic() != Mnemonic::Ud2 {
            return None;
        }
        if into.contains_key(&(c.fail + 1)) {
            return None;
        }
        let from_checks = |b: &usize| {
            checks
                .iter()
                .any(|k| k.taken.is_none() && k.parts.last() == Some(b))
        };
        if into
            .get(&c.fail)
            .is_some_and(|bs| !bs.iter().all(from_checks))
        {
            return None;
        }
        let before = c.fail.checked_sub(1).map(|k| &insns[k]);
        let falls_in = before.is_some_and(|b| {
            matches!(b.flow_control(), FlowControl::Next | FlowControl::Call)
                || (b.flow_control() == FlowControl::ConditionalBranch
                    && c.taken != Some(c.fail - 1))
        });
        if falls_in {
            return None;
        }
        fails.insert(c.fail);
    }
    // No other call of __stack_chk_fail.
    if insns
        .iter()
        .enumerate()
        .any(|(i, x)| calls_fail(x) && !fails.contains(&i))
    {
        return None;
    }

    // Every return is reached only from a compare's equal path, straight and with no call.
    let mut exits: Vec<(usize, usize)> = Vec::new();
    for (e, insn) in insns.iter().enumerate() {
        let leaves = match insn.flow_control() {
            FlowControl::Return => true,
            FlowControl::UnconditionalBranch => {
                direct_target(insn).is_none_or(|t| !(start..end).contains(&t))
            }
            FlowControl::IndirectBranch => return None,
            _ => false,
        };
        if !leaves {
            continue;
        }
        let guarded = checks.iter().find(|c| {
            c.cont <= e
                && (c.cont..e).all(|k| insns[k].flow_control() == FlowControl::Next)
                && (c.cont..=e).all(|k| match into.get(&k) {
                    None => true,
                    Some(bs) => k == c.cont && c.taken.is_some_and(|t| bs == &vec![t]),
                })
        });
        match guarded {
            Some(c) => exits.push((c.cont, e)),
            None => return None,
        }
    }
    // And every compare leads to one.
    if checks
        .iter()
        .any(|c| !exits.iter().any(|(s, _)| *s == c.cont))
    {
        return None;
    }
    let in_exit = |k: usize| exits.iter().any(|(s, e)| (*s..=*e).contains(&k));
    let in_fail = |k: usize| fails.iter().any(|f| k == *f || k == f + 1);

    let mut parts: BTreeSet<usize> = [store_at, entry_read].into_iter().collect();
    parts.extend(entry_def);
    for c in &checks {
        parts.extend(c.parts.iter().copied());
    }
    parts.extend(fails.iter().flat_map(|f| [*f, f + 1]));
    // An entry register a compare reads the address through holds it from its load to every
    // compare: nothing writes it in between, a call where a call may change it.
    for (r, def) in checks.iter().filter_map(|c| {
        let r = c.through_entry?;
        Some((r, *entry_address.get(&r)?))
    }) {
        parts.insert(def);
        let changed = insns.iter().enumerate().any(|(k, x)| {
            k > def && !in_exit(k) && !in_fail(k) && written(&mut info, x).contains(&r)
        });
        if changed {
            return None;
        }
    }
    // The slot is touched by the store and the compares alone, and the guard read by them alone.
    let through: BTreeMap<Register, usize> = checks
        .iter()
        .filter_map(|c| {
            let r = c.through_entry?;
            Some((r, *entry_address.get(&r)?))
        })
        .collect();
    for (k, x) in insns.iter().enumerate() {
        if parts.contains(&k) {
            continue;
        }
        if (0..x.op_count()).any(|op| overlaps(x, op))
            || (x.mnemonic() == Mnemonic::Lea
                && frame_slot(x, 1).is_some_and(|d| d >= slot.0 && d < slot.1))
        {
            return None;
        }
        if rip(x).is_some_and(|a| guard.at.contains(&a) || guard.through.contains(&a)) {
            return None;
        }
        if !in_exit(k)
            && read(&mut info, x)
                .iter()
                .any(|r| through.get(r).is_some_and(|def| k > *def))
        {
            return None;
        }
    }
    let reads: BTreeSet<u64> = std::iter::once(entry_read)
        .chain(checks.iter().map(|c| c.read))
        .map(|k| insns[k].ip())
        .collect();
    Some(StackProtector {
        slot: if disp < 0 {
            format!("rbp-{:#x}", disp.unsigned_abs())
        } else {
            format!("rbp+{disp:#x}")
        },
        offset,
        instructions: parts.iter().map(|k| insns[*k].ip()).collect(),
        reads,
    })
}

// --- the fold in the C ---------------------------------------------------------------------------

/// Compiler-inserted code the C shows folded into one line (ATL-24): display only, the C keeping
/// every line.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Fold {
    /// What the compiler inserted: [`STACK_PROTECTOR`].
    pub what: String,
    /// The line shown in their place, at line `at`, indented as that line, with the addresses of
    /// every line it hides: what ties it to the listing.
    pub line: CLine,
    pub at: usize,
    /// The lines it hides, ascending.
    pub hidden: Vec<usize>,
    /// The lines shown `by` characters less indented while folded: the body of the compare that
    /// guarded them.
    pub dedent: Vec<usize>,
    pub by: usize,
    /// The canary's slot as decomp keeps the local, and what the frame's locals label it.
    #[serde(with = "crate::wire::storage")]
    pub slot: Storage,
    pub role: String,
}

/// Whether `t` is spacing.
fn blank(t: &CToken) -> bool {
    t.kind == TokenKind::Syntax && t.text.trim().is_empty()
}

/// The tokens of `line` that are not spacing.
fn solid(line: &CLine) -> Vec<&CToken> {
    line.tokens.iter().filter(|t| !blank(t)).collect()
}

/// The line's indentation: its first token's, where that is spacing.
fn indent(line: &CLine) -> usize {
    line.tokens
        .first()
        .filter(|t| blank(t))
        .map_or(0, |t| t.text.len())
}

/// Whether the tokens are the guard as the C prints it: a global, or a global's part
/// (`__stack_chk_guard._0_8_`).
fn is_guard(tokens: &[&CToken]) -> bool {
    match tokens {
        [g] => g.kind == TokenKind::Global,
        // decomp prints a part as plain syntax: `_0_8_`, 8 bytes from 0.
        [g, dot, part] => {
            g.kind == TokenKind::Global
                && dot.text.trim() == "."
                && part.local.is_none()
                && !part.text.is_empty()
                && part
                    .text
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_')
        }
        _ => false,
    }
}

/// The canary as the C prints it.
#[derive(Debug, Clone, Copy)]
enum Canary<'a> {
    /// A local decomp keeps in the slot of the frame: what it prints while the slot may be aliased.
    Slot(&'a Storage),
    /// A value decomp keeps nowhere, by its name: what it makes of the slot once it can tell no
    /// pointer reaches it (a person's local typed beside it, ATL-24's regression of 2026-10-08):
    /// the store and the slot's read gone, the value read at the function's entry.
    Value(&'a str),
}

/// Whether `t` is the canary.
fn is_slot(t: &CToken, canary: Canary) -> bool {
    t.kind == TokenKind::Variable
        && match canary {
            Canary::Slot(slot) => t.local.as_ref() == Some(slot),
            Canary::Value(name) => t.local.is_none() && t.global.is_none() && t.text == name,
        }
}

/// `slot = guard;`
fn stores_guard(line: &CLine, canary: Canary) -> bool {
    let s = solid(line);
    match s.as_slice() {
        [l, eq, rest @ .., semi] => {
            is_slot(l, canary) && eq.text.trim() == "=" && semi.text.trim() == ";" && is_guard(rest)
        }
        _ => false,
    }
}

/// The canary of `lines`, where decomp keeps it as a value of no storage: the one line
/// `value = guard;` printed at the function's `entry` and no instruction else, `value` a variable
/// decomp keeps nowhere. `None` where there is no such line, or more than one.
fn kept_nowhere(lines: &[CLine], entry: u64) -> Option<(usize, &str)> {
    let mut found = lines.iter().enumerate().filter_map(|(k, l)| {
        let [v, ..] = solid(l)[..] else {
            return None;
        };
        let canary = Canary::Value(v.text.as_str());
        (l.addresses == [entry] && stores_guard(l, canary)).then_some((k, v.text.as_str()))
    });
    let one = found.next()?;
    found.next().is_none().then_some(one)
}

/// `if (guard == slot) {`, `if (slot != guard) {` and the like: the compare and nothing else.
fn compares_guard(line: &CLine, canary: Canary) -> bool {
    let s = solid(line);
    let [kw, open, inner @ .., close, brace] = s.as_slice() else {
        return false;
    };
    if kw.text.trim() != "if" || open.text.trim() != "(" || close.text.trim() != ")" {
        return false;
    }
    if brace.text.trim() != "{" {
        return false;
    }
    let op = |t: &CToken| t.kind == TokenKind::Operator && matches!(t.text.trim(), "==" | "!=");
    match inner {
        [l, o, rest @ ..] if is_slot(l, canary) && op(o) => is_guard(rest),
        [rest @ .., o, l] if is_slot(l, canary) && op(o) => is_guard(rest),
        _ => false,
    }
}

/// The line closing the block line `open` opens, by the braces of the lines after it.
fn closing(lines: &[CLine], open: usize) -> Option<usize> {
    let mut depth = 1i64;
    for (k, l) in lines.iter().enumerate().skip(open + 1) {
        for t in l.tokens.iter().filter(|t| t.kind == TokenKind::Syntax) {
            depth += t.text.matches('{').count() as i64;
            depth -= t.text.matches('}').count() as i64;
            if depth == 0 {
                return Some(k);
            }
        }
    }
    None
}

/// A line of comments alone.
fn comment_only(line: &CLine) -> bool {
    let s = solid(line);
    !s.is_empty() && s.iter().all(|t| t.kind == TokenKind::Comment) && line.addresses.is_empty()
}

/// A declaration of one local: its type, its name, `;`, and no instruction.
fn declares(line: &CLine) -> Option<&str> {
    if !line.addresses.is_empty() {
        return None;
    }
    let s = solid(line);
    let [ty @ .., name, semi] = s.as_slice() else {
        return None;
    };
    (semi.text.trim() == ";"
        && name.kind == TokenKind::Variable
        && !ty.is_empty()
        && ty
            .iter()
            .all(|t| t.kind == TokenKind::Type || t.text.trim() == "*"))
    .then_some(name.text.as_str())
}

/// The fold of `p`'s stack protector `sp`, where the C prints it as the pattern says: the store,
/// each compare's `if` and its closing brace (its body shown less indented where it is no part of
/// the protector), the failing call and what decomp makes of `ud2`, the slot's declaration, and the
/// declarations, comments and the head comment that are about them alone. The canary is the
/// slot's local, or the value decomp keeps nowhere ([`kept_nowhere`]). `None` where any line
/// prints an instruction of it beside one that is not, or the canary is used anywhere else.
pub fn fold(p: &Pseudo, sp: &StackProtector) -> Option<Fold> {
    let lines = &p.lines;
    let slot = Storage::Stack { offset: sp.offset };
    let set = &sp.instructions;
    let touches = |l: &CLine| l.addresses.iter().any(|a| set.contains(a));
    let ours = |l: &CLine| !l.addresses.is_empty() && l.addresses.iter().all(|a| set.contains(a));
    // The canary is the slot's local, or, where no line stores the guard to that, a value decomp
    // keeps nowhere: then the line storing it is the one line it prints at the entry, and the
    // instructions of the slot's store and read are printed by no line (any that prints one is
    // held to them below).
    let in_slot = Canary::Slot(&slot);
    let (canary, at_entry) = if lines.iter().any(|l| touches(l) && stores_guard(l, in_slot)) {
        (in_slot, None)
    } else {
        match kept_nowhere(lines, p.address) {
            Some((k, name)) => (Canary::Value(name), Some(k)),
            None => (in_slot, None),
        }
    };
    let touches = |k: usize| at_entry == Some(k) || touches(&lines[k]);
    let ours = |k: usize| at_entry == Some(k) || ours(&lines[k]);
    let mut hidden: BTreeSet<usize> = BTreeSet::new();
    let mut dedent = Vec::new();
    let mut by = 0;
    let mut stores = Vec::new();
    let mut compares = 0;
    let mut i = 0;
    while i < lines.len() {
        let l = &lines[i];
        if !touches(i) {
            i += 1;
            continue;
        }
        if !ours(i) {
            return None;
        }
        if solid(l).last().is_some_and(|t| t.text.trim() == "{") {
            if !compares_guard(l, canary) {
                return None;
            }
            compares += 1;
            let close = closing(lines, i)?;
            if solid(&lines[close]).len() != 1 {
                return None;
            }
            let body = i + 1..close;
            let protector = body
                .clone()
                .all(|k| ours(k) || comment_only(&lines[k]) || solid(&lines[k]).is_empty());
            if protector {
                hidden.extend(i..=close);
            } else if body.clone().any(touches) {
                return None;
            } else {
                hidden.extend([i, close]);
                for k in body.clone() {
                    // One step, the first line's: a deeper line keeps its own nesting.
                    if by == 0 {
                        by = indent(&lines[k]).saturating_sub(indent(l));
                    }
                    dedent.push(k);
                }
            }
            i = close + 1;
            continue;
        }
        if stores_guard(l, canary) {
            stores.push(i);
        }
        hidden.insert(i);
        i += 1;
    }
    let [at] = stores[..] else {
        return None;
    };
    if compares == 0 {
        return None;
    }
    // The slot's local is used nowhere else; its declaration goes with it.
    for (k, l) in lines.iter().enumerate() {
        if hidden.contains(&k) || !l.tokens.iter().any(|t| is_slot(t, canary)) {
            continue;
        }
        if declares(l).is_some() {
            hidden.insert(k);
        } else {
            return None;
        }
    }
    // A declaration of a local the hidden lines alone use, a comment between hidden lines, and the
    // head comment of callees only hidden lines call.
    let used_only_hidden = |name: &str, k: usize| {
        let on = |l: &CLine| {
            l.tokens
                .iter()
                .any(|t| t.kind == TokenKind::Variable && t.text == name)
        };
        let mut uses = lines.iter().enumerate().filter(|(j, l)| *j != k && on(l));
        let first = uses.next();
        first.is_some()
            && first
                .into_iter()
                .chain(uses)
                .all(|(j, _)| hidden.contains(&j))
    };
    let declared: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(k, l)| {
            !hidden.contains(k) && declares(l).is_some_and(|n| used_only_hidden(n, *k))
        })
        .map(|(k, _)| k)
        .collect();
    hidden.extend(declared);
    let between: Vec<usize> = (1..lines.len().saturating_sub(1))
        .filter(|k| {
            !hidden.contains(k)
                && comment_only(&lines[*k])
                && hidden.contains(&(k - 1))
                && hidden.contains(&(k + 1))
        })
        .collect();
    hidden.extend(between);
    let called = |hid: bool| -> BTreeSet<&str> {
        lines
            .iter()
            .enumerate()
            .filter(|(k, _)| hidden.contains(k) == hid)
            .flat_map(|(_, l)| l.calls.iter().map(|c| c.name.as_str()))
            .collect()
    };
    let (only_hidden, kept) = (called(true), called(false));
    let head: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(k, l)| {
            !hidden.contains(k)
                && comment_only(l)
                && solid(l).len() == 1
                && crate::decomp::recovered_names(&l.text()).is_some_and(|names| {
                    names
                        .iter()
                        .all(|n| only_hidden.contains(n) && !kept.contains(n))
                })
        })
        .map(|(k, _)| k)
        .collect();
    hidden.extend(head);
    dedent.retain(|k| !hidden.contains(k));

    let addresses: BTreeSet<u64> = hidden
        .iter()
        .flat_map(|k| lines[*k].addresses.iter().copied())
        .collect();
    let mut tokens = Vec::new();
    if let Some(first) = lines[at].tokens.first().filter(|t| blank(t)) {
        tokens.push(first.clone());
    }
    tokens.push(CToken::plain(
        TokenKind::Comment,
        format!("/* {STACK_PROTECTOR}: canary at {} (compiler) */", sp.slot),
        None,
    ));
    Some(Fold {
        what: STACK_PROTECTOR.into(),
        line: CLine {
            tokens,
            calls: Vec::new(),
            addresses: addresses.into_iter().collect(),
        },
        at,
        hidden: hidden.into_iter().collect(),
        dedent,
        by,
        slot,
        role: CANARY.into(),
    })
}

/// The lines of `p` as shown with its folds folded: each fold's line in place of what it hides,
/// a guarded body less indented.
pub fn folded_text(p: &Pseudo) -> Vec<String> {
    let mut out = Vec::new();
    for (k, l) in p.lines.iter().enumerate() {
        if let Some(f) = p.folds.iter().find(|f| f.at == k) {
            out.push(f.line.text());
        }
        if p.folds.iter().any(|f| f.hidden.contains(&k)) {
            continue;
        }
        let text = l.text();
        match p.folds.iter().find(|f| f.dedent.contains(&k)) {
            Some(f) => {
                let cut = text.len() - text.trim_start().len();
                out.push(text[cut.min(f.by)..].to_string());
            }
            None => out.push(text),
        }
    }
    out
}
