// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Every path from a function's entry to one of its instructions (ATL-88.16, the plan's K3a):
//! `values::paths::paths_to` over flows built here. Each rule with its control: the same flow with
//! what the rule is about taken away or changed.

use atlas_probe::values::form::Flow;
use atlas_probe::values::paths::{paths_to, NoPaths, PATH_LIMIT};

/// The address of a flow's `i`th instruction: irregular steps, as instructions' lengths are, so a
/// target is found by its address and never by its index.
fn at(i: usize) -> u64 {
    0x2a40 + 3 * i as u64 + (i as u64 % 2)
}

/// A flow of `kinds`, each given the address [`at`] says; a target is given as an index.
#[derive(Clone, Copy)]
enum K {
    N,
    C,
    R,
    S,
    I,
    B(usize),
    J(usize),
    /// A jump to an address no instruction has.
    Out,
}

fn flow(kinds: &[K]) -> Vec<(u64, Flow)> {
    kinds
        .iter()
        .enumerate()
        .map(|(i, k)| {
            let f = match *k {
                K::N => Flow::Next,
                K::C => Flow::Call,
                K::R => Flow::Return,
                K::S => Flow::Stop,
                K::I => Flow::IndirectJump,
                K::B(t) => Flow::Branch(at(t)),
                K::J(t) => Flow::Jump(at(t)),
                K::Out => Flow::Jump(0x9_0000),
            };
            (at(i), f)
        })
        .collect()
}

fn paths(kinds: &[K], to: usize) -> Result<Vec<Vec<usize>>, NoPaths> {
    paths_to(&flow(kinds), to, PATH_LIMIT)
}

/// `n` diamonds in a row, each a branch over one instruction, then the site: 2^n paths.
fn diamonds(n: usize) -> Vec<K> {
    let mut kinds = Vec::new();
    for _ in 0..n {
        let b = kinds.len();
        kinds.push(K::B(b + 2));
        kinds.push(K::N);
    }
    kinds.push(K::N);
    kinds
}

use K::{Out, B, C, I, J, N, R, S};

#[test]
fn a_straight_function_has_one_path() {
    assert_eq!(paths(&[N, N, N], 2), Ok(vec![vec![0, 1, 2]]));
    assert_eq!(paths(&[N], 0), Ok(vec![vec![0]]));
}

#[test]
fn a_branch_gives_both_ways_fall_through_first() {
    assert_eq!(
        paths(&[B(3), N, N, N], 3),
        Ok(vec![vec![0, 1, 2, 3], vec![0, 3]])
    );
    assert_eq!(paths(&[B(2), N, N], 2), Ok(vec![vec![0, 1, 2], vec![0, 2]]));
    // The control: the branch made a plain instruction, and only the fall-through is left.
    assert_eq!(paths(&[N, N, N, N], 3), Ok(vec![vec![0, 1, 2, 3]]));
}

#[test]
fn a_branch_to_the_next_instruction_is_one_path() {
    assert_eq!(paths(&[B(1), N], 1), Ok(vec![vec![0, 1]]));
    // The control: a branch over one instruction is two.
    assert_eq!(paths(&[B(2), N, N], 2).map(|p| p.len()), Ok(2));
}

#[test]
fn control_a_return_ends_a_path() {
    assert_eq!(paths(&[N, R, N], 2), Err(NoPaths::Unreached));
    // A return on one way of a branch leaves the other.
    assert_eq!(paths(&[B(3), N, R, N], 3), Ok(vec![vec![0, 3]]));
}

#[test]
fn a_stop_ends_a_path() {
    assert_eq!(paths(&[S, N], 1), Err(NoPaths::Unreached));
    // The control: the same flow with the stop made a call goes on past it.
    assert_eq!(paths(&[C, N], 1), Ok(vec![vec![0, 1]]));
}

#[test]
fn a_call_returns_to_the_next_instruction() {
    assert_eq!(paths(&[N, C, N], 2), Ok(vec![vec![0, 1, 2]]));
    // The control: a return in its place does not.
    assert_eq!(paths(&[N, R, N], 2), Err(NoPaths::Unreached));
}

