// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-5.9's first criterion, since ATL-9.6 held to a recording: include/, man/ and the site
//! generated from the reference data (orbdata at the commit pins.toml pins: measured/, names/,
//! external/, hardware/) are, file for file, the sha256 recorded in tests/recorded/outputs.sha256.
//! A data repository holds no outputs: they are orbabi's. The recording, made by this generator
//! from orbdata at 64523d0, is orbabi's committed include/, man/ and site/ at 8312a65 file for file
//! (the same 475 paths and sha256), and its include/ and man/ were ps4-abi's committed ones at
//! b2e04c4 byte for byte but for decision-11's rename, the measuring digest and decision-14's mask
//! (ATL-9.6's notes). It is a list of sha256 rather than a pin of orbabi, so the front ends' tests,
//! which may not hold atlas-testkit, read it too. None of the outputs carries a tool version, so
//! nothing is excepted.
//!
//! An output changed on purpose is recorded again with `ORBATLAS_RECORD=outputs cargo test -p
//! atlas-generate --test parity`, which writes the recording and fails; run again without it.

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

/// include/ and man/ from `data`, and the site over those headers, each by its path (the site's
/// under `site/`) with its sha256.
fn generated(data: &Scratch) -> BTreeMap<String, String> {
    let outputs = support::outputs(&paths(data));
    let mut out: BTreeMap<String, String> = outputs
        .iter()
        .map(|(p, b)| (p.clone(), atlas_testkit::sha256(b)))
        .collect();
    // The site offers the headers generated here.
    support::write_all(
        &data.0,
        outputs
            .into_iter()
            .filter(|(p, _)| p.starts_with("include/"))
            .collect(),
    );
    let site = atlas_generate::outputs::site(&paths(data), support::pinned(), &[])
        .unwrap_or_else(|e| panic!("{e}"));
    for (p, b) in site {
        out.insert(format!("site/{p}"), atlas_testkit::sha256(&b));
    }
    out
}

#[test]
fn the_outputs_are_the_recorded_ones() {
    let ours = generated(&support::data());
    if std::env::var("ORBATLAS_RECORD").as_deref() == Ok("outputs") {
        let text: String = ours.iter().map(|(p, s)| format!("{s}  {p}\n")).collect();
        let at =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/recorded/outputs.sha256");
        std::fs::write(&at, text).expect("the recording written");
        panic!(
            "{} recorded: run again without ORBATLAS_RECORD",
            at.display()
        );
    }
    let theirs = support::recorded();
    let count = |prefix: &str| theirs.keys().filter(|p| p.starts_with(prefix)).count();
    assert!(count("include/orbis/") > 40, "{}", count("include/orbis/"));
    assert!(count("man/") >= 120, "{}", count("man/"));
    assert!(count("site/") > 300, "{}", count("site/"));
    assert!(theirs.contains_key("include/libc-report.md"));
    assert_eq!(support::differing(&ours, &theirs), Vec::<String>::new());
}

/// The control: a names file changed changes its header, and the comparison says so; of include/,
/// nothing else.
#[test]
fn control_a_changed_names_file_changes_its_header() {
    let data = support::data();
    let path = data.join("names/libSceRandom.yaml");
    let text = std::fs::read_to_string(&path).expect("names/libSceRandom.yaml");
    // A parameter renamed: a choice, which reaches the header and nothing else of include/.
    let renamed = text.replacen(r#""name": "buf""#, r#""name": "bytes""#, 1);
    assert_ne!(renamed, text, "libSceRandom.yaml names a parameter buf");
    std::fs::write(&path, renamed).expect("written");
    let ours = generated(&data);
    let differing = support::differing(&ours, &support::recorded());
    let include: Vec<&String> = differing
        .iter()
        .filter(|p| p.starts_with("include/"))
        .collect();
    assert_eq!(
        include,
        ["include/orbis/libSceRandom.h: not the recorded one"]
    );
}
