// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! SEE ALSO by a shared caller (ATL-63, docs/ui/redesign.md 12.10): the functions a caller calls
//! together with this one, the caller named. Each rule is held on several inputs, each with a
//! control that differs only where the rule bites.

use std::collections::{BTreeMap, BTreeSet};

use atlas_choices::see_also::callers::{breadth, shared_caller_proposals, SharedCaller};

/// `function -> callers`, from literal pairs.
fn map(entries: &[(&str, &[&str])]) -> BTreeMap<String, BTreeSet<String>> {
    entries
        .iter()
        .map(|(f, cs)| (f.to_string(), cs.iter().map(|c| c.to_string()).collect()))
        .collect()
}

fn none() -> Vec<SharedCaller> {
    Vec::new()
}

fn p(function: &str, caller: &str, shared: usize) -> SharedCaller {
    SharedCaller {
        function: function.into(),
        caller: caller.into(),
        shared,
    }
}

/// A library whose callers are invented: two in a.sprx, one in b.elf and c.elf, and one in
/// init.sprx that calls six of its functions.
fn library() -> BTreeMap<String, BTreeSet<String>> {
    map(&[
        (
            "sceKernelUnlink",
            &[
                "a.sprx fn_100",
                "a.sprx fn_200",
                "b.elf main",
                "init.sprx fn_9",
            ],
        ),
        ("sceKernelUnlinkat", &["a.sprx fn_100", "a.sprx fn_200"]),
        ("sceKernelOpen", &["a.sprx fn_100", "c.elf fn_7"]),
        ("sceKernelStat", &["b.elf main", "a.sprx fn_100"]),
        ("sceKernelClose", &["c.elf fn_7"]),
        ("sceKernelX1", &["init.sprx fn_9"]),
        ("sceKernelX2", &["init.sprx fn_9"]),
        ("sceKernelX3", &["init.sprx fn_9"]),
        ("sceKernelX4", &["init.sprx fn_9"]),
        ("sceKernelX5", &["init.sprx fn_9"]),
        ("sceKernelNever", &[]),
    ])
}

#[test]
fn breadth_is_how_many_functions_a_caller_calls() {
    let lib = library();
    assert_eq!(breadth("a.sprx fn_100", &lib), 4);
    assert_eq!(breadth("a.sprx fn_200", &lib), 2);
    assert_eq!(breadth("b.elf main", &lib), 2);
    assert_eq!(breadth("c.elf fn_7", &lib), 2);
    assert_eq!(breadth("init.sprx fn_9", &lib), 6);
    // The control: a caller of none of them.
    assert_eq!(breadth("d.elf fn_1", &lib), 0);
    assert_eq!(breadth("", &lib), 0);
}

#[test]
fn on_unlink_every_function_sharing_a_caller_is_proposed_in_order() {
    assert_eq!(
        shared_caller_proposals("sceKernelUnlink", &library(), 8),
        vec![
            p("sceKernelStat", "b.elf main", 2),
            p("sceKernelUnlinkat", "a.sprx fn_200", 2),
            p("sceKernelOpen", "a.sprx fn_100", 1),
            p("sceKernelX1", "init.sprx fn_9", 1),
            p("sceKernelX2", "init.sprx fn_9", 1),
            p("sceKernelX3", "init.sprx fn_9", 1),
            p("sceKernelX4", "init.sprx fn_9", 1),
            p("sceKernelX5", "init.sprx fn_9", 1),
        ]
    );
}

#[test]
fn a_function_sharing_no_caller_is_not_proposed() {
    let lib = library();
    let on_open = shared_caller_proposals("sceKernelOpen", &lib, 8);
    assert_eq!(
        on_open,
        vec![
            p("sceKernelClose", "c.elf fn_7", 1),
            p("sceKernelStat", "a.sprx fn_100", 1),
            p("sceKernelUnlink", "a.sprx fn_100", 1),
            p("sceKernelUnlinkat", "a.sprx fn_100", 1),
        ]
    );
    // sceKernelClose shares only c.elf fn_7 with sceKernelOpen.
    assert_eq!(
        shared_caller_proposals("sceKernelClose", &lib, 8),
        vec![p("sceKernelOpen", "c.elf fn_7", 1)]
    );
    assert!(!on_open.iter().any(|s| s.function.starts_with("sceKernelX")));
}

