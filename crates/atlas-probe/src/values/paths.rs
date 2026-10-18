// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Every path from a function's first instruction to one of its instructions (ATL-88.16, the
//! kernel interface scan's K3a): the ways the code can go to a call site, each a straight walk
//! that never goes back, read over the function's instructions in address order as
//! [`super::form::flow`] says control leaves each.
//!
//! ⚠ What it assumes (decision-27 D7, D8): a function with any indirect jump has targets that are
//! not known, so no set of paths can be said to be all of them, and it is refused whole; a loop is
//! not gone around (an edge back to an instruction at or before the one it leaves is dropped), so
//! a path that runs a loop body is not one of these; a call returns to the next instruction; a
//! jump to an address that is no instruction of the function leaves it. Which path is taken is not
//! known: each is a way the code can go.

use std::collections::HashMap;

use super::form::Flow;

/// At most this many paths are read to one instruction (decision-27 D8): more, and the site is
/// refused as too many paths.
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
    /// More than `limit` paths reach it.
    TooMany { limit: usize },
}

/// Every path from `flow[0]` to `flow[to]`, each as the indices of the instructions it runs
/// through, `to` last, at most `limit` of them. `flow` is the function's instructions in address
/// order, each with its address and how control leaves it.
///
/// The edges of an instruction, in this order: to the next one after a [`Flow::Next`] or a
/// [`Flow::Call`]; to the next one and then to the target after a [`Flow::Branch`]; to the target
/// after a [`Flow::Jump`]; none after a [`Flow::Return`] or a [`Flow::Stop`]. A target that is no
/// instruction's address leaves the function, and an edge to an instruction at or before the one it
/// leaves is dropped; a branch to the next instruction is one edge, the paths either way being the
/// same. A path ends at `to`: its edges are not followed. The paths come depth first, each edge
/// in that order, so the fall-through way of a branch comes before the taken one.
pub fn paths_to(flow: &[(u64, Flow)], to: usize, limit: usize) -> Result<Vec<Vec<usize>>, NoPaths> {
    if to >= flow.len() {
        return Err(NoPaths::OutOfRange);
    }
    if let Some((at, _)) = flow.iter().find(|(_, f)| *f == Flow::IndirectJump) {
        return Err(NoPaths::IndirectJump { at: *at });
    }
    let mut index: HashMap<u64, usize> = HashMap::with_capacity(flow.len());
    for (i, (address, _)) in flow.iter().enumerate() {
        index.entry(*address).or_insert(i);
    }
    // The edges of `i` that go forward and stay at or before `to`, in their order.
    let edges = |i: usize| -> [Option<usize>; 2] {
        let next = (i + 1 < flow.len()).then_some(i + 1);
        let target = |t: u64| index.get(&t).copied();
        let [a, b] = match flow[i].1 {
            Flow::Next | Flow::Call => [next, None],
            Flow::Branch(t) => [next, target(t)],
            Flow::Jump(t) => [target(t), None],
            Flow::Return | Flow::Stop | Flow::IndirectJump => [None, None],
        };
        let keep = |j: Option<usize>| j.filter(|&j| j > i && j <= to);
        // A branch to the next instruction goes one way: the same path either way.
        [keep(a), keep(b).filter(|&j| Some(j) != keep(a))]
    };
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
