//! A batch's local edits are resolved against the C its other edits give, wherever they stand in it.
use super::local_copies::{copy_storage, first_register, key, local, text};
use super::*;

const REGISTERS: [(&str, &str, &str); 3] = [
    ("RSI", "uleb_next", "uint8_t *"),
    ("RDX", "uleb_value", "uint64_t"),
    ("RCX", "uleb_shift", ""),
];

/// `sceTinyLocalLoops`: the edits that name the first loop's variables, and those that name the
/// second loop's, whose keys the C has only after the first ones.
struct Loops {
    dir: atlas_testkit::temp::TempDir,
    app: App,
    function: FunctionId,
    first: Vec<Edit>,
    second: Vec<Edit>,
}

fn loops() -> Loops {
    let dir = project_with_flags(false, true);
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = f("sceTinyLocalLoops");
    let original = app.function_c(app.revision(), &function).unwrap();
    let first: Vec<_> = REGISTERS
        .iter()
        .map(|(register, name, ty)| {
            let storage = first_register(&original, register);
            local(&app, &function, storage, name, ty)
        })
        .collect();
    // The keys are read where a session made the first edits, then taken back.
    for edit in &first {
        run(&mut app, edit.clone());
    }
    let seeded = app.function_c(app.revision(), &function).unwrap();
    let second = [
        ("RSI", "sleb_next", "uint8_t *"),
        ("RDX", "sleb_value", "uint64_t"),
    ]
    .iter()
    .map(|(register, name, ty)| {
        let storage = copy_storage(&original, &seeded, register);
        local(&app, &function, storage, name, ty)
    })
    .collect();
    for _ in &first {
        run(&mut app, Edit::Undo);
    }
    assert_eq!(app.function_c(app.revision(), &function).unwrap(), original);
    Loops {
        dir,
        app,
        function,
        first,
        second,
    }
}

/// `edits`, each after what it needs, and a reason for all the C they give leaves open.
fn complete(app: &App, function: &FunctionId, edits: &[Edit]) -> SubmitFunction {
    let mut submission = SubmitFunction {
        against: app.revision(),
        function: function.clone(),
        model: "synthetic/model".into(),
        batch: Edit::Batch {
            edits: edits.to_vec(),
        },
    };
    let given = app.preview_submit_function(submission.clone()).unwrap();
    let open = given
        .reading
        .items
        .iter()
        .filter(|i| !i.settled())
        .map(|i| i.key.clone());
    let steps = given.steps.iter().flat_map(|s| &s.steps).filter(|s| {
        s.form && s.state != StepState::Done && s.state != StepState::Waiting && s.kind != "ready"
    });
    let reasons = open
        .chain(steps.map(words::step_key))
        .map(|item| Edit::ReadingOpen {
            function: function.clone(),
            item,
            reason: Some("Needs a synthetic caller".into()),
            source: source(app, function),
        });
    submission.batch = Edit::Batch {
        edits: edits.iter().cloned().chain(reasons).collect(),
    };
    submission
}

fn edits_of(submission: &SubmitFunction) -> Vec<Edit> {
    let Edit::Batch { edits } = &submission.batch else {
        unreachable!()
    };
    edits.clone()
}

fn with(submission: &SubmitFunction, edits: Vec<Edit>) -> SubmitFunction {
    SubmitFunction {
        batch: Edit::Batch { edits },
        ..submission.clone()
    }
}

fn preview(app: &App, function: &FunctionId, edits: Vec<Edit>) -> SubmitPreview {
    app.preview_submit_function(SubmitFunction {
        against: app.revision(),
        function: function.clone(),
        model: "synthetic/model".into(),
        batch: Edit::Batch { edits },
    })
    .unwrap()
}

/// What the dry run says of the edit at `path`, its own refusal alone.
fn said(preview: &SubmitPreview, path: usize) -> String {
    let Some(SubmitRefusal::Items { items }) = &preview.refusal else {
        panic!("{:?}", preview.refusal);
    };
    items
        .iter()
        .find(|i| matches!(&i.item, SubmitItem::Edit { path: p, .. } if *p == [path]))
        .unwrap_or_else(|| panic!("nothing at {path}: {items:?}"))
        .why
        .clone()
}

fn customized(edit: &Edit) -> &CustomizeLocal {
    let Edit::Local(local) = edit else {
        panic!("{edit:?}")
    };
    local
}

fn named(edit: &Edit, name: &str) -> Edit {
    Edit::Local(CustomizeLocal {
        name: name.into(),
        ..customized(edit).clone()
    })
}

/// The locals of `edits` given their names by one split; an empty name takes a choice back.
fn split(edits: &[(&Edit, &str)]) -> Edit {
    let first = customized(edits[0].0);
    Edit::SplitLocal {
        function: first.local.function.clone(),
        parts: edits
            .iter()
            .map(|(edit, name)| {
                let local = customized(edit);
                SplitPart {
                    storage: local.local.storage.clone(),
                    range: None,
                    name: (*name).into(),
                    ty: (!name.is_empty()).then(|| local.ty.clone()),
                }
            })
            .collect(),
        source: first.source.clone(),
    }
}