#[test]
fn the_caller_named_calls_the_fewest_functions() {
    // Unlinkat shares fn_100 (four functions) and fn_200 (two): fn_200 is named.
    let lib = library();
    let on_unlink = shared_caller_proposals("sceKernelUnlink", &lib, 8);
    let unlinkat = on_unlink
        .iter()
        .find(|s| s.function == "sceKernelUnlinkat")
        .unwrap();
    assert_eq!(unlinkat.caller, "a.sprx fn_200");
    // The control: fn_200 calling two more functions makes fn_100 the narrower.
    let mut wider = lib.clone();
    for f in ["sceKernelW1", "sceKernelW2", "sceKernelW3"] {
        wider.insert(f.into(), ["a.sprx fn_200".to_string()].into());
    }
    let on_unlink = shared_caller_proposals("sceKernelUnlink", &wider, 8);
    let unlinkat = on_unlink
        .iter()
        .find(|s| s.function == "sceKernelUnlinkat")
        .unwrap();
    assert_eq!(unlinkat.caller, "a.sprx fn_100");
}

#[test]
fn callers_of_the_same_breadth_go_by_id() {
    let both = map(&[
        ("sceFoo", &["z caller", "a caller"]),
        ("sceBar", &["z caller", "a caller"]),
    ]);
    assert_eq!(
        shared_caller_proposals("sceFoo", &both, 8),
        vec![p("sceBar", "a caller", 2)]
    );
    // The control: `a caller` calling one more function leaves `z caller` the narrower.
    let wider = map(&[
        ("sceFoo", &["z caller", "a caller"]),
        ("sceBar", &["z caller", "a caller"]),
        ("sceBaz", &["a caller"]),
    ]);
    assert_eq!(
        shared_caller_proposals("sceFoo", &wider, 8),
        vec![p("sceBar", "z caller", 2), p("sceBaz", "a caller", 1)]
    );
}

#[test]
fn more_shared_callers_come_before_a_narrower_caller() {
    let lib = map(&[
        ("f", &["wide1", "wide2", "narrow"]),
        ("g", &["wide1", "wide2"]),
        ("k", &["narrow"]),
        ("h1", &["wide1", "wide2"]),
        ("h2", &["wide1", "wide2"]),
        ("h3", &["wide1", "wide2"]),
        ("h4", &["wide1", "wide2"]),
    ]);
    assert_eq!(
        shared_caller_proposals("f", &lib, 2),
        vec![p("g", "wide1", 2), p("h1", "wide1", 2)]
    );
    let all = shared_caller_proposals("f", &lib, 10);
    assert_eq!(all.len(), 6);
    assert_eq!(all[5], p("k", "narrow", 1));
}

#[test]
fn of_the_same_shared_count_the_narrower_caller_comes_first() {
    // zeta's caller calls two functions, alpha's three: zeta first, though alpha sorts first.
    let lib = map(&[
        ("f", &["n1", "n2"]),
        ("zeta", &["n1"]),
        ("alpha", &["n2"]),
        ("other", &["n2"]),
    ]);
    assert_eq!(
        shared_caller_proposals("f", &lib, 8),
        vec![p("zeta", "n1", 1), p("alpha", "n2", 1), p("other", "n2", 1)]
    );
    // The control: the same breadth on both sides puts them by name.
    let even = map(&[("f", &["n1", "n2"]), ("zeta", &["n1"]), ("alpha", &["n2"])]);
    assert_eq!(
        shared_caller_proposals("f", &even, 8),
        vec![p("alpha", "n2", 1), p("zeta", "n1", 1)]
    );
}

#[test]
fn limit_cuts_after_the_order() {
    let lib = library();
    let all = shared_caller_proposals("sceKernelUnlink", &lib, 100);
    assert_eq!(all.len(), 8);
    assert_eq!(
        shared_caller_proposals("sceKernelUnlink", &lib, 3),
        all[..3]
    );
    assert_eq!(shared_caller_proposals("sceKernelUnlink", &lib, 0), none());
}

#[test]
fn nothing_is_proposed_without_a_caller_of_own() {
    let lib = library();
    assert_eq!(shared_caller_proposals("sceKernelNever", &lib, 8), none());
    assert_eq!(shared_caller_proposals("sceKernelMissing", &lib, 8), none());
    assert_eq!(
        shared_caller_proposals("sceKernelUnlink", &BTreeMap::new(), 8),
        none()
    );
    // A function with no caller is never proposed, whatever own's callers are.
    assert!(!shared_caller_proposals("sceKernelUnlink", &lib, 100)
        .iter()
        .any(|s| s.function == "sceKernelNever"));
}

#[test]
fn own_is_never_proposed_even_where_it_calls_itself() {
    let lib = map(&[
        ("sceRecurse", &["sceRecurse", "a.elf main"]),
        ("sceOther", &["a.elf main"]),
    ]);
    assert_eq!(
        shared_caller_proposals("sceRecurse", &lib, 8),
        vec![p("sceOther", "a.elf main", 1)]
    );
}
