// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The paths from a function's first instruction to one of its instructions (ATL-88.16, the kernel
//! interface scan's K3a): the ways the code can go to a call site, each a straight walk that never
//! goes back, read over the function's instructions in address order as [`super::form::flow`] says
//! control leaves each. The scan reads them merged ([`states_to`], decision-30): the function
//! walked once, the distinct states each instruction is reached in kept with how many paths give
//! each. [`paths_to`] enumerates the same paths one by one; it is the reference the merged walk is
//! held to (its tests, and a store test over every site it reads), and the scan does not use it.
//! Both take their edges from one rule ([`Edges`]).
//!
//! ⚠ What it assumes (decision-27 D7, decision-30): a function with any indirect jump has targets
//! that are not known, so no set of paths can be said to be all of them, and it is refused whole;
//! a loop is not gone around (an edge back to an instruction at or before the one it leaves is
//! dropped), so a path that runs a loop body is not one of these; a call returns to the next
//! instruction; a jump to an address that is no instruction of the function leaves it. Which path
//! is taken is not known: each is a way the code can go.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use super::form::Flow;

/// The most paths [`paths_to`] read to one instruction when the scan enumerated them (decision-27
/// D8, superseded by decision-30): the reference's limit, over which the merged walk is held to it.
pub const PATH_LIMIT: usize = 64;

/// Why there are no paths to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NoPaths {
    /// The instruction asked for is past the end of the function's instructions.
    OutOfRange,
    /// The function has an indirect jump, the first at this address.
    IndirectJump { at: u64 },
    /// No path from the first instruction reaches the one asked for.
    Unreached,
    /// More than `limit` paths reach it ([`paths_to`]).
    TooMany { limit: usize },
    /// More than `limit` distinct states reach one instruction on the way to it ([`states_to`]).
    TooManyStates { limit: usize },
    /// More paths reach it than a count holds (`u64::MAX`, [`states_to`]).
    TooManyPaths,
}

/// The edges of a function's instructions, as both walks take them: the one successor rule.
///
/// The edges of an instruction, in this order: to the next one after a [`Flow::Next`] or a
/// [`Flow::Call`]; to the next one and then to the target after a [`Flow::Branch`]; to the target
/// after a [`Flow::Jump`]; none after a [`Flow::Return`] or a [`Flow::Stop`]. A target that is no
/// instruction's address leaves the function, and an edge to an instruction at or before the one it
/// leaves, or past `to`, is dropped; a branch to the next instruction is one edge, the paths either
/// way being the same.
struct Edges<'f> {
    flow: &'f [(u64, Flow)],
    index: HashMap<u64, usize>,
    to: usize,
}