/// The batch as given, turned round, and with its last edit first: a key before what makes it.
fn orders(edits: &[Edit]) -> Vec<Vec<Edit>> {
    let mut reversed = edits.to_vec();
    reversed.reverse();
    let mut rotated = edits.to_vec();
    rotated.rotate_right(1);
    vec![edits.to_vec(), reversed, rotated]
}

/// The names/ and annotations/ files left by `made`, ordinary edits, and then `submission`: saved,
/// then written back as they were. Each call is its own session.
fn files_after(
    dir: &std::path::Path,
    made: &[Edit],
    submission: &SubmitFunction,
) -> Vec<(String, Vec<u8>)> {
    let repo = dir.join(tiny::REPO);
    let before = project_files(&repo);
    let mut app = tiny::open(dir, &support::settings()).unwrap();
    for edit in made {
        run(&mut app, edit.clone());
    }
    let submission = SubmitFunction {
        against: app.revision(),
        ..submission.clone()
    };
    let dry = app.preview_submit_function(submission.clone()).unwrap();
    assert_eq!(dry.refusal, None);
    app.submit_function(submission.clone()).unwrap();
    let at = app.revision();
    let c = app.function_c(at, &submission.function).unwrap();
    assert_eq!(
        atlas_app::api::code::model_c(&app, at, &c).unwrap(),
        dry.c,
        "a dry run shows what the submission gives"
    );
    assert_eq!(app.reading(at, &submission.function).unwrap(), dry.reading);
    let saved = saved_choices(&mut app, dir);
    for (path, bytes) in before {
        std::fs::write(repo.join(path), bytes).unwrap();
    }
    saved
}

/// Everything a refused submission must leave alone.
fn state(
    app: &App,
    function: &FunctionId,
    repo: &std::path::Path,
) -> impl PartialEq + std::fmt::Debug {
    let at = app.revision();
    (
        at,
        app.history(at).unwrap(),
        app.function_c(at, function).unwrap(),
        app.reading(at, function).unwrap(),
        project_files(repo),
    )
}

#[test]
fn a_local_another_local_edit_exposes_is_named_in_every_order_as_two_batches_name_it() {
    let Loops {
        dir,
        mut app,
        function,
        first,
        second,
    } = loops();
    let together: Vec<_> = first.iter().chain(&second).cloned().collect();
    let one = complete(&app, &function, &together);
    // In two steps: the second loop's names where the first loop's are made already.
    let left: Vec<_> = edits_of(&one)
        .into_iter()
        .filter(|e| !first.contains(e))
        .collect();
    let two = files_after(&dir, &first, &with(&one, left.clone()));
    for edits in orders(&edits_of(&one)) {
        let found = files_after(&dir, &[], &with(&one, edits));
        assert_eq!(found, two);
    }
    let doc = String::from_utf8(
        two.iter()
            .find(|(path, _)| path.starts_with("annotations/"))
            .unwrap()
            .1
            .clone(),
    )
    .unwrap();
    assert!(doc.contains("sleb_next") && doc.contains("sleb_value"));

    // Control: without the edits that expose them, the same names are refused, each with what it
    // waits for, and nothing of the batch is kept.
    let repo = dir.join(tiny::REPO);
    let before = state(&app, &function, &repo);
    for edits in orders(&left) {
        let paths: Vec<_> = edits
            .iter()
            .enumerate()
            .filter(|(_, e)| second.contains(e))
            .map(|(i, _)| i)
            .collect();
        let bad = with(&one, edits);
        let dry = app.preview_submit_function(bad.clone()).unwrap();
        let found = issues(app.submit_function(bad));
        assert_eq!(
            dry.refusal,
            Some(SubmitRefusal::Items {
                items: found.clone()
            })
        );
        for path in &paths {
            assert!(
                found.iter().any(
                    |i| matches!(&i.item, SubmitItem::Edit { path: p, .. } if p == &[*path])
                        && i.why.contains("no token of the C")
                        && i.why
                            .ends_with("with the batch's other edits made but the refused ones")
                ),
                "{path}: {found:?}"
            );
        }
        assert_eq!(state(&app, &function, &repo), before);
    }
}

