//! Saved synthetic reasons are changed one field at a time; restoring that field clears the
//! diagnosis and removes the function from the same queue. No console data or recordings.
use super::*;
use atlas_api::{NextFunctionSelection, ReadingOpenStatus as Status, SubmitFunction};
use serde_json::json;

#[test]
fn orphan_moved_and_legacy_variable_reasons_return_work_until_verified_again() {
    let dir = project();
    let function = f(tiny::TINY_FUNCTION);
    let selection = NextFunctionSelection::Functions(vec![function.clone()]);
    let path = dir
        .join(tiny::REPO)
        .join(format!("annotations/ps4/11.00/{}.yaml", tiny::TINY));
    let queue = |app: &App| {
        app.next_function_selected(app.revision(), &selection, &[])
            .unwrap()
    };
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let listing = app.listing(app.revision(), &function).unwrap();
    let source = source(&listing, true);
    let reason = |key: &str, text: Option<&str>| Edit::ReadingOpen {
        function: function.clone(),
        item: key.into(),
        reason: text.map(str::to_string),
        source: source.clone(),
    };
    let open = reading(&app, &function);
    run(
        &mut app,
        Edit::Batch {
            edits: open
                .items
                .iter()
                .filter(|i| !i.settled())
                .map(|i| reason(&i.key, Some("Needs a synthetic caller")))
                .collect(),
        },
    );
    run(&mut app, Edit::Save { confirmed: vec![] });
    let good = atlas_choices::annotations::read(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let entries = good["reading_open"].as_array().unwrap();
    let variable = entries
        .iter()
        .position(|e| e["item"] == "variable:param_1")
        .unwrap();
    let fingerprint = &entries[variable]["fingerprint"];
    assert!(fingerprint["type"].as_str().is_some_and(|s| !s.is_empty()));
    assert!(fingerprint["first_use"]
        .as_str()
        .and_then(atlas_format::conventions::address)
        .is_some());
    let stable = entries
        .iter()
        .find(|e| e["item"].as_str().unwrap().starts_with("local:register:"))
        .unwrap();
    assert!(
        stable.get("fingerprint").is_none(),
        "register keys need no fingerprint"
    );
    let justified = reading(&app, &function);
    assert!(justified.may_submit());
    assert!(justified.items.iter().all(|i| i.stale.is_none()));
    assert!(
        queue(&app).functions.is_empty(),
        "matching fingerprints grant no extra queue work"
    );

    for (status, field) in [
        (Status::Orphan, "item"),
        (Status::Moved, "type"),
        (Status::Moved, "first_use"),
        (Status::Unverified, "fingerprint"),
    ] {
        let mut broken = good.clone();
        let entry = &mut broken["reading_open"][variable];
        match field {
            // With the fingerprint the C has, it would be followed (follow.rs).
            "item" => {
                entry["item"] = json!("variable:vanished_synthetic_variable");
                entry["fingerprint"]["first_use"] = json!("0xfffffff0");
            }
            "type" => entry["fingerprint"]["type"] = json!("struct AnotherSyntheticVariable *"),
            "first_use" => entry["fingerprint"]["first_use"] = json!("0xfffffff0"),
            "fingerprint" => {
                entry.as_object_mut().unwrap().remove("fingerprint");
            }
            _ => unreachable!(),
        }
        let key = entry["item"].as_str().unwrap().to_string();
        std::fs::write(&path, atlas_choices::annotations::write(&broken, "")).unwrap();
        let mut changed = tiny::open(&dir, &support::settings()).unwrap();
        let read = reading(&changed, &function);
        let stale = read.items.iter().find(|i| i.key == key).unwrap();
        assert_eq!(
            stale.stale.as_ref().map(|s| s.status),
            Some(status),
            "{field}: {read:?}"
        );
        assert_eq!(
            stale.stale.as_ref().unwrap().reason,
            "Needs a synthetic caller"
        );
        assert!(stale.left_open.is_none());
        assert!(!read.may_submit());
        let words = atlas_api::words::reading_reason(stale).unwrap();
        assert!(words.contains("Stale reason") && words.contains(status.words()));
        let next = queue(&changed);
        assert!(
            next.functions.iter().any(|i| i.id.function == function),
            "{field}: {next:?}"
        );
        assert_eq!(
            queue(&changed),
            next,
            "reads never consume the legacy re-reading obligation"
        );
        let edit = reason(&key, Some("A new synthetic reason"));
        if status != Status::Unverified {
            let before = changed.unsaved(changed.revision()).unwrap();
            let revision = changed.revision();
            let refusal = changed
                .command(Command {
                    against: revision,
                    edit: edit.clone(),
                })
                .unwrap_err();
            let said = match status {
                Status::Orphan => "has no such item",
                _ => "stale",
            };
            assert!(format!("{refusal:?}").contains(said), "{refusal:?}");
            assert_eq!(changed.revision(), revision);
            assert_eq!(changed.unsaved(changed.revision()).unwrap(), before);
            // The very same edit through the model gate refuses as well, including dry runs.
            let submission = SubmitFunction {
                against: changed.revision(),
                function: function.clone(),
                model: "synthetic/model".into(),
                batch: Edit::Batch { edits: vec![edit] },
            };
            assert!(changed.submit_function(submission.clone()).is_err());
            if let Ok(preview) = changed.preview_submit_function(submission) {
                assert!(preview.refusal.is_some());
            }
            if status == Status::Orphan {
                run(&mut changed, reason(&key, None));
                assert!(reading(&changed, &function)
                    .items
                    .iter()
                    .all(|i| i.key != key));
            } else {
                // Control: clearing the stale entry permits a fresh reason bound to the current
                // C, in one batch too.
                run(
                    &mut changed,
                    Edit::Batch {
                        edits: vec![
                            reason(&key, None),
                            reason(&key, Some("Needs a synthetic caller")),
                        ],
                    },
                );
                assert!(reading(&changed, &function).may_submit());
            }
        } else {
            // Another entry's save leaves the one without a fingerprint as it was.
            let other = stable["item"].as_str().unwrap();
            run(
                &mut changed,
                reason(other, Some("Another synthetic reason")),
            );
            run(&mut changed, Edit::Save { confirmed: vec![] });
            let kept =
                atlas_choices::annotations::read(&std::fs::read_to_string(&path).unwrap()).unwrap();
            let of = |doc: &serde_json::Map<String, serde_json::Value>, key: &str| {
                let list = doc["reading_open"].as_array().unwrap();
                list.iter().find(|e| e["item"] == key).unwrap().clone()
            };
            assert_eq!(of(&kept, other)["reason"], "Another synthetic reason");
            assert_eq!(of(&kept, &key), of(&broken, &key));
            assert!(!queue(&changed).functions.is_empty());
            // The file itself remembers re-reading: resaving upgrades its existing entry.
            run(&mut changed, reason(&key, Some("Needs a synthetic caller")));
            run(&mut changed, Edit::Save { confirmed: vec![] });
            let upgraded =
                atlas_choices::annotations::read(&std::fs::read_to_string(&path).unwrap()).unwrap();
            assert_eq!(
                upgraded["reading_open"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|e| e["item"] == key)
                    .unwrap()["fingerprint"],
                *fingerprint
            );
            let reopened = tiny::open(&dir, &support::settings()).unwrap();
            assert!(reading(&reopened, &function).may_submit());
            assert!(
                queue(&reopened).functions.is_empty(),
                "legacy work is returned only until its reason is verified"
            );
        }
        // Control for each planted defect: restoring the saved meaning removes its stale mark,
        // and the same function no longer returns. No queue acknowledgement state exists.
        std::fs::write(&path, atlas_choices::annotations::write(&good, "")).unwrap();
        let restored = tiny::open(&dir, &support::settings()).unwrap();
        assert_eq!(reading(&restored, &function), justified);
        assert!(queue(&restored).functions.is_empty());
    }
}

/// A key of what the function has not is an orphan, of every kind, its removal accepted
/// alone and in a batch through both gates and a new reason under it refused. The reason of a local
/// the C has is the control all along: it has no fingerprint, applies, and is never called moved or
/// unverified. So are the reasons of the form's steps.
#[test]
fn a_reason_whose_key_the_function_lost_is_an_orphan_only_a_removal_is_taken_for() {
    let dir = project();
    let function = f(tiny::TINY_FUNCTION);
    let selection = NextFunctionSelection::Functions(vec![function.clone()]);
    let path = dir
        .join(tiny::REPO)
        .join(format!("annotations/ps4/11.00/{}.yaml", tiny::TINY));
    let queued = |app: &App| {
        let next = app.next_function_selected(app.revision(), &selection, &[]);
        !next.unwrap().functions.is_empty()
    };
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let source = source(&app.listing(app.revision(), &function).unwrap(), true);
    let reason = |key: &str, text: Option<&str>| Edit::ReadingOpen {
        function: function.clone(),
        item: key.into(),
        reason: text.map(str::to_string),
        source: source.clone(),
    };
    let open = reading(&app, &function);
    // The form's steps too, so that a submission of the removals alone lacks nothing else.
    let steps = app.steps(app.revision(), &function).unwrap().steps;
    let steps = steps.iter().filter(|s| {
        use atlas_api::StepState::{Done, Waiting};
        s.form && s.kind != "ready" && !matches!(s.state, Done | Waiting)
    });
    let edits = open.items.iter().filter(|i| !i.settled());
    let edits = edits
        .map(|i| i.key.clone())
        .chain(steps.map(atlas_api::words::step_key))
        .map(|key| reason(&key, Some("Needs a synthetic caller")))
        .collect();
    run(&mut app, Edit::Batch { edits });
    run(&mut app, Edit::Save { confirmed: vec![] });
    let justified = reading(&app, &function);
    let kept = justified
        .items
        .iter()
        .find(|i| i.key.starts_with("local:register:"))
        .expect("tiny keeps a local in a register");
    assert!(justified.may_submit() && !queued(&app));

    let good = atlas_choices::annotations::read(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let gone = [
        "local:stack:-0x7f8",
        "local:register:RBX:0xfffffff0",
        "local:stack:-0x7f8:from:0x1:to:0x2",
        "global:0xfffffff0",
        "function:0xfffffff0",
        "step:param:99",
    ];
    let mut old = good.clone();
    let entries = old["reading_open"].as_array_mut().unwrap();
    let template = entries.iter().find(|e| e["item"] == *kept.key).unwrap();
    let template = template.clone();
    assert!(template.get("fingerprint").is_none());
    for key in gone {
        let mut entry = template.clone();
        entry["item"] = json!(key);
        entry["reason"] = json!("An earlier synthetic reason");
        entries.push(entry);
    }
    std::fs::write(&path, atlas_choices::annotations::write(&old, "")).unwrap();
    let opened = || tiny::open(&dir, &support::settings()).unwrap();
    let submission = |app: &App, edits: Vec<Edit>| SubmitFunction {
        against: app.revision(),
        function: function.clone(),
        model: "synthetic/model".into(),
        batch: Edit::Batch { edits },
    };

    let mut app = opened();
    let read = reading(&app, &function);
    for key in gone {
        let item = read.items.iter().find(|i| i.key == key);
        let item = item.unwrap_or_else(|| panic!("{key} is not said: {read:?}"));
        let stale = item.stale.as_ref().unwrap();
        assert_eq!(stale.status, Status::Orphan, "{key}");
        assert_eq!(stale.reason, "An earlier synthetic reason");
        assert!(item.left_open.is_none() && !item.settled());
        // A new reason under the key is refused, and nothing changes.
        let revision = app.revision();
        let new = reason(key, Some("A new synthetic reason"));
        let command = Command {
            against: revision,
            edit: new.clone(),
        };
        let refusal = app.command(command).unwrap_err();
        assert!(
            format!("{refusal:?}").contains("has no such item"),
            "{refusal:?}"
        );
        let replaced = Edit::Batch {
            edits: vec![reason(key, None), new.clone()],
        };
        let command = Command {
            against: revision,
            edit: replaced,
        };
        let refusal = app.command(command).unwrap_err();
        assert!(
            format!("{refusal:?}").contains("has no such item"),
            "{refusal:?}"
        );
        assert!(app.submit_function(submission(&app, vec![new])).is_err());
        assert_eq!(app.revision(), revision);
    }
    // The one the C has is as it was, beside them.
    assert!(read.items.contains(kept));
    assert_eq!(read.items.len(), justified.items.len() + gone.len());
    assert!(!read.may_submit() && queued(&app));

    // Removed one by one, then in one batch, then by a model's submission of nothing else.
    for key in gone {
        run(&mut app, reason(key, None));
        assert!(reading(&app, &function).items.iter().all(|i| i.key != key));
    }
    assert_eq!(reading(&app, &function), justified);
    let removals = || gone.iter().map(|key| reason(key, None)).collect::<Vec<_>>();
    let mut app = opened();
    let edits = removals();
    run(&mut app, Edit::Batch { edits });
    assert_eq!(reading(&app, &function), justified);
    let mut app = opened();
    // Control: with one left in place the submission is refused, naming it.
    let two = submission(&app, removals()[1..].to_vec());
    let refusal = format!("{:?}", app.submit_function(two).unwrap_err());
    assert!(
        refusal.contains(gone[0]) && refusal.contains("orphan"),
        "{refusal}"
    );
    assert!(!refusal.contains(gone[1]), "{refusal}");
    app.submit_function(submission(&app, removals())).unwrap();
    run(&mut app, Edit::Save { confirmed: vec![] });
    let app = opened();
    assert_eq!(reading(&app, &function), justified);
    assert!(!queued(&app));
    let saved = atlas_choices::annotations::read(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(saved, good);
}

/// Without a decompiler nothing is known of the C: the reading is refused, never full of orphans.
#[test]
fn a_c_that_cannot_be_read_makes_no_reason_an_orphan() {
    let dir = project();
    let function = f(tiny::TINY_FUNCTION);
    let mut settings = support::settings();
    let read = |settings| {
        let app = tiny::open(&dir, settings).unwrap();
        app.reading(app.revision(), &function)
    };
    let mut app = tiny::open(&dir, &settings).unwrap();
    let source = source(&app.listing(app.revision(), &function).unwrap(), true);
    let local = reading(&app, &function).items;
    let local = local.iter().find(|i| i.key.starts_with("local:")).unwrap();
    let edit = Edit::ReadingOpen {
        function: function.clone(),
        item: local.key.clone(),
        reason: Some("Needs a synthetic caller".into()),
        source,
    };
    run(&mut app, edit);
    run(&mut app, Edit::Save { confirmed: vec![] });
    drop(app);
    let good = read(&settings).unwrap();
    assert!(good.items.iter().all(|i| i.stale.is_none()));
    settings.decomp.binary = dir.join("no-such-decompiler");
    // The C kept from the readings above would answer without the decompiler.
    let app = tiny::open(&dir, &settings).unwrap();
    let selection = NextFunctionSelection::Functions(vec![function.clone()]);
    let result = app.reading(app.revision(), &function);
    assert!(result.is_err(), "{result:?}");
    let next = app
        .next_function_selected(app.revision(), &selection, &[])
        .unwrap();
    assert!(next.functions.is_empty() && !next.not_answerable.is_empty());
}
