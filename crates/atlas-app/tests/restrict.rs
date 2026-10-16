// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A parameter's suggestion from a page that spells `restrict` (FreeBSD 11's stat(2):
//! `struct stat * restrict sb`). Taken whole, the type went into names/ as the page spells it,
//! which this tool cannot size: the argument lost its place in the list, its step said "not
//! declared", the save was refused as one integer argument short of the floor, and taking it
//! again changed nothing. Now a take writes the type without `restrict` (names/ never spells it:
//! no C++ keyword, the pointer passed the same), mends a kept one, and refuses, with why, a type
//! it cannot size. Over a project of atlas_app::tiny of this test's own, its one page rewritten.
//! Every check with its control.

mod support;

use std::path::{Path, PathBuf};

use atlas_api::{Atlas, Command, Edit, FunctionId, Refusal, StepAt, Steps};
use atlas_app::tiny;

/// The project, built in a directory of this test's own.
fn project() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("atlas-app-restrict-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let out = dir.join("build");
    let (flags, also) = tiny::flags();
    let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
    let apart = out.join("unmeasured");
    let sce = |r: Result<PathBuf, String>| r.unwrap_or_else(|e| panic!("{e}"));
    let modules = tiny::Modules {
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

fn paged() -> FunctionId {
    FunctionId {
        library: tiny::TINY.into(),
        function: atlas_shared::nid(tiny::TINY_PAGE),
    }
}

fn steps(app: &atlas_app::api::App) -> Steps {
    app.steps(app.revision(), &paged())
        .unwrap_or_else(|r| panic!("{r}"))
}

/// Arg 0's step: its index and its text.
fn arg0(app: &atlas_app::api::App) -> (usize, String) {
    let s = steps(app);
    let at = s
        .steps
        .iter()
        .position(|x| x.kind == "param" && x.position == Some(0))
        .expect("arg 0's step");
    (at, s.steps[at].text.clone())
}

fn run(app: &mut atlas_app::api::App, edit: Edit) -> Result<String, Refusal> {
    let against = app.revision();
    app.command(Command { against, edit }).map(|a| a.message)
}

fn take(app: &mut atlas_app::api::App) -> Result<String, Refusal> {
    run(
        app,
        Edit::TakeSuggestion {
            function: paged(),
            index: 0,
            rank: 1,
        },
    )
}

/// sceTinyTakesPath's page, its parameter spelled `spelling`.
fn page(dir: &Path, spelling: &str) {
    let file = dir.join("freebsd/lib/libc/sys/sceTinyTakesPath.2");
    let text = tiny::TINY_PAGE_TEXT.replace("\"const char *path\"", &format!("\"{spelling}\""));
    assert_ne!(text, tiny::TINY_PAGE_TEXT);
    std::fs::write(&file, text).unwrap_or_else(|e| panic!("{e}"));
}

/// The names file, and sceTinyTakesPath's parameter's type in it set to `ty`.
fn names(dir: &Path, ty: &str) -> PathBuf {
    let file = dir
        .join(tiny::REPO)
        .join(format!("names/{}.yaml", tiny::TINY));
    let text = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{e}"));
    let typed = r#"{"name": "path", "type": "const char *""#;
    assert_eq!(text.matches(typed).count(), 1, "{text}");
    let to = format!(r#"{{"name": "path", "type": "{ty}""#);
    std::fs::write(&file, text.replace(typed, &to)).unwrap_or_else(|e| panic!("{e}"));
    file
}

/// The parameter's type set back to `const char *`, from the page's spelling.
fn names_back(dir: &Path) {
    let file = dir
        .join(tiny::REPO)
        .join(format!("names/{}.yaml", tiny::TINY));
    let text = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{e}"));
    let typed = r#"{"name": "path", "type": "const char * restrict""#;
    let to = r#"{"name": "path", "type": "const char *""#;
    std::fs::write(&file, text.replace(typed, to)).unwrap_or_else(|e| panic!("{e}"));
}

/// sceTinyTakesPath's measured classes left out: no use says what its argument is.
fn unclassed(dir: &Path) {
    let file = dir
        .join(tiny::REPO)
        .join(format!("measured/{}.json", tiny::TINY));
    let text = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{e}"));
    let mut doc: serde_json::Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}"));
    let record = doc["functions"][atlas_shared::nid(tiny::TINY_PAGE)]
        .as_object_mut()
        .expect("its record");
    assert!(record.contains_key("classes") || record.contains_key("caller_classes"));
    record.remove("classes");
    record.remove("caller_classes");
    std::fs::write(&file, atlas_measure::ingest::render(&doc)).unwrap_or_else(|e| panic!("{e}"));
}

/// ⚠ One test: a project open is the working directory (atlas_app::tiny), so the parts run in
/// turn over one project.
#[test]
fn a_take_spells_no_restrict_and_refuses_a_type_it_cannot_size() {
    let dir = project();
    a_page_s_restrict_is_left_out_of_the_type_taken(&dir);
    a_kept_restrict_is_mended_and_the_entry_saves(&dir);
    a_type_this_tool_cannot_size_is_refused_with_why(&dir);
    std::fs::remove_dir_all(&dir).ok();
}

fn a_page_s_restrict_is_left_out_of_the_type_taken(dir: &Path) {
    page(dir, "const char * restrict path");
    let app = tiny::open(dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    let (at, text) = arg0(&app);
    assert_eq!(text, "path: const char *");
    let fill = app
        .fill_in(
            app.revision(),
            &StepAt {
                function: paged(),
                step: at,
            },
        )
        .unwrap_or_else(|r| panic!("{r}"));
    let first = fill.suggestions.first().expect("the page's suggestion");
    assert_eq!(first.name, "path");
    // The page's type, as names/ spells it.
    assert_eq!(first.ty.as_deref(), Some("const char *"));
    // Control: the page backs it, its type too, as the page of a pointer without `restrict`
    // would (the last part's control).
    assert!(
        first.from.iter().any(|x| x.contains("FreeBSD")),
        "{:?}",
        first.from
    );
}

fn a_kept_restrict_is_mended_and_the_entry_saves(dir: &Path) {
    // The entry as the take used to leave it: the page's type, `restrict` and all.
    let file = names(dir, "const char * restrict");
    let mut app = tiny::open(dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    // Its step says why the argument has no place, not that it is not declared.
    let (_, text) = arg0(&app);
    assert_eq!(
        text,
        "path: const char * restrict, a type this tool cannot size: no place"
    );
    take(&mut app).unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(arg0(&app).1, "path: const char *");
    let saved = run(&mut app, Edit::Save { confirmed: vec![] }).unwrap_or_else(|r| panic!("{r}"));
    assert!(saved.starts_with("saved "), "{saved}");
    let text = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{e}"));
    assert!(
        text.contains(r#"{"name": "path", "type": "const char *""#),
        "{text}"
    );
    assert!(text.contains("its `restrict` left out"), "{text}");
    // Control: the entry as it was, reopened, has the argument out of place again.
    names(dir, "const char * restrict");
    let app = tiny::open(dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    assert!(arg0(&app).1.ends_with("cannot size: no place"));
}

fn a_type_this_tool_cannot_size_is_refused_with_why(dir: &Path) {
    // A typedef the check cannot size (as `mode_t` of chmod(2)): the page agrees once no use of
    // the argument says it is a pointer.
    page(dir, "tiny_handle_t path");
    unclassed(dir);
    names_back(dir);
    let file = dir
        .join(tiny::REPO)
        .join(format!("names/{}.yaml", tiny::TINY));
    let before = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{e}"));
    let mut app = tiny::open(dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    let revision = app.revision();
    let refused = take(&mut app);
    match &refused {
        Err(Refusal::Refused { why, .. }) => assert!(
            why.contains("\"tiny_handle_t\", which this tool cannot size"),
            "{why}"
        ),
        other => panic!("{other:?}"),
    }
    // Nothing changed: the entry as it was, the revision the same.
    assert_eq!(app.revision(), revision);
    assert_eq!(arg0(&app).1, "path: const char *");
    let saved = run(&mut app, Edit::Save { confirmed: vec![] }).unwrap_or_else(|r| panic!("{r}"));
    assert!(saved.contains("nothing to save"), "{saved}");
    assert_eq!(
        std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{e}")),
        before
    );
    // Control: the page's type a pointer, the same take is applied.
    page(dir, "char *path");
    let mut app = tiny::open(dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    take(&mut app).unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(arg0(&app).1, "path: char *");
}