impl<'f> Edges<'f> {
    fn new(flow: &'f [(u64, Flow)], to: usize) -> Edges<'f> {
        let mut index: HashMap<u64, usize> = HashMap::with_capacity(flow.len());
        for (i, (address, _)) in flow.iter().enumerate() {
            index.entry(*address).or_insert(i);
        }
        Edges { flow, index, to }
    }

    /// The edges of `i` that go forward and stay at or before `to`, in their order.
    fn of(&self, i: usize) -> [Option<usize>; 2] {
        let next = (i + 1 < self.flow.len()).then_some(i + 1);
        let target = |t: u64| self.index.get(&t).copied();
        let [a, b] = match self.flow[i].1 {
            Flow::Next | Flow::Call => [next, None],
            Flow::Branch(t) => [next, target(t)],
            Flow::Jump(t) => [target(t), None],
            Flow::Return | Flow::Stop | Flow::IndirectJump => [None, None],
        };
        let keep = |j: Option<usize>| j.filter(|&j| j > i && j <= self.to);
        // A branch to the next instruction goes one way: the same path either way.
        [keep(a), keep(b).filter(|&j| Some(j) != keep(a))]
    }
}

/// Every path from `flow[0]` to `flow[to]`, each as the indices of the instructions it runs
/// through, `to` last, at most `limit` of them. `flow` is the function's instructions in address
/// order, each with its address and how control leaves it; the edges are [`Edges`]'. A path ends
/// at `to`: its edges are not followed. The paths come depth first, each edge in its order, so the
/// fall-through way of a branch comes before the taken one.
pub fn paths_to(flow: &[(u64, Flow)], to: usize, limit: usize) -> Result<Vec<Vec<usize>>, NoPaths> {
    if to >= flow.len() {
        return Err(NoPaths::OutOfRange);
    }
    if let Some((at, _)) = flow.iter().find(|(_, f)| *f == Flow::IndirectJump) {
        return Err(NoPaths::IndirectJump { at: *at });
    }
    let edges = Edges::new(flow, to);
    let edges = |i: usize| edges.of(i);
    // How many paths lead from each instruction to `to`, saturating past the limit. Every edge
    // goes forward, so each instruction's count is made after those its edges reach.
    let cap = limit.saturating_add(1);
    let mut count = vec![0usize; to + 1];
    count[to] = 1;
    for i in (0..to).rev() {
        count[i] = edges(i)
            .into_iter()
            .flatten()
            .fold(0usize, |sum, j| sum.saturating_add(count[j]).min(cap));
    }
    if count[0] == 0 {
        return Err(NoPaths::Unreached);
    }
    if count[0] > limit {
        return Err(NoPaths::TooMany { limit });
    }
    // Depth first, without recursion (a path may run through thousands of instructions), into
    // the instructions that reach `to` only.
    let mut paths = Vec::with_capacity(count[0]);
    let mut path = vec![0usize];
    let mut cursor = vec![0usize];
    while let Some(&i) = path.last() {
        if i == to {
            paths.push(path.clone());
            path.pop();
            cursor.pop();
            continue;
        }
        let tried = cursor
            .last_mut()
            .expect("a cursor per instruction of the path");
        let next = edges(i)
            .into_iter()
            .enumerate()
            .skip(*tried)
            .find_map(|(k, j)| j.filter(|&j| count[j] > 0).map(|j| (k, j)));
        match next {
            Some((k, j)) => {
                *tried = k + 1;
                path.push(j);
                cursor.push(0);
            }
            None => {
                path.pop();
                cursor.pop();
            }
        }
    }
    Ok(paths)
}

/// At most this many distinct states are kept at one instruction (decision-30): more, and the site
/// is refused as too many states. 512 reads every site of the owner's PS4 11.00 and PS5 7.00 images
/// that the enumeration of 64 paths refused (97 and 138), in at most about 20 ms each; 64 left 15.
pub const STATE_LIMIT: usize = 512;

/// Every distinct state the paths from `flow[0]` to `flow[to]` reach `flow[to]` in, just before it
/// runs, each with how many paths give it, in the order each was first reached (decision-30,
/// superseding decision-27 D8). The paths are [`paths_to`]'s, but they are not enumerated: the
/// function is walked once in index order, each edge going forward, and at each instruction the
/// distinct states that reach it are kept with their path counts; `step` moves a state past the
/// instruction of an index. Two paths reaching an instruction in equal states go on as one, so
/// what reaches `to` is what [`paths_to`]'s paths each evaluated to, grouped: the same states
/// with the same counts wherever it reads them.
///
/// The edges are [`paths_to`]'s. Only instructions with a path to `to` are walked. Refused where
/// more than `limit` distinct states reach one instruction ([`NoPaths::TooManyStates`]), or where
/// a path count would pass `u64::MAX` ([`NoPaths::TooManyPaths`]).
pub fn states_to<S, F>(
    flow: &[(u64, Flow)],
    to: usize,
    limit: usize,
    entry: S,
    mut step: F,
) -> Result<Vec<(S, u64)>, NoPaths>
where
    S: Clone + Eq + Hash,
    F: FnMut(&mut S, usize),
{
    if to >= flow.len() {
        return Err(NoPaths::OutOfRange);
    }
    if let Some((at, _)) = flow.iter().find(|(_, f)| *f == Flow::IndirectJump) {
        return Err(NoPaths::IndirectJump { at: *at });
    }
    let edges = Edges::new(flow, to);
    // Which instructions have a path to `to`: every edge goes forward, so each is known after
    // those its edges reach.
    let mut reaches = vec![false; to + 1];
    reaches[to] = true;
    for i in (0..to).rev() {
        reaches[i] = edges.of(i).into_iter().flatten().any(|j| reaches[j]);
    }
    if !reaches[0] {
        return Err(NoPaths::Unreached);
    }
    // The states waiting at each instruction: each with its hash (to compare few), its count.
    let mut waiting: Vec<Vec<(u64, S, u64)>> = vec![Vec::new(); to + 1];
    waiting[0].push((hash(&entry), entry, 1));
    for i in 0..to {
        let here = std::mem::take(&mut waiting[i]);
        if here.is_empty() {
            continue;
        }
        let next: Vec<usize> = edges
            .of(i)
            .into_iter()
            .flatten()
            .filter(|&j| reaches[j])
            .collect();
        for (_, mut state, count) in here {
            step(&mut state, i);
            let h = hash(&state);
            for &j in &next {
                let there = &mut waiting[j];
                match there.iter().position(|(g, s, _)| *g == h && *s == state) {
                    Some(k) => {
                        let n = &mut there[k].2;
                        *n = n.checked_add(count).ok_or(NoPaths::TooManyPaths)?;
                    }
                    None if there.len() >= limit => {
                        return Err(NoPaths::TooManyStates { limit });
                    }
                    None => there.push((h, state.clone(), count)),
                }
            }
        }
    }
    Ok(std::mem::take(&mut waiting[to])
        .into_iter()
        .map(|(_, s, n)| (s, n))
        .collect())
}

fn hash<S: Hash>(s: &S) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}
