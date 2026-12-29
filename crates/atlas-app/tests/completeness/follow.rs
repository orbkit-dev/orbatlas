//! A saved reason follows its variable when the decompiler numbers its variables again. The files
//! are saved by the application; then the names in them are put back to what an earlier numbering
//! would have called the same variables, which is what a changed C leaves behind.
use super::*;
use atlas_api::{NextFunctionSelection, ReadingOpenStatus as Status, SubmitFunction};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

/// Its first two parameters are of one type and used first by one instruction, the next two too.
const GROUPS: &str = "fnSevenArgs";

fn file(dir: &Path) -> PathBuf {
    dir.join(tiny::REPO)
        .join(format!("annotations/ps4/11.00/{}.yaml", tiny::TINY))
}

fn doc(dir: &Path) -> Map<String, Value> {
    atlas_choices::annotations::read(&std::fs::read_to_string(file(dir)).unwrap()).unwrap()
}

fn put(dir: &Path, doc: &Map<String, Value>) {
    std::fs::write(file(dir), atlas_choices::annotations::write(doc, "")).unwrap();
}

fn opened(dir: &Path) -> App {
    tiny::open(dir, &support::settings()).unwrap()
}

fn reason(app: &App, function: &FunctionId, key: &str, text: Option<&str>) -> Edit {
    Edit::ReadingOpen {
        function: function.clone(),
        item: key.into(),
        reason: text.map(str::to_string),
        source: source(&app.listing(app.revision(), function).unwrap(), true),
    }
}

/// Every open item and step of `function` left open, each with a text of its own, and saved.
fn left_open(app: &mut App, function: &FunctionId) -> Reading {
    let open = reading(app, function).items;
    let steps = app.steps(app.revision(), function).unwrap().steps;
    let steps = steps.iter().filter(|s| {
        use atlas_api::StepState::{Done, Waiting};
        s.form && s.kind != "ready" && !matches!(s.state, Done | Waiting)
    });
    let keys = open.iter().filter(|i| !i.settled()).map(|i| i.key.clone());
    let keys = keys.chain(steps.map(atlas_api::words::step_key));
    let edits = keys
        .map(|key| {
            let text = format!("Synthetic reason of {}", key.replace(':', " "));
            reason(app, function, &key, Some(&text))
        })
        .collect();
    run(app, Edit::Batch { edits });
    run(app, Edit::Save { confirmed: vec![] });
    let read = reading(app, function);
    assert!(read.may_submit());
    read
}

/// Whether each entry is a variable reason of the function at `at`, whose parameters it renames.
fn renamed(doc: &Map<String, Value>, at: u64, name: impl Fn(u32) -> u32) -> Map<String, Value> {
    let mut doc = doc.clone();
    let mut count = 0;
    for entry in doc["reading_open"].as_array_mut().unwrap() {
        let number = entry["item"]
            .as_str()
            .and_then(|k| k.strip_prefix("variable:param_"))
            .and_then(|n| n.parse().ok());
        if entry["function"] == format!("{at:#x}") {
            if let Some(number) = number {
                entry["item"] = json!(format!("variable:param_{}", name(number)));
                count += 1;
            }
        }
    }
    assert!(count > 1);
    doc
}

fn entries(doc: &Map<String, Value>, at: u64) -> Vec<&Value> {
    let of = json!(format!("{at:#x}"));
    let entries = doc["reading_open"].as_array().unwrap().iter();
    let mut entries: Vec<_> = entries.filter(|e| e["function"] == of).collect();
    entries.sort_by_key(|e| e["item"].as_str().unwrap().to_string());
    entries
}

fn queued(app: &App, function: &FunctionId) -> bool {
    let selection = NextFunctionSelection::Functions(vec![function.clone()]);
    let next = app.next_function_selected(app.revision(), &selection, &[]);
    !next.unwrap().functions.is_empty()
}