/// A prototype that returns a value gives the C the local that holds it.
#[test]
fn a_prototype_exposes_a_local_named_before_it_with_the_prototype_taken_out_as_control() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = internal();
    let original = app.function_c(app.revision(), &function).unwrap();
    let mut label = complete_internal(&app).remove(0);
    let Edit::Label {
        prototype: Some(prototype),
        ..
    } = &mut label
    else {
        unreachable!()
    };
    prototype.returns = "int64_t".into();
    run(&mut app, label.clone());
    let typed = app.function_c(app.revision(), &function).unwrap();
    let locals = |c: &FunctionC| -> Vec<Storage> {
        let mut found: Vec<Storage> = Vec::new();
        for t in c.lines.iter().flat_map(|l| &l.tokens) {
            if let Some(Subject::Local { storage }) = &t.subject {
                if !found.contains(storage) {
                    found.push(storage.clone());
                }
            }
        }
        found
    };
    let had = locals(&original);
    let exposed: Vec<_> = locals(&typed)
        .into_iter()
        .filter(|s| !had.contains(s))
        .collect();
    assert!(!exposed.is_empty(), "{}", text(&typed.lines));
    let named: Vec<_> = exposed
        .iter()
        .enumerate()
        .map(|(i, s)| local(&app, &function, s.clone(), &format!("exposed_{i}"), ""))
        .collect();
    run(&mut app, Edit::Undo);
    let together: Vec<_> = std::iter::once(label.clone()).chain(named).collect();
    let one = complete(&app, &function, &together);
    let rest: Vec<_> = edits_of(&one).into_iter().filter(|e| *e != label).collect();
    let two = files_after(&dir, &[label], &with(&one, rest.clone()));
    for edits in orders(&edits_of(&one)) {
        assert_eq!(files_after(&dir, &[], &with(&one, edits)), two);
    }
    // Control: the same names without the prototype.
    let repo = dir.join(tiny::REPO);
    let before = state(&app, &function, &repo);
    let found = issues(app.submit_function(with(&one, rest)));
    for storage in &exposed {
        assert!(
            found
                .iter()
                .any(|i| i.why.contains("no token of the C") && i.why.contains(&storage.words())),
            "{found:?}"
        );
    }
    assert_eq!(state(&app, &function, &repo), before);
}

/// What a batch costs, whatever its order: the C of the pending names before the batch, and the C
/// after each edit that changes it. Neither count is more than the listed order cost before a
/// batch's edits waited for each other (atl-107.69), and the last edit's C is the preview's.
#[test]
fn a_batch_decompiles_once_for_each_c_its_edits_give() {
    let Loops {
        app,
        function,
        first,
        second,
        dir: _dir,
    } = loops();
    let counted = |edits: Vec<Edit>| {
        let one = complete(&app, &function, &edits);
        let counts: Vec<usize> = orders(&edits_of(&one))
            .into_iter()
            .map(|edits| {
                let before = app.built().1;
                let dry = app.preview_submit_function(with(&one, edits)).unwrap();
                assert_eq!(dry.refusal, None);
                app.built().1 - before
            })
            .collect();
        counts
    };
    let edits = first.len();
    assert_eq!(counted(first.clone()), [edits + 1; 3]);
    let together: Vec<_> = first.iter().chain(&second).cloned().collect();
    assert_eq!(counted(together.clone()), [together.len() + 1; 3]);
}

/// A split gives the C the second loop's pointer, whichever of the two the batch holds first. The
/// control is the same split without a name, which leaves the values merged.
#[test]
fn a_split_exposes_a_local_named_before_it_with_the_merged_values_as_control() {
    let Loops {
        mut app,
        function,
        mut first,
        mut second,
        dir: _dir,
    } = loops();
    let pointer = first.remove(0);
    let copy = second.remove(0);
    let one = complete(
        &app,
        &function,
        &[
            vec![split(&[(&pointer, "uleb_next")])],
            first,
            vec![copy.clone()],
        ]
        .concat(),
    );
    let mut c = Vec::new();
    for edits in orders(&edits_of(&one)) {
        let dry = app.preview_submit_function(with(&one, edits)).unwrap();
        assert_eq!(dry.refusal, None);
        assert!(dry.c.contains("sleb_next"), "{}", dry.c);
        c.push(dry.c);
    }
    assert!(c.iter().all(|other| *other == c[0]));
    let merged: Vec<_> = edits_of(&one)
        .into_iter()
        .map(|e| match e {
            Edit::SplitLocal { .. } => split(&[(&pointer, "")]),
            e => e,
        })
        .collect();
    let at = merged.iter().position(|e| *e == copy).unwrap();
    let found = issues(app.submit_function(with(&one, merged)));
    assert!(
        found.iter().any(|i| i.why.contains("no token of the C")
            && matches!(&i.item, SubmitItem::Edit { path, .. } if *path == [at])),
        "{found:?}"
    );
}

/// Two edits of one local, of one kind or of two: the last one listed holds, as in a session. Each
/// pair turned round is the other's control.
#[test]
fn the_last_listed_edit_of_one_local_holds_whatever_its_kind() {
    let Loops {
        app,
        function,
        first,
        dir: _dir,
        ..
    } = loops();
    let (x, y) = (&first[0], &first[2]);
    let pairs = [
        (named(x, "name_a"), named(x, "name_b")),
        (named(x, "name_a"), split(&[(x, "name_b")])),
        // The later split's first part is the other's, and its parts are not.
        (
            split(&[(x, "name_a")]),
            split(&[(x, "name_b"), (y, "name_c")]),
        ),
        (split(&[(y, "name_c"), (x, "name_a")]), named(x, "name_b")),
        (named(x, "name_a"), split(&[(x, "")])),
    ];
    for (a, b) in pairs {
        for (edits, last_is_b) in [([&a, &b], true), ([&b, &a], false)] {
            let one = complete(&app, &function, &edits.map(Clone::clone));
            let dry = app.preview_submit_function(one).unwrap();
            assert_eq!(dry.refusal, None, "{edits:?}");
            assert_eq!(dry.c.contains("name_a"), !last_is_b, "{edits:?}\n{}", dry.c);
            let taken_back = b == split(&[(x, "")]);
            assert_eq!(
                dry.c.contains("name_b"),
                last_is_b && !taken_back,
                "{edits:?}\n{}",
                dry.c
            );
        }
    }
}

