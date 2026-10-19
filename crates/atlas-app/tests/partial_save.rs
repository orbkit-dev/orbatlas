// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-62 (docs/ui/redesign.md 12.9, board `Saving`): a save writes every file whose check passes.
//! Over atlas_app::tiny, its own copy: a local renamed (the image's annotations) and the function
//! named with no return type (names/, which check refuses). The save writes the annotations and
//! refuses names/, naming it with why and its contradiction with where it is fixed; the history keeps the name's edit alone, the one Undo takes back
//! next; the report says which edit was written. Every check with its control.

mod support;

use std::path::{Path, PathBuf};

use atlas_api::{Atlas, Command, CustomizeLocal, Edit, FunctionId, Subject};
use atlas_app::api::App;
use atlas_app::tiny;

fn build(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("atlas-app-{name}-{}", std::process::id()));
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

fn function() -> FunctionId {
    FunctionId {
        library: tiny::TINY.into(),
        function: atlas_shared::nid(tiny::TINY_FUNCTION),
    }
}

fn apply(app: &mut App, edit: Edit) -> String {
    let against = app.revision();
    app.command(Command { against, edit })
        .unwrap_or_else(|r| panic!("{r}"))
        .message
}

/// The first local of the function's C renamed `name`: an edit of the image's annotations.
fn rename_local(app: &mut App, name: &str) -> String {
    let at = app.revision();
    let c = app.function_c(at, &function()).expect("the C");
    let storage = c
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .find_map(|t| match &t.subject {
            Some(Subject::Local { storage }) => Some(storage.clone()),
            _ => None,
        })
        .expect("a local");
    let form = app
        .customize_form(
            at,
            &atlas_api::LocalId {
                function: function(),
                storage,
            },
        )
        .expect("its form");
    apply(
        app,
        Edit::Local(CustomizeLocal {
            local: form.local.clone(),
            name: name.into(),
            ty: form.ty.clone(),
            array: form.array,
            source: form.source.pick.clone(),
        }),
    )
}

/// The project's file of `tiny` under `kind` (`names`, `annotations`).
fn file(dir: &Path, kind: &str) -> PathBuf {
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.file_name().and_then(|n| n.to_str())
                == Some(&format!("{}.yaml", tiny::TINY))
                && p.components().any(|c| c.as_os_str() == kind)
            {
                return p;
            }
        }
    }
    panic!("no {kind} file of {} under {}", tiny::TINY, dir.display())
}