#[test]
fn a_shifted_reason_applies_at_once_and_its_name_is_written_with_an_edit_of_its_function_only() {
    let dir = project();
    let (function, other) = (f(GROUPS), f(tiny::TINY_FUNCTION));
    let mut app = opened(&dir);
    left_open(&mut app, &other);
    let justified = left_open(&mut app, &function);
    let good = doc(&dir);
    let at = justified.address;
    // Each name but the last names another variable now, two of them one of the same group.
    let shifted = renamed(&good, at, |n| n - 1);
    put(&dir, &shifted);
    let old = std::fs::read_to_string(file(&dir)).unwrap();
    // Control: by its name alone every reason but one would be another variable's.
    let by_name = |i: &&atlas_api::ReadingItem| {
        let mut saved = entries(&shifted, at).into_iter();
        let saved = saved.find(|e| e["item"] == i.key.as_str());
        i.key.starts_with("variable:")
            && saved.is_some_and(|e| e["reason"].as_str() != i.left_open.as_deref())
    };
    assert!(justified.items.iter().filter(by_name).count() >= 4);

    // Reading, listing the work, the form check and a save with nothing to save write nothing.
    let mut app = opened(&dir);
    assert_eq!(reading(&app, &function), justified);
    assert!(!queued(&app, &function));
    app.steps(app.revision(), &function).unwrap();
    assert!(app.unsaved(app.revision()).unwrap().files.is_empty());
    let _ = app.command(Command {
        against: app.revision(),
        edit: Edit::Save { confirmed: vec![] },
    });
    assert_eq!(std::fs::read_to_string(file(&dir)).unwrap(), old);

    // An edit of another function leaves the names as they are.
    let key = "variable:param_1";
    let edit = reason(&app, &other, key, Some("Another function's new reason"));
    run(&mut app, edit);
    run(&mut app, Edit::Save { confirmed: vec![] });
    assert_eq!(entries(&doc(&dir), at), entries(&shifted, at));
    assert_eq!(reading(&app, &function), justified);

    // A reason edited in the same save as it is followed: each entry is under its name of now.
    // Another session has the file open as it is before that.
    let mut second = opened(&dir);
    assert_eq!(reading(&second, &function), justified);
    let edit = reason(&app, &function, "variable:param_2", Some("Edited"));
    run(&mut app, edit);
    let edited = reading(&app, &function);
    // Undo takes the one edit back, and the names with it.
    run(&mut app, Edit::Undo);
    assert_eq!(reading(&app, &function), justified);
    assert!(app.unsaved(app.revision()).unwrap().files.is_empty());
    run(&mut app, Edit::Redo);
    assert_eq!(reading(&app, &function), edited);
    run(&mut app, Edit::Save { confirmed: vec![] });
    let mut expected = good.clone();
    let list = expected["reading_open"].as_array_mut().unwrap();
    let own = json!(format!("{at:#x}"));
    let changed = list
        .iter_mut()
        .find(|e| e["function"] == own && e["item"] == "variable:param_2");
    changed.unwrap()["reason"] = json!("Edited");
    assert_eq!(entries(&doc(&dir), at), entries(&expected, at));

    // The other session's edit does not put the old names back over it.
    let saved = doc(&dir);
    let edit = reason(&second, &function, "variable:param_3", Some("Too late"));
    let against = second.revision();
    let written = second.command(Command { against, edit }).and_then(|_| {
        let against = second.revision();
        let edit = Edit::Save { confirmed: vec![] };
        second.command(Command { against, edit })
    });
    let said = written.unwrap().message;
    assert!(said.contains("the file changed on disk"), "{said}");
    assert_eq!(doc(&dir), saved);

    // A session over that file, which an earlier numbering is planted in again.
    put(&dir, &renamed(&doc(&dir), at, |n| n + 1));
    let mut app = opened(&dir);
    assert_eq!(reading(&app, &function), edited);
    // A removal goes to the variable that is shown, not to the entry that has its name.
    let edit = reason(&app, &function, "variable:param_3", None);
    run(&mut app, edit);
    run(&mut app, Edit::Save { confirmed: vec![] });
    let kept = doc(&dir);
    let left = entries(&kept, at);
    let mut wanted = entries(&expected, at);
    wanted.retain(|e| e["item"] != "variable:param_3");
    assert_eq!(left, wanted);
}