/// An edit that waits for another one does not overwrite a later one of its own choice.
#[test]
fn an_edit_that_waited_does_not_replace_the_later_one_of_its_local() {
    let Loops {
        app,
        function,
        first,
        second,
        dir: _dir,
    } = loops();
    let copy = &second[0];
    let one = complete(
        &app,
        &function,
        &first.iter().chain(&second).cloned().collect::<Vec<_>>(),
    );
    let rest: Vec<_> = edits_of(&one).into_iter().filter(|e| e != copy).collect();
    let (local, split) = (named(copy, "name_a"), split(&[(copy, "name_b")]));
    // The local edit waits for the first loop's names; the split is stored without a wait.
    for (pair, last, other) in [
        ([local.clone(), split.clone()], "name_b", "name_a"),
        ([split, local], "name_a", "name_b"),
    ] {
        let edits = pair.into_iter().chain(rest.clone()).collect();
        let dry = preview(&app, &function, edits);
        assert_eq!(dry.refusal, None);
        assert!(dry.c.contains(last) && !dry.c.contains(other), "{}", dry.c);
    }
}

/// The variable a value is merged into and the value named in one batch, in both orders: the name
/// of the variable leaves nothing merged. The control is a value that is in no C.
#[test]
fn a_merged_value_is_named_beside_its_variable_in_either_order() {
    let dir = project();
    let app = tiny::open(&dir, &support::settings()).unwrap();
    let function = f(tiny::TINY_MERGED);
    let c = app.function_c(app.revision(), &function).unwrap();
    let variable = first_register(&c, "RAX");
    let merged = c
        .values
        .iter()
        .filter_map(|v| v.storage.clone())
        .find(|v| *v != variable)
        .expect("a value merged into the variable");
    let value = |storage| Edit::Value {
        function: function.clone(),
        storage,
        name: "merged_value".into(),
        source: source(&app, &function),
    };
    let whole = local(&app, &function, variable, "whole_variable", "");
    let one = complete(&app, &function, &[value(merged), whole.clone()]);
    for edits in orders(&edits_of(&one)) {
        let dry = app.preview_submit_function(with(&one, edits)).unwrap();
        assert_eq!(dry.refusal, None);
        assert!(
            dry.c.contains("merged_value") && dry.c.contains("whole_variable"),
            "{}",
            dry.c
        );
    }
    let absent = Storage::Register {
        register: "RAX".into(),
        at: "0x7000".into(),
    };
    let dry = preview(&app, &function, vec![value(absent), whole]);
    assert!(said(&dry, 0).contains("no value of a merged variable"));
}

/// A reason for a local the batch names is taken before the name and after it. The control is one
/// for a local no edit gives the C.
#[test]
fn a_reason_for_a_local_the_batch_names_is_taken_in_either_order() {
    let Loops {
        app,
        function,
        first,
        dir: _dir,
        ..
    } = loops();
    let one = complete(&app, &function, &first);
    let reason = |key: String| Edit::ReadingOpen {
        function: function.clone(),
        item: key,
        reason: Some("Needs a synthetic caller".into()),
        source: source(&app, &function),
    };
    let Storage::Register { register, at } = &customized(&first[0]).local.storage else {
        unreachable!()
    };
    let given = reason(format!("local:register:{register}:{at}"));
    let around = |reason: Edit| {
        let edits = edits_of(&one);
        let mut before = edits.clone();
        before.insert(0, reason.clone());
        let mut after = edits;
        after.push(reason);
        [(before, 0), (after.clone(), after.len() - 1)]
    };
    for (edits, _) in around(given) {
        let dry = preview(&app, &function, edits);
        assert_eq!(dry.refusal, None);
    }
    for (edits, at) in around(reason(format!("local:register:{register}:0x7000"))) {
        let dry = preview(&app, &function, edits);
        assert!(said(&dry, at).contains("has no such item"));
    }
}

