//! A variadic function's declaration through the edits (atl-107.83): `sceTinyAddsList` of tiny.c takes one
//! fixed argument and an ellipsis it reads, `fnFixedTwoNoVa` two arguments and none, and both
//! verdicts are the ingest's.
use super::*;

fn variadic_project() -> atlas_testkit::temp::TempDir {
    project_built(false, &["-DTINY_VARIADIC"], &["sceTinyAddsList"], |raw| raw)
}

fn functions() -> (FunctionId, FunctionId) {
    (f("sceTinyAddsList"), f("fnFixedTwoNoVa"))
}

/// sceTinyAddsList's record in measured/ as `change` leaves it.
fn remeasured(dir: &std::path::Path, change: impl Fn(&mut serde_json::Value)) {
    let path = dir
        .join(tiny::REPO)
        .join(format!("measured/ps4/{}", tiny::TINY));
    let mut measured = atlas_format::layout::read_library(&path).unwrap();
    change(&mut measured["functions"][&functions().0.function]);
    atlas_format::layout::write(
        &path,
        &measured,
        atlas_format::layout::Family::Library,
        &atlas_format::layout::unmeasured,
        None,
    )
    .unwrap();
}

/// The names of a function's prototype, each from `source`, with its count given by `count`.
fn prototype(function: &FunctionId, name: &str, source: &Source, count: Edit) -> Vec<Edit> {
    let param = |part: Part, text: &str| Edit::Param {
        function: function.clone(),
        index: 0,
        part,
        text: text.into(),
        source: source.clone(),
        also: vec![],
    };
    vec![
        Edit::FunctionName {
            function: function.clone(),
            name: name.into(),
        },
        count,
        Edit::Returns {
            function: function.clone(),
            ty: "int32_t".into(),
            source: source.clone(),
            also: vec![],
        },
        param(Part::Type, "int32_t"),
        param(Part::Name, "count"),
    ]
}

fn variadic(function: &FunctionId, source: &Source) -> Edit {
    Edit::Variadic {
        function: function.clone(),
        source: source.clone(),
        also: vec![],
    }
}

fn arity(function: &FunctionId, arity: u32, source: &Source) -> Edit {
    Edit::Arity {
        function: function.clone(),
        arity,
        source: source.clone(),
        also: vec![],
    }
}