#[test]
fn a_save_writes_what_passes_and_keeps_the_edits_of_a_file_it_refused() {
    let dir = build("partial-save");
    let mut app = tiny::open(&dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    let (names, annotations) = (file(&dir, "names"), file(&dir, "annotations"));
    let local = rename_local(&mut app, "kept_local");
    let named = apply(
        &mut app,
        Edit::FunctionName {
            function: function(),
            name: tiny::TINY_FUNCTION.into(),
        },
    );
    // Named with no return type: check refuses names/ (missing-returns).
    let planted = std::fs::read_to_string(&names).expect("names");
    // The result says so before Save: the header is not written now, for the return type not
    // given yet, at the function's returns step, work not finished, not a contradiction.
    let written = app
        .result(app.revision(), &function())
        .expect("the result")
        .written;
    assert!(written.header.is_some(), "the header is written");
    assert_eq!(
        vec![(
            Some(function()),
            Some(tiny::TINY_FUNCTION),
            Some("returns"),
            "missing-returns",
            true
        )],
        written
            .faults
            .iter()
            .map(|f| (
                f.function.clone(),
                f.name.as_deref(),
                f.step.as_deref(),
                f.code.as_str(),
                f.unfinished
            ))
            .collect::<Vec<_>>()
    );

    let before = app.revision();
    apply(&mut app, Edit::Save { confirmed: vec![] });
    assert_ne!(before, app.revision(), "the save changed nothing");
    assert!(
        std::fs::read_to_string(&annotations)
            .expect("annotations")
            .contains("kept_local"),
        "the annotations, which pass, were not written"
    );
    assert_eq!(
        planted,
        std::fs::read_to_string(&names).expect("names"),
        "names/, which check refuses, was written"
    );
    let history = app.history(app.revision()).expect("the history");
    assert_eq!(
        vec![named.clone()],
        history.undo,
        "the history kept otherwise"
    );
    let report = history.last_save.expect("the save's report");
    assert_eq!(
        vec![(named.clone(), false), (local.clone(), true)],
        report
            .edits
            .iter()
            .map(|e| (e.said.clone(), e.saved))
            .collect::<Vec<_>>()
    );
    assert_eq!(1, report.refused.len(), "{:?}", report.refused);
    let refused = &report.refused[0];
    assert_eq!(
        ("names", false, Some(0)),
        (refused.file.as_str(), refused.changed_on_disk, refused.edit)
    );
    assert!(refused.why.contains("missing-returns"), "{}", refused.why);
    // Its contradiction, with where it is fixed: the function's return type.
    let fault = refused.faults.first().expect("a contradiction");
    assert_eq!(
        (Some(function()), Some("returns"), "missing-returns", true),
        (
            fault.function.clone(),
            fault.step.as_deref(),
            fault.code.as_str(),
            fault.unfinished
        )
    );
    assert_eq!(Some(tiny::TINY_FUNCTION), fault.name.as_deref());
    assert!(
        names.ends_with(&refused.path),
        "{} is not {}",
        refused.path,
        names.display()
    );
    // Undo takes back the name's edit, never the local's, which is written.
    apply(&mut app, Edit::Undo);
    let history = app.history(app.revision()).expect("the history");
    assert!(history.undo.is_empty() && history.last_save.is_none());
    assert!(
        app.unsaved(app.revision()).expect("unsaved").is_empty(),
        "Undo left something unsaved"
    );
    assert!(std::fs::read_to_string(&annotations)
        .expect("annotations")
        .contains("kept_local"));
    // Control: with the name taken back the header is written, and no fault is said.
    let written = app
        .result(app.revision(), &function())
        .expect("the result")
        .written;
    assert_eq!(
        (None, 0),
        (written.header.as_deref(), written.faults.len()),
        "{written:?}"
    );

    // Control: with nothing check refuses, the save writes everything and nothing is left to
    // undo.
    let dir = build("partial-save-control");
    let mut app = tiny::open(&dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    rename_local(&mut app, "kept_local");
    apply(&mut app, Edit::Save { confirmed: vec![] });
    let history = app.history(app.revision()).expect("the history");
    assert!(history.undo.is_empty() && history.saved && history.last_save.is_none());
    a_file_changed_on_disk_is_written_over_only_when_confirmed();
}

/// ATL-62: the image's names for reading changed on disk since they were read are refused as
/// changed, the edit kept; a save confirming that file writes it over, and nothing is left to
/// undo. The control: a save that confirms nothing refuses it again and leaves the other version
/// on disk. One project per binary is open at a time (its directory is the working one), so this
/// runs after the test above, from it.
fn a_file_changed_on_disk_is_written_over_only_when_confirmed() {
    let dir = build("on-disk");
    let mut app = tiny::open(&dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    let reading = file(&dir, "annotations");
    rename_local(&mut app, "mine_local");
    let theirs = format!(
        "{}# written by somebody else\n",
        std::fs::read_to_string(&reading).expect("the names for reading")
    );
    std::fs::write(&reading, &theirs).expect("plant");
    apply(&mut app, Edit::Save { confirmed: vec![] });
    let refused = app
        .history(app.revision())
        .expect("history")
        .last_save
        .expect("a report")
        .refused;
    assert_eq!(1, refused.len(), "{refused:?}");
    assert!(refused[0].changed_on_disk, "{}", refused[0].why);
    let path = refused[0].path.clone();
    // Control: confirming nothing writes nothing over it.
    apply(&mut app, Edit::Save { confirmed: vec![] });
    assert_eq!(
        theirs,
        std::fs::read_to_string(&reading).expect("the names for reading")
    );
    assert_eq!(1, app.history(app.revision()).expect("history").undo.len());
    apply(
        &mut app,
        Edit::Save {
            confirmed: vec![path],
        },
    );
    let mine = std::fs::read_to_string(&reading).expect("the names for reading");
    assert!(mine.contains("mine_local"), "{mine}");
    let history = app.history(app.revision()).expect("history");
    assert!(history.undo.is_empty() && history.last_save.is_none());
}