/// A local's edit is a name and a type. One refused for its type leaves no name in the trial,
/// where it would hide that the local is open. The control is the type repaired.
#[test]
fn a_refused_edit_leaves_nothing_half_made_in_the_trial() {
    let Loops {
        app,
        function,
        first,
        dir: _dir,
        ..
    } = loops();
    let one = complete(&app, &function, &first);
    let mut edits = edits_of(&one);
    let good = preview(&app, &function, edits.clone());
    assert_eq!(good.refusal, None);
    assert!(good.c.contains("uleb_next"));
    edits[0] = Edit::Local(CustomizeLocal {
        ty: "uint8_t ]]".into(),
        ..customized(&edits[0]).clone()
    });
    let dry = preview(&app, &function, edits);
    said(&dry, 0);
    assert!(!dry.c.contains("uleb_next"), "{}", dry.c);
}

/// A mistake is refused for itself, whatever else is refused: no edit is said to be made that was
/// not, and one mistake says nothing of another. Given up for a later edit of its choice, it says so.
#[test]
fn a_key_in_no_c_says_which_edits_were_made() {
    let Loops {
        app,
        function,
        first,
        second,
        dir: _dir,
    } = loops();
    let together: Vec<_> = first.iter().chain(&second).cloned().collect();
    let good = edits_of(&complete(&app, &function, &together));
    let absent = |at: &str| {
        let mut local = customized(&first[0]).clone();
        local.local.storage = Storage::Register {
            register: "RSI".into(),
            at: at.into(),
        };
        Edit::Local(local)
    };
    let all_made = "is the local RSI from 0x7001, with the batch's other edits made";
    let some_made = " with the batch's other edits made but the refused ones";
    let end = good.len();
    let with_these = |more: &[Edit]| {
        let edits = good.iter().chain(more).cloned().collect();
        preview(&app, &function, edits)
    };
    let one = with_these(&[absent("0x7001")]);
    assert!(said(&one, end).ends_with(all_made), "{}", said(&one, end));
    let two = with_these(&[absent("0x7001"), absent("0x7002")]);
    for (at, key) in [(end, "0x7001"), (end + 1, "0x7002")] {
        let why = said(&two, at);
        assert!(why.ends_with(some_made) && why.contains(key), "{why}");
        assert!(!why.contains('['), "no other edit is named: {why}");
    }
    let twice = with_these(&[absent("0x7001"), absent("0x7001")]);
    assert!(said(&twice, end).ends_with(&format!(
        "before the edit at [{}], which changes the same choice",
        end + 1
    )));
    assert!(said(&twice, end + 1).ends_with(some_made));
    // The edit that gives the C the second loop's pointer is itself refused.
    let mut edits = good.clone();
    edits[0] = Edit::Local(CustomizeLocal {
        ty: "uint8_t ]]".into(),
        ..customized(&edits[0]).clone()
    });
    let dry = preview(&app, &function, edits);
    let at = good.iter().position(|e| *e == second[0]).unwrap();
    assert!(said(&dry, at).ends_with(some_made), "{}", said(&dry, at));
}

fn made(function: &FunctionId, name: &str, source: &Source) -> Edit {
    Edit::ImageStructure {
        function: function.clone(),
        name: name.into(),
        size: 8,
        source: source.clone(),
    }
}

fn changed(function: &FunctionId, name: &str, change: StructureChange) -> Edit {
    Edit::Restructure {
        function: function.clone(),
        structure: name.into(),
        change,
    }
}

fn typed(edit: &Edit, name: &str, ty: &str) -> Edit {
    Edit::Local(CustomizeLocal {
        name: name.into(),
        ty: ty.into(),
        ..customized(edit).clone()
    })
}

/// The issues the dry run gives, none where it accepts.
fn found(preview: &SubmitPreview) -> Vec<SubmitIssue> {
    match &preview.refusal {
        None => Vec::new(),
        Some(SubmitRefusal::Items { items }) => items.clone(),
        other => panic!("{other:?}"),
    }
}

/// A structure renamed after a local, or a split, whose type names it: the type is respelled, as in
/// a session. The control is the rename listed first, with the new name in the type.
#[test]
fn a_rename_listed_after_a_type_that_names_the_structure_respells_it() {
    let Loops {
        dir,
        app,
        function,
        first,
        ..
    } = loops();
    let source = source(&app, &function);
    let make = made(&function, "SceA", &source);
    let rename = changed(
        &function,
        "SceA",
        StructureChange::Rename {
            name: "SceB".into(),
            source: source.clone(),
        },
    );
    let (a, b) = (
        typed(&first[0], "uleb_next", "SceA *"),
        typed(&first[0], "uleb_next", "SceB *"),
    );
    let value = typed(&first[1], "uleb_value", "SceB *");
    let as_split = |edit: &Edit| split(&[(edit, "uleb_next")]);
    for [used, control] in [[a.clone(), b.clone()], [as_split(&a), as_split(&b)]] {
        let one = complete(&app, &function, &[make.clone(), used, rename.clone()]);
        let first = complete(&app, &function, &[make.clone(), rename.clone(), control]);
        let files = files_after(&dir, &[], &one);
        assert_eq!(files, files_after(&dir, &[], &first));
        let doc = String::from_utf8(files[1].1.clone()).unwrap();
        assert!(doc.contains("SceB *") && !doc.contains("SceA"), "{doc}");
    }
    // A type listed after the rename names what there is after it.
    let both = [make.clone(), a, rename.clone(), value];
    let dry = app
        .preview_submit_function(complete(&app, &function, &both))
        .unwrap();
    assert_eq!(dry.refusal, None);
    for name in ["uleb_next", "uleb_value"] {
        assert!(dry.c.contains(&format!("SceB *{name}")), "{}", dry.c);
    }
}

