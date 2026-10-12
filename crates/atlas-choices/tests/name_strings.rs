// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A name for an unnamed export from its image's strings (ATL-59.5, docs/ui/differences.md B5).
//! The bytes are built here with names planted in them, each NID computed by atlas_shared::nid;
//! every rule is held on several inputs, each with a control: a string whose NID nobody asked for,
//! a NID with no string, a string the rule leaves out.

use atlas_choices::name_strings::{candidates, names_from_strings, StringName, MAX_LEN, MIN_LEN};
use atlas_shared::nid;

fn found(name: &str, offset: usize) -> StringName {
    StringName {
        nid: nid(name),
        name: name.into(),
        offset,
    }
}

fn none() -> Vec<StringName> {
    Vec::new()
}

/// Where `needle` first lies in `hay`.
fn at(hay: &[u8], needle: &str) -> usize {
    hay.windows(needle.len())
        .position(|w| w == needle.as_bytes())
        .unwrap()
}

/// An image's bytes as a string table and code would hold them: binary noise, NUL-ended strings,
/// a format string.
fn image(strings: &[&str]) -> Vec<u8> {
    let mut out = vec![
        0x7f, b'E', b'L', b'F', 2, 1, 1, 9, 0, 0, 0xff, 0xfe, 0x90, 0xc3,
    ];
    for s in strings {
        out.extend_from_slice(s.as_bytes());
        out.push(0);
        out.extend_from_slice(&[0xe8, 0x01, 0x00, 0x00, 0x00]);
    }
    out.extend_from_slice(&[0x00, 0x48, 0x89, 0xe5]);
    out
}

#[test]
fn the_limits_are_three_and_1024() {
    assert_eq!(MIN_LEN, 3);
    assert_eq!(MAX_LEN, 1024);
}

#[test]
fn a_candidate_is_a_run_of_identifier_bytes() {
    assert_eq!(candidates(b"\0sceKernelOpen\0"), [(1, "sceKernelOpen")]);
    assert_eq!(
        candidates(b"sceKernelOpen: failed %d\n"),
        [(0, "sceKernelOpen"), (15, "failed")]
    );
    assert_eq!(
        candidates(b"sceFoo.bar$baz@qux"),
        [(0, "sceFoo"), (7, "bar"), (11, "baz"), (15, "qux")]
    );
    // A run that ends the bytes.
    assert_eq!(candidates(b"\x01\x02xyzzy"), [(2, "xyzzy")]);
    assert!(candidates(b"").is_empty());
    assert!(candidates(b"\0\xff\0 -+").is_empty());
}

#[test]
fn a_candidate_is_three_bytes_or_more() {
    assert_eq!(candidates(b"ab\0abc\0a\0"), [(3, "abc")]);
    assert!(candidates(b"%d %s").is_empty());
}

#[test]
fn leading_digits_are_dropped() {
    assert_eq!(candidates(b"12sceFoo\0"), [(2, "sceFoo")]);
    assert_eq!(candidates(b"\x009_open"), [(2, "_open"), (3, "open")]);
    // Digits alone, or with too little after them, give nothing.
    assert!(candidates(b"123\0").is_empty());
    assert!(candidates(b"1234ab\0").is_empty());
    // A digit inside or at the end of a run stays.
    assert_eq!(candidates(b"sceKernelMmap2\0"), [(0, "sceKernelMmap2")]);
}

#[test]
fn a_run_with_leading_underscores_is_tried_without_them_too() {
    assert_eq!(candidates(b"_sceFoo\0"), [(0, "_sceFoo"), (1, "sceFoo")]);
    assert_eq!(candidates(b"\0__error"), [(1, "__error"), (3, "error")]);
    // The rest must start with a letter and be three bytes or more.
    assert_eq!(candidates(b"_ab\0"), [(0, "_ab")]);
    assert_eq!(candidates(b"_12ab\0"), [(0, "_12ab")]);
    assert_eq!(candidates(b"___\0"), [(0, "___")]);
    // An underscore inside a run is part of it.
    assert_eq!(candidates(b"pthread_create"), [(0, "pthread_create")]);
}

#[test]
fn a_run_longer_than_1024_bytes_is_no_candidate() {
    let longest = "a".repeat(MAX_LEN);
    let mut bytes = vec![0u8];
    bytes.extend_from_slice(longest.as_bytes());
    assert_eq!(candidates(&bytes), [(1, longest.as_str())]);
    let longer = "b".repeat(MAX_LEN + 1);
    let mut bytes = vec![0u8];
    bytes.extend_from_slice(longer.as_bytes());
    bytes.extend_from_slice(b"\0abc");
    assert_eq!(candidates(&bytes), [(MAX_LEN + 3, "abc")]);
    // Counted after its leading digits.
    let digits = format!("99{longest}");
    assert_eq!(candidates(digits.as_bytes()), [(2, longest.as_str())]);
}

#[test]
fn a_byte_outside_ascii_ends_a_run() {
    assert_eq!(
        candidates(b"\xffsce\xc3\xa9Foo\x80bar"),
        [(1, "sce"), (6, "Foo"), (10, "bar")]
    );
}

#[test]
fn a_string_that_hashes_to_an_unnamed_nid_is_proposed() {
    let bytes = image(&["sceTinyHidden", "sceTinyOther: %s failed", "sceTinyDecoy"]);
    let unnamed = [
        nid("sceTinyHidden"),
        nid("sceTinyOther"),
        nid("sceTinyAbsent"),
    ];
    let unnamed: Vec<&str> = unnamed.iter().map(String::as_str).collect();
    assert_eq!(
        names_from_strings(&bytes, &unnamed),
        [
            found("sceTinyHidden", at(&bytes, "sceTinyHidden")),
            found("sceTinyOther", at(&bytes, "sceTinyOther")),
        ]
    );
    // The control: sceTinyDecoy lies there too, but nobody asked for its NID.
    let decoy = nid("sceTinyDecoy");
    assert_eq!(
        names_from_strings(&bytes, &[decoy.as_str()]),
        [found("sceTinyDecoy", at(&bytes, "sceTinyDecoy"))]
    );
    assert_eq!(names_from_strings(&bytes, &[]), none());
}

