// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A set (atlas-choices' `sets`, decision-9) joined with a library's progress: the layouts its
//! members reach.

use std::collections::BTreeSet;

use atlas_generate::progress;

/// The layouts of `library` the set's `members` reach (ps4-abi ABI-138), by key: each an argument or the
/// return of a member ([`progress::Row::reached_from`]), and every other layout bound to a structure
/// that one of those is bound to (ps4-abi decision-22). What `tui --set` lists on the structure screen.
pub fn layouts(
    members: &BTreeSet<(String, String)>,
    library: &progress::Library,
) -> BTreeSet<String> {
    let layouts = || {
        library
            .entries
            .iter()
            .map(|e| &e.row)
            .filter(|r| r.kind == atlas_choices::names::Kind::Structure && !r.key.is_empty())
    };
    let reached: Vec<&progress::Row> = layouts()
        .filter(|r| {
            r.reached_from
                .as_ref()
                .is_some_and(|nid| members.contains(&(library.library.clone(), nid.clone())))
        })
        .collect();
    let bound: BTreeSet<&str> = reached.iter().filter_map(|r| r.name.as_deref()).collect();
    layouts()
        .filter(|r| {
            reached.iter().any(|x| x.key == r.key)
                || r.name.as_deref().is_some_and(|n| bound.contains(n))
        })
        .map(|r| r.key.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_generate::progress::Group;

    /// A library of `layouts`, each `(key, reached from, structure bound)`.
    fn library(layouts: &[(&str, &str, Option<&str>)]) -> progress::Library {
        let entry = |key: &str, from: &str, name: Option<&str>| progress::Entry {
            row: progress::Row {
                kind: atlas_choices::names::Kind::Structure,
                key: key.into(),
                name: name.map(str::to_string),
                ready: false,
                known: progress::Known::Nothing,
                reached_from: Some(from.into()),
                progress: progress::Progress {
                    elements: Vec::new(),
                    not_applicable: Vec::new(),
                },
                libc: None,
                system: None,
            },
            faults: Vec::new(),
            group: Group::Untouched,
        };
        progress::Library {
            library: "libX".into(),
            entries: layouts.iter().map(|(k, f, n)| entry(k, f, *n)).collect(),
        }
    }

    fn keys(members: &[(&str, &str)], lib: &progress::Library) -> Vec<String> {
        let members = members
            .iter()
            .map(|(l, n)| (l.to_string(), n.to_string()))
            .collect();
        layouts(&members, lib).into_iter().collect()
    }

    #[test]
    fn a_sets_layouts_are_its_functions_and_those_bound_to_the_same_structure() {
        let lib = library(&[
            ("libX:A:arg0", "A", Some("S")),
            ("libX:B:arg1", "B", Some("S")),
            ("libX:B:arg2", "B", None),
            ("libX:C:arg0", "C", Some("T")),
        ]);
        assert_eq!(
            vec!["libX:A:arg0", "libX:B:arg1"],
            keys(&[("libX", "A")], &lib)
        );
        assert_eq!(
            vec!["libX:A:arg0", "libX:B:arg1", "libX:B:arg2"],
            keys(&[("libX", "B")], &lib)
        );
        // The control: the binding taken away leaves only A's own; A of another library, nothing.
        let unbound = library(&[("libX:A:arg0", "A", Some("S")), ("libX:B:arg1", "B", None)]);
        assert_eq!(vec!["libX:A:arg0"], keys(&[("libX", "A")], &unbound));
        assert!(keys(&[("libY", "A")], &lib).is_empty());
    }
}
