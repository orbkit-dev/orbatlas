// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The paths [`super::returned`] and [`super::compared`] read, walked over a function's code
//! (ATL-86), every instruction converted into the form by [`super::form`].
//!
//! - **What a function returns** ([`returns`]): its code, and the code of every function a direct
//!   jump out of it lands at the start of (a tail jump: where `extent` says a function starts),
//!   one control-flow graph; each way out of it reachable from its entry: a `ret`, an indirect
//!   jump, a direct jump to where no function starts. From each `ret` the paths are walked back,
//!   instruction by instruction, to where `rax` is settled: a constant, or a reason that no
//!   earlier instruction changes (a call, a load, an address, an instruction the form does not
//!   follow). A path still waiting on what the function was entered with is walked back further,
//!   splitting where several instructions lead to one, until it reaches the function's entry. No
//!   instruction is on one path twice, so a loop is walked once round.
//! - **What a caller compares a result with** ([`after_call`]): the paths from the instruction
//!   after the call forward, through the caller's own code, both ways at each conditional jump,
//!   until the result is overwritten, a call or a `ret` takes it, a switch reads it, or the path
//!   leaves the function or comes back to itself.
//!
//! Both are bounded: [`MAX_PATHS`] paths read per `ret` or call site, [`MAX_LENGTH`] instructions
//! per path, [`MAX_FUNCTIONS`] functions followed through tail jumps. What a bound cuts is said
//! ([`Exit::Paths`], [`AfterCall::complete`]), never dropped.

use std::collections::{BTreeMap, BTreeSet};

use iced_x86::{FlowControl, Instruction, InstructionInfoFactory, Mnemonic};

use super::compared::{compared_constants, Compared, End};
use super::returned::{returned_constant, NoConstant};
use super::{form, Step};
use crate::disasm::decode_extent;
use crate::module::Module;

/// Paths read per `ret`, or per call site.
pub const MAX_PATHS: usize = 256;
/// Instructions on one path.
pub const MAX_LENGTH: usize = 4096;
/// Functions one walk follows: the function and the functions it reaches through tail jumps.
pub const MAX_FUNCTIONS: usize = 64;

/// How one way out of a function leaves `rax`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Exit {
    /// A `ret` on a path that leaves a constant: the instruction that set it last (`at`), the
    /// width it wrote, the low `bits` bits of `rax`, and those read as signed.
    Constant {
        at: u64,
        bits: u8,
        value: u64,
        signed: i64,
    },
    /// A `ret` on a path that leaves no constant, and why ([`NoConstant`]; never `NoRet`).
    NoConstant(NoConstant),
    /// A `ret` more paths lead to than [`MAX_PATHS`], or one longer than [`MAX_LENGTH`]: the paths
    /// not read are not settled.
    Paths,
    /// An indirect jump: where it goes is not read, so neither is what the code there returns.
    IndirectJump,
    /// A direct jump out of the function to `to`, where no function starts (an import's entry,
    /// a function no extent bounds), or past [`MAX_FUNCTIONS`]: not followed.
    JumpOut { to: u64 },
}

/// One way out, and what it leaves: `at` the instruction that leaves (a `ret` or a jump), `in`
/// the start of the function whose code holds it (the function's own, or a tail callee's).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Way {
    pub at: u64,
    pub function: u64,
    pub exit: Exit,
}

/// One function's code and the functions its tail jumps reach, as one graph over instruction
/// indices.
struct Graph {
    steps: Vec<Step>,
    flow: Vec<FlowControl>,
    mnemonic: Vec<Mnemonic>,
    /// The start of the function each instruction is of.
    function: Vec<u64>,
    succ: Vec<Vec<usize>>,
    /// Ways out that are no `ret`, by instruction.
    leaves: BTreeMap<usize, Exit>,
}

