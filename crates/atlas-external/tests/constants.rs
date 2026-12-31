// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi decision-41: a FreeBSD constant family read from the pinned tree by the pinned clang, and
//! transposed into external/ and held to it. (The sets and bindings of names/ are atlas-choices'.)

mod support;

use std::collections::BTreeSet;

use atlas_external::constants::{self, Families};
use support::Scratch;

/// AC2: FreeBSD 11's CLOCK_* family, by the pinned clang, with CLOCK_PROCESS_CPUTIME_ID 15 at
/// sys/sys/time.h:401; a prefix nothing defines yields nothing, and a function-like macro is none.
#[test]
fn freebsds_clock_family_is_read_from_the_pinned_header() {
    let tree = support::tree("5ed7eb0d97ba");
    let bin = support::bin();
    let family = atlas_external::constants::read_family(&tree, &bin, "sys/sys/time.h", "CLOCK_")
        .expect("reads");
    assert!(
        family.contains(&("CLOCK_PROCESS_CPUTIME_ID".into(), 15, 401)),
        "{family:#?}"
    );
    assert!(family
        .iter()
        .any(|(n, v, _)| n == "CLOCK_REALTIME" && *v == 0));
    let none =
        atlas_external::constants::read_family(&tree, &bin, "sys/sys/time.h", "CLOCK_NOSUCH_")
            .expect("reads");
    assert!(none.is_empty(), "{none:#?}");
}

/// The families a set takes are transposed, and the gate's comparison catches an edited value;
/// what is transposed reads back as what the tree gives. The controls: an edited value, a family of a
/// tree nobody pinned, and nothing asked for, nothing written.
#[test]
fn a_family_is_transposed_and_an_edited_value_is_caught() {
    let trees = atlas_testkit::pins::trees::<atlas_external::Tree>();
    let bin = support::bin();
    let wanted: BTreeSet<(String, String, String)> =
        [("11".into(), "sys/sys/time.h".into(), "CLOCK_".into())].into();
    let files = constants::transpose(&trees, &bin, &wanted).expect("transposes");
    let name = "constants/5ed7eb0d97ba/sys/sys/time.h/CLOCK_.tsv";
    let text = files
        .get(name)
        .unwrap_or_else(|| panic!("{:?}", files.keys()));
    assert!(
        text.contains("\n15\tCLOCK_PROCESS_CPUTIME_ID\t401\n"),
        "{text}"
    );
    let s = Scratch::new("constants");
    for (n, t) in &files {
        let p = s.0.join(n);
        std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
        std::fs::write(p, t).expect("written");
    }
    assert!(atlas_external::freebsd_doc::stale(&s.0, &files).is_empty());
    let transposed = constants::Transposed {
        trees: &trees,
        dir: &s.0,
    };
    let pinned = constants::Pinned::new(trees.clone(), bin.clone());
    let read = |f: &dyn Families| f.family("11", "sys/sys/time.h", "CLOCK_").expect("read");
    assert_eq!(read(&pinned), read(&transposed));
    // Control: a value edited by hand is not what the transposition writes.
    let edited = text.replace(
        "15\tCLOCK_PROCESS_CPUTIME_ID",
        "16\tCLOCK_PROCESS_CPUTIME_ID",
    );
    std::fs::write(s.0.join(name), edited).expect("edited");
    assert_eq!(1, atlas_external::freebsd_doc::stale(&s.0, &files).len());
    assert_ne!(read(&pinned), read(&transposed));
    let unpinned: BTreeSet<(String, String, String)> =
        [("4".into(), "sys/sys/time.h".into(), "CLOCK_".into())].into();
    assert!(constants::transpose(&trees, &bin, &unpinned).is_err());
    assert!(constants::transpose(&trees, &bin, &BTreeSet::new())
        .expect("transposes")
        .is_empty());
}

/// atl-107.75: a family's header is one of the tree: a path out of it is none. The control: the same
/// header named straight.
#[test]
fn a_family_s_header_is_one_of_the_tree() {
    use atlas_external::constants::include_name;
    assert_eq!(Some("sys/time.h".into()), include_name("sys/sys/time.h"));
    assert_eq!(None, include_name("sys/sys/../sys/time.h"));
    assert_eq!(None, include_name("include/../../outside.h"));
}

/// atl-107.98: FreeBSD 11 says which names of its families are second names: by the body
/// (`MAP_COPY MAP_PRIVATE`) or the comment (`O_SYNC`, a "POSIX synonym for O_FSYNC"). The control:
/// PTHREAD_CANCEL_ holds two families, whose two zeros it does not say are one constant. AF_LOCAL
/// and AF_UNIX stand for each other and are one; AF_INET6_SDP and AF_MAX are both 42 and are not.
#[test]
fn freebsd_says_which_names_are_second_names() {
    let pinned = constants::Pinned::new(vec![support::tree("5ed7eb0d97ba")], support::bin());
    let second = |header: &str, prefix: &str| -> Vec<(String, String)> {
        let found = pinned.second_names("11", header, prefix);
        found.into_iter().collect()
    };
    let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
    assert_eq!(
        second("sys/sys/mman.h", "MAP_"),
        [
            pair("MAP_ANONYMOUS", "MAP_ANON"),
            pair("MAP_COPY", "MAP_PRIVATE")
        ]
    );
    let open = second("sys/sys/fcntl.h", "O_");
    assert!(open.contains(&pair("O_SYNC", "O_FSYNC")), "{open:?}");
    assert_eq!(second("include/pthread.h", "PTHREAD_CANCEL_"), []);
    let of_af = pinned.second_names("11", "sys/sys/socket.h", "AF_");
    assert_eq!(
        (&*of_af["AF_LOCAL"], &*of_af["AF_UNIX"]),
        ("AF_UNIX", "AF_LOCAL")
    );
    assert!(constants::one_constant(&of_af, "AF_LOCAL", "AF_UNIX"));
    assert!(!constants::one_constant(&of_af, "AF_INET6_SDP", "AF_MAX"));
}
