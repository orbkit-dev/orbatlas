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
            "item" => entry["item"] = json!("variable:vanished_synthetic_variable"),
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
            assert!(format!("{refusal:?}").contains("stale"));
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
