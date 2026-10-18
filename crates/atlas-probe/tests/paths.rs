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

// --- The merged walk (decision-30) ---------------------------------------------------------------

use atlas_probe::values::paths::{states_to, STATE_LIMIT};
use std::hash::{Hash, Hasher};

/// The merged walk with each state the path itself so far: every path once, as [`paths_to`] gives
/// it (the merge leaves distinct states apart).
fn walked(kinds: &[K], to: usize, limit: usize) -> Result<Vec<(Vec<usize>, u64)>, NoPaths> {
    states_to(
        &flow(kinds),
        to,
        limit,
        Vec::new(),
        |p: &mut Vec<usize>, i| p.push(i),
    )
}

/// The states [`paths_to`]'s paths each fold to under `step` from `entry`, each once with how many
/// paths give it, sorted: the enumeration grouped.
fn folded<S: Clone + Ord>(
    kinds: &[K],
    to: usize,
    entry: S,
    step: impl Fn(&mut S, usize),
) -> Result<Vec<(S, u64)>, NoPaths> {
    let mut out: std::collections::BTreeMap<S, u64> = Default::default();
    for p in paths_to(&flow(kinds), to, usize::MAX)? {
        let mut s = entry.clone();
        for &i in &p[..p.len() - 1] {
            step(&mut s, i);
        }
        *out.entry(s).or_default() += 1;
    }
    Ok(out.into_iter().collect())
}

/// The merged walk under `step`, sorted.
fn merged<S: Clone + Ord + Hash>(
    kinds: &[K],
    to: usize,
    entry: S,
    step: impl Fn(&mut S, usize),
) -> Result<Vec<(S, u64)>, NoPaths> {
    let mut got = states_to(&flow(kinds), to, usize::MAX, entry, |s, i| step(s, i))?;
    got.sort();
    Ok(got)
}

/// A flow of `n` instructions from a seed: plain ones, calls, returns, stops, branches and jumps
/// forward and back, and jumps out.
fn random_flow(seed: u64, n: usize) -> Vec<K> {
    let mut x = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    let mut next = || {
        x = x
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (x >> 33) as usize
    };
    (0..n)
        .map(|i| match next() % 16 {
            0..=5 => N,
            6 => C,
            7 => R,
            8 => S,
            9 => Out,
            10..=13 => B((i + 1 + next() % 6).min(n - 1)),
            14 => J((i + 1 + next() % 6).min(n - 1)),
            _ => B(next() % n),
        })
        .collect()
}

#[test]
fn the_merged_walk_gives_each_path_where_no_two_states_are_equal() {
    let mut read = 0;
    for seed in 0..300 {
        let kinds = random_flow(seed, 24);
        for to in 0..kinds.len() {
            let paths = paths_to(&flow(&kinds), to, PATH_LIMIT);
            let got = walked(&kinds, to, usize::MAX);
            match paths {
                Ok(mut p) => {
                    let mut g: Vec<Vec<usize>> = got
                        .expect("the walk reads what the enumeration reads")
                        .into_iter()
                        .map(|(mut s, n)| {
                            assert_eq!(n, 1, "seed {seed}, to {to}");
                            s.push(to);
                            s
                        })
                        .collect();
                    p.sort();
                    g.sort();
                    assert_eq!(p, g, "seed {seed}, to {to}");
                    read += 1;
                }
                Err(NoPaths::TooMany { .. }) => assert!(got.is_ok(), "seed {seed}, to {to}"),
                Err(e) => assert_eq!(got, Err(e), "seed {seed}, to {to}"),
            }
        }
    }
    assert!(read > 1000, "{read} sites read");
}

#[test]
fn equal_states_merge_and_their_paths_add_up() {
    // A state that keeps only some of what a path did: many paths, few states.
    let step = |s: &mut u8, i: usize| *s = s.wrapping_add((i % 3) as u8) % 5;
    for seed in 0..300 {
        let kinds = random_flow(seed, 24);
        for to in 0..kinds.len() {
            let want = folded(&kinds, to, 0u8, step);
            let got = merged(&kinds, to, 0u8, step);
            assert_eq!(got, want, "seed {seed}, to {to}");
        }
    }
    // The control: a merge that takes every state as one gives one state where the paths give
    // several.
    #[derive(Clone, PartialOrd, Ord)]
    struct One(u8);
    impl PartialEq for One {
        fn eq(&self, _: &One) -> bool {
            true
        }
    }
    impl Eq for One {}
    impl Hash for One {
        fn hash<H: Hasher>(&self, _: &mut H) {}
    }
    let kinds = diamonds(3);
    let to = kinds.len() - 1;
    let several = |s: &mut u8, i: usize| *s = s.wrapping_add(i as u8);
    let want = folded(&kinds, to, 0u8, several).unwrap();
    assert!(want.len() > 1);
    let broken = states_to(&flow(&kinds), to, usize::MAX, One(0), |s, i| {
        several(&mut s.0, i)
    })
    .unwrap();
    let broken: Vec<(u8, u64)> = broken.into_iter().map(|(s, n)| (s.0, n)).collect();
    assert_ne!(broken, want);
    assert_eq!(broken.len(), 1);
}