#[test]
fn a_jump_inside_is_followed() {
    assert_eq!(paths(&[N, J(3), N, N], 3), Ok(vec![vec![0, 1, 3]]));
}

#[test]
fn control_a_jump_outside_ends_it() {
    assert_eq!(paths(&[Out, N], 1), Err(NoPaths::Unreached));
    assert_eq!(paths(&[B(2), Out, N], 2), Ok(vec![vec![0, 2]]));
}

#[test]
fn a_back_edge_is_not_taken() {
    assert_eq!(paths(&[N, B(0), N], 2), Ok(vec![vec![0, 1, 2]]));
    // A jump back is no way on at all, and a jump to itself neither.
    assert_eq!(paths(&[N, J(0), N], 2), Err(NoPaths::Unreached));
    assert_eq!(paths(&[N, J(1), N], 2), Err(NoPaths::Unreached));
    // The control: the same jump forward is taken.
    assert_eq!(paths(&[N, J(2), N], 2), Ok(vec![vec![0, 1, 2]]));
}

#[test]
fn an_indirect_jump_anywhere_refuses_the_function() {
    assert_eq!(
        paths(&[N, I, N], 2),
        Err(NoPaths::IndirectJump { at: at(1) })
    );
    // After the site too: the function's paths cannot be said to be all of them.
    assert_eq!(
        paths(&[N, N, N, I], 1),
        Err(NoPaths::IndirectJump { at: at(3) })
    );
    // The first is named.
    assert_eq!(
        paths(&[I, N, I], 1),
        Err(NoPaths::IndirectJump { at: at(0) })
    );
    // The control: the same flow with a direct jump in its place is read.
    assert_eq!(paths(&[N, J(2), N], 2), Ok(vec![vec![0, 1, 2]]));
}

#[test]
fn more_paths_than_the_limit_are_refused() {
    let seven = diamonds(7);
    assert_eq!(
        paths(&seven, seven.len() - 1),
        Err(NoPaths::TooMany { limit: 64 })
    );
    // A limit of 0 refuses even one path.
    assert_eq!(
        paths_to(&flow(&[N, N]), 1, 0),
        Err(NoPaths::TooMany { limit: 0 })
    );
}

#[test]
fn exactly_the_limit_is_given() {
    let six = diamonds(6);
    let got = paths(&six, six.len() - 1).expect("64 paths are read");
    assert_eq!(got.len(), 64);
    // Each once, each from the entry to the site.
    let mut unique = got.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), 64);
    assert!(got
        .iter()
        .all(|p| p[0] == 0 && *p.last().unwrap() == six.len() - 1));
    // The control: the same flow under a limit one lower is refused.
    assert_eq!(
        paths_to(&flow(&six), six.len() - 1, 63),
        Err(NoPaths::TooMany { limit: 63 })
    );
}

#[test]
fn out_of_range_is_refused() {
    assert_eq!(paths(&[N, N], 5), Err(NoPaths::OutOfRange));
    assert_eq!(paths(&[N, N], 2), Err(NoPaths::OutOfRange));
    assert_eq!(paths(&[], 0), Err(NoPaths::OutOfRange));
    // The control: the last instruction is in range.
    assert_eq!(paths(&[N, N], 1), Ok(vec![vec![0, 1]]));
}

#[test]
fn the_edges_of_to_are_not_followed() {
    // The site is a branch back to the entry and a return follows it: neither counts.
    assert_eq!(paths(&[N, B(0), R], 1), Ok(vec![vec![0, 1]]));
    // Paths past the site that come back are no paths to it: the site at 1 is reached once,
    // whatever the branch after it does.
    assert_eq!(paths(&[N, N, B(4), N, N], 1), Ok(vec![vec![0, 1]]));
    // The control: the same branch before the site gives two.
    assert_eq!(paths(&[B(2), N, N], 2).map(|p| p.len()), Ok(2));
}

#[test]
fn a_long_path_is_read_without_recursion() {
    let mut kinds = vec![N; 200_000];
    kinds[0] = B(100_000);
    let got = paths(&kinds, kinds.len() - 1).expect("two paths");
    assert_eq!(got.len(), 2);
    assert_eq!(got[0].len(), 200_000);
    assert_eq!(got[1].len(), 100_001);
}
