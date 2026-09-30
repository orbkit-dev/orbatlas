// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The fixtures themselves: each assembles, names are unique, expectations agree with each other.

mod support;

use support::cases::*;

#[test]
fn every_case_assembles_into_an_elf() {
    for f in all() {
        let elf = f.elf();
        assert_eq!(&elf[..4], b"\x7fELF", "{}", f.name);
        assert!(!f.bytes().is_empty(), "{}", f.name);
    }
}

#[test]
fn names_are_unique() {
    let mut names: Vec<_> = all().iter().map(|f| f.name).collect();
    names.sort();
    let n = names.len();
    names.dedup();
    assert_eq!(n, names.len());
}

#[test]
fn expectations_are_consistent() {
    for f in all() {
        let e = f.expect;
        let highest = e.ints.iter().map(|(i, _)| i + 1).max();
        // Arity is the highest observed register, as a lower bound, and nothing else.
        assert_eq!(e.arity, highest, "{}", f.name);
        for field in e.fields {
            assert!(
                e.ints.contains(&(field.arg, Class::Pointer)),
                "{}: a field on a non-pointer argument",
                f.name
            );
        }
    }
}