/// An edit that is no reason, of a local of the function: the names go into the same save.
#[test]
fn a_local_named_writes_the_followed_names_in_the_same_save() {
    let dir = project();
    let function = f(tiny::TINY_STRUCTURE_LOCAL);
    let mut app = opened(&dir);
    let justified = left_open(&mut app, &function);
    let good = doc(&dir);
    let at = justified.address;
    put(&dir, &renamed(&good, at, |n| n + 1));
    let mut app = opened(&dir);
    assert_eq!(reading(&app, &function), justified);
    let c = app.function_c(app.revision(), &function).unwrap();
    let mut tokens = c.lines.iter().flat_map(|l| &l.tokens);
    let storage = tokens.find_map(|t| match &t.subject {
        Some(Subject::Local {
            storage: s @ atlas_api::Storage::Stack { .. },
        }) => Some(s.clone()),
        _ => None,
    });
    let local = LocalId {
        function: function.clone(),
        storage: storage.expect("a local on the stack"),
    };
    let form = app.customize_form(app.revision(), &local).unwrap();
    let edit = Edit::Local(CustomizeLocal {
        local,
        name: "synthetic_local".into(),
        ty: form.ty,
        array: form.array,
        source: source(&app.listing(app.revision(), &function).unwrap(), false),
    });
    run(&mut app, edit);
    run(&mut app, Edit::Save { confirmed: vec![] });
    let saved = doc(&dir);
    assert!(saved["locals"]
        .as_array()
        .unwrap()
        .iter()
        .any(|l| l["name"] == "synthetic_local"));
    assert_eq!(entries(&saved, at), entries(&good, at));
}

/// A group whose sizes differ is stale as a whole, through the reading, the queue and the gate,
/// and a submission mends it only by taking every stale reason away and giving new ones.
#[test]
fn a_group_that_gained_or_lost_a_member_is_mended_by_removing_all_of_its_reasons() {
    let dir = project();
    let function = f(GROUPS);
    let mut app = opened(&dir);
    let justified = left_open(&mut app, &function);
    let good = doc(&dir);
    let at = justified.address;
    let own = json!(format!("{at:#x}"));
    let (first, second) = ("variable:param_1", "variable:param_2");
    let print = |key: &str| {
        let of = entries(&good, at);
        of.iter().find(|e| e["item"] == key).unwrap()["fingerprint"].clone()
    };
    assert_eq!(print(first), print(second), "one group");
    assert_ne!(print(first), print("variable:param_3"), "and another");
    let gone = "variable:param_9";
    for gained in [false, true] {
        let mut broken = good.clone();
        let list = broken["reading_open"].as_array_mut().unwrap();
        let place = list
            .iter()
            .position(|e| e["function"] == own && e["item"] == second)
            .unwrap();
        // The C has one variable more than the file has reasons, or one fewer.
        if gained {
            list.remove(place);
        } else {
            let mut entry = list[place].clone();
            entry["item"] = json!(gone);
            entry["reason"] = json!("Synthetic reason of what is gone");
            list.push(entry);
        }
        put(&dir, &broken);
        let mut app = opened(&dir);
        let read = reading(&app, &function);
        let status = |key: &str| {
            let item = read.items.iter().find(|i| i.key == key)?;
            assert!(item.stale.is_none() || item.left_open.is_none(), "{item:?}");
            item.stale.as_ref().map(|s| s.status)
        };
        assert_eq!(status(first), Some(Status::Moved));
        assert_eq!(status(second), (!gained).then_some(Status::Moved));
        assert_eq!(status(gone), (!gained).then_some(Status::Orphan));
        // Control: the group beside it is whole and applies.
        for key in ["variable:param_3", "variable:param_4"] {
            let of = |r: &Reading| r.items.iter().find(|i| i.key == key).cloned();
            assert_eq!(of(&read), of(&justified));
        }
        assert!(!read.may_submit() && queued(&app, &function));

        let removals: Vec<_> = [first, second, gone]
            .into_iter()
            .filter(|key| status(key).is_some())
            .map(|key| reason(&app, &function, key, None))
            .collect();
        let new: Vec<_> = [first, second]
            .iter()
            .map(|key| reason(&app, &function, key, Some("Read again")))
            .collect();
        let submission = |app: &App, edits: Vec<Edit>| SubmitFunction {
            against: app.revision(),
            function: function.clone(),
            model: "synthetic/model".into(),
            batch: Edit::Batch { edits },
        };
        // Making the sizes equal again is not enough: an old reason left untouched stays stale.
        let short = if gained {
            vec![new[1].clone()]
        } else {
            vec![removals[2].clone()]
        };
        let refused = app.submit_function(submission(&app, short)).unwrap_err();
        let refused = format!("{refused:?}");
        assert!(refused.contains("param_1"), "{refused}");
        assert_eq!(doc(&dir), broken);
        let all = removals.into_iter().chain(new).collect();
        app.submit_function(submission(&app, all)).unwrap();
        run(&mut app, Edit::Save { confirmed: vec![] });
        let app = opened(&dir);
        let read = reading(&app, &function);
        assert!(read.may_submit() && !queued(&app, &function));
        for item in &read.items {
            let expected = match item.key.as_str() {
                key if key == first || key == second => Some("Read again".to_string()),
                key => {
                    let before = justified.items.iter().find(|i| i.key == key);
                    before.unwrap().left_open.clone()
                }
            };
            assert_eq!(item.left_open, expected, "{}", item.key);
        }
        put(&dir, &good);
    }
}

