// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-5.9's first criterion: include/, man/ and the site generated from ps4-abi's committed data at
//! b2e04c4 (measured/, names/, external/, hardware/) equal ps4-abi's outputs byte for byte, as
//! decision-11 renames them (atlas_testkit::rename: the banners, the schemas and the site's frame,
//! and nothing else). include/ and man/ are ps4-abi's committed files, renamed; the site is not
//! committed there, so it is held to the sha256 of every file `ps4-abi site` (ps4-abi's release
//! build at e17b6af, which regenerated b2e04c4) wrote from the same data, recorded in
//! tests/recorded/site-b2e04c4.sha256, with the rename undone on ours. None of the outputs carries a
//! tool version, so nothing else is excepted. What a header echoes of its inputs (their schemas,
//! the measuring tool's name) is the input's, ps4-abi's here.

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
        atlas_format::firmware::ROWS,
    )
    .unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn the_headers_are_ps4_abis() {
    let data = support::data();
    let ours = headers(&data);
    let theirs = support::renamed_under("include/orbis");
    assert!(theirs.len() > 40, "{}", theirs.len());
    assert_eq!(support::differing(&ours, &theirs), Vec::<String>::new());
    // The control on the rename: every header ps4-abi wrote names it, and is not what is written.
    let unrenamed = support::committed_under("include/orbis");
    assert_eq!(support::differing(&ours, &unrenamed).len(), ours.len());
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
    let theirs = support::renamed_under("include/orbis");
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
    let theirs = support::renamed_under("include")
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
    let theirs = support::renamed_under("man");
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
    // ps4-abi's site is held only by its files' sha256, so the rename is undone on ours. That is
    // the rename's inverse only where ps4-abi wrote none of orbatlas's phrases: not in its outputs
    // the site carries, nor in the frame and assets it wrote.
    // The index lists each file it offers with its size, which the rename changed by as many bytes
    // as it changed the file: the size is undone with it.
    let size = |p: &str, n: usize| format!("{p}</a> <span class=\"faint\">{n} bytes</span>");
    let sizes: Vec<(String, String)> = files
        .iter()
        .filter(|(p, _)| p.starts_with("include/"))
        .filter_map(|(p, b)| {
            let t = std::str::from_utf8(b).ok()?;
            let theirs = atlas_testkit::rename::unrenamed(t).len();
            Some((size(p, b.len()), size(p, theirs)))
        })
        .collect();
    assert!(sizes.len() > 40, "{}", sizes.len());
    let undone = |p: &str, b: &Vec<u8>| match std::str::from_utf8(b) {
        Ok(t) => {
            let mut t = atlas_testkit::rename::unrenamed(t);
            if p == "index.html" {
                for (ours, theirs) in &sizes {
                    assert!(t.contains(ours.as_str()), "index.html lists {ours}");
                    t = t.replace(ours.as_str(), theirs);
                }
            }
            t.into_bytes()
        }
        Err(_) => b.clone(),
    };
    for (path, text) in support::committed_under("include")
        .iter()
        .chain(&support::committed_under("man"))
    {
        assert_eq!(
            atlas_testkit::rename::holds_no_new_phrase(text),
            Vec::<&str>::new(),
            "{path}"
        );
    }
    let ours: BTreeMap<String, String> = files
        .iter()
        .map(|(p, b)| (p.clone(), atlas_testkit::sha256(&undone(p, b))))
        .collect();
    let theirs = recorded_site();
    assert!(theirs.len() > 300, "{}", theirs.len());
    assert_eq!(support::differing(&ours, &theirs), Vec::<String>::new());
    // The control: the site as written names orbatlas, so no page with the frame is ps4-abi's.
    let written: BTreeMap<String, String> = files
        .iter()
        .map(|(p, b)| (p.clone(), atlas_testkit::sha256(b)))
        .collect();
    let html: Vec<&String> = files.keys().filter(|p| p.ends_with(".html")).collect();
    assert!(html.len() > 100, "{}", html.len());
    for p in html {
        assert_ne!(written.get(p), theirs.get(p), "{p}");
    }
}