/// A structure deleted after a local whose type names it is refused, as in a session. The controls
/// are a type that names another structure, and the size of the structure changed in its place.
#[test]
fn a_delete_listed_after_a_type_that_names_the_structure_is_refused() {
    let Loops {
        app,
        function,
        first,
        dir: _dir,
        ..
    } = loops();
    let source = source(&app, &function);
    let make = made(&function, "SceA", &source);
    let delete = changed(
        &function,
        "SceA",
        StructureChange::Delete { instances: true },
    );
    let size = changed(&function, "SceA", StructureChange::Size { size: 16 });
    let local = typed(&first[0], "uleb_next", "SceA *");
    let bad = complete(
        &app,
        &function,
        &[make.clone(), local.clone(), delete.clone()],
    );
    let dry = app.preview_submit_function(bad).unwrap();
    assert!(
        said(&dry, 2).contains("SceA is the type of the local uleb_next: retype it first"),
        "{}",
        said(&dry, 2)
    );
    let good = complete(&app, &function, &[make.clone(), local, size]);
    assert_eq!(app.preview_submit_function(good).unwrap().refusal, None);
    let other = complete(&app, &function, &[make, first[0].clone(), delete]);
    assert_eq!(app.preview_submit_function(other).unwrap().refusal, None);
}

/// No type a batch gives may name a structure that is not there when it is done, whether the batch
/// took it away or never made it. The control is the structure made, before the type or after it.
#[test]
fn a_type_of_a_structure_that_is_not_there_in_the_end_is_refused() {
    let Loops {
        app,
        function,
        first,
        dir: _dir,
        ..
    } = loops();
    let source = source(&app, &function);
    let make = made(&function, "SceA", &source);
    let delete = changed(
        &function,
        "SceA",
        StructureChange::Delete { instances: true },
    );
    let rename = changed(
        &function,
        "SceA",
        StructureChange::Rename {
            name: "SceB".into(),
            source: source.clone(),
        },
    );
    let local = typed(&first[0], "uleb_next", "SceA *");
    let storage = customized(&local).local.storage.words();
    let bad = [
        vec![local.clone()],
        vec![make.clone(), delete, local.clone()],
        vec![make.clone(), rename, local.clone()],
    ];
    for edits in bad {
        let why = format!(
            "the edit at [{}] gives uleb_next (local {storage}) the type `SceA *`, and with this \
             submission this library's files do not declare SceA: make the structure in the same \
             submission (image_structure), or give `void *` or an integer type, as for a handle, \
             an enum or a typedef (SceKernelEqueue), which has no structure to declare",
            edits.len() - 1
        );
        let one = complete(&app, &function, &edits);
        let dry = app.preview_submit_function(one).unwrap();
        assert!(
            found(&dry)
                .iter()
                .any(|i| i.why == why && i.label.contains("uleb_next")),
            "{edits:?}\n{:?}",
            dry.refusal
        );
    }
    for edits in [[make.clone(), local.clone()], [local, make]] {
        let one = complete(&app, &function, &edits);
        assert_eq!(app.preview_submit_function(one).unwrap().refusal, None);
    }
}

const UNDECLARED: &str = "this library's files do not declare";

/// A local saved with a type nothing declares does not hold back an edit of another one. The
/// control is the same type given by the batch.
#[test]
fn a_type_undeclared_before_the_batch_does_not_hold_back_another_edit() {
    let Loops {
        mut app,
        function,
        first,
        dir,
        ..
    } = loops();
    let old = typed(&first[0], "uleb_next", "SceNeverMade *");
    let given = complete(&app, &function, &[old.clone(), first[2].clone()]);
    let dry = app.preview_submit_function(given).unwrap();
    assert!(found(&dry).iter().any(|i| i.why.contains(UNDECLARED)));

    run(&mut app, old);
    let saved = saved_choices(&mut app, &dir);
    assert!(String::from_utf8_lossy(&saved[1].1).contains("SceNeverMade *"));
    let one = complete(&app, &function, &[first[2].clone()]);
    assert_eq!(app.preview_submit_function(one).unwrap().refusal, None);
}

