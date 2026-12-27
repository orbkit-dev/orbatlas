//! What an accepted submission left right is held again by the next one: a name given elsewhere, or
//! a file another program wrote, makes a saved quotation wrong in the same session (atl-107.63).
use super::*;

/// The line of `function`'s listing that calls `callee`, as a model quotes it.
fn quoting(app: &App, function: &FunctionId, callee: &str) -> Source {
    let listing = app.listing(app.revision(), function).unwrap();
    let line = listing
        .lines
        .iter()
        .find(|l| l.line.tokens.iter().any(|t| t.text == callee))
        .unwrap_or_else(|| panic!("{} calls {callee}", function.function));
    let Source::ModelReading { model, image, .. } = source(app, function) else {
        unreachable!()
    };
    Source::ModelReading {
        model,
        image,
        at: format!("{:#x}", line.address.unwrap()),
        insn: atlas_app::reading::instruction_text(
            line.address,
            line.note_at,
            line.line.tokens.iter().map(|t| t.text.as_str()),
        ),
    }
}

/// A public function that calls the internal one, as its listing names it now.
fn caller(app: &App, callee: &str) -> FunctionId {
    let named = |function: &FunctionId| {
        app.listing(app.revision(), function).is_ok_and(|listing| {
            listing
                .lines
                .iter()
                .any(|l| l.address.is_some() && l.line.tokens.iter().any(|t| t.text == callee))
        })
    };
    app.functions()
        .into_iter()
        .map(|(id, _)| id)
        .find(|id| id.library == tiny::TINY && !id.function.starts_with("fn_") && named(id))
        .expect("an export calls the internal function")
}

/// The internal function's batch, its name `name`.
fn worker(app: &App, name: &str) -> Vec<Edit> {
    let mut edits = complete_internal(app);
    let Edit::Label { name: given, .. } = &mut edits[0] else {
        panic!("the label comes first")
    };
    *given = name.into();
    edits
}

/// Every open item of `function` given a reason, the first resting on a quoted call of `callee`.
fn quoted_reasons(app: &App, function: &FunctionId, callee: &str) -> Vec<Edit> {
    let mut edits = reasons(app, function, true);
    let Some(Edit::ReadingOpen { source, .. }) = edits.first_mut() else {
        panic!("the function has an open item")
    };
    *source = quoting(app, function, callee);
    edits
}

fn preview(app: &App, function: &FunctionId, edits: &[Edit]) -> Option<SubmitRefusal> {
    app.preview_submit_function(SubmitFunction {
        against: app.revision(),
        function: function.clone(),
        model: "synthetic/model".into(),
        batch: Edit::Batch {
            edits: edits.to_vec(),
        },
    })
    .unwrap()
    .refusal
}

fn save(app: &mut App) {
    run(app, Edit::Save { confirmed: vec![] });
    assert!(app.unsaved(app.revision()).unwrap().files.is_empty());
}

fn annotations(root: &std::path::Path) -> std::path::PathBuf {
    let dir = root.join(tiny::REPO).join("annotations/ps4/11.00");
    let file = dir.join(format!("{}.yaml", tiny::TINY));
    assert!(file.is_file(), "{}", file.display());
    file
}

#[test]
fn a_new_name_that_breaks_a_saved_quotation_is_refused_after_accepted_submissions() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let (function, public) = (internal(), caller(&app, "fn_600"));
    let batch = worker(&app, "synthetic_worker");
    submit(&mut app, &function, batch).unwrap();
    let batch = quoted_reasons(&app, &public, "synthetic_worker");
    // The dry run and the submission have held every source of both files, and saved them.
    assert_eq!(preview(&app, &public, &batch), None);
    submit(&mut app, &public, batch).unwrap();
    save(&mut app);

    let renamed = worker(&app, "renamed_worker");
    for _ in 0..2 {
        let Some(SubmitRefusal::Items { items }) = preview(&app, &function, &renamed) else {
            panic!("the public function's quotation is of the old name")
        };
        assert!(
            items
                .iter()
                .any(|i| i.why.contains(" prints ") && i.why.contains("renamed_worker")),
            "{items:?}"
        );
    }
    let revision = app.revision();
    let items = issues(submit(&mut app, &function, renamed));
    assert!(items.iter().any(|i| {
        matches!(&i.source, Some(Source::ModelReading { insn, .. }) if insn.contains("synthetic_worker"))
    }), "{items:?}");
    assert_eq!(app.revision(), revision);

    // The control: the same batch without the new name breaks nothing.
    let kept = worker(&app, "synthetic_worker");
    assert_eq!(preview(&app, &function, &kept), None);
    submit(&mut app, &function, kept).unwrap();
}

#[test]
fn a_file_another_program_wrote_is_read_again_by_the_next_submission() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let (function, public) = (internal(), caller(&app, "fn_600"));
    let batch = worker(&app, "synthetic_worker");
    submit(&mut app, &function, batch).unwrap();
    let batch = reasons(&app, &public, true);
    submit(&mut app, &public, batch).unwrap();
    save(&mut app);
    let path = annotations(&dir);
    let saved = std::fs::read_to_string(&path).unwrap();

    // A choice of names/ alone: annotations/ has no edit, and its names are the file's.
    let quoted = vec![Edit::Doc {
        function: public.clone(),
        param: None,
        text: "Calls the synthetic worker.".into(),
        source: quoting(&app, &public, "synthetic_worker"),
        also: vec![],
    }];
    let refusal = |app: &App| match preview(app, &public, &quoted) {
        Some(SubmitRefusal::Items { items }) => items
            .iter()
            .map(|i| format!("{}: {}\n", i.label, i.why))
            .collect::<String>(),
        other => format!("{other:?}"),
    };
    assert_eq!(refusal(&app), "None");
    // As a checkout under the session would: the function is called something else on disk.
    let other = saved.replace("synthetic_worker", "checked_out_worker");
    assert_ne!(other, saved);
    std::fs::write(&path, other).unwrap();
    let why = refusal(&app);
    assert!(
        why.contains(" prints ") && why.contains("checked_out_worker"),
        "{why}"
    );
    assert!(submit(&mut app, &public, quoted.clone()).is_err());
    // The control: with the file as it was, the same batch is accepted again.
    std::fs::write(&path, &saved).unwrap();
    assert_eq!(refusal(&app), "None");
    submit(&mut app, &public, quoted).unwrap();
}
