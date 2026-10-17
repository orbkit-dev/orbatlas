// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `hints` (ATL-7.9, ps4-abi ABI-42): every image of the corpora read, the file written where the
//! session reads hints and in the shape it reads, an image that cannot be read named, never a file
//! that looks complete. What ties a word to a parameter is atlas-measure's (its tests/hints.rs).

use std::path::{Path, PathBuf};

use atlas_app::commands::hints::{hints, Hints, SCHEMA};
use atlas_app::commands::Io;
use serde_json::{json, Value};

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir =
            std::env::temp_dir().join(format!("atlas-app-hints-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        Scratch(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// A measured library of one function tiny.c exports, its name known to external/, and a corpus of
/// tiny's caller and an image that is not one.
fn data(dir: &Path) -> Hints {
    let nid = atlas_testkit::nid("sceTinyPassesSecond");
    std::fs::create_dir_all(dir.join("measured")).expect("mkdir");
    atlas_format::layout::write(
        &dir.join("measured/ps4/libSceTiny"),
        &json!({"schema": atlas_format::schema::MEASURED, "library": "libSceTiny",
                "image": {"source_path": "/system/common/lib/libSceTiny.sprx"},
                "functions": {nid.clone(): {}}}),
        atlas_format::layout::Family::Library,
        &atlas_format::layout::unmeasured,
        None,
    )
    .expect("written");
    std::fs::create_dir_all(dir.join("external")).expect("mkdir");
    std::fs::write(
        dir.join("external/known-names.json"),
        json!({"names": {nid: "sceTinyPassesSecond"}}).to_string(),
    )
    .expect("written");
    let corpus = dir.join("corpus");
    std::fs::create_dir_all(&corpus).expect("mkdir");
    let caller = atlas_testkit::sce::build_caller(&dir.join("build")).expect("the caller builds");
    std::fs::copy(caller, corpus.join("libSceTinyCaller.sprx")).expect("copied");
    std::fs::write(corpus.join("garbage.sprx"), b"not an image").expect("written");
    Hints {
        library: "libSceTiny".into(),
        callers: vec![corpus],
        measured: Some(dir.join("measured/ps4")),
        external: Some(dir.join("external")),
        out: None,
    }
}

fn run(h: &Hints, home: Option<&Path>) -> (i32, String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = hints(
        h,
        home,
        &mut Io {
            out: &mut out,
            err: &mut err,
        },
    );
    (
        code,
        String::from_utf8_lossy(&out).into_owned(),
        String::from_utf8_lossy(&err).into_owned(),
    )
}

#[test]
fn hints_are_written_where_the_session_reads_them_with_each_unreadable_image_named() {
    let s = Scratch::new("written");
    let h = data(&s.0);
    let home = s.0.join("home");
    let (code, out, err) = run(&h, Some(&home));
    assert_eq!(0, code, "{err}");
    let path = home.join(".cache/ps4-abi-hints/libSceTiny.json");
    assert!(out.contains("2 image(s), 1 unreadable"), "{out}");
    assert!(out.contains(&path.display().to_string()), "{out}");
    let doc: Value =
        serde_json::from_str(&std::fs::read_to_string(&path).expect("written")).expect("JSON");
    assert_eq!(SCHEMA, doc["schema"]);
    assert_eq!("libSceTiny", doc["library"]);
    assert!(doc["functions"].is_object(), "{doc}");
    let unreadable = doc["unreadable"].as_array().expect("unreadable");
    assert_eq!(1, unreadable.len(), "{unreadable:?}");
    assert!(unreadable[0]
        .as_str()
        .is_some_and(|u| u.contains("garbage.sprx")));

    // --out wins over the home's cache.
    let elsewhere = s.0.join("elsewhere.json");
    let (code, _, err) = run(
        &Hints {
            out: Some(elsewhere.clone()),
            ..h.clone()
        },
        Some(&home),
    );
    assert_eq!(0, code, "{err}");
    assert!(elsewhere.is_file());
}

/// The controls: a library nothing measured, and no home and no --out, write nothing.
#[test]
fn nothing_is_written_without_the_measurement_or_a_place_for_it() {
    let s = Scratch::new("refused");
    let h = data(&s.0);
    let home = s.0.join("home");
    let (code, _, err) = run(
        &Hints {
            library: "libSceNothing".into(),
            ..h.clone()
        },
        Some(&home),
    );
    assert_eq!(1, code);
    assert!(err.contains("libSceNothing/core.json"), "{err}");
    assert!(!home.join(".cache/ps4-abi-hints").exists());
    let (code, _, err) = run(&h, None);
    assert_eq!(1, code);
    assert!(err.contains("no --out and no home directory"), "{err}");
}
