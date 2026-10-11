// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A generated header compiled alone for the console, nothing written (ATL-17): its asserts hold,
//! one that does not hold fails naming it, and the compile is the console's, not the host's.

mod support;

use std::collections::BTreeMap;

use atlas_generate::compile::compile_alone;

fn files(asserts: &str) -> BTreeMap<String, String> {
    let mut f = BTreeMap::new();
    f.insert(
        "types.h".to_string(),
        atlas_generate::generate::TYPES_H.to_string(),
    );
    f.insert(
        "libX.h".to_string(),
        format!("#include <orbis/types.h>\n{asserts}"),
    );
    f
}

#[test]
fn a_header_s_asserts_are_held_compiled_alone_for_the_console() {
    let bin = support::pinned().bin.clone();
    // long double is 16 bytes on the console's amd64 and 8 on an arm64 macOS host.
    let holds = files(
        "_Static_assert(sizeof(uint32_t) == 4, \"w\");\n\
         _Static_assert(sizeof(long double) == 16, \"the console's\");\n",
    );
    assert_eq!(compile_alone(&bin, &holds, "libX.h", None), Ok(Ok(2)));
    // Control: an assert that does not hold fails, and says which.
    let fails = files("_Static_assert(sizeof(uint32_t) == 8, \"planted\");\n");
    match compile_alone(&bin, &fails, "libX.h", None) {
        Ok(Err((1, error))) => assert!(error.contains("planted"), "{error}"),
        other => panic!("{other:?}"),
    }
    // A header not generated is not compiled.
    assert!(compile_alone(&bin, &holds, "libY.h", None).is_err());
}

/// decision-19: a header that includes a FreeBSD family's header compiles against the pinned
/// tree's headers, and its names are the tree's; the control, the same header with no tree given,
/// does not compile.
#[test]
fn a_header_including_freebsd_s_compiles_against_the_pinned_tree() {
    let pinned = support::pinned();
    let tree = pinned.trees.first().expect("a pinned tree");
    let with = files(
        "#include <sys/time.h>\n\
         _Static_assert(CLOCK_MONOTONIC == 4, \"FreeBSD's\");\n",
    );
    assert_eq!(
        compile_alone(&pinned.bin, &with, "libX.h", Some(tree)),
        Ok(Ok(1))
    );
    match compile_alone(&pinned.bin, &with, "libX.h", None) {
        Ok(Err((1, error))) => assert!(error.contains("sys/time.h"), "{error}"),
        other => panic!("{other:?}"),
    }
}
