// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi decision-29's nested roots, as the generator's readers see them (ps4-abi ABI-115): a root nested under
//! `measured/` changes nothing a single-root command outputs. The optional keys' validation, and
//! the PS5 runs' ingest, are atlas-measure's (ATL-5.7), as are the xrefs' files.
//!
//! ⚠ The nested roots are paired with the same file placed where a single-root reader does read it.
//!
//! The data is written for the tests (decision-22: no entry of orbdata's): libSceIme's measurement
//! (tests/ime), the test names document, and caller corpora and a console file of the right shape
//! written here.

mod ime;
mod support;

use std::path::{Path, PathBuf};

use atlas_generate::{generate, progress};
use serde_json::{json, Value};

/// No ps4libdoc: nothing here names an export the names file does not.
fn external() -> PathBuf {
    PathBuf::from("/nonexistent/external/ps4libdoc")
}

/// A caller corpus of libSceIme written for the test, of `id`, against the image of
/// libSceIme's measurement (tests/ime), calling nothing measured.
fn corpus(id: &str) -> Value {
    let sha = ime::measured()["image"]["sha256"].clone();
    json!({"library": "libSceIme", "callee": {"firmware": "11.00", "image_sha256": sha,
                      "measured": "measured/ps4/libSceIme/"},
           "corpus": {"id": id, "images": 1,
                      "name": format!("a corpus written for the tests ({id})")},
           "functions": {}})
}

fn write(to: &Path, text: &str) {
    std::fs::create_dir_all(to.parent().expect("a parent")).expect("mkdir");
    std::fs::write(to, text).expect("write");
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "ps4-abi-roots-{name}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        Scratch(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

// --- AC2: a nested root is invisible to every single-root reader --------------------------------------

/// What every single-root reader outputs over `measured`, as text: the libraries it finds, the
/// headers, the progress report, the candidates, the corpora and the files a cross-reference reads.
fn outputs(measured: &Path, names: &Path) -> String {
    let mut out = String::new();
    let libraries = generate::measured_libraries(measured);
    out.push_str(&format!("libraries {libraries:?}\n"));
    match generate::generate_with(
        names,
        measured,
        Some(&external()),
        None,
        support::pinned().headers(),
        &libraries,
    ) {
        Ok(files) => {
            for (name, text) in files {
                out.push_str(&format!("== {name}\n{text}"));
            }
        }
        Err(e) => out.push_str(&format!("refused {e}\n")),
    }
    for library in &libraries {
        match progress::load(
            measured,
            names,
            &external(),
            &[],
            support::pinned().headers(),
            library,
        ) {
            Ok(lib) => out.push_str(&progress::render(&lib, false)),
            Err(e) => out.push_str(&format!("progress refused {e}\n")),
        }
        let corpora =
            atlas_generate::inputs::read_corpora(measured, library).expect("the corpora read");
        out.push_str(&format!("corpora {}\n", Value::Array(corpora)));
    }
    match atlas_generate::candidates::collect(measured, names, &external()) {
        Ok(report) => out.push_str(&atlas_generate::candidates::render(&report)),
        Err(e) => out.push_str(&format!("candidates refused {e}\n")),
    }
    out
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to.parent().expect("a parent")).expect("mkdir");
    std::fs::copy(from, to).expect("copy");
}

/// A root of the same inner shape as `measured/<platform>/`: the library, its corpora and a
/// console file.
fn plant_root(at: &Path, variant: &Value) {
    support::write_library(at, variant);
    for id in ["npxs", "cusa-00002"] {
        support::write_corpus(at, id, &corpus(id));
    }
    write(
        &at.join("hardware/libSceImeDialog.json"),
        &json!({"schema": "ps4-abi-hardware/1", "library": "libSceImeDialog",
                "note": "written for the tests", "runs": [], "structures": {},
                "read_floors": {}, "void": {}})
        .to_string(),
    );
}

#[test]
fn a_nested_root_changes_nothing_a_single_root_reader_outputs() {
    let scratch = Scratch::new("nested");
    let (measured, names) = (scratch.0.join("measured/ps4"), scratch.0.join("names"));
    support::write_library(&measured, &ime::measured());
    for id in ["npxs", "cusa-00001", "cusa-00002"] {
        support::write_corpus(&measured, id, &corpus(id));
    }
    copy(
        &atlas_testkit::synthetic("libSceIme.names.yaml"),
        &names.join("libSceIme.yaml"),
    );
    let before = outputs(&measured, &names);
    assert!(
        before.contains("== libSceIme.h"),
        "the data generates: {before}"
    );

    // The variant differs from the reference in a fact every reader shows: the image's sha256.
    let mut variant = ime::measured();
    variant["image"]["sha256"] = json!("0".repeat(64));
    assert_ne!(ime::measured(), variant, "the variant differs");
    // Each nested root, and another platform's root beside this one (decision-26).
    let mut planted: Vec<PathBuf> = atlas_generate::roots::NESTED
        .iter()
        .map(|name| match *name {
            "firmware" => measured.join("firmware/9.00"),
            other => measured.join(other),
        })
        .collect();
    planted.push(scratch.0.join("measured/ps5"));
    for at in &planted {
        plant_root(at, &variant);
        // And a library the reference root does not have.
        let mut twin = variant.clone();
        twin["library"] = json!("libSceTwin");
        support::write_library(at, &twin);
    }
    assert_eq!(before, outputs(&measured, &names));

    // The control: the same file where a single-root reader reads it changes what it outputs.
    support::write_library(&measured, &variant);
    let after = outputs(&measured, &names);
    assert_ne!(
        before, after,
        "the variant at measured/ps4/libSceIme/ is read"
    );
    assert!(after.contains(&"0".repeat(64)));
}
