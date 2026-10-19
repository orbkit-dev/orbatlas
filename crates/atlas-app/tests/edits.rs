// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-38: an edit reads again only what it changes, and a save nothing. Over atlas_app::tiny, its
//! own copy: a function's doc is answered by its steps and its declaration without the list's
//! marks built again and without its C read again (decomp is told nothing new); the list builds
//! them again once asked; a return type has its C read again; a save has nothing read again. Every
//! check with its control.

mod support;

use std::path::PathBuf;

use atlas_api::{Atlas, Command, Edit, FormFor, FunctionId, ListQuery, Source};
use atlas_app::api::App;
use atlas_app::tiny;

fn build() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("atlas-app-edits-{}", std::process::id()));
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

/// The function's steps and declaration, at the revision now.
fn its_views(app: &App) {
    let at = app.revision();
    app.steps(at, &function()).expect("the steps");
    app.declaration(at, &function()).expect("the declaration");
}

/// Every view of the function at the revision now: the list, the steps, the declaration and the C.
fn every_view(app: &App) {
    its_views(app);
    let at = app.revision();
    app.function_list(at, &ListQuery::of(tiny::TINY))
        .expect("the list");
    app.function_c(at, &function()).expect("the C");
}

/// The reading the return type's form offers first, as a source.
fn reading(app: &App) -> Source {
    let form = app
        .source_form(
            app.revision(),
            &FormFor::Part {
                function: function(),
                part: "returns".into(),
            },
        )
        .unwrap_or_else(|r| panic!("{r}"));
    let pick = form
        .kinds
        .iter()
        .find(|k| k.kind == "reading")
        .map(atlas_app::api::function::default_pick)
        .expect("a reading offered");
    Source::from_pick(&pick).unwrap_or_else(|e| panic!("{e:?}"))
}

fn apply(app: &mut App, edit: Edit) {
    let against = app.revision();
    app.command(Command { against, edit })
        .unwrap_or_else(|r| panic!("{r}"));
}

#[test]
fn an_edit_reads_again_only_what_it_changes_and_a_save_nothing() {
    let dir = build();
    let mut app = tiny::open(&dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    // Named first: every other choice hangs on its name.
    apply(
        &mut app,
        Edit::FunctionName {
            function: function(),
            name: tiny::TINY_FUNCTION.into(),
        },
    );
    every_view(&app);
    let (marks, c) = app.built();
    assert!(marks > 0 && c > 0, "nothing was built: {marks} {c}");

    // A doc: the function's own views answer without the list's marks built again.
    let source = reading(&app);
    apply(
        &mut app,
        Edit::Doc {
            function: function(),
            param: None,
            text: "Passes its second argument on.".into(),
            source: source.clone(),
            also: vec![],
        },
    );
    its_views(&app);
    assert_eq!(marks, app.built().0, "the steps built the whole list");
    // Its C is not read again: decomp is told nothing new.
    app.function_c(app.revision(), &function()).expect("the C");
    assert_eq!(c, app.built().1, "the C was read again after a doc");
    // Control: the list builds the marks again.
    app.function_list(app.revision(), &ListQuery::of(tiny::TINY))
        .expect("the list");
    assert_eq!(marks + 1, app.built().0, "the list was not built again");

    // Control: a return type changes the prototype decomp is told, so the C is read again.
    let c = app.built().1;
    apply(
        &mut app,
        Edit::Returns {
            function: function(),
            ty: "int".into(),
            source,
            also: vec![],
        },
    );
    every_view(&app);
    assert_eq!(
        c + 1,
        app.built().1,
        "the C was not read again after a return type"
    );
    let (marks, c) = app.built();

    // A save: every view at the revision after it is answered with nothing read again.
    let before = app.revision();
    apply(&mut app, Edit::Save { confirmed: vec![] });
    assert_ne!(before, app.revision());
    every_view(&app);
    assert_eq!((marks, c), app.built(), "a save read something again");
}
