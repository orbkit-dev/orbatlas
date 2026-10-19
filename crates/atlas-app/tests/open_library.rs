// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-14: a library other than the one opened first is opened by asking for its list, named or
//! not: libSceTinyCaller has no names file, its functions are listed, an edit of one is applied,
//! and the first save makes its names file. Over a project of atlas_app::tiny of this test's own,
//! since a save writes into it. Every check with its control.

mod support;

use std::path::PathBuf;

use atlas_api::{Atlas, Command, Edit, FormFor, ListQuery, Refusal, Source};
use atlas_app::tiny;

/// The project, built in a directory of this test's own.
fn project() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("atlas-app-open-library-{}", std::process::id()));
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

#[test]
fn a_library_with_no_names_file_opens_and_its_first_save_makes_one() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    let names = dir
        .join(tiny::REPO)
        .join(format!("names/{}.yaml", tiny::TINY_CALLER));
    // The library opened first is libSceTiny; the caller's has no names file.
    assert!(app.functions().iter().all(|(f, _)| f.library == tiny::TINY));
    assert!(
        !names.exists(),
        "{} exists before any save",
        names.display()
    );
    let at = app.revision();
    let named = |app: &atlas_app::api::App| {
        app.project(app.revision())
            .expect("the project")
            .libraries
            .iter()
            .find(|l| l.library == tiny::TINY_CALLER)
            .map(|l| l.named)
    };
    assert_eq!(named(&app), Some(false));

    let list = app
        .function_list(at, &ListQuery::of(tiny::TINY_CALLER))
        .expect("the caller's list");
    let first = list
        .groups
        .iter()
        .flat_map(|g| &g.rows)
        .map(|r| r.function.clone())
        .next()
        .expect("a function of the caller");
    assert_eq!(first.library, tiny::TINY_CALLER);
    // Opening it is no edit: the revision stays, and the library opened first answers as before.
    assert_eq!(app.revision(), at);
    assert!(app.function_list(at, &ListQuery::of(tiny::TINY)).is_ok());
    // Control: a library nothing measures has no list.
    assert!(matches!(
        app.function_list(at, &ListQuery::of("libSceNowhere")),
        Err(Refusal::NotFound { .. })
    ));

    // Its name, the export of tiny_caller.c whose NID it is.
    let name = ["sceTinyCallerOne", "sceTinyCallerTwo", "sceTinyCallerGated"]
        .into_iter()
        .find(|n| atlas_shared::nid(n) == first.function)
        .expect("an export of tiny_caller.c");
    let applied = app
        .command(Command {
            against: at,
            edit: Edit::FunctionName {
                function: first.clone(),
                name: name.into(),
            },
        })
        .unwrap_or_else(|r| panic!("{r}"));
    // A return type, which a names entry needs to be saved, from the reading its form offers.
    let form = app
        .source_form(
            applied.revision,
            &FormFor::Part {
                function: first.clone(),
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
    let applied = app
        .command(Command {
            against: applied.revision,
            edit: Edit::Returns {
                function: first.clone(),
                ty: "int".into(),
                source: Source::from_pick(&pick).unwrap_or_else(|e| panic!("{e:?}")),
                also: vec![],
            },
        })
        .unwrap_or_else(|r| panic!("{r}"));
    // Control: an edit alone writes nothing.
    assert!(!names.exists(), "an edit wrote {}", names.display());
    let saved = app
        .command(Command {
            against: applied.revision,
            edit: Edit::Save { confirmed: vec![] },
        })
        .unwrap_or_else(|r| panic!("{r}"));
    assert!(
        names.is_file(),
        "the save made no {}: {}",
        names.display(),
        saved.message
    );
    assert_eq!(named(&app), Some(true));
    std::fs::remove_dir_all(&dir).ok();
}