fn try_run(app: &mut App, edit: Edit) -> Result<(), String> {
    app.command(Command {
        against: app.revision(),
        edit,
    })
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// The function's line of the names file the edits left, as saved.
fn saved(app: &mut App, dir: &std::path::Path) -> String {
    run(app, Edit::Save { confirmed: vec![] });
    std::fs::read_to_string(dir.join(tiny::REPO).join("names/libSceTiny.yaml")).unwrap()
}

/// The header generated from what is saved.
fn header(dir: &std::path::Path) -> String {
    let repo = dir.join(tiny::REPO);
    atlas_generate::generate::generate(
        &repo.join("names"),
        &repo.join("measured/ps4"),
        &[tiny::TINY.to_string()],
        support::tools().headers(),
    )
    .expect("generates")["libSceTiny.h"]
        .clone()
}

/// The declaration as the header carries it, which the window's own line is.
fn declaration(app: &App, function: &FunctionId) -> String {
    let declared = app.declaration(app.revision(), function).unwrap();
    let shown: String = declared.parts.iter().map(|p| p.text.as_str()).collect();
    let written = declared.in_header.expect("the header carries it").c;
    // Every argument shown and no more, so none the register save area alone counts.
    assert_eq!(shown, written);
    written
}

/// The step of the argument count.
fn count_step(app: &App, function: &FunctionId) -> FillIn {
    let steps = app.steps(app.revision(), function).unwrap().steps;
    let step = steps.iter().position(|s| s.kind == "arity").unwrap();
    app.fill_in(
        app.revision(),
        &StepAt {
            function: function.clone(),
            step,
        },
    )
    .unwrap()
}

/// The submission gate takes the declaration a measured variadic function needs, with every step
/// but the prose settled; the same batch with a fixed count in place of the variadic is refused.
#[test]
fn a_function_measured_variadic_is_submitted_with_its_ellipsis_and_a_fixed_list_is_refused() {
    submitted_with_its_ellipsis(Some(3));
}

/// The same with no bound measured, as PS5's sceKernelFcntl is: how many parameters are fixed is a
/// reading either way (owner, 2026-12-29).
#[test]
fn a_function_measured_variadic_with_no_bound_is_submitted_with_its_ellipsis() {
    submitted_with_its_ellipsis(None);
}

fn submitted_with_its_ellipsis(floor: Option<u64>) {
    let dir = variadic_project();
    // Past the fixed argument, as the register save area makes it in PS4's sceKernelFcntl.
    remeasured(&dir, |record| match floor {
        Some(floor) => record["arity"]["floor"]["value"] = serde_json::json!(floor),
        None => record["arity"] = serde_json::json!({}),
    });
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let (function, _) = functions();
    let source = source(&app, &function);
    let arguments = |app: &App| {
        let steps = app.steps(app.revision(), &function).unwrap().steps;
        steps.iter().filter(|s| s.kind == "param").count()
    };
    assert_eq!(
        arguments(&app) as u64,
        floor.unwrap_or(0),
        "the control: undeclared, the floor counts"
    );
    let whole = |app: &mut App, count: Edit| {
        // The reasons are for what the prototype leaves open, so they are taken after it.
        let edits = prototype(&function, "sceTinyAddsList", &source, count);
        for edit in edits.clone() {
            try_run(app, edit)?;
        }
        let open = reasons(app, &function, true);
        for _ in &edits {
            run(app, Edit::Undo);
        }
        Ok::<_, String>([edits, open].concat())
    };
    let batch = whole(&mut app, variadic(&function, &source)).unwrap();
    assert!(
        !batch
            .iter()
            .any(|e| matches!(e, Edit::ReadingOpen { item, .. } if item.starts_with("step:arity"))),
        "the count is settled: {batch:?}"
    );
    let ours = |s: &Edit| {
        if matches!(s, Edit::Variadic { .. }) {
            arity(&function, 3, &source)
        } else {
            s.clone()
        }
    };
    let fixed: Vec<Edit> = batch.iter().map(ours).collect();
    let refused = issues(submit(&mut app, &function, fixed));
    assert!(
        refused.iter().any(|i| i.label == "argument count"),
        "{refused:?}"
    );
    let without: Vec<Edit> = batch
        .iter()
        .filter(|e| !matches!(e, Edit::Variadic { .. }))
        .cloned()
        .collect();
    let refused = issues(submit(&mut app, &function, without));
    assert!(
        refused.iter().any(|i| i.label == "argument count"),
        "{refused:?}"
    );

    submit(&mut app, &function, batch).unwrap();
    assert_eq!(
        declaration(&app, &function),
        "int32_t sceTinyAddsList(int32_t count, ...);"
    );
    let steps = app.steps(app.revision(), &function).unwrap().steps;
    let count = steps.iter().find(|s| s.kind == "arity").unwrap();
    assert_eq!(count.state, StepState::Done);
    assert_eq!(count.held, Some(Held::Variadic { fixed: 1 }));
    assert_eq!(arguments(&app), 1, "the register save area is no argument");
    let text = saved(&mut app, &dir);
    assert!(text.contains("variadic: true"), "{text}");
    let header = header(&dir);
    assert!(
        header.contains("int32_t sceTinyAddsList(int32_t count, ...);"),
        "{header}"
    );
    assert!(
        header.contains("1 parameter(s) before the ellipsis: a reading, not measured"),
        "{header}"
    );
    let manual = app
        .result(app.revision(), &function)
        .unwrap()
        .manual
        .join("\n");
    assert!(
        manual.contains(".Fn sceTinyAddsList \"int32_t count\" \"...\""),
        "{manual}"
    );
    // The manual has no other sentence that says the count is a reading (atl-107.83).
    let words = manual.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        words.contains("The 1 parameter(s) before the ellipsis are a reading"),
        "{manual}"
    );
    let c = app.function_c(app.revision(), &function).unwrap();
    let line = |l: &CodeLine| l.tokens.iter().map(|t| t.text.as_str()).collect::<String>();
    let c: Vec<String> = c.lines.iter().map(line).collect();
    assert!(
        c.iter()
            .any(|l| l.contains("sceTinyAddsList(int32_t count,...)")),
        "{c:#?}"
    );
}

/// The edit's rule is check's: a function measured fixed, or with no verdict, is refused in check's
/// words and nothing is written, while the measured variadic one is taken.
#[test]
fn a_function_measured_fixed_or_not_read_is_not_declared_variadic() {
    let dir = variadic_project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let (function, fixed) = functions();
    let source = source(&app, &function);
    let named = |app: &mut App, function: &FunctionId, name: &str| {
        run(
            app,
            Edit::FunctionName {
                function: function.clone(),
                name: name.into(),
            },
        )
    };
    named(&mut app, &fixed, "fnFixedTwoNoVa");
    let theirs = super::source(&app, &fixed);
    let refused = try_run(&mut app, variadic(&fixed, &theirs)).unwrap_err();
    assert!(
        refused.contains("nothing measured says this function is variadic"),
        "{refused}"
    );
    named(&mut app, &function, "sceTinyAddsList");
    try_run(&mut app, variadic(&function, &source)).unwrap();

    // The verdict taken away from the measurement.
    remeasured(&dir, |record| {
        record
            .as_object_mut()
            .unwrap()
            .remove("variadic")
            .expect("the ingest gives the verdict");
    });
    let mut unread = tiny::open(&dir, &support::settings()).unwrap();
    named(&mut unread, &function, "sceTinyAddsList");
    let refused = try_run(&mut unread, variadic(&function, &source)).unwrap_err();
    assert!(
        refused.contains("no verdict on variadic was measured"),
        "{refused}"
    );
}

