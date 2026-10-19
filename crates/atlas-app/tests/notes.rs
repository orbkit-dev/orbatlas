// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A person's note on a function (`Edit::Note`), over a project of atlas_app::tiny of this test's
//! own: one edit, at any step and on a ready function, listed by `Atlas::notes` (its platform, its
//! name, whether it is ready, the note whole), taken back whole by one Undo, saved as the entry's
//! `note` and nothing else of it changed; no header or manual page carries it. Every check with
//! its control: a function without a note is not listed.

mod support;

use std::path::PathBuf;

use atlas_api::{Atlas, Command, Edit, FunctionId, FunctionNote, Refusal};
use atlas_app::api::App;
use atlas_app::tiny;

const NOTE: &str =
    "returns an error code: come back to it once constants read as names\nthe value is an int32_t";

fn project() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("atlas-app-notes-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let out = dir.join("build");
    let (flags, also) = tiny::flags();
    let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
    let apart = out.join("unmeasured");
    let sce = |r: Result<PathBuf, String>| r.unwrap_or_else(|e| panic!("{e}"));
    let modules = tiny::Modules {
        copy: None,
        shells: Vec::new(),
        ps5: None,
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

fn f(name: &str) -> FunctionId {
    FunctionId {
        library: tiny::TINY.into(),
        function: atlas_shared::nid(name),
    }
}

fn apply(app: &mut App, edit: Edit) -> Result<String, Refusal> {
    let against = app.revision();
    app.command(Command { against, edit }).map(|a| a.message)
}

fn note(function: &FunctionId, text: &str) -> Edit {
    Edit::Note {
        function: function.clone(),
        text: text.into(),
    }
}

fn notes(app: &App, library: Option<&str>) -> Vec<FunctionNote> {
    app.notes(app.revision(), library)
        .unwrap_or_else(|r| panic!("{r}"))
}

/// The header's files and the function's manual page, as generated now.
fn generated(app: &App, function: &FunctionId) -> (String, Vec<String>) {
    let at = app.revision();
    let header = app.header(at, tiny::TINY).unwrap_or_else(|r| panic!("{r}"));
    let text: String = header.files.iter().map(|f| f.text.as_str()).collect();
    let result = app.result(at, function).unwrap_or_else(|r| panic!("{r}"));
    (text, result.manual)
}

#[test]
fn a_note_is_one_edit_listed_saved_and_carried_by_nothing_generated() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    let path = f(tiny::TINY_PAGE);
    // Control first: tiny's names have no note.
    assert!(notes(&app, None).is_empty());
    apply(
        &mut app,
        Edit::Ready {
            function: path.clone(),
            ready: true,
        },
    )
    .unwrap_or_else(|r| panic!("{r}"));
    let before = generated(&app, &path);
    apply(&mut app, note(&path, &format!("{NOTE}\n\n"))).unwrap_or_else(|r| panic!("{r}"));
    let listed = notes(&app, None);
    assert_eq!(
        listed,
        [FunctionNote {
            platform: "ps4".into(),
            function: path.clone(),
            name: tiny::TINY_PAGE.into(),
            ready: true,
            note: NOTE.into(),
        }],
        "the trailing blank lines dropped, ready kept"
    );
    assert_eq!(listed[0].first_line(), NOTE.lines().next().unwrap());
    // A library of its own lists its own; the control: another library lists none.
    assert_eq!(notes(&app, Some(tiny::TINY)).len(), 1);
    assert!(notes(&app, Some(tiny::TINY_CALLER)).is_empty());
    // Nothing generated carries it.
    let after = generated(&app, &path);
    assert_eq!(
        after, before,
        "a note reached the header or the manual page"
    );
    assert!(!after.0.contains("come back"));
    // Refused: the same note again, an empty one where there is none, a function not named.
    assert!(apply(&mut app, note(&path, NOTE)).is_err());
    let mode = f("sceTinyTakesMode");
    assert!(apply(&mut app, note(&mode, " \n")).is_err());
    assert!(apply(&mut app, note(&f("sceTinyNoSuchFunction"), NOTE)).is_err());
    // One Undo takes it away whole; the control: ready, an edit before it, stays.
    apply(&mut app, Edit::Undo).unwrap_or_else(|r| panic!("{r}"));
    assert!(notes(&app, None).is_empty());
    let steps = app
        .steps(app.revision(), &path)
        .unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(steps.group, "ready");
    // Written again and saved: the entry's note, and nothing else of the file changed.
    let file = dir.join("repo/names").join(format!("{}.yaml", tiny::TINY));
    let unsaved = app
        .unsaved(app.revision())
        .unwrap_or_else(|r| panic!("{r}"));
    apply(&mut app, Edit::Save { confirmed: vec![] }).unwrap_or_else(|r| panic!("{r}"));
    let was = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{e}"));
    apply(&mut app, note(&path, NOTE)).unwrap_or_else(|r| panic!("{r}"));
    apply(&mut app, Edit::Save { confirmed: vec![] }).unwrap_or_else(|r| panic!("{r}"));
    let now = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{e}"));
    let added: Vec<&str> = now
        .lines()
        .filter(|l| !was.lines().any(|w| w == *l))
        .collect();
    let gone: Vec<&str> = was
        .lines()
        .filter(|l| !now.lines().any(|n| n == *l))
        .collect();
    assert!(gone.is_empty(), "{gone:?}");
    assert_eq!(added.len(), 1, "{added:?}");
    assert!(added[0].trim_start().starts_with("note:"), "{added:?}");
    assert!(unsaved.edits() > 0);
    // atlas-cli notes reads what is saved, by the same query: text and JSON; the control: another
    // library has none.
    let locator = atlas_app::commands::Locator {
        home: None,
        store_var: Some(tiny::STORE.into()),
    };
    let read = |library: Option<&str>| {
        atlas_app::commands::notes::read(
            std::path::Path::new("."),
            library,
            &locator,
            Ok(support::settings()),
        )
        .unwrap_or_else(|e| panic!("{e}"))
    };
    let saved = read(None);
    assert_eq!(saved, notes(&app, None));
    let text = atlas_app::commands::notes::words(&saved, false);
    assert_eq!(
        text,
        format!(
            "ps4 libSceTiny sceTinyTakesPath ready\n    {}\n",
            NOTE.replace('\n', "\n    ")
        )
    );
    let json: Vec<FunctionNote> =
        serde_json::from_str(&atlas_app::commands::notes::words(&saved, true))
            .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(json, saved);
    let none = read(Some(tiny::TINY_CALLER));
    assert!(none.is_empty());
    assert_eq!(
        atlas_app::commands::notes::words(&none, false),
        "no function has a note\n"
    );
    // Taken away by an empty note, as the field emptied takes it.
    apply(&mut app, note(&path, "")).unwrap_or_else(|r| panic!("{r}"));
    assert!(notes(&app, None).is_empty());
}