/// A submission over a renumbered file: it says nothing of the followed reasons, and they are
/// written under their names of now with it.
#[test]
fn a_submission_writes_the_followed_names_of_its_function() {
    let dir = project();
    let function = f(GROUPS);
    let mut app = opened(&dir);
    let justified = left_open(&mut app, &function);
    let good = doc(&dir);
    let at = justified.address;
    put(&dir, &renamed(&good, at, |n| n - 1));
    let mut app = opened(&dir);
    let key = "variable:param_4";
    let edits = vec![reason(&app, &function, key, Some("Read again"))];
    let submission = SubmitFunction {
        against: app.revision(),
        function: function.clone(),
        model: "synthetic/model".into(),
        batch: Edit::Batch { edits },
    };
    // A preview keeps nothing.
    let preview = app.preview_submit_function(submission.clone()).unwrap();
    assert!(preview.refusal.is_none(), "{:?}", preview.refusal);
    assert!(app.unsaved(app.revision()).unwrap().files.is_empty());
    app.submit_function(submission).unwrap();
    run(&mut app, Edit::Save { confirmed: vec![] });
    let saved = doc(&dir);
    let (saved, good) = (entries(&saved, at), entries(&good, at));
    assert_eq!(saved.len(), good.len());
    for (now, before) in saved.iter().zip(good) {
        assert_eq!(now["item"], before["item"]);
        let edited = now["item"] == key;
        let expected = if edited {
            "Read again"
        } else {
            before["reason"].as_str().unwrap()
        };
        assert_eq!(now["reason"], expected);
    }
}

fn submission(app: &App, function: &FunctionId, edits: Vec<Edit>) -> SubmitFunction {
    SubmitFunction {
        against: app.revision(),
        function: function.clone(),
        model: "synthetic/model".into(),
        batch: Edit::Batch { edits },
    }
}

/// The entry of `function` under `key`, taken out of `doc`, for a chain of names.
fn taken(doc: &mut Map<String, Value>, at: u64, key: &str) -> Value {
    let list = doc["reading_open"].as_array_mut().unwrap();
    let own = json!(format!("{at:#x}"));
    let place = list
        .iter()
        .position(|e| e["function"] == own && e["item"] == key);
    list.remove(place.unwrap())
}

/// A stale reason has the name of param_5, whose own reason waits under param_6, whose own waits
/// under param_9. The two are alone in their groups.
fn chained(good: &Map<String, Value>, at: u64) -> Map<String, Value> {
    let mut doc = good.clone();
    let mut fifth = taken(&mut doc, at, "variable:param_5");
    let mut sixth = taken(&mut doc, at, "variable:param_6");
    assert_ne!(fifth["fingerprint"], sixth["fingerprint"]);
    let mut stale = fifth.clone();
    stale["reason"] = json!("Of a variable that is gone");
    stale["fingerprint"]["first_use"] = json!("0xfffffff0");
    fifth["item"] = json!("variable:param_6");
    sixth["item"] = json!("variable:param_9");
    let list = doc["reading_open"].as_array_mut().unwrap();
    list.extend([stale, fifth, sixth]);
    doc
}