impl Graph {
    /// The function at `entry` (`size` bytes) and every function its direct jumps out land at the
    /// start of. `None` when its own code does not decode.
    fn of(
        module: &Module,
        entry: u64,
        size: u64,
        extent: &dyn Fn(u64) -> Option<u64>,
    ) -> Option<Graph> {
        let mut functions: BTreeMap<u64, Vec<Instruction>> = BTreeMap::new();
        functions.insert(entry, decode_extent(module, entry, size)?);
        let mut queue = vec![entry];
        let mut out_of: BTreeMap<u64, u64> = BTreeMap::new();
        out_of.insert(entry, entry + size);
        while let Some(at) = queue.pop() {
            let end = out_of[&at];
            let targets: Vec<u64> = functions[&at]
                .iter()
                .filter(|i| {
                    matches!(
                        i.flow_control(),
                        FlowControl::UnconditionalBranch | FlowControl::ConditionalBranch
                    )
                })
                .map(Instruction::near_branch_target)
                .filter(|t| !(at..end).contains(t))
                .collect();
            for to in targets {
                if functions.contains_key(&to) || functions.len() >= MAX_FUNCTIONS {
                    continue;
                }
                let Some(size) = extent(to) else { continue };
                if let Some(insns) = decode_extent(module, to, size) {
                    functions.insert(to, insns);
                    out_of.insert(to, to + size);
                    queue.push(to);
                }
            }
        }
        let mut info = InstructionInfoFactory::new();
        let mut steps = Vec::new();
        let mut flow = Vec::new();
        let mut mnemonic = Vec::new();
        let mut function = Vec::new();
        let mut insns = Vec::new();
        for (&start, list) in &functions {
            for i in list {
                steps.push(form::step(i, &mut info));
                flow.push(i.flow_control());
                mnemonic.push(i.mnemonic());
                function.push(start);
                insns.push(*i);
            }
        }
        // An address decoded twice (two extents overlapping) is the first function's.
        let mut index: BTreeMap<u64, usize> = BTreeMap::new();
        for (n, i) in insns.iter().enumerate() {
            index.entry(i.ip()).or_insert(n);
        }
        let mut succ = Vec::with_capacity(insns.len());
        let mut leaves = BTreeMap::new();
        for (n, i) in insns.iter().enumerate() {
            let next = index
                .get(&i.next_ip())
                .copied()
                .filter(|&m| function[m] == function[n]);
            let to = i.near_branch_target();
            let mut target = || match index.get(&to) {
                Some(&m) => Some(m),
                None => {
                    leaves.insert(n, Exit::JumpOut { to });
                    None
                }
            };
            let s: Vec<usize> = match i.flow_control() {
                FlowControl::Return | FlowControl::Exception => vec![],
                FlowControl::Interrupt if i.mnemonic() == Mnemonic::Int3 => vec![],
                FlowControl::IndirectBranch => {
                    leaves.insert(n, Exit::IndirectJump);
                    vec![]
                }
                FlowControl::UnconditionalBranch => target().into_iter().collect(),
                FlowControl::ConditionalBranch => target().into_iter().chain(next).collect(),
                _ if i.mnemonic() == Mnemonic::Hlt => vec![],
                _ => next.into_iter().collect(),
            };
            succ.push(s);
        }
        Some(Graph {
            steps,
            flow,
            mnemonic,
            function,
            succ,
            leaves,
        })
    }

    /// Every instruction reachable from instruction 0's function entry.
    fn reachable(&self, from: usize) -> Vec<bool> {
        let mut seen = vec![false; self.steps.len()];
        let mut stack = vec![from];
        while let Some(i) = stack.pop() {
            if std::mem::replace(&mut seen[i], true) {
                continue;
            }
            stack.extend(self.succ[i].iter().copied().filter(|&j| !seen[j]));
        }
        seen
    }
}

/// A path as a chain of nodes: an instruction, and the node of the next (a walk back) or the
/// previous (a walk forward) instruction on it.
struct Chain {
    nodes: Vec<(usize, Option<usize>)>,
}

