// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The platforms a store holds (atlas-project, which depends on nothing of ours) and those a
//! measured file may name (atlas-shared) are written twice, since neither crate may hold the other;
//! atlas-app holds both, so here they are held equal.

/// Where `a` and `b` differ, as a platform named by one only, or the same platforms ordered
/// otherwise.
fn differences(a: &[&str], b: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = a
        .iter()
        .filter(|p| !b.contains(p))
        .map(|p| format!("{p}: the store's only"))
        .collect();
    out.extend(
        b.iter()
            .filter(|p| !a.contains(p))
            .map(|p| format!("{p}: measured/'s only")),
    );
    if out.is_empty() && a != b {
        out.push(format!("ordered otherwise: {a:?}, {b:?}"));
    }
    out
}

/// The control: a platform one list lacks is caught, and so is another order.
#[test]
fn the_stores_platforms_are_measureds() {
    let (store, measured) = (
        atlas_project::store::PLATFORMS,
        atlas_shared::roots::PLATFORMS,
    );
    assert_eq!(differences(store, measured), Vec::<String>::new());
    assert_eq!(
        differences(&store[..1], measured),
        vec![format!("{}: measured/'s only", measured[1])]
    );
    let reversed: Vec<&str> = store.iter().rev().copied().collect();
    assert_eq!(differences(&reversed, measured).len(), 1);
}
