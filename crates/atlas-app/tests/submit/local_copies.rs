//! Naming a loop can expose another loop's copies only after isolation.
use super::*;

pub(super) fn text(lines: &[CodeLine]) -> String {
    lines
        .iter()
        .map(|l| l.tokens.iter().map(|t| t.text.as_str()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

pub(super) fn key(storage: &Storage) -> String {
    match storage {
        Storage::Register { register, at } => format!("local:register:{register}:{at}"),
        Storage::Stack { offset } => format!("local:stack:{offset}"),
    }
}

pub(super) fn local(
    app: &App,
    function: &FunctionId,
    storage: Storage,
    name: &str,
    ty: &str,
) -> Edit {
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

pub(super) fn first_register(c: &FunctionC, register: &str) -> Storage {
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

pub(super) fn copy_storage(original: &FunctionC, seeded: &FunctionC, register: &str) -> Storage {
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
    let baseline_reasons = of_the_resulting_c(app, function, baseline_reasons);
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
    // A split is stored without asking the C for its storage: the copy named by one shows no use.
    let named = Edit::SplitLocal {
        function: function.clone(),
        parts: vec![SplitPart {
            storage: copy.clone(),
            range: None,
            name: "sleb_next".into(),
            ty: Some("uint8_t *".into()),
        }],
        source: source(&app, &function),
    };
    let bad = submission(&app, &function, vec![named, take_back.clone()]);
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
    // The local edit is held to the C the take back leaves, before it and after it.
    for edits in [
        vec![edit.clone(), take_back.clone()],
        vec![take_back, edit.clone()],
    ] {
        let at = edits.iter().position(|e| *e == edit).unwrap();
        let found = issues(submit(&mut app, &function, edits));
        assert!(
            found.iter().any(|i| i.why.contains("no token of the C")
                && matches!(&i.item, SubmitItem::Edit { path, .. } if *path == [at])),
            "{found:?}"
        );
        assert_eq!(app.history(revision).unwrap(), history);
        assert_eq!(app.function_c(revision, &function).unwrap(), seeded);
    }
    // Restoring the isolating choice makes the exact same copy edit apply.
    let good = submission(&app, &function, vec![edit]);
    let preview = app.preview_submit_function(good.clone()).unwrap();
    assert!(preview.refusal.is_none(), "{:?}", preview.refusal);
    assert!(preview.c.matches("sleb_next").count() > 1);
    app.submit_function(good).unwrap();
}

fn left_open(app: &App, function: &FunctionId, keys: &[String]) -> Vec<Edit> {
    keys.iter()
        .map(|key| Edit::ReadingOpen {
            function: function.clone(),
            item: key.clone(),
            reason: Some("Needs a synthetic caller".into()),
            source: source(app, function),
        })
        .collect()
}

/// Taking the choice that isolates a loop's copy back takes the copy's storage out of the C: its
/// saved reason is an orphan the submission is refused for, until the batch removes it. The
/// reason of the pointer the C keeps is the control.
#[test]
fn a_local_s_reason_is_an_orphan_once_the_choice_that_shows_the_local_is_taken_back() {
    let dir = project_with_flags(false, true);
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = f("sceTinyLocalLoops");
    let (original, pointer) = seed(&mut app, &function);
    let seeded = app.function_c(app.revision(), &function).unwrap();
    let copy = key(&copy_storage(&original, &seeded, "RSI"));
    let kept = key(&pointer);
    submit_all(&mut app, &function);
    let status = |app: &App, key: &str| {
        let read = app.reading(app.revision(), &function).unwrap();
        let item = read.items.into_iter().find(|i| i.key == key);
        item.map(|i| i.stale.map(|s| s.status))
    };
    assert_eq!(status(&app, &copy), Some(None));
    assert_eq!(status(&app, &kept), Some(None));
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
    run(&mut app, take_back);
    assert_eq!(
        status(&app, &copy),
        Some(Some(atlas_api::ReadingOpenStatus::Orphan))
    );
    assert_eq!(status(&app, &kept), Some(None));
    let removal = |app: &App| {
        let mut edits = left_open(app, &function, std::slice::from_ref(&copy));
        if let Edit::ReadingOpen { reason, .. } = &mut edits[0] {
            *reason = None;
        }
        edits.remove(0)
    };
    // Control: the same submission without the removal is refused for the orphan alone.
    let missing = left_open(&app, &function, std::slice::from_ref(&kept));
    let found = issues(submit(&mut app, &function, missing.clone()));
    assert!(
        found.iter().any(
            |i| i.why.contains("orphan") && i.item == SubmitItem::Reading { key: copy.clone() }
        ),
        "{found:?}"
    );
    let mut mended = vec![removal(&app)];
    mended.extend(missing);
    submit(&mut app, &function, mended).unwrap();
    assert_eq!(status(&app, &copy), None);
}

/// Two definitions given one name are one settled item, under the first one's key. The reason
/// saved for the other is of a local the C still has, so it is no orphan.
#[test]
fn a_reason_of_a_local_listed_under_another_s_name_is_no_orphan() {
    let dir = project_with_flags(false, true);
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    hidden_reason(&mut app, &f("sceTinyLocalLoops"));
}

/// The second loop's pointer given a reason and then the first one's name, so that no item says
/// the reason: both storages, the first loop's first.
fn hidden_reason(app: &mut App, function: &FunctionId) -> [Storage; 2] {
    let (original, pointer) = seed(app, function);
    let seeded = app.function_c(app.revision(), function).unwrap();
    let copy = copy_storage(&original, &seeded, "RSI");
    let of_copy = key(&copy);
    let reasons = left_open(app, function, std::slice::from_ref(&of_copy));
    run(app, Edit::Batch { edits: reasons });
    // As seed names and types the first loop's pointer.
    let named = Edit::SplitLocal {
        function: function.clone(),
        parts: vec![SplitPart {
            storage: copy.clone(),
            range: None,
            name: "uleb_next".into(),
            ty: Some("uint8_t *".into()),
        }],
        source: source(app, function),
    };
    run(app, named);
    let c = app.function_c(app.revision(), function).unwrap();
    assert!(
        c.lines
            .iter()
            .flat_map(|l| &l.tokens)
            .any(|t| t.text == "uleb_next"
                && matches!(&t.subject, Some(Subject::Local { storage }) if *storage == copy)),
        "the C has the copy under the shared name:\n{}",
        text(&c.lines)
    );
    let read = app.reading(app.revision(), function).unwrap();
    assert!(read.items.iter().all(|i| i.stale.is_none()), "{read:?}");
    assert!(
        read.items.iter().all(|i| i.key != of_copy),
        "the case this is about: the copy is not listed: {read:?}"
    );
    assert_eq!(read.unlisted_reasons, [of_copy]);
    [pointer, copy]
}

/// A reason no item says is removed alone, and wherever the batch that makes it an orphan removes
/// it. Controls: without the removal the batch is refused for the orphan, a key with nothing saved
/// is refused, and Undo brings the reason back to be removed again.
#[test]
fn a_reason_no_item_says_is_removed_alone_and_at_any_place_of_the_batch() {
    let dir = project_with_flags(false, true);
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = f("sceTinyLocalLoops");
    let storages = hidden_reason(&mut app, &function);
    let hidden = key(&storages[1]);
    submit_all(&mut app, &function);
    let source_of = source(&app, &function);
    let removal = |key: &str| Edit::ReadingOpen {
        function: function.clone(),
        item: key.into(),
        reason: None,
        source: source_of.clone(),
    };
    let refused = |app: &mut App, key: &str| {
        let command = Command {
            against: app.revision(),
            edit: removal(key),
        };
        let why = format!("{:?}", app.command(command).unwrap_err());
        assert!(why.contains("not an open reading item"), "{why}");
    };

    // The reading says that there is one, and not once only the form's steps have one left.
    let has = |app: &App| {
        app.reading(app.revision(), &function)
            .unwrap()
            .unlisted_reasons
            .contains(&hidden)
    };
    assert!(has(&app));
    let of_c: Vec<_> = app
        .reading(app.revision(), &function)
        .unwrap()
        .items
        .iter()
        .filter(|i| i.left_open.is_some())
        .map(|i| i.key.clone())
        .collect();
    assert!(of_c
        .iter()
        .all(|k| k.starts_with("variable:") || k.starts_with("local:")));
    let edits: Vec<_> = of_c.iter().map(|k| removal(k)).collect();
    assert!(!edits.is_empty());
    run(&mut app, Edit::Batch { edits });
    assert!(has(&app), "the one no item says is still saved");
    run(&mut app, removal(&hidden));
    assert!(!has(&app));
    let left = app.reading(app.revision(), &function).unwrap();
    let left = left.unlisted_reasons;
    assert!(
        !left.is_empty() && left.iter().all(|k| k.starts_with("step:")),
        "the reasons of the form's steps are left: {left:?}"
    );
    run(&mut app, Edit::Undo);
    run(&mut app, Edit::Undo);

    // Alone, by a command and by a submission.
    for submitted in [false, true] {
        if submitted {
            submit(&mut app, &function, vec![removal(&hidden)]).unwrap();
        } else {
            run(&mut app, removal(&hidden));
        }
        refused(&mut app, &hidden);
        run(&mut app, Edit::Undo);
    }
    refused(&mut app, "local:stack:-0x7f8");
    refused(&mut app, "variable:vanished_synthetic_variable");

    // Both names taken back: the C merges the two pointers again.
    let mut back = vec![Edit::SplitLocal {
        function: function.clone(),
        parts: storages
            .iter()
            .map(|storage| SplitPart {
                storage: storage.clone(),
                range: None,
                name: String::new(),
                ty: None,
            })
            .collect(),
        source: source(&app, &function),
    }];
    let preview = app
        .preview_submit_function(SubmitFunction {
            against: app.revision(),
            function: function.clone(),
            model: "synthetic/model".into(),
            batch: Edit::Batch {
                edits: back.clone(),
            },
        })
        .unwrap();
    let open = preview.reading.items.iter().filter(|i| !i.settled());
    let open = open.filter(|i| !i.has_reason()).map(|i| i.key.clone());
    let open: Vec<_> = open.collect();
    back.extend(left_open(&app, &function, &open));
    let found = issues(submit(&mut app, &function, back.clone()));
    let orphan = SubmitItem::Reading {
        key: hidden.clone(),
    };
    assert!(
        matches!(&found[..], [one] if one.item == orphan && one.why.contains("orphan")),
        "{found:?}"
    );
    for at in [0, back.len()] {
        let mut batch = back.clone();
        batch.insert(at, removal(&hidden));
        submit(&mut app, &function, batch).unwrap_or_else(|why| panic!("{at}: {why:?}"));
        let read = app.reading(app.revision(), &function).unwrap();
        assert!(read.may_submit() && read.items.iter().all(|i| i.key != hidden));
        run(&mut app, Edit::Undo);
    }
    // The reason is back: the names alone make it an orphan again.
    run(&mut app, back.swap_remove(0));
    let read = app.reading(app.revision(), &function).unwrap();
    let item = read.items.iter().find(|i| i.key == hidden).unwrap();
    assert_eq!(
        item.stale.as_ref().unwrap().reason,
        "Needs a synthetic caller"
    );
}

/// Every open item of the function and its form left open.
fn submit_all(app: &mut App, function: &FunctionId) {
    let edits = reasons(app, function, true);
    submit(app, function, edits).unwrap();
}
