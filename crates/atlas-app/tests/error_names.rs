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

fn project(_name: &str, shells: bool) -> atlas_testkit::temp::TempDir {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let out = dir.join("build");
    let (flags, also) = tiny::flags();
    let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
    let apart = out.join("unmeasured");
    let sce = |r: Result<PathBuf, String>| r.unwrap_or_else(|e| panic!("{e}"));
    let modules = tiny::Modules {
        copy: None,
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
    FunctionId::base(tiny::TINY, atlas_shared::nid(name))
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
                .join(format!("measured/ps4/{}", tiny::TINY))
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
    // decision-25 amended 2026-12-31: check says which model took a name; this one a person took.
    assert!(!said.contains("taken by model"), "{said}");
    let taken = dir.join("taken.yaml");
    let by_a_model = "\"kind\": \"sony-name\", \"model\": \"synthetic/model\"";
    std::fs::write(&taken, text.replace("\"kind\": \"sony-name\"", by_a_model)).expect("written");
    let (code, said) = check(&dir, &taken, true);
    assert_eq!(0, code, "{said}");
    assert!(
        said.contains("1 of its error codes' names of Sony's image taken by model synthetic/model"),
        "{said}"
    );
    // The firmware is a name and no path, whoever took the name, and with no store read too. The
    // control is the same file with the plain name (above).
    let detour = dir.join("detour.yaml");
    for path in [
        "../../ps5/firmware/13.60",
        "../firmware/11.00",
        "11.00/",
        "./11.00",
    ] {
        for by in ["\"kind\": \"sony-name\"", by_a_model] {
            let text = text.replace("\"kind\": \"sony-name\"", by);
            let (plain, other) = (
                "\"firmware\": \"11.00\"",
                format!("\"firmware\": \"{path}\""),
            );
            assert_eq!(1, text.matches(plain).count(), "{text}");
            std::fs::write(&detour, text.replace(plain, &other)).expect("written");
            for store in [true, false] {
                let (code, said) = check(&dir, &detour, store);
                assert_eq!(1, code, "{path}: {said}");
                assert!(said.contains("is no firmware's name"), "{path}: {said}");
            }
        }
    }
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
        .join(format!("measured/ps4/{}", tiny::TINY));
    let mut doc: serde_json::Value = crate::support::ime::read_doc(&file);
    let instruction_at = doc["functions"][&mode.function]["address"]
        .as_str()
        .unwrap()
        .to_string();
    let instruction_address =
        u64::from_str_radix(instruction_at.trim_start_matches("0x"), 16).unwrap();
    let unused = tiny::TINY_ERROR_UNUSED.1;
    doc["functions"][&mode.function]["returned_values"] = serde_json::json!({
        "exits": [
            {"at": "0x2650", "in": "0x2370", "value": format!("{unused:#x}"),
             "signed": i64::from(unused as i32), "bits": 32, "set_at": instruction_at},
            {"at": "0x2670", "in": "0x2370", "value": "0x0", "signed": 0, "bits": 32,
             "set_at": "0x2668"},
        ],
        "method": "written for the tests", "assumes": "written for the tests", "task": "ATL-90",
    });
    crate::support::ime::write_doc(&file, &doc);
    let mut app = tiny::open(&dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    let proposals = proposed(&app, &mode, "returns");
    assert_eq!(1, proposals.len(), "0 is no code: {proposals:?}");
    let p = &proposals[0];
    assert_eq!(tiny::TINY_ERROR_UNUSED.0, p.name);
    assert!(!p.listed, "{p:?}");
    assert_eq!(
        vec![atlas_api::Where::Code {
            module: "libSceTiny.sprx".into(),
            address: instruction_address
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
            at: instruction_at.clone()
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

/// ATL-58: a person's reading names a code outside Sony's table. The same reading cannot
/// rename a code Sony's table holds; a missing tie cannot add an error.
#[test]
fn reading_names_an_absent_code_with_provenance_and_reuses_it() {
    let dir = project("error-reading", true);
    let mode = f("sceTinyTakesMode");
    let code = 0x80ff002au32;
    let file = dir
        .join(tiny::REPO)
        .join(format!("measured/ps4/{}", tiny::TINY));
    let mut doc: serde_json::Value = support::ime::read_doc(&file);
    let other_function = f(tiny::TINY_PAGE);
    let mode_at = doc["functions"][&mode.function]["address"]
        .as_str()
        .unwrap()
        .to_string();
    let other_at = doc["functions"][&other_function.function]["address"]
        .as_str()
        .unwrap()
        .to_string();
    for (function, set_at) in [
        (&mode, mode_at.as_str()),
        (&other_function, other_at.as_str()),
    ] {
        doc["functions"][&function.function]["returned_values"] = serde_json::json!({
            "exits": [{"at": "0x2650", "in": "0x2370", "value": format!("{code:#x}"),
                "signed": i64::from(code as i32), "bits": 32, "set_at": set_at}],
            "method": "written for the tests", "assumes": "written for the tests", "task": "ATL-58",
        });
    }
    support::ime::write_doc(&file, &doc);
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let source = atlas_api::Source::Reading {
        corpus: None,
        image: "libSceTiny.sprx".into(),
        at: mode_at.clone(),
    };
    let edit = Edit::ErrorName {
        function: mode.clone(),
        code: format!("0x{code:08X}"),
        name: "ORBIS_TINY_ERROR_BUSY".into(),
        source: source.clone(),
        returned: Some(source.clone()),
    };
    assert!(proposed(&app, &f(tiny::TINY_PAGE), "errors").is_empty());
    let mut untied = edit.clone();
    if let Edit::ErrorName { returned, .. } = &mut untied {
        *returned = None;
    }
    assert!(apply(&mut app, untied).is_err());
    apply(&mut app, edit.clone()).unwrap();
    let (header, page) = generated(&app, &mode);
    assert!(
        header.contains("#define ORBIS_TINY_ERROR_BUSY 0x80ff002a"),
        "{header}"
    );
    assert!(
        header.contains("reading") && header.contains(&mode_at),
        "{header}"
    );
    assert!(page.contains("ORBIS_TINY_ERROR_BUSY"), "{page}");
    let other = proposed(&app, &f(tiny::TINY_PAGE), "errors");
    assert_eq!(1, other.len(), "{other:?}");
    let Edit::ErrorName {
        source: original, ..
    } = &other[0].edit
    else {
        panic!()
    };
    assert_eq!(&source, original);
    assert!(
        matches!(&other[0].edit, Edit::ErrorName { returned: Some(atlas_api::Source::Reading { at, .. }), .. } if at == &other_at)
    );
    apply(&mut app, other[0].edit.clone()).unwrap();
    let (header, _) = generated(&app, &mode);
    assert_eq!(1, header.matches("#define ORBIS_TINY_ERROR_BUSY ").count());

    // The C is read again after naming: a different function's returned -1 uses the name too.
    let buffer = f(tiny::TINY_ERRORS);
    let before = app.function_c(app.revision(), &buffer).unwrap();
    assert!(!before
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .any(|t| t.text == "ORBIS_TINY_ERROR_NEGATIVE"));
    apply(
        &mut app,
        Edit::ErrorName {
            function: mode.clone(),
            code: "0xFFFFFFFF".into(),
            name: "ORBIS_TINY_ERROR_NEGATIVE".into(),
            source: source.clone(),
            returned: Some(source.clone()),
        },
    )
    .unwrap();
    let named = app.function_c(app.revision(), &buffer).unwrap();
    assert!(
        named
            .lines
            .iter()
            .flat_map(|l| &l.tokens)
            .any(|t| t.text == "ORBIS_TINY_ERROR_NEGATIVE"),
        "{named:?}"
    );
    apply(&mut app, Edit::Undo).unwrap();
    assert_eq!(before, app.function_c(app.revision(), &buffer).unwrap());

    // Sony's code cannot acquire a person's name, nor reading-only provenance.
    let wrong = Edit::ErrorName {
        function: f(tiny::TINY_ERRORS),
        code: ONE.into(),
        name: "ORBIS_TINY_ERROR_OTHER".into(),
        source: source.clone(),
        returned: None,
    };
    let refusal = apply(&mut app, wrong).unwrap_err().to_string();
    assert!(refusal.contains(tiny::TINY_ERROR_ONE.0), "{refusal}");
    apply(&mut app, Edit::Save { confirmed: vec![] }).unwrap();
    let saved = dir
        .join(tiny::REPO)
        .join(format!("names/{}.yaml", tiny::TINY));
    let (status, said) = check(&dir, &saved, true);
    assert_eq!(0, status, "{said}");
    let (status, said) = check(&dir, &saved, false);
    assert_eq!(0, status, "{said}");
    assert!(
        said.contains(atlas_app::error_names::NOT_VERIFIED),
        "{said}"
    );
    let text = std::fs::read_to_string(&saved).unwrap();
    assert!(
        text.contains("ORBIS_TINY_ERROR_BUSY") && text.contains(&mode_at),
        "{text}"
    );
    reading_headers_compile_and_repeat(&dir);

    // Reopening after a new assembly arrives must hold existing names to Sony's table.
    let shell = atlas_testkit::cil::assembly_file(
        &dir.join("new-shell"),
        "ps4",
        &[(
            tiny::TINY_SHELL_ENUM.0,
            tiny::TINY_SHELL_ENUM.1,
            &[("SCE_TINY_ERROR_BUSY", code)],
        )],
    )
    .unwrap();
    let installed = dir
        .join("store/ps4/firmware/11.00")
        .join(tiny::SHELL_DIR)
        .join(tiny::TINY_SHELL_FILE);
    let original = std::fs::read(&installed).unwrap();
    std::fs::copy(&shell, &installed).unwrap();
    let mut reopened = tiny::open(&dir, &support::settings()).unwrap();
    apply(
        &mut reopened,
        Edit::Note {
            function: mode.clone(),
            text: "A synthetic note.".into(),
        },
    )
    .unwrap();
    reopened
        .command(Command {
            against: reopened.revision(),
            edit: Edit::Save { confirmed: vec![] },
        })
        .unwrap();
    let report = reopened
        .history(reopened.revision())
        .unwrap()
        .last_save
        .unwrap();
    assert!(
        report
            .refused
            .iter()
            .any(|f| f.why.contains(atlas_app::error_names::NOT_SONYS)
                && f.why.contains("SCE_TINY_ERROR_BUSY")),
        "{report:?}"
    );
    assert_eq!(
        text,
        std::fs::read_to_string(&saved).unwrap(),
        "a conflicting file must not be saved"
    );
    // Control: removing the new table removes the conflict and permits the save.
    std::fs::write(&installed, original).unwrap();
    let mut reopened = tiny::open(&dir, &support::settings()).unwrap();
    apply(
        &mut reopened,
        Edit::Note {
            function: mode.clone(),
            text: "A synthetic note.".into(),
        },
    )
    .unwrap();
    apply(&mut reopened, Edit::Save { confirmed: vec![] }).unwrap();
    assert_ne!(text, std::fs::read_to_string(&saved).unwrap());

    // Another measured firmware alone can make a reading-backed name conflict.
    let old_shell = dir
        .join("store/ps4/firmware/10.00")
        .join(tiny::SHELL_DIR)
        .join(tiny::TINY_SHELL_FILE);
    std::fs::create_dir_all(old_shell.parent().unwrap()).unwrap();
    std::fs::copy(&shell, &old_shell).unwrap();
    let mut older = doc.clone();
    older["image"]["firmware"] = "10.00".into();
    let older_file = dir.join("older.json");
    std::fs::write(&older_file, serde_json::to_vec(&older).unwrap()).unwrap();
    let ask = atlas_app::commands::check::Check {
        positional: vec![saved.display().to_string(), file.display().to_string()],
        older: vec![older_file.display().to_string()],
        store: Some(dir.join("store")),
        ..Default::default()
    };
    let run = |ask: &atlas_app::commands::check::Check| {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let status = atlas_app::commands::check::check(
            ask,
            &support::settings(),
            &mut atlas_app::commands::Io {
                out: &mut out,
                err: &mut err,
            },
        );
        (
            status,
            format!(
                "{}{}",
                String::from_utf8(out).unwrap(),
                String::from_utf8(err).unwrap()
            ),
        )
    };
    let (status, said) = run(&ask);
    assert_eq!(1, status, "{said}");
    assert!(said.contains("SCE_TINY_ERROR_BUSY"), "{said}");
    let mut control = ask.clone();
    control.older.clear();
    let (status, said) = run(&control);
    assert_eq!(0, status, "{said}");

    // Check also refuses a hand-written reading
    // that names Sony's code.
    let wrong = dir.join("wrong-reading.yaml");
    std::fs::write(&wrong, text.replace("0x80FF002A", ONE)).unwrap();
    let (status, said) = check(&dir, &wrong, true);
    assert_eq!(1, status, "{said}");
    assert!(said.contains(tiny::TINY_ERROR_ONE.0), "{said}");
}

/// The reading path's complete generated tree repeats and compiles; removing its define fails.
fn reading_headers_compile_and_repeat(dir: &Path) {
    let repo = dir.join(tiny::REPO);
    let paths = atlas_generate::reader::Paths {
        measured: repo.join("measured"),
        names: repo.join("names"),
        external: repo.join("external/ps4libdoc"),
        freebsd_man: repo.join(atlas_external::freebsd_doc::DIR),
        include: dir.join("reading-include"),
    };
    let generate = || {
        atlas_generate::outputs::trees(
            &paths,
            &support::settings().pinned(),
            atlas_format::firmware::ROWS,
        )
        .unwrap()
    };
    let first = generate();
    assert_eq!(first, generate());
    let mut changed = first.clone();
    let (_, header) = changed
        .iter_mut()
        .find(|(_, text)| text.contains("#define ORBIS_TINY_ERROR_BUSY "))
        .unwrap();
    *header = header.replace("#define ORBIS_TINY_ERROR_BUSY 0x80ff002a", "");
    assert_ne!(
        first, changed,
        "the repeat check must detect a missing define"
    );
    for (name, text) in &first {
        let file = paths.include.join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    let header = first
        .iter()
        .find(|(_, text)| text.contains("#define ORBIS_TINY_ERROR_BUSY "))
        .unwrap()
        .0;
    let tree = atlas_testkit::pins::trees::<atlas_external::Tree>()
        .into_iter()
        .find(|t| t.name == "11")
        .unwrap();
    let sysroot = dir.join("reading-sysroot");
    atlas_external::freebsd_layout::sysroot(&tree.dir, &sysroot.join("usr/include")).unwrap();
    let clang = atlas_testkit::pins::llvm_bin().unwrap().join("clang");
    let source = dir.join("reading.c");
    std::fs::write(&source, format!("#include <{header}>\n_Static_assert(ORBIS_TINY_ERROR_BUSY == 0x80ff002a, \"named value\");\n")).unwrap();
    let compile = || {
        std::process::Command::new(&clang)
            .args([
                "--target=x86_64-unknown-freebsd12",
                "-std=c11",
                "-fsyntax-only",
                "-Wall",
                "-Wextra",
                "-Werror",
            ])
            .arg("--sysroot")
            .arg(&sysroot)
            .arg("-isystem")
            .arg(tree.dir.join("include"))
            .arg("-I")
            .arg(&paths.include)
            .arg(&source)
            .output()
            .unwrap()
    };
    let output = compile();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    std::fs::write(paths.include.join(header), &changed[header]).unwrap();
    assert!(
        !compile().status.success(),
        "a missing define must fail compilation"
    );
}

#[test]
fn schema_diagnostic_accepts_reading_provenance() {
    let doc = include_str!("../../../docs/names-schema.md");
    let diagnostic = |text: &str| {
        text.lines()
            .find(|l| l.starts_with("| `missing-source` | a name"))
            .unwrap()
            .contains("no complete `sony-name`, `reading` or `model-reading` source")
    };
    assert!(diagnostic(doc));
    assert!(!diagnostic(&doc.replace(
        "no complete `sony-name`, `reading` or `model-reading` source",
        "no `sony-name` source"
    )));
}

#[test]
fn a_models_error_name_is_reused_with_the_model_provenance() {
    let dir = project("model-error-reading", true);
    let mode = f("sceTinyTakesMode");
    let other = f(tiny::TINY_PAGE);
    let code = 0x80ff002au32;
    let file = dir
        .join(tiny::REPO)
        .join(format!("measured/ps4/{}", tiny::TINY));
    let mut measured = support::ime::read_doc(&file);
    for function in [&mode, &other] {
        measured["functions"][&function.function]["returned_values"] = serde_json::json!({
            "exits": [{"at": "0x2650", "in": "0x2370", "value": format!("{code:#x}"),
                "signed": i64::from(code as i32), "bits": 32, "set_at": "0x2646"}],
            "method": "written for the tests", "assumes": "written for the tests", "task": "atl-107.1",
        });
    }
    support::ime::write_doc(&file, &measured);
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let listing = app.listing(app.revision(), &mode).unwrap();
    let line = listing
        .lines
        .iter()
        .find(|line| line.address.is_some())
        .unwrap();
    let insn: String = line.line.tokens[1..line.note_at.unwrap_or(line.line.tokens.len())]
        .iter()
        .map(|t| t.text.as_str())
        .collect();
    let source = atlas_api::Source::ModelReading {
        model: "example/model".into(),
        image: "libSceTiny.sprx".into(),
        at: format!("{:#x}", line.address.unwrap()),
        insn: insn.clone(),
    };
    // Control: without the model's choice there is no name to reuse or show in C.
    assert!(proposed(&app, &other, "errors").is_empty());
    apply(
        &mut app,
        Edit::ErrorName {
            function: mode.clone(),
            code: format!("{code:#x}"),
            name: "ORBIS_MODEL_ERROR_BUSY".into(),
            source: source.clone(),
            returned: Some(source.clone()),
        },
    )
    .unwrap();
    let proposals = proposed(&app, &other, "errors");
    assert_eq!(proposals.len(), 1);
    assert!(matches!(&proposals[0].edit, Edit::ErrorName { source: kept, .. } if kept == &source));
    let (header, _) = generated(&app, &mode);
    assert!(
        header.contains(&format!(
            "model-reading example/model libSceTiny.sprx {:#x}",
            line.address.unwrap()
        )) && !header.contains(&insn),
        "{header}"
    );
    app.function_c(app.revision(), &mode)
        .expect("C reads with the model's named code");
}