impl Chain {
    fn push(&mut self, at: usize, link: Option<usize>) -> usize {
        self.nodes.push((at, link));
        self.nodes.len() - 1
    }

    /// The instructions from `node` along its links.
    fn walk(&self, mut node: Option<usize>) -> impl Iterator<Item = usize> + '_ {
        std::iter::from_fn(move || {
            let (at, link) = self.nodes[node?];
            node = link;
            Some(at)
        })
    }
}

/// Every way out of the function at `entry` (`size` bytes, its extent), through the tail jumps
/// it makes, each with what it leaves in `rax`, sorted, each distinct way once. `extent` gives the
/// extent of a function starting at an address, `None` where none starts there. `None` when the
/// function's own code does not decode.
pub fn returns(
    module: &Module,
    entry: u64,
    size: u64,
    extent: &dyn Fn(u64) -> Option<u64>,
) -> Option<Vec<Way>> {
    let g = Graph::of(module, entry, size, extent)?;
    let start = g.function.iter().position(|&f| f == entry)?;
    let start = (start..g.steps.len()).find(|&i| g.steps[i].at == entry)?;
    let reach = g.reachable(start);
    let mut pred: Vec<Vec<usize>> = vec![Vec::new(); g.steps.len()];
    for (i, s) in g.succ.iter().enumerate().filter(|(i, _)| reach[*i]) {
        for &j in s {
            pred[j].push(i);
        }
    }
    let mut out = BTreeSet::new();
    for i in (0..g.steps.len()).filter(|&i| reach[i]) {
        let way = |exit| Way {
            at: g.steps[i].at,
            function: g.function[i],
            exit,
        };
        if let Some(exit) = g.leaves.get(&i) {
            out.insert(way(*exit));
        }
        if g.flow[i] != FlowControl::Return || g.mnemonic[i] != Mnemonic::Ret {
            continue;
        }
        for exit in back_from(&g, &pred, start, i) {
            out.insert(way(exit));
        }
    }
    Some(out.into_iter().collect())
}

/// What the paths to the `ret` at `ret` leave in `rax`, walked back from it.
fn back_from(g: &Graph, pred: &[Vec<usize>], start: usize, ret: usize) -> BTreeSet<Exit> {
    let mut out = BTreeSet::new();
    let mut chain = Chain { nodes: Vec::new() };
    let first = chain.push(ret, None);
    let mut stack = vec![(first, 1usize)];
    let mut read = 0;
    while let Some((mut node, mut length)) = stack.pop() {
        // Back along instructions only one instruction leads to.
        loop {
            let at = chain.nodes[node].0;
            if at == start || length >= MAX_LENGTH {
                break;
            }
            match pred[at].as_slice() {
                [p] => {
                    node = chain.push(*p, Some(node));
                    length += 1;
                }
                _ => break,
            }
        }
        read += 1;
        if read > MAX_PATHS {
            out.insert(Exit::Paths);
            break;
        }
        if length >= MAX_LENGTH {
            out.insert(Exit::Paths);
            continue;
        }
        let path: Vec<Step> = chain.walk(Some(node)).map(|i| g.steps[i].clone()).collect();
        let at = chain.nodes[node].0;
        match returned_constant(&path) {
            Ok(r) => {
                out.insert(Exit::Constant {
                    at: r.at,
                    bits: r.bits,
                    value: r.value,
                    signed: r.signed,
                });
            }
            // Waiting on what the function was entered with: back further, where it can go.
            Err(why @ (NoConstant::Entry | NoConstant::Computed { .. })) => {
                let on: BTreeSet<usize> = chain.walk(Some(node)).collect();
                let back: Vec<usize> = if at == start {
                    Vec::new()
                } else {
                    pred[at]
                        .iter()
                        .copied()
                        .filter(|p| !on.contains(p))
                        .collect()
                };
                if back.is_empty() {
                    out.insert(Exit::NoConstant(why));
                }
                for p in back {
                    let n = chain.push(p, Some(node));
                    stack.push((n, length + 1));
                }
            }
            Err(why) => {
                out.insert(Exit::NoConstant(why));
            }
        }
    }
    out
}