/// Another edit of the function keeps the ellipsis, and no fixed count comes beside it. The control
/// is the same entry before the declaration: it takes the count.
#[test]
fn another_edit_keeps_the_ellipsis_and_a_fixed_count_is_refused_beside_it() {
    let dir = variadic_project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let (function, _) = functions();
    let source = source(&app, &function);
    let values = |app: &App| count_step(app, &function).arity;
    let offered = values(&app)
        .expect("a count is offered before the declaration")
        .values[0];
    run(
        &mut app,
        Edit::FunctionName {
            function: function.clone(),
            name: "sceTinyAddsList".into(),
        },
    );
    try_run(&mut app, arity(&function, offered, &source)).unwrap();
    // The declaration takes the count's place.
    for edit in prototype(
        &function,
        "sceTinyAddsList",
        &source,
        variadic(&function, &source),
    ) {
        run(&mut app, edit);
    }
    assert_eq!(values(&app), None);
    let whole = "int32_t sceTinyAddsList(int32_t count, ...);";
    assert_eq!(declaration(&app, &function), whole);
    for refused in [
        arity(&function, offered, &source),
        Edit::NoArguments {
            function: function.clone(),
        },
    ] {
        assert!(try_run(&mut app, refused).is_err());
        assert_eq!(declaration(&app, &function), whole);
    }
    run(
        &mut app,
        Edit::Param {
            function: function.clone(),
            index: 0,
            part: Part::Name,
            text: "terms".into(),
            source: source.clone(),
            also: vec![],
        },
    );
    run(
        &mut app,
        Edit::Doc {
            function: function.clone(),
            param: None,
            text: "Adds the integers of its variable list.".into(),
            source: source.clone(),
            also: vec![],
        },
    );
    let whole = "int32_t sceTinyAddsList(int32_t terms, ...);";
    assert_eq!(declaration(&app, &function), whole);
    let text = saved(&mut app, &dir);
    assert!(text.contains("variadic: true"), "{text}");
    // Read again from the files, as the window's next start does.
    let again = tiny::open(&dir, &support::settings()).unwrap();
    assert_eq!(declaration(&again, &function), whole);
    let head = count_step(&again, &function);
    assert!(
        head.notes
            .iter()
            .any(|n| n.contains("a variable list after its parameters")),
        "{:?}",
        head.notes
    );
}

/// Declaring takes away the empty list of `(void)`, and `(void)` is refused beside the mark in its
/// own words. The control is the function before the mark, which takes `(void)`.
#[test]
fn the_empty_list_and_the_ellipsis_do_not_stand_together() {
    let dir = variadic_project();
    // A count of 0 can be chosen only where no floor is measured.
    remeasured(&dir, |record| {
        record["arity"] = serde_json::json!({});
    });
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let (function, _) = functions();
    let source = source(&app, &function);
    let none = Edit::NoArguments {
        function: function.clone(),
    };
    let written = |app: &App| {
        let declared = app.declaration(app.revision(), &function).unwrap();
        declared.in_header.expect("the header carries it").c
    };
    run(
        &mut app,
        prototype(&function, "sceTinyAddsList", &source, none.clone()).remove(0),
    );
    // Choosing 0 declares `(void)`.
    run(&mut app, arity(&function, 0, &source));
    assert!(written(&app).contains("(void)"), "{}", written(&app));
    run(&mut app, variadic(&function, &source));
    assert!(!written(&app).contains("(void)"), "{}", written(&app));

    // Measured 0 of every kind, the count is settled with no choice, so only the mark refuses it.
    let zero = serde_json::json!({"ceiling": {"value": 0, "callers": [], "source": "a test",
        "assumes": "a test", "method": "a test", "task": "ABI-7"}});
    remeasured(&dir, |record| {
        for bounds in ["arity", "float_arity", "stack_arity"] {
            record[bounds] = zero.clone();
        }
    });
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    run(
        &mut app,
        prototype(&function, "sceTinyAddsList", &source, none.clone()).remove(0),
    );
    run(&mut app, none.clone());
    run(&mut app, Edit::Undo);
    run(&mut app, variadic(&function, &source));
    let refused = try_run(&mut app, none).unwrap_err();
    assert!(
        refused.contains("the entry declares it variadic"),
        "{refused}"
    );
}

