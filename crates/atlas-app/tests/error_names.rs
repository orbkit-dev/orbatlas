// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! decision-25 over a project of atlas_app::tiny of this test's own, its store holding a synthetic
//! shell assembly (atlas-testkit's CIL) whose enum names invented codes: the errors and return type
//! steps propose Sony's name of each code a function's errors list holds or its measurement shows
//! it returning; taken, one edit, the header defines it and the manual page lists it by name and
//! value; `check` holds the name to the store. Every check with its control: a code no function
//! returns or lists is never proposed, nothing is written before the person takes it, Undo takes
//! the define away, a name the table gives otherwise is refused, and without a store it is said
//! pending.

mod support;

use std::path::{Path, PathBuf};

use atlas_api::{Atlas, Command, Edit, ErrorNameProposal, FunctionId, Refusal, StepAt};
use atlas_app::api::App;
use atlas_app::tiny;

fn project(name: &str, shells: bool) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("atlas-app-{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let out = dir.join("build");
    let (flags, also) = tiny::flags();
    let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
    let apart = out.join("unmeasured");
    let sce = |r: Result<PathBuf, String>| r.unwrap_or_else(|e| panic!("{e}"));
    let modules = tiny::Modules {
        shells: if shells {
            support::shells(&out)
        } else {
            Vec::new()
        },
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

/// The proposals of `function`'s step of `kind` (`errors`, `returns`).
fn proposed(app: &App, function: &FunctionId, kind: &str) -> Vec<ErrorNameProposal> {
    let at = app.revision();
    let steps = app.steps(at, function).unwrap_or_else(|r| panic!("{r}"));
    let step = steps
        .steps
        .iter()
        .position(|s| s.kind == kind)
        .unwrap_or_else(|| panic!("no {kind} step"));
    let fill = app
        .fill_in(
            at,
            &StepAt {
                function: function.clone(),
                step,
            },
        )
        .unwrap_or_else(|r| panic!("{r}"));
    fill.error_names
}

/// The library's header and `function`'s manual page, as generated now.
fn generated(app: &App, function: &FunctionId) -> (String, String) {
    let at = app.revision();
    let header = app.header(at, tiny::TINY).unwrap_or_else(|r| panic!("{r}"));
    let text: String = header.files.iter().map(|f| f.text.as_str()).collect();
    let result = app.result(at, function).unwrap_or_else(|r| panic!("{r}"));
    (text, result.manual.join("\n"))
}

/// `check` of the names file at `names` against tiny's measurement, with the store or without.
fn check(dir: &Path, names: &Path, store: bool) -> (i32, String) {
    let check = atlas_app::commands::check::Check {
        positional: vec![
            names.display().to_string(),
            dir.join(tiny::REPO)
                .join(format!("measured/{}.json", tiny::TINY))
                .display()
                .to_string(),
        ],
        store: Some(dir.join("store")),
        no_store: !store,
        ..Default::default()
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = atlas_app::commands::check::check(
        &check,
        &support::settings(),
        &mut atlas_app::commands::Io {
            out: &mut out,
            err: &mut err,
        },
    );
    (
        code,
        format!(
            "{}{}",
            String::from_utf8_lossy(&out),
            String::from_utf8_lossy(&err)
        ),
    )
}

const ONE: &str = "0x80FF0001";

/// decision-25: sceTinyTakesBuffer's errors list 0x80FF0001 with no name; its errors step and its
/// return type step propose SCE_TINY_ERROR_ONE from the store's shell, as a ready `sony-name`
/// source, and nothing is written until it is taken; taken, it is one edit: the header defines it
/// once, the manual page lists it by name and value, the proposal is held, and Undo takes it all
/// back. Saved, `check` holds it to the store; a name the table gives otherwise is refused, and
/// without a store it is pending. The controls: 0x80FF0009, which the shell names and no function
/// returns or lists, is proposed nowhere; a store with no shell proposes nothing.
#[test]
fn a_listed_code_is_proposed_by_sonys_name_and_taken_as_one_edit() {
    let dir = project("error-names", true);
    let mut app = tiny::open(&dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    let buffer = f(tiny::TINY_ERRORS);
    let (header, page) = generated(&app, &buffer);
    assert!(!header.contains(tiny::TINY_ERROR_ONE.0), "{header}");
    assert!(!page.contains(tiny::TINY_ERROR_ONE.0), "{page}");
    let errors = proposed(&app, &buffer, "errors");
    assert_eq!(1, errors.len(), "{errors:?}");
    let p = &errors[0];
    assert_eq!(
        (ONE, tiny::TINY_ERROR_ONE.0),
        (p.code.as_str(), p.name.as_str())
    );
    assert!(
        p.listed && p.returned.is_empty() && p.held.is_none(),
        "{p:?}"
    );
    assert!(p.from.starts_with("Sce.Vsh.Common.ErrorCode in "), "{p:?}");
    let Edit::ErrorName {
        source, returned, ..
    } = &p.edit
    else {
        panic!("{p:?}")
    };
    assert_eq!(
        None,
        returned.as_ref(),
        "a listed code needs no tie of its own"
    );
    assert!(
        matches!(source, atlas_api::Source::SonyName { platform, firmware, value, .. }
            if platform == "ps4" && firmware == "11.00" && value == ONE),
        "{source:?}"
    );
    // The return type step proposes the same; the control, a step of another kind, none.
    assert_eq!(errors, proposed(&app, &buffer, "returns"));
    assert!(proposed(&app, &buffer, "name").is_empty());
    // The control: the code no function returns or lists is never proposed, of any function.
    let unused = format!("0x{:08X}", tiny::TINY_ERROR_UNUSED.1);
    for function in [tiny::TINY_PAGE, "sceTinyTakesMode", tiny::TINY_ERRNO] {
        let none = proposed(&app, &f(function), "errors");
        assert!(
            none.iter().all(|p| p.code != unused),
            "{function}: {none:?}"
        );
        assert!(
            none.is_empty(),
            "{function} lists and returns no code: {none:?}"
        );
    }
    // Nothing is written by proposing it.
    assert_eq!((header.clone(), page.clone()), generated(&app, &buffer));

    apply(&mut app, p.edit.clone()).unwrap_or_else(|r| panic!("{r}"));
    let (named, named_page) = generated(&app, &buffer);
    let define = format!("#define {} 0x80ff0001", tiny::TINY_ERROR_ONE.0);
    assert_eq!(1, named.matches(&define).count(), "{named}");
    assert!(!named.contains(tiny::TINY_ERROR_UNUSED.0), "{named}");
    assert!(
        named_page.contains(&format!("{} Pq 0x80ff0001", tiny::TINY_ERROR_ONE.0)),
        "{named_page}"
    );
    assert!(named_page.contains("The buffer is busy."), "{named_page}");
    let held = proposed(&app, &buffer, "errors");
    assert_eq!(Some(tiny::TINY_ERROR_ONE.0), held[0].held.as_deref());
    // Taken twice is refused: it holds it already.
    assert!(apply(&mut app, p.edit.clone()).is_err());
    // Undo takes it back whole.
    apply(&mut app, Edit::Undo).unwrap_or_else(|r| panic!("{r}"));
    assert_eq!((header, page), generated(&app, &buffer));
    apply(&mut app, p.edit.clone()).unwrap_or_else(|r| panic!("{r}"));
    apply(&mut app, Edit::Save { confirmed: vec![] }).unwrap_or_else(|r| panic!("{r}"));

    let saved = dir
        .join(tiny::REPO)
        .join(format!("names/{}.yaml", tiny::TINY));
    let text = std::fs::read_to_string(&saved).expect("saved");
    assert!(text.contains("\"kind\": \"sony-name\""), "{text}");
    let (code, said) = check(&dir, &saved, true);
    assert_eq!(0, code, "{said}");
    assert!(
        !said.contains(atlas_app::error_names::NOT_VERIFIED),
        "{said}"
    );
    // Without a store it is pending, and passes.
    let (code, said) = check(&dir, &saved, false);
    assert_eq!(0, code, "{said}");
    assert!(
        said.contains(&format!(
            "pending: {}",
            atlas_app::error_names::NOT_VERIFIED
        )),
        "{said}"
    );
    // A name the table gives otherwise is refused; the same file with the store's name passes
    // (above, the control).
    let wrong = dir.join("wrong.yaml");
    std::fs::write(
        &wrong,
        text.replace(
            &format!("\"name\": \"{}\"", tiny::TINY_ERROR_ONE.0),
            "\"name\": \"SCE_TINY_ERROR_OTHER\"",
        ),
    )
    .expect("written");
    let (code, said) = check(&dir, &wrong, true);
    assert_eq!(1, code, "{said}");
    assert!(
        said.contains(&format!(": {}: ", atlas_app::error_names::NOT_SONYS)),
        "{said}"
    );
    // A value the table names nowhere is refused too.
    let unnamed = dir.join("unnamed.yaml");
    std::fs::write(
        &unnamed,
        text.replace(ONE, "0x80FF0002")
            .replace("0x80ff0001", "0x80ff0002"),
    )
    .expect("written");
    let (code, said) = check(&dir, &unnamed, true);
    assert_eq!(1, code, "{said}");
    assert!(
        said.contains(&format!(": {}: ", atlas_app::error_names::NOT_IN_IMAGE)),
        "{said}"
    );

    // The control: a store with no shell proposes nothing.
    let bare = project("error-names-bare", false);
    let app = tiny::open(&bare, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    assert!(proposed(&app, &buffer, "errors").is_empty());
}

/// decision-25: a code the measurement shows the function returning, and its list does not hold,
/// is proposed with where it is returned; taken, it is added to the list with a reading of that
/// instruction as its tie, and named. The control: a returned constant the table does not name
/// (0) is not proposed.
#[test]
fn a_returned_code_is_proposed_with_where_it_is_returned() {
    let dir = project("error-names-returned", true);
    let mode = f("sceTinyTakesMode");
    let file = dir
        .join(tiny::REPO)
        .join(format!("measured/{}.json", tiny::TINY));
    let mut doc: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).expect("read")).expect("json");
    let unused = tiny::TINY_ERROR_UNUSED.1;
    doc["functions"][&mode.function]["returned_values"] = serde_json::json!({
        "exits": [
            {"at": "0x2650", "in": "0x2370", "value": format!("{unused:#x}"),
             "signed": i64::from(unused as i32), "bits": 32, "set_at": "0x2646"},
            {"at": "0x2670", "in": "0x2370", "value": "0x0", "signed": 0, "bits": 32,
             "set_at": "0x2668"},
        ],
        "method": "written for the tests", "assumes": "written for the tests", "task": "ATL-90",
    });
    std::fs::write(&file, atlas_measure::ingest::render(&doc)).expect("written");
    let mut app = tiny::open(&dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    let proposals = proposed(&app, &mode, "returns");
    assert_eq!(1, proposals.len(), "0 is no code: {proposals:?}");
    let p = &proposals[0];
    assert_eq!(tiny::TINY_ERROR_UNUSED.0, p.name);
    assert!(!p.listed, "{p:?}");
    assert_eq!(
        vec![atlas_api::Where::Code {
            module: "libSceTiny.sprx".into(),
            address: 0x2646
        }],
        p.returned
    );
    let Edit::ErrorName { returned, .. } = &p.edit else {
        panic!("{p:?}")
    };
    assert_eq!(
        Some(&atlas_api::Source::Reading {
            corpus: None,
            image: "libSceTiny.sprx".into(),
            at: "0x2646".into()
        }),
        returned.as_ref()
    );
    apply(&mut app, p.edit.clone()).unwrap_or_else(|r| panic!("{r}"));
    let (header, page) = generated(&app, &mode);
    assert!(
        header.contains(&format!("#define {} 0x80ff0009", tiny::TINY_ERROR_UNUSED.0)),
        "{header}"
    );
    assert!(page.contains(tiny::TINY_ERROR_UNUSED.0), "{page}");
    // The control: the same edit with no tie, of a code the list does not hold, is refused.
    apply(&mut app, Edit::Undo).unwrap_or_else(|r| panic!("{r}"));
    let Edit::ErrorName {
        function,
        code,
        name,
        source,
        ..
    } = p.edit.clone()
    else {
        unreachable!()
    };
    let untied = Edit::ErrorName {
        function,
        code,
        name,
        source,
        returned: None,
    };
    assert!(apply(&mut app, untied).is_err());
}