#[test]
fn paths_past_the_enumerations_limit_are_counted_in_one_state() {
    // Twenty diamonds whose instructions change nothing: a million paths, one state.
    let kinds = diamonds(20);
    let to = kinds.len() - 1;
    assert_eq!(
        states_to(&flow(&kinds), to, STATE_LIMIT, (), |_, _| {}),
        Ok(vec![((), 1 << 20)])
    );
    // The control: the enumeration refuses them.
    assert_eq!(
        paths(&kinds, to),
        Err(NoPaths::TooMany { limit: PATH_LIMIT })
    );
}

#[test]
fn more_distinct_states_than_the_limit_are_refused() {
    // Each diamond's instruction marks its own bit: 2^n distinct states after n diamonds.
    let bit = |s: &mut u64, i: usize| {
        if i % 2 == 1 {
            *s |= 1 << (i / 2)
        }
    };
    let six = diamonds(6);
    let got = states_to(&flow(&six), six.len() - 1, 64, 0u64, bit).expect("64 states");
    assert_eq!(got.len(), 64);
    assert!(got.iter().all(|(_, n)| *n == 1));
    let seven = diamonds(7);
    assert_eq!(
        states_to(&flow(&seven), seven.len() - 1, 64, 0u64, bit),
        Err(NoPaths::TooManyStates { limit: 64 })
    );
    // The control: the same seven under the scan's limit.
    assert_eq!(
        states_to(&flow(&seven), seven.len() - 1, STATE_LIMIT, 0u64, bit).map(|s| s.len()),
        Ok(128)
    );
}

#[test]
fn a_state_off_every_path_to_the_site_is_not_kept() {
    // Seven marking diamonds after the site, then a return: 128 states would be made past it, but
    // nothing past the site leads to it.
    let mut kinds = vec![N, N];
    kinds.extend(diamonds(7));
    let bit = |s: &mut u64, i: usize| *s |= 1 << (i % 64);
    assert_eq!(states_to(&flow(&kinds), 1, 1, 0u64, bit), Ok(vec![(1, 1)]));
    // A dead end before the site: the branch at 0 goes to the site; past it seven marking diamonds
    // (128 states) run into a stop, and their states are not kept.
    let mut dead = vec![B(17)];
    for d in 0..7 {
        dead.push(B(3 + 2 * d));
        dead.push(N);
    }
    dead.extend([N, S, N]);
    let site = dead.len() - 1;
    assert_eq!(site, 17);
    assert_eq!(
        states_to(&flow(&dead), site, 64, 0u64, bit),
        Ok(vec![(1, 1)])
    );
    // The control: with the stop made a plain instruction the dead end reaches the site, and its
    // 128 states are more than 64.
    dead[site - 1] = N;
    assert_eq!(
        states_to(&flow(&dead), site, 64, 0u64, bit),
        Err(NoPaths::TooManyStates { limit: 64 })
    );
}

#[test]
fn a_count_past_u64_is_refused() {
    let k = diamonds(63);
    assert_eq!(
        states_to(&flow(&k), k.len() - 1, 1, (), |_, _| {}),
        Ok(vec![((), 1 << 63)])
    );
    let k = diamonds(64);
    assert_eq!(
        states_to(&flow(&k), k.len() - 1, 1, (), |_, _| {}),
        Err(NoPaths::TooManyPaths)
    );
}

#[test]
fn the_merged_walk_refuses_as_the_enumeration_does() {
    let w = |kinds: &[K], to| states_to(&flow(kinds), to, STATE_LIMIT, (), |_, _| {});
    assert_eq!(w(&[N, I, N], 2), Err(NoPaths::IndirectJump { at: at(1) }));
    assert_eq!(w(&[N, R, N], 2), Err(NoPaths::Unreached));
    assert_eq!(w(&[N, N], 2), Err(NoPaths::OutOfRange));
    // The control: a jump forward in the indirect jump's place is read.
    assert_eq!(w(&[N, J(2), N], 2), Ok(vec![((), 1)]));
}