#[test]
fn a_nid_with_no_string_gets_nothing() {
    let bytes = image(&["sceTinyHidden"]);
    let absent = nid("sceTinyAbsent");
    assert_eq!(names_from_strings(&bytes, &[absent.as_str()]), none());
    assert_eq!(names_from_strings(b"", &[absent.as_str()]), none());
    // Not a NID at all.
    assert_eq!(names_from_strings(&bytes, &["sceTinyHidden"]), none());
}

#[test]
fn the_proposals_go_by_offset_whatever_order_the_nids_come_in() {
    let bytes = image(&["sceTinyZeta", "sceTinyAlpha", "sceTinyMid"]);
    let nids = [nid("sceTinyMid"), nid("sceTinyAlpha"), nid("sceTinyZeta")];
    let unnamed: Vec<&str> = nids.iter().map(String::as_str).collect();
    assert_eq!(
        names_from_strings(&bytes, &unnamed),
        [
            found("sceTinyZeta", at(&bytes, "sceTinyZeta")),
            found("sceTinyAlpha", at(&bytes, "sceTinyAlpha")),
            found("sceTinyMid", at(&bytes, "sceTinyMid")),
        ]
    );
}

#[test]
fn a_name_found_twice_is_proposed_once_at_its_first_offset() {
    let bytes = image(&["sceTinyTwice", "noise", "sceTinyTwice"]);
    let twice = nid("sceTinyTwice");
    let first = at(&bytes, "sceTinyTwice");
    assert_eq!(
        names_from_strings(&bytes, &[twice.as_str(), twice.as_str()]),
        [found("sceTinyTwice", first)]
    );
}

#[test]
fn a_name_under_underscores_is_found_with_them_and_without() {
    let bytes = image(&["_sceTinyUnder", "__error", "__x_y"]);
    let under = nid("sceTinyUnder");
    assert_eq!(
        names_from_strings(&bytes, &[under.as_str()]),
        [found("sceTinyUnder", at(&bytes, "_sceTinyUnder") + 1)]
    );
    let with = nid("_sceTinyUnder");
    assert_eq!(
        names_from_strings(&bytes, &[with.as_str(), under.as_str()]),
        [
            found("_sceTinyUnder", at(&bytes, "_sceTinyUnder")),
            found("sceTinyUnder", at(&bytes, "_sceTinyUnder") + 1),
        ]
    );
    let error = nid("__error");
    assert_eq!(
        names_from_strings(&bytes, &[error.as_str()]),
        [found("__error", at(&bytes, "__error"))]
    );
    // The control: only the whole run and the run without all its leading underscores are tried.
    let one = nid("_error");
    assert_eq!(names_from_strings(&bytes, &[one.as_str()]), none());
    let x = nid("_x_y");
    assert_eq!(names_from_strings(&bytes, &[x.as_str()]), none());
}

#[test]
fn a_name_inside_a_longer_run_is_not_found() {
    let bytes = image(&["sceTinyHiddenImpl", "XsceTinyHidden"]);
    let hidden = nid("sceTinyHidden");
    assert_eq!(names_from_strings(&bytes, &[hidden.as_str()]), none());
    // The control: the same name with a byte that ends the run before it.
    let bytes = image(&["X.sceTinyHidden"]);
    assert_eq!(
        names_from_strings(&bytes, &[hidden.as_str()]),
        [found("sceTinyHidden", at(&bytes, "sceTinyHidden"))]
    );
}

#[test]
fn a_name_after_digits_is_found_past_them() {
    let bytes = image(&["7sceTinyAfterDigit"]);
    let after = nid("sceTinyAfterDigit");
    assert_eq!(
        names_from_strings(&bytes, &[after.as_str()]),
        [found(
            "sceTinyAfterDigit",
            at(&bytes, "7sceTinyAfterDigit") + 1
        )]
    );
    // The digit is not part of the name tried.
    let with = nid("7sceTinyAfterDigit");
    assert_eq!(names_from_strings(&bytes, &[with.as_str()]), none());
}

#[test]
fn the_lengths_bound_what_is_found() {
    let bytes = image(&["abc", "ab"]);
    let (abc, ab) = (nid("abc"), nid("ab"));
    assert_eq!(
        names_from_strings(&bytes, &[abc.as_str(), ab.as_str()]),
        [found("abc", at(&bytes, "abc"))]
    );
    let longest = "n".repeat(MAX_LEN);
    let longer = "m".repeat(MAX_LEN + 1);
    let bytes = image(&[&longest, &longer]);
    let nids = [nid(&longest), nid(&longer)];
    let unnamed: Vec<&str> = nids.iter().map(String::as_str).collect();
    assert_eq!(
        names_from_strings(&bytes, &unnamed),
        [found(&longest, at(&bytes, &longest))]
    );
}

#[test]
fn the_whole_image_is_searched() {
    // A megabyte of bytes that are no identifier, then the name at its end.
    let mut bytes = vec![0xaau8; 1 << 20];
    bytes.extend_from_slice(b"\0sceTinyAtTheEnd");
    let end = nid("sceTinyAtTheEnd");
    assert_eq!(
        names_from_strings(&bytes, &[end.as_str()]),
        [found("sceTinyAtTheEnd", (1 << 20) + 1)]
    );
}