/// A removal takes away the reason that is shown under a key, never the one that the file still
/// keeps under that name for another variable; and once the stale reason is gone, by hand or in a
/// submission, those that waited for its name have theirs.
#[test]
fn a_removal_over_a_chain_of_names_takes_the_shown_reason_and_frees_the_rest() {
    let dir = project();
    let function = f(GROUPS);
    let mut app = opened(&dir);
    let justified = left_open(&mut app, &function);
    let good = doc(&dir);
    let at = justified.address;
    let (fifth, sixth) = ("variable:param_5", "variable:param_6");
    let shown = |app: &App, key: &str| {
        let items = reading(app, &function).items;
        let item = items.into_iter().find(|i| i.key == key).unwrap();
        (item.left_open, item.stale.map(|s| s.status))
    };
    let of = |key: &str| {
        let item = justified.items.iter().find(|i| i.key == key);
        item.unwrap().left_open.clone()
    };
    let saved_as = |key: &str| {
        let doc = doc(&dir);
        let entries = entries(&doc, at);
        let entry = entries.into_iter().find(|e| e["item"] == key);
        entry.map(|e| e["reason"].as_str().unwrap().to_string())
    };

    put(&dir, &chained(&good, at));
    let mut app = opened(&dir);
    assert_eq!(shown(&app, fifth), (of(fifth), Some(Status::Moved)));
    assert_eq!(shown(&app, sixth), (of(sixth), None));
    let edit = reason(&app, &function, sixth, None);
    run(&mut app, edit);
    assert_eq!(shown(&app, sixth), (None, None));
    assert_eq!(shown(&app, fifth), (of(fifth), Some(Status::Moved)));
    run(&mut app, Edit::Save { confirmed: vec![] });
    assert_eq!(saved_as(sixth), of(fifth), "param_5's own reason is kept");
    assert_eq!(saved_as("variable:param_9"), None);

    for by_hand in [true, false] {
        put(&dir, &chained(&good, at));
        let mut app = opened(&dir);
        let edit = reason(&app, &function, fifth, None);
        if by_hand {
            run(&mut app, edit);
        } else {
            let batch = submission(&app, &function, vec![edit]);
            app.submit_function(batch).unwrap();
        }
        run(&mut app, Edit::Save { confirmed: vec![] });
        assert_eq!(entries(&doc(&dir), at), entries(&good, at), "{by_hand}");
        assert_eq!(reading(&app, &function), justified);
    }
}

/// An edit that says nothing of a variable writes the followed names all the same, by hand and in a
/// submission.
#[test]
fn an_edit_of_a_step_alone_writes_the_followed_names() {
    let dir = project();
    let function = f(GROUPS);
    let mut app = opened(&dir);
    let justified = left_open(&mut app, &function);
    let good = doc(&dir);
    let at = justified.address;
    let shifted = renamed(&good, at, |n| n - 1);
    let old = entries(&shifted, at);
    let step = old
        .iter()
        .filter_map(|e| e["item"].as_str())
        .find(|k| k.starts_with("step:"))
        .unwrap();
    let mut expected = good.clone();
    let mut entry = taken(&mut expected, at, step);
    entry["reason"] = json!("Read again");
    let list = expected["reading_open"].as_array_mut().unwrap();
    list.push(entry);
    let named = |list: &[&Value]| -> Vec<(Value, Value)> {
        let one = |e: &&Value| (e["item"].clone(), e["reason"].clone());
        list.iter().map(one).collect()
    };
    for by_hand in [false, true] {
        put(&dir, &shifted);
        let mut app = opened(&dir);
        let edit = reason(&app, &function, step, Some("Read again"));
        if by_hand {
            run(&mut app, edit);
        } else {
            let batch = submission(&app, &function, vec![edit]);
            app.submit_function(batch).unwrap();
        }
        run(&mut app, Edit::Save { confirmed: vec![] });
        let saved = doc(&dir);
        let (saved, expected) = (entries(&saved, at), entries(&expected, at));
        assert_eq!(named(&saved), named(&expected), "by hand: {by_hand}");
    }
}

