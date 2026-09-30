// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-5.9's first criterion: include/, man/ and the site generated from ps4-abi's committed data at
//! b2e04c4 (measured/, names/, external/, hardware/) equal ps4-abi's outputs byte for byte. include/
//! and man/ are ps4-abi's committed files; the site is not committed there, so it is held to the
//! sha256 of every file `ps4-abi site` (ps4-abi's release build at e17b6af, which regenerated
//! b2e04c4) wrote from the same data, recorded in tests/recorded/site-b2e04c4.sha256. None of the
//! outputs carries a tool version, so nothing is excepted.

mod support;

use std::collections::BTreeMap;

use atlas_generate::reader::Paths;
use support::Scratch;

fn paths(data: &Scratch) -> Paths {
    Paths {
        measured: data.join("measured"),
        names: data.join("names"),
        external: data.join("external/ps4libdoc"),
        freebsd_man: data.join("external/freebsd-man"),
        include: data.join("include"),
    }
}

fn headers(data: &Scratch) -> BTreeMap<String, String> {
    atlas_generate::outputs::headers(
        &paths(data),
        support::pinned(),
        atlas_generate::firmware::ROWS,
    )
    .unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn the_headers_are_ps4_abis() {
    let data = support::data();
    let ours = headers(&data);
    let theirs = support::committed_under("include/orbis");
    assert!(theirs.len() > 40, "{}", theirs.len());
    assert_eq!(support::differing(&ours, &theirs), Vec::<String>::new());
}

/// The control: a names file changed changes a header, and the comparison says which.
#[test]
fn control_a_changed_names_file_changes_a_header() {
    let data = support::data();
    let path = data.join("names/libSceRandom.yaml");
    let text = std::fs::read_to_string(&path).expect("names/libSceRandom.yaml");
    // A parameter renamed: a choice, which reaches the header and nothing else.
    let renamed = text.replacen(r#""name": "buf""#, r#""name": "bytes""#, 1);
    assert_ne!(renamed, text, "libSceRandom.yaml names a parameter buf");
    std::fs::write(&path, renamed).expect("written");
    let ours = headers(&data);
    let theirs = support::committed_under("include/orbis");
    assert_eq!(
        support::differing(&ours, &theirs),
        vec!["libSceRandom.h: not ps4-abi's".to_string()]
    );
}

#[test]
fn the_libc_report_is_ps4_abis() {
    let data = support::data();
    let ours = atlas_generate::outputs::libc_report(&paths(&data), support::pinned())
        .unwrap_or_else(|e| panic!("{e}"));
    let theirs = support::committed_under("include")
        .remove("libc-report.md")
        .expect("include/libc-report.md");
    assert!(ours == theirs, "include/libc-report.md is not ps4-abi's");
}

#[test]
fn the_manual_pages_are_ps4_abis_and_lint_clean() {
    let data = support::data();
    let (ours, lint) = atlas_generate::outputs::manuals(&paths(&data), support::pinned())
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(lint, Vec::<String>::new());
    let theirs = support::committed_under("man");
    assert!(theirs.len() >= 120, "{}", theirs.len());
    assert_eq!(support::differing(&ours, &theirs), Vec::<String>::new());
}

/// The sha256 of every file ps4-abi's site wrote from b2e04c4, as `sha256  path` lines.
fn recorded_site() -> BTreeMap<String, String> {
    include_str!("recorded/site-b2e04c4.sha256")
        .lines()
        .map(|l| {
            let (sha, path) = l.split_once("  ").expect("sha256  path");
            (path.to_string(), sha.to_string())
        })
        .collect()
}

#[test]
fn the_site_is_ps4_abis() {
    let data = support::data();
    // The site offers the headers generated here, as ps4-abi's offered its committed ones.
    let include = data.join("include/orbis");
    std::fs::create_dir_all(&include).expect("include/orbis");
    for (name, text) in headers(&data) {
        std::fs::write(include.join(name), text).expect("a header");
    }
    std::fs::write(
        data.join("include/libc-report.md"),
        atlas_generate::outputs::libc_report(&paths(&data), support::pinned())
            .unwrap_or_else(|e| panic!("{e}")),
    )
    .expect("libc-report.md");
    let files = atlas_generate::outputs::site(&paths(&data), support::pinned(), &[])
        .unwrap_or_else(|e| panic!("{e}"));
    let ours: BTreeMap<String, String> = files
        .iter()
        .map(|(p, b)| (p.clone(), atlas_testkit::sha256(b)))
        .collect();
    let theirs = recorded_site();
    assert!(theirs.len() > 300, "{}", theirs.len());
    assert_eq!(support::differing(&ours, &theirs), Vec::<String>::new());
}
