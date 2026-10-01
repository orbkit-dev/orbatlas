// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-13: the launcher's project over atlas_app::tiny, its own copy (the project is the working
//! directory while it is open): the reader's summary read once however often the project is asked,
//! a summary that cannot be read is a note and not a refusal, and the notes of opening are the
//! project's. Every check with its control.

mod support;

use std::path::PathBuf;

use atlas_api::Atlas;
use atlas_app::tiny;

fn build() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("atlas-app-summary-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let out = dir.join("build");
    let (flags, also) = tiny::flags();
    let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
    let apart = out.join("unmeasured");
    let sce = |r: Result<PathBuf, String>| r.unwrap_or_else(|e| panic!("{e}"));
    let modules = tiny::Modules {
        tiny: sce(support::sce_module::build_exporting(&out, &flags, &also)),
        caller: sce(support::sce_module::build_caller(&out)),
        unmeasured: sce(support::sce_module::build_exporting_as(
            &apart,
            &[],
            &[],
            tiny::TINY_UNMEASURED,
        )),
        outer: sce(support::sce_module::build_caller_as(
            &apart,
            tiny::TINY_OUTER,
            tiny::TINY_UNMEASURED,
        )),
    };
    tiny::build(&dir, &modules, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    dir
}

#[test]
fn the_summary_is_read_once_and_one_that_cannot_be_is_a_note() {
    let dir = build();
    let open = || tiny::open(&dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));

    let app = open();
    let first = app.project(app.revision()).expect("the project");
    assert!(first.notes.is_empty(), "{:?}", first.notes);
    assert!(
        first.libraries.iter().any(|l| l.entries > 0),
        "progress is shown"
    );
    for _ in 0..4 {
        assert_eq!(Ok(&first), app.project(app.revision()).as_ref());
    }
    assert_eq!(1, app.summaries_read(), "asked five times, read once");

    // The notes of opening are the project's; the control is the project above, opened with none.
    let noted = open().noted(vec![
        "the data was made with another measuring digest".into()
    ]);
    let p = noted.project(noted.revision()).expect("the project");
    assert_eq!(
        vec!["the data was made with another measuring digest".to_string()],
        p.notes
    );

    // Without include/ (orbdata holds none) the summary cannot be read: the project still opens,
    // with no progress and a note saying why, and the refusal is kept, not read again.
    let include = dir.join(tiny::REPO).join("include");
    let away = dir.join("include.away");
    std::fs::rename(&include, &away).expect("include/ moved away");
    let bare = open();
    let p = bare
        .project(bare.revision())
        .expect("the project, without its summary");
    assert_eq!(first.root, p.root);
    assert_eq!(first.platform, p.platform);
    assert_eq!(first.firmware, p.firmware);
    assert!(p
        .libraries
        .iter()
        .all(|l| l.entries == 0 && l.mean_percent.is_none()));
    assert_eq!(1, p.notes.len(), "{:?}", p.notes);
    assert!(
        p.notes[0].starts_with("no progress is shown"),
        "{:?}",
        p.notes
    );
    for _ in 0..4 {
        assert_eq!(Ok(&p), bare.project(bare.revision()).as_ref());
    }
    assert_eq!(1, bare.summaries_read(), "a refused summary was read again");
    // Control: include/ back, a project opened again reads its summary and shows its progress.
    std::fs::rename(&away, &include).expect("include/ back");
    let again = open();
    assert_eq!(Ok(first), again.project(again.revision()));
    std::env::set_current_dir(std::env::temp_dir()).ok();
    std::fs::remove_dir_all(&dir).ok();
}