/// A constant set of the library is a type, though no structure has its name. The control is the
/// same type without the set.
#[test]
fn a_type_of_a_constant_set_is_declared() {
    let Loops {
        mut app,
        function,
        first,
        dir: _dir,
        ..
    } = loops();
    let undeclared = |app: &App| {
        let edits = [typed(&first[1], "uleb_value", "SceSyntheticMode")];
        let one = complete(app, &function, &edits);
        let dry = app.preview_submit_function(one).unwrap();
        found(&dry)
            .into_iter()
            .filter(|i| i.why.contains(UNDECLARED))
            .count()
    };
    assert_eq!(undeclared(&app), 1);
    run(
        &mut app,
        Edit::ConstantNew {
            library: tiny::TINY.into(),
            set: "SceSyntheticMode".into(),
            kind: atlas_api::SetKind::Enum,
            base: Some("int64_t".into()),
        },
    );
    assert_eq!(undeclared(&app), 0);
}

/// A split, then a name for the same merged value, then the variable's own name: the value waits
/// for the split and still comes before the variable. The control is the batch without the split.
#[test]
fn a_value_split_and_then_named_comes_before_its_variable() {
    let dir = project();
    let app = tiny::open(&dir, &support::settings()).unwrap();
    let function = f(tiny::TINY_MERGED);
    let c = app.function_c(app.revision(), &function).unwrap();
    let variable = first_register(&c, "RAX");
    let merged = c
        .values
        .iter()
        .filter_map(|v| v.storage.clone())
        .find(|v| *v != variable)
        .expect("a value merged into the variable");
    let whole = local(&app, &function, variable, "whole_variable", "");
    let mut part = customized(&whole).clone();
    part.local.storage = merged.clone();
    let taken_back = split(&[(&Edit::Local(part), "")]);
    let value = Edit::Value {
        function: function.clone(),
        storage: merged,
        name: "merged_value".into(),
        source: source(&app, &function),
    };
    let shown = |edits: &[Edit]| {
        let one = complete(&app, &function, edits);
        let dry = app.preview_submit_function(one).unwrap();
        assert_eq!(dry.refusal, None);
        dry.c
    };
    let plain = shown(&[value.clone(), whole.clone()]);
    assert!(plain.contains("merged_value"), "{plain}");
    assert_eq!(shown(&[taken_back, value, whole]), plain);
}

/// The first of two reasons for one item waits for the prototype that gives the C the item, and
/// does not replace the second. The control is the pair turned round.
#[test]
fn a_reason_that_waited_does_not_replace_the_later_one_of_its_item() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = internal();
    let keys = |app: &App| -> Vec<String> {
        let reading = app.reading(app.revision(), &function).unwrap();
        reading.items.into_iter().map(|i| i.key).collect()
    };
    let had = keys(&app);
    let mut label = complete_internal(&app).remove(0);
    let Edit::Label {
        prototype: Some(prototype),
        ..
    } = &mut label
    else {
        unreachable!()
    };
    prototype.returns = "int64_t".into();
    run(&mut app, label.clone());
    let key = keys(&app)
        .into_iter()
        .find(|k| k.starts_with("local:") && !had.contains(k))
        .expect("a local the prototype gives");
    run(&mut app, Edit::Undo);
    let reason = |text: &str| Edit::ReadingOpen {
        function: function.clone(),
        item: key.clone(),
        reason: Some(text.into()),
        source: source(&app, &function),
    };
    for (one, two) in [("Reason one", "Reason two"), ("Reason two", "Reason one")] {
        let edits = vec![reason(one), label.clone(), reason(two)];
        let dry = preview(&app, &function, edits);
        assert!(found(&dry)
            .iter()
            .all(|i| !matches!(i.item, SubmitItem::Edit { .. })));
        let item = dry.reading.items.iter().find(|i| i.key == key).unwrap();
        assert_eq!(item.left_open.as_deref(), Some(two));
    }
}

/// The paths of the edits the dry run refuses, whatever else the batch lacks.
fn refused_edits(app: &App, function: &FunctionId, edits: Vec<Edit>) -> Vec<Vec<usize>> {
    found(&preview(app, function, edits))
        .into_iter()
        .filter_map(|i| match i.item {
            SubmitItem::Edit { path, .. } => Some(path),
            _ => None,
        })
        .collect()
}

/// A field named before the edit that adds it, and again after: the first can only be refused, and
/// is not applied after the second. The control is the field added first.
#[test]
fn an_edit_of_a_measured_layout_does_not_replace_a_later_one() {
    let dir = project();
    let app = tiny::open(&dir, &support::settings()).unwrap();
    let function = f(tiny::TINY_LAYOUT_FUNCTION);
    let layout = tiny::tiny_layout();
    // The layout's structure has three fields.
    let field = |name: &str| Edit::Field {
        layout: layout.clone(),
        index: 3,
        part: Part::Name,
        text: name.into(),
        source: source(&app, &function),
    };
    let add = Edit::AddField {
        layout: layout.clone(),
    };
    let (one, two) = (field("field_one"), field("field_two"));
    let bad = vec![one.clone(), add.clone(), two.clone()];
    assert_eq!(refused_edits(&app, &function, bad), [[0]]);
    let none: [Vec<usize>; 0] = [];
    assert_eq!(refused_edits(&app, &function, vec![add, one, two]), none);
}