/// What a caller does with a call's result, read on the paths after the call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AfterCall {
    /// Every compare of the result with a constant on any path, sorted, each once.
    pub compared: Vec<Compared>,
    /// Where reading stopped, on each path, each once.
    pub ends: Vec<End>,
    /// Every path was read: false where [`MAX_PATHS`] or [`MAX_LENGTH`] cut the walk.
    pub complete: bool,
}

/// What the caller's code in the function `[function, function + size)` does with the result of
/// the call at `call`. `None` when the function does not decode or holds no instruction at
/// `call`.
pub fn after_call(module: &Module, function: u64, size: u64, call: u64) -> Option<AfterCall> {
    let insns = decode_extent(module, function, size)?;
    let mut info = InstructionInfoFactory::new();
    let steps: Vec<Step> = insns.iter().map(|i| form::step(i, &mut info)).collect();
    let index: BTreeMap<u64, usize> = insns.iter().enumerate().map(|(n, i)| (i.ip(), n)).collect();
    let c = *index.get(&call)?;
    let succ = |n: usize| -> Vec<usize> {
        let i = &insns[n];
        let next = index.get(&i.next_ip()).copied();
        let target = index.get(&i.near_branch_target()).copied();
        match i.flow_control() {
            FlowControl::Return | FlowControl::Exception | FlowControl::IndirectBranch => vec![],
            FlowControl::UnconditionalBranch => target.into_iter().collect(),
            FlowControl::ConditionalBranch => target.into_iter().chain(next).collect(),
            _ if i.mnemonic() == Mnemonic::Hlt => vec![],
            _ => next.into_iter().collect(),
        }
    };
    let mut compared = BTreeSet::new();
    let mut ends = BTreeSet::new();
    let mut complete = true;
    let mut chain = Chain { nodes: Vec::new() };
    let mut stack: Vec<(Option<usize>, usize, usize)> =
        succ(c).into_iter().map(|n| (None, n, 0usize)).collect();
    if stack.is_empty() {
        ends.insert(End::PathEnds);
    }
    let mut read = 0;
    while let Some((prev, first, length)) = stack.pop() {
        let mut node = chain.push(first, prev);
        let mut length = length + 1;
        // Forward along instructions that lead to one only, to a call or a `ret` at most (either
        // ends the reading), or to a jump back onto the path.
        let mut current = first;
        let mut next = succ(first);
        while next.len() == 1 && length < MAX_LENGTH {
            let flow = insns[current].flow_control();
            if matches!(flow, FlowControl::Call | FlowControl::IndirectCall)
                || (flow == FlowControl::UnconditionalBranch
                    && chain.walk(Some(node)).any(|i| i == next[0]))
            {
                break;
            }
            current = next[0];
            node = chain.push(current, Some(node));
            length += 1;
            next = succ(current);
        }
        read += 1;
        if read > MAX_PATHS {
            complete = false;
            break;
        }
        if length >= MAX_LENGTH {
            complete = false;
            continue;
        }
        let mut path: Vec<Step> = chain.walk(Some(node)).map(|i| steps[i].clone()).collect();
        path.reverse();
        let found = compared_constants(&path);
        compared.extend(found.compared);
        if found.end != End::PathEnds {
            ends.insert(found.end);
            continue;
        }
        let on: BTreeSet<usize> = chain.walk(Some(node)).collect();
        let on_ways: Vec<usize> = next.into_iter().filter(|n| !on.contains(n)).collect();
        if on_ways.is_empty() {
            ends.insert(End::PathEnds);
        }
        for n in on_ways {
            stack.push((Some(node), n, length));
        }
    }
    Some(AfterCall {
        compared: compared.into_iter().collect(),
        ends: ends.into_iter().collect(),
        complete,
    })
}