/// A count and the mark are one choice: the one listed last holds, also where the first waits for
/// the name. The control is the batch in the other order, whose count the mark refuses.
#[test]
fn a_count_that_waited_does_not_come_after_the_variadic_listed_last() {
    let dir = variadic_project();
    let app = tiny::open(&dir, &support::settings()).unwrap();
    let (function, _) = functions();
    let source = source(&app, &function);
    let refused = |first: Edit, last: Edit| {
        let mut edits = prototype(&function, "sceTinyAddsList", &source, last);
        edits.insert(0, first);
        let preview = app
            .preview_submit_function(SubmitFunction {
                against: app.revision(),
                function: function.clone(),
                model: "synthetic/model".into(),
                batch: Edit::Batch { edits },
            })
            .unwrap();
        let Some(SubmitRefusal::Items { items }) = preview.refusal else {
            panic!("the prose is open")
        };
        items
            .into_iter()
            .filter(|i| matches!(i.item, SubmitItem::Edit { .. }))
            .map(|i| i.why)
            .collect::<Vec<_>>()
    };
    let (count, mark) = (arity(&function, 2, &source), variadic(&function, &source));
    assert_eq!(refused(count.clone(), mark.clone()), Vec::<String>::new());
    let other = refused(mark, count);
    assert!(
        other.iter().any(|w| w.contains("declares it variadic")),
        "{other:?}"
    );
}

/// The prologue's measurement backs the mark, one source at a time, and nothing backs a mark that
/// is not there: the source of another part may name `variadic` too only once it is declared.
#[test]
fn a_source_backs_the_mark_only_where_it_is() {
    let dir = variadic_project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let (function, fixed) = functions();
    let returns = |function: &FunctionId, source: &Source| Edit::Returns {
        function: function.clone(),
        ty: "int32_t".into(),
        source: source.clone(),
        also: vec!["variadic".into()],
    };
    for (function, name, why) in [
        (
            &fixed,
            "fnFixedTwoNoVa",
            "nothing measured says this function is variadic",
        ),
        (
            &function,
            "sceTinyAddsList",
            "in one batch it is listed before",
        ),
    ] {
        run(
            &mut app,
            Edit::FunctionName {
                function: function.clone(),
                name: name.into(),
            },
        );
        let theirs = source(&app, function);
        let refused = try_run(&mut app, returns(function, &theirs)).unwrap_err();
        assert!(refused.contains(why), "{refused}");
    }
    // The fixed function's half-written entry would hold the save.
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    run(
        &mut app,
        Edit::FunctionName {
            function: function.clone(),
            name: "sceTinyAddsList".into(),
        },
    );
    let read = source(&app, &function);
    let measured = Source::Measurement {
        fact: "the prologue saves the vector registers behind a test of al".into(),
    };
    run(&mut app, variadic(&function, &read));
    run(&mut app, variadic(&function, &measured));
    run(&mut app, returns(&function, &read));
    run(&mut app, variadic(&function, &measured));
    for edit in prototype(
        &function,
        "sceTinyAddsList",
        &read,
        variadic(&function, &measured),
    ) {
        run(&mut app, edit);
    }
    let text = saved(&mut app, &dir);
    let names = atlas_choices::names::read(&text).unwrap();
    let entry = names["functions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["variadic"] == true)
        .unwrap_or_else(|| panic!("{text}"));
    let backing: Vec<_> = entry["sources"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["for"].as_array().unwrap().contains(&"variadic".into()))
        .map(|s| s["kind"].as_str().unwrap())
        .collect();
    assert_eq!(backing, ["measurement"], "{entry}");
}

/// FreeBSD's page of a function measured variadic proposes no count, which check would refuse. The
/// control is the same page over the function measured fixed, whose count it proposes.
#[test]
fn freebsds_page_proposes_no_count_for_a_function_measured_variadic() {
    let proposed = |measured_variadic: bool| {
        let dir = variadic_project();
        let page = tiny::TINY_PAGE_TEXT
            .replace(tiny::TINY_PAGE, "sceTinyAddsList")
            .replace("\"const char *path\"", "\"int32_t count\" \"...\"");
        std::fs::write(dir.join("freebsd/lib/libc/sys/sceTinyAddsList.2"), page).unwrap();
        remeasured(&dir, |record| {
            record["arity"] = serde_json::json!({});
            record["variadic"]["value"] = serde_json::json!(measured_variadic);
        });
        let mut app = tiny::open(&dir, &support::settings()).unwrap();
        let (function, _) = functions();
        run(
            &mut app,
            Edit::FunctionName {
                function: function.clone(),
                name: "sceTinyAddsList".into(),
            },
        );
        count_step(&app, &function).take.map(|t| t.value)
    };
    assert_eq!(proposed(true), None);
    assert_eq!(proposed(false), Some("1".to_string()));
}