/// The gate knows the reasons it has just been given: one forgotten variable of a group is the only
/// thing it asks for. Control: an old reason of the group that the batch leaves is refused beside
/// it, as stale.
#[test]
fn a_forgotten_variable_of_a_group_does_not_make_the_given_reasons_stale() {
    let dir = project();
    let function = f(GROUPS);
    let mut app = opened(&dir);
    let untouched = std::fs::read_to_string(file(&dir)).ok();
    left_open(&mut app, &function);
    let good = doc(&dir);
    let at = reading(&app, &function).address;
    let (first, second) = ("variable:param_1", "variable:param_2");
    let keys: Vec<String> = entries(&good, at)
        .iter()
        .map(|e| e["item"].as_str().unwrap().to_string())
        .collect();
    let refused = |app: &mut App, keys: &mut dyn Iterator<Item = &String>| {
        let edits = keys
            .map(|key| reason(app, &function, key, Some("Given now")))
            .collect();
        let batch = submission(app, &function, edits);
        format!("{:?}", app.submit_function(batch).unwrap_err())
    };

    match untouched {
        Some(text) => std::fs::write(file(&dir), text).unwrap(),
        None => std::fs::remove_file(file(&dir)).unwrap(),
    }
    let mut app = opened(&dir);
    let said = refused(&mut app, &mut keys.iter().filter(|k| *k != second));
    assert!(said.contains(second), "{said}");
    assert!(!said.contains(first) && !said.contains("tale"), "{said}");

    let mut broken = good.clone();
    taken(&mut broken, at, second);
    put(&dir, &broken);
    let mut app = opened(&dir);
    let said = refused(&mut app, &mut keys.iter().filter(|k| *k == second));
    assert!(said.contains(first) && said.contains("tale"), "{said}");
    assert!(!said.contains(second), "{said}");
}

/// The advice for a reason without a fingerprint, to save it again, leaves the variable one reason,
/// also where its own is kept under an older name.
#[test]
fn an_unverified_reason_saved_again_leaves_one_reason_of_its_variable() {
    let dir = project();
    let function = f(GROUPS);
    let mut app = opened(&dir);
    let justified = left_open(&mut app, &function);
    let good = doc(&dir);
    let at = justified.address;
    let key = "variable:param_6";
    let mut old = good.clone();
    let mut own = taken(&mut old, at, key);
    let mut legacy = own.clone();
    legacy.as_object_mut().unwrap().remove("fingerprint");
    legacy["reason"] = json!("Of some earlier variable");
    own["item"] = json!("variable:param_9");
    let list = old["reading_open"].as_array_mut().unwrap();
    list.extend([legacy, own]);
    put(&dir, &old);
    let mut app = opened(&dir);
    let read = reading(&app, &function);
    let item = read.items.iter().find(|i| i.key == key).unwrap();
    assert_eq!(item.stale.as_ref().unwrap().status, Status::Unverified);
    assert!(item.left_open.is_some());
    let edit = reason(&app, &function, key, Some("Read again"));
    run(&mut app, edit);
    run(&mut app, Edit::Save { confirmed: vec![] });
    assert!(reading(&app, &function).may_submit());
    let saved = doc(&dir);
    let (saved, good) = (entries(&saved, at), entries(&good, at));
    assert_eq!(saved.len(), good.len());
    let new = saved.iter().find(|e| e["item"] == key).unwrap();
    assert_eq!(new["reason"], "Read again");
}

/// An edit that needs no C is not refused because the followed names cannot be written.
#[test]
fn an_edit_is_taken_though_the_c_of_a_followed_reason_cannot_be_read() {
    let dir = project();
    let function = f(tiny::TINY_FUNCTION);
    let mut app = opened(&dir);
    left_open(&mut app, &function);
    let good = doc(&dir);
    let step = "step:see_also";
    let edit = reason(&app, &function, step, None);
    let mut settings = support::settings();
    settings.decomp.binary = dir.join("no-such-decompiler");
    let mut app = tiny::open(&dir, &settings).unwrap();
    assert!(app.reading(app.revision(), &function).is_err());
    run(&mut app, edit);
    run(&mut app, Edit::Save { confirmed: vec![] });
    let mut expected = good.clone();
    let at = address_of(&good, step);
    taken(&mut expected, at, step);
    assert_eq!(doc(&dir)["reading_open"], expected["reading_open"]);
}

/// Where the one function that leaves `key` open starts.
fn address_of(doc: &Map<String, Value>, key: &str) -> u64 {
    let list = doc["reading_open"].as_array().unwrap();
    let entry = list.iter().find(|e| e["item"] == key).unwrap();
    atlas_format::conventions::address(entry["function"].as_str().unwrap()).unwrap()
}
