//! Naming a loop can expose another loop's copies only after isolation.
use super::*;

fn text(lines: &[CodeLine]) -> String {
    lines
        .iter()
        .map(|l| l.tokens.iter().map(|t| t.text.as_str()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

fn key(storage: &Storage) -> String {
    match storage {
        Storage::Register { register, at } => format!("local:register:{register}:{at}"),
        Storage::Stack { offset } => format!("local:stack:{offset}"),
    }
}

fn local(app: &App, function: &FunctionId, storage: Storage, name: &str, ty: &str) -> Edit {
    let local = LocalId {
        function: function.clone(),
        storage,
    };
    // The form resolves its token through the ordinary local editor/local_target.
    let form = app.customize_form(app.revision(), &local).unwrap();
    Edit::Local(CustomizeLocal {
        local,
        name: name.into(),
        ty: if ty.is_empty() { form.ty } else { ty.into() },
        array: form.array,
        source: source(app, function),
    })
}

fn first_register(c: &FunctionC, register: &str) -> Storage {
    c.lines
        .iter()
        .flat_map(|l| &l.tokens)
        .find_map(|t| match &t.subject {
            Some(Subject::Local {
                storage: s @ Storage::Register { register: r, .. },
            }) if r == register => Some(s.clone()),
            _ => None,
        })
        .unwrap()
}

fn seed(app: &mut App, function: &FunctionId) -> (FunctionC, Storage) {
    let original = app.function_c(app.revision(), function).unwrap();
    let pointer = first_register(&original, "RSI");
    for (register, name, ty) in [
        ("RSI", "uleb_next", "uint8_t *"),
        ("RDX", "uleb_value", "uint64_t"),
        ("RCX", "uleb_shift", ""),
    ] {
        let edit = local(app, function, first_register(&original, register), name, ty);
        run(app, edit);
    }
    (original, pointer)
}

fn copy_storage(original: &FunctionC, seeded: &FunctionC, register: &str) -> Storage {
    seeded
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .find_map(|t| {
            let Some(Subject::Local {
                storage: s @ Storage::Register { register: r, .. },
            }) = &t.subject
            else {
                return None;
            };
            (r == register
                && !original
                    .lines
                    .iter()
                    .flat_map(|l| &l.tokens)
                    .any(|t| matches!(&t.subject, Some(Subject::Local {storage}) if storage == s)))
            .then(|| s.clone())
        })
        .expect("isolation must expose another loop's storage, absent from the original C")
}

fn submission(app: &App, function: &FunctionId, mut edits: Vec<Edit>) -> SubmitFunction {
    let mut baseline_reasons = reasons(app, function, true);
    baseline_reasons.append(&mut edits);
    let mut submission = SubmitFunction {
        against: app.revision(),
        function: function.clone(),
        model: "synthetic/model".into(),
        batch: Edit::Batch {
            edits: baseline_reasons,
        },
    };
    // Reasons cover the actual pending C too: they must never excuse an ineffective edit.
    let preview = app.preview_submit_function(submission.clone()).unwrap();
    let Edit::Batch { edits } = &mut submission.batch else {
        unreachable!()
    };
    edits.extend(
        preview
            .reading
            .items
            .iter()
            .filter(|i| !i.settled())
            .map(|i| Edit::ReadingOpen {
                function: function.clone(),
                item: i.key.clone(),
                reason: Some("Needs a synthetic caller".into()),
                source: source(app, function),
            }),
    );
    submission
}

fn assert_names(c: &str) {
    for name in [
        "uleb_next",
        "uleb_shift",
        "uleb_value",
        "sleb_next",
        "sleb_value",
    ] {
        assert!(
            c.matches(name).count() > 1,
            "{name} must name uses, not just a declaration:\n{c}"
        );
    }
}

/// A split invalidates generated symbols used by later stored choices. The divisor
/// retains its exact register key through trial, submission, save and reopening.
#[test]
fn sign_extended_divisor_after_split_reaches_saved_c_and_reading_with_omission_control() {
    let dir = project_with_fixtures(false, false, true);
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = f("sceTinyLocalDivisor");
    let original = app.function_c(app.revision(), &function).unwrap();
    let divisor = first_register(&original, "R11");
    let rounded = original
        .values
        .iter()
        .find_map(|v| match &v.storage {
            Some(s @ Storage::Register { register, .. }) if register == "RSI" => Some(s.clone()),
            _ => None,
        })
        .expect("a merged rounded value which needs type varnode");
    let split = Edit::SplitLocal {
        function: function.clone(),
        parts: vec![SplitPart {
            storage: rounded,
            range: None,
            name: "rounded_size".into(),
            ty: Some("uint64_t".into()),
        }],
        source: source(&app, &function),
    };
    let edit = local(&app, &function, divisor.clone(), "block_size", "uint64_t");
    let request = submission(&app, &function, vec![split.clone(), edit.clone()]);
    let preview = app.preview_submit_function(request.clone()).unwrap();
    assert!(preview.refusal.is_none(), "{:?}", preview.refusal);
    assert!(preview.c.matches("block_size").count() > 2, "{}", preview.c);
    assert!(
        preview.c.matches("rounded_size").count() > 2,
        "{}",
        preview.c
    );
    assert!(preview
        .reading
        .items
        .iter()
        .any(|i| i.key == key(&divisor) && i.settled()));
    assert_eq!(app.function_c(app.revision(), &function).unwrap(), original);

    // Omit only the divisor's name: keep the preceding split and its invalidation.
    let control = app
        .preview_submit_function(submission(&app, &function, vec![split]))
        .unwrap();
    assert!(!control.c.contains("block_size"));
    assert!(control
        .reading
        .items
        .iter()
        .any(|i| i.key == key(&divisor) && !i.settled()));

    app.submit_function(request).unwrap();
    run(&mut app, Edit::Save { confirmed: vec![] });
    let reopened = tiny::open(&dir, &support::settings()).unwrap();
    let saved = reopened.function_c(reopened.revision(), &function).unwrap();
    assert!(
        text(&saved.lines).matches("block_size").count() > 2,
        "{}",
        text(&saved.lines)
    );
    assert!(reopened
        .reading(reopened.revision(), &function)
        .unwrap()
        .items
        .iter()
        .any(|i| i.key == key(&divisor) && i.settled()));
}

#[test]
fn split_loop_copies_reach_local_trial_submission_and_saved_c_with_omission_control() {
    let dir = project_with_flags(false, true);
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = f("sceTinyLocalLoops");
    let (original, _) = seed(&mut app, &function);
    let seeded = app.function_c(app.revision(), &function).unwrap();
    let pointer = copy_storage(&original, &seeded, "RSI");
    let value = copy_storage(&original, &seeded, "RDX");
    let edit = local(&app, &function, pointer.clone(), "sleb_next", "uint8_t *");
    let Edit::Local(customize) = &edit else {
        unreachable!()
    };
    let trial = app
        .trial(
            app.revision(),
            &TrialAsk::Local {
                local: customize.local.clone(),
                name: customize.name.clone(),
                ty: customize.ty.clone(),
            },
        )
        .unwrap();
    assert!(
        text(&trial).matches("sleb_next").count() > 1,
        "{}",
        text(&trial)
    );
    assert_eq!(app.function_c(app.revision(), &function).unwrap(), seeded);

    let edits = vec![
        edit,
        local(&app, &function, value.clone(), "sleb_value", "uint64_t"),
    ];
    let request = submission(&app, &function, edits);
    let preview = app.preview_submit_function(request.clone()).unwrap();
    assert!(preview.refusal.is_none(), "{:?}", preview.refusal);
    assert_names(&preview.c);
    for storage in [&pointer, &value] {
        assert!(
            preview
                .reading
                .items
                .iter()
                .any(|i| i.key == key(storage) && i.settled()),
            "{:?}",
            preview.reading
        );
    }
    // Removing the copy edits retains generated names and open reading keys.
    let omitted = submission(&app, &function, vec![]);
    let control = app.preview_submit_function(omitted).unwrap();
    assert!(!control.c.contains("sleb_next") && !control.c.contains("sleb_value"));
    assert!(control
        .reading
        .items
        .iter()
        .any(|i| i.key == key(&pointer) && !i.settled()));

    app.submit_function(request).unwrap();
    let adopted = app.function_c(app.revision(), &function).unwrap();
    assert_eq!(
        atlas_app::api::code::model_c(&app, app.revision(), &adopted).unwrap(),
        preview.c
    );
    assert_eq!(
        app.reading(app.revision(), &function).unwrap(),
        preview.reading
    );
    run(&mut app, Edit::Save { confirmed: vec![] });
    let reopened = tiny::open(&dir, &support::settings()).unwrap();
    let saved = reopened.function_c(reopened.revision(), &function).unwrap();
    assert_names(&text(&saved.lines));
    for storage in [&pointer, &value] {
        assert!(reopened
            .reading(reopened.revision(), &function)
            .unwrap()
            .items
            .iter()
            .any(|i| i.key == key(storage) && i.settled()));
    }
}

#[test]
fn split_loop_copy_without_its_isolating_choice_is_refused_even_with_open_reasons() {
    let dir = project_with_flags(false, true);
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = f("sceTinyLocalLoops");
    let (original, pointer) = seed(&mut app, &function);
    let seeded = app.function_c(app.revision(), &function).unwrap();
    let copy = copy_storage(&original, &seeded, "RSI");
    let edit = local(&app, &function, copy.clone(), "sleb_next", "uint8_t *");
    // First resolve the copy through the real local editor, then remove the choice that
    // made it a separate symbol. Its inc key is not a storage offered by the merged C.
    let take_back = Edit::SplitLocal {
        function: function.clone(),
        parts: vec![SplitPart {
            storage: pointer,
            range: None,
            name: String::new(),
            ty: None,
        }],
        source: source(&app, &function),
    };
    let bad = submission(&app, &function, vec![edit.clone(), take_back]);
    let revision = app.revision();
    let history = app.history(revision).unwrap();
    let preview = app.preview_submit_function(bad.clone()).unwrap();
    assert!(!preview.c.contains("sleb_next"), "{}", preview.c);
    assert!(
        preview.reading.may_submit(),
        "all open items have explicit reasons"
    );
    assert!(!preview
        .reading
        .items
        .iter()
        .any(|i| i.key == key(&copy) && i.settled()));
    let Some(SubmitRefusal::Items { items }) = &preview.refusal else {
        panic!("a no-effect local must be refused: {preview:?}");
    };
    assert!(
        items
            .iter()
            .any(|i| matches!(i.item, SubmitItem::Choice { .. })
                && i.why.contains("sleb_next")
                && i.why.contains("no effect on the C")
                && matches!(i.source, Some(Source::ModelReading { .. }))),
        "{items:?}"
    );
    assert_eq!(
        app.submit_function(bad).unwrap_err(),
        preview.refusal.unwrap()
    );
    assert_eq!(app.revision(), revision);
    assert_eq!(app.history(revision).unwrap(), history);
    assert_eq!(app.function_c(revision, &function).unwrap(), seeded);
    // Restoring the isolating choice makes the exact same copy edit apply.
    let good = submission(&app, &function, vec![edit]);
    let preview = app.preview_submit_function(good.clone()).unwrap();
    assert!(preview.refusal.is_none(), "{:?}", preview.refusal);
    assert!(preview.c.matches("sleb_next").count() > 1);
    app.submit_function(good).unwrap();
}