/// A name for a measured layout renames the structure it has, which the edit does not say: a local
/// listed before it is respelled all the same. The controls are the rename listed first, with the
/// new name in the type and with the old one.
#[test]
fn a_measured_layout_renamed_after_a_type_that_names_it_respells_it() {
    let dir = project();
    let app = tiny::open(&dir, &support::settings()).unwrap();
    let function = f(tiny::TINY_LAYOUT_FUNCTION);
    let c = app.function_c(app.revision(), &function).unwrap();
    let register = first_register(&c, "RAX");
    let rename = Edit::Structure {
        layout: tiny::tiny_layout(),
        name: "SceSyntheticObject".into(),
        source: source(&app, &function),
    };
    let typed = |ty: &str| local(&app, &function, register.clone(), "object", ty);
    let shown = |edits: Vec<Edit>| {
        let dry = preview(&app, &function, edits);
        let gone = found(&dry)
            .into_iter()
            .filter(|i| i.why.contains(UNDECLARED))
            .count();
        assert!(found(&dry)
            .iter()
            .all(|i| !matches!(i.item, SubmitItem::Edit { .. })));
        (dry.c, gone)
    };
    let first = shown(vec![rename.clone(), typed("SceSyntheticObject *")]);
    assert_eq!(first.1, 0);
    assert_eq!(shown(vec![typed("TinyObject *"), rename.clone()]), first);
    // The old name after the rename names nothing.
    assert_eq!(shown(vec![rename, typed("TinyObject *")]).1, 1);
}

/// A reason for a local only another edit exposes is taken in every order, though the batch names
/// that local too: it is given between the two. Control: without the edits that expose it the
/// reason is refused, naming its edit.
#[test]
fn a_reason_for_a_local_the_batch_exposes_and_names_is_taken_in_every_order() {
    let Loops {
        dir: _dir,
        app,
        function,
        first,
        second,
    } = loops();
    let of = key(&customized(&second[0]).local.storage);
    let reason = Edit::ReadingOpen {
        function: function.clone(),
        item: of.clone(),
        reason: Some("Needs a synthetic caller".into()),
        source: source(&app, &function),
    };
    let mut edits: Vec<_> = first.iter().chain(&second).cloned().collect();
    edits.push(reason.clone());
    let all = edits_of(&complete(&app, &function, &edits));
    for edits in orders(&all) {
        let shown = preview(&app, &function, edits);
        assert_eq!(shown.refusal, None);
        let item = shown.reading.items.iter().find(|i| i.key == of).unwrap();
        assert!(item.settled() && item.left_open.is_some(), "{item:?}");
    }
    for edits in orders(&all) {
        let left: Vec<_> = edits.into_iter().filter(|e| !first.contains(e)).collect();
        let path = left.iter().position(|e| *e == reason).unwrap();
        let why = said(&preview(&app, &function, left), path);
        assert!(
            why.contains("has no such item: leave this reason out"),
            "{why}"
        );
    }
}

/// A reason for a step only a higher count gives is taken in every order. Control: without what gives the step the reason is refused, naming its edit.
#[test]
fn a_reason_for_what_another_edit_opens_is_taken_in_every_order() {
    let dir = project();
    let app = tiny::open(&dir, &support::settings()).unwrap();
    let function = f(tiny::TINY_FUNCTION);
    let source = source(&app, &function);
    let count = Edit::Arity {
        function: function.clone(),
        arity: 3,
        source: source.clone(),
        also: vec![],
    };
    let mut edits = vec![
        Edit::FunctionName {
            function: function.clone(),
            name: tiny::TINY_FUNCTION.into(),
        },
        count.clone(),
        Edit::Returns {
            function: function.clone(),
            ty: "int32_t".into(),
            source: source.clone(),
            also: vec![],
        },
    ];
    edits.extend((0..3).map(|index| Edit::Param {
        function: function.clone(),
        index,
        part: Part::Type,
        text: ["int32_t", "void *", "int32_t"][index].into(),
        source: source.clone(),
        also: vec![],
    }));
    let reason = Edit::ReadingOpen {
        function: function.clone(),
        item: "step:param:2".into(),
        reason: Some("Needs a synthetic caller".into()),
        source,
    };
    edits.push(reason.clone());
    let all = edits_of(&complete(&app, &function, &edits));
    let mut given = Vec::new();
    for edits in orders(&all) {
        let shown = preview(&app, &function, edits);
        assert_eq!(shown.refusal, None);
        given.push((shown.c, shown.steps, shown.reading));
    }
    assert!(given.windows(2).all(|two| two[0] == two[1]));
    for edits in orders(&all) {
        let gives = |e: &Edit| *e == count || matches!(e, Edit::Param { index: 2, .. });
        let without: Vec<_> = edits.into_iter().filter(|e| !gives(e)).collect();
        let path = without.iter().position(|e| *e == reason).unwrap();
        let why = said(&preview(&app, &function, without), path);
        assert!(
            why.contains("has no such item: leave this reason out"),
            "{why}"
        );
    }
}
