//! The model gate over synthetic modules only. Each refusal is paired with a repaired control.
#[path = "submit/batch_order.rs"]
mod batch_order;
#[path = "submit/constant_sets.rs"]
mod constant_sets;
#[path = "submit/error_names.rs"]
mod error_names;
#[path = "submit/global_arrays.rs"]
mod global_arrays;
#[path = "submit/global_size.rs"]
mod global_size;
#[path = "submit/handed_lengths.rs"]
mod handed_lengths;
#[path = "submit/local_copies.rs"]
mod local_copies;
#[path = "submit/local_typedefs.rs"]
mod local_typedefs;
#[path = "submit/model_runs.rs"]
mod model_runs;
#[path = "submit/prototype_types.rs"]
mod prototype_types;
#[path = "submit/quoted_labels.rs"]
mod quoted_labels;
#[path = "submit/readonly.rs"]
mod readonly;
#[path = "submit/shared_names.rs"]
mod shared_names;
#[path = "submit/source_again.rs"]
mod source_again;
mod support;
#[path = "submit/tail_imports.rs"]
mod tail_imports;
#[path = "submit/variadic.rs"]
mod variadic;
use atlas_api::*;
use atlas_app::{api::App, tiny};
fn project() -> atlas_testkit::temp::TempDir {
    project_with_readonly(false)
}
fn project_with_readonly(readonly: bool) -> atlas_testkit::temp::TempDir {
    project_with_flags(readonly, false)
}
fn project_with_flags(readonly: bool, loops: bool) -> atlas_testkit::temp::TempDir {
    project_with_fixtures(readonly, loops, false)
}
fn project_with_fixtures(
    readonly: bool,
    loops: bool,
    divisor: bool,
) -> atlas_testkit::temp::TempDir {
    project_with_types(readonly, loops, divisor, false)
}
fn project_with_types(
    readonly: bool,
    loops: bool,
    divisor: bool,
    types: bool,
) -> atlas_testkit::temp::TempDir {
    project_over(readonly, loops, divisor, types, |raw| raw)
}
/// The project over tiny's module as `made` makes it of the one the flags build.
fn project_over(
    readonly: bool,
    loops: bool,
    divisor: bool,
    types: bool,
    made: impl Fn(Vec<u8>) -> Vec<u8>,
) -> atlas_testkit::temp::TempDir {
    let (mut flags, mut also) = (Vec::new(), Vec::new());
    if types {
        flags.push("-DTINY_PROTOTYPE_TYPES");
        also.extend([
            "sceTinyPrototypePid",
            "sceTinyPrototypeOffset",
            "sceTinyPrototypeInfo",
        ]);
    }
    if readonly {
        flags.push("-DTINY_READONLY_GLOBAL");
        also.push("sceTinyReadsReadonly");
    }
    if loops {
        flags.push("-DTINY_LOCAL_LOOPS");
        also.push("sceTinyLocalLoops");
    }
    if divisor {
        flags.push("-DTINY_LOCAL_DIVISOR");
        also.push("sceTinyLocalDivisor");
    }
    project_built(readonly, &flags, &also, made)
}
/// The project over tiny's module built with `more` flags that export `exports`, beside a PS5 build
/// of it where `ps5`.
fn project_built(
    ps5: bool,
    more: &[&str],
    exports: &[&'static str],
    made: impl Fn(Vec<u8>) -> Vec<u8>,
) -> atlas_testkit::temp::TempDir {
    project_shelled(ps5, more, exports, made, false)
}
/// The project whose store holds each platform's shell assembly where `shells`.
fn project_with_shells(shells: bool) -> atlas_testkit::temp::TempDir {
    project_shelled(false, &[], &[], |raw| raw, shells)
}
fn project_shelled(
    ps5: bool,
    more: &[&str],
    exports: &[&'static str],
    made: impl Fn(Vec<u8>) -> Vec<u8>,
    shells: bool,
) -> atlas_testkit::temp::TempDir {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let out = dir.join("build");
    let (mut flags, mut also) = tiny::flags();
    flags.extend(more.iter().map(|f| f.to_string()));
    also.extend(exports);
    let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
    let apart = out.join("unmeasured");
    let modules = tiny::Modules {
        copy: None,
        shells: if shells {
            support::shells(&out)
        } else {
            Vec::new()
        },
        ps5: ps5.then(|| {
            support::sce_module::build_ps5_exporting(&out.join("ps5"), &flags, &also).unwrap()
        }),
        tiny: support::sce_module::build_exporting(&out, &flags, &also).unwrap(),
        caller: support::sce_module::build_caller(&out).unwrap(),
        unmeasured: support::sce_module::build_exporting_as(
            &apart,
            &[],
            &[],
            tiny::TINY_UNMEASURED,
        )
        .unwrap(),
        outer: support::sce_module::build_caller_as(
            &apart,
            tiny::TINY_OUTER,
            tiny::TINY_UNMEASURED,
        )
        .unwrap(),
    };
    let raw = std::fs::read(&modules.tiny).unwrap();
    std::fs::write(&modules.tiny, made(raw)).unwrap();
    tiny::build(&dir, &modules, &support::settings()).unwrap();
    dir
}

fn f(name: &str) -> FunctionId {
    FunctionId::base(tiny::TINY, atlas_shared::nid(name))
}
fn source(app: &App, function: &FunctionId) -> Source {
    let listing = app.listing(app.revision(), function).unwrap();
    let line = listing.lines.iter().find(|l| l.address.is_some()).unwrap();
    Source::ModelReading {
        model: "synthetic/model".into(),
        image: listing.image.unwrap(),
        at: format!("{:#x}", line.address.unwrap()),
        insn: atlas_app::reading::instruction_text(
            line.address,
            line.note_at,
            line.line.tokens.iter().map(|t| t.text.as_str()),
        ),
    }
}
fn submit(app: &mut App, function: &FunctionId, edits: Vec<Edit>) -> SubmitResult {
    app.submit_function(SubmitFunction {
        against: app.revision(),
        function: function.clone(),
        model: "synthetic/model".into(),
        batch: Edit::Batch { edits },
    })
}
fn internal() -> FunctionId {
    FunctionId::base(tiny::TINY, "fn_600")
}
fn run(app: &mut App, edit: Edit) {
    app.command(Command {
        against: app.revision(),
        edit,
    })
    .unwrap();
}
fn issues(result: SubmitResult) -> Vec<SubmitIssue> {
    match result {
        Err(SubmitRefusal::Items { items }) => items,
        other => panic!("expected structured items: {other:?}"),
    }
}
fn complete_internal(app: &App) -> Vec<Edit> {
    let function = internal();
    let source = source(app, &function);
    let mut edits = vec![Edit::Label {
        function: function.clone(),
        address: 0x600,
        name: "synthetic_worker".into(),
        source: source.clone(),
        prototype: Some(InternalPrototype {
            returns: "int32_t".into(),
            params: vec![Param {
                name: "input".into(),
                ty: "int32_t".into(),
            }],
        }),
        description: Some("Returns the input or a synthetic failure.".into()),
    }];
    let c = app.function_c(app.revision(), &function).unwrap();
    let mut storages = std::collections::HashSet::new();
    for token in c.lines.iter().flat_map(|l| &l.tokens) {
        if let Some(Subject::Local { storage }) = &token.subject {
            if !storages.insert(storage.clone()) {
                continue;
            }
            let local = LocalId {
                function: function.clone(),
                storage: storage.clone(),
            };
            let form = app.customize_form(app.revision(), &local).unwrap();
            edits.push(Edit::Local(CustomizeLocal {
                local,
                name: format!("synthetic_value_{}", storages.len()),
                ty: form.ty,
                array: form.array,
                source: source.clone(),
            }));
        }
    }
    edits
}
fn reasons(app: &App, function: &FunctionId, include_steps: bool) -> Vec<Edit> {
    let source = source(app, function);
    let mut keys: Vec<String> = app
        .reading(app.revision(), function)
        .unwrap()
        .items
        .into_iter()
        .filter(|i| !i.settled())
        .map(|i| i.key)
        .collect();
    if include_steps {
        keys.extend(
            app.steps(app.revision(), function)
                .unwrap()
                .steps
                .into_iter()
                .filter(|s| {
                    s.form
                        && s.state != StepState::Done
                        && s.state != StepState::Waiting
                        && s.kind != "ready"
                })
                .map(|s| words::step_key(&s)),
        );
    }
    keys.into_iter()
        .map(|item| Edit::ReadingOpen {
            function: function.clone(),
            item,
            reason: Some("Needs a caller that shows the meaning".into()),
            source: source.clone(),
        })
        .collect()
}

/// `edits` without the reasons for variables and locals their own C no longer has: a variable the
/// batch names, say, or a register nothing reads once the function returns nothing.
fn of_the_resulting_c(app: &App, function: &FunctionId, mut edits: Vec<Edit>) -> Vec<Edit> {
    let preview = app
        .preview_submit_function(SubmitFunction {
            against: app.revision(),
            function: function.clone(),
            model: "synthetic/model".into(),
            batch: Edit::Batch {
                edits: edits.clone(),
            },
        })
        .unwrap();
    let gone = |key: &str| {
        let item = preview.reading.items.iter().find(|i| i.key == key);
        match item.map(|i| i.stale.as_ref().map(|s| s.status)) {
            Some(status) => status == Some(atlas_api::ReadingOpenStatus::Orphan),
            None => key.starts_with("variable:"),
        }
    };
    edits.retain(|e| !matches!(e, Edit::ReadingOpen { item, .. } if gone(item)));
    edits
}

#[test]
fn a_reason_for_a_variable_the_batch_names_is_refused_with_its_removal_as_control() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = internal();
    let open = reasons(&app, &function, false);
    let named = complete_internal(&app);
    let key = "variable:param_1";
    let of = |edits: &[Edit]| {
        edits
            .iter()
            .position(|e| matches!(e, Edit::ReadingOpen { item, .. } if item == key))
    };
    let at = of(&open).expect("the unnamed parameter is open");
    // Given in the same batch, before the name.
    let batch: Vec<Edit> = open.iter().cloned().chain(named.clone()).collect();
    let revision = app.revision();
    let found = issues(submit(&mut app, &function, batch.clone()));
    assert!(
        found.iter().any(|i| i.why.contains("has no such item")
            && matches!(&i.item, SubmitItem::Edit { path, .. } if *path == [at])),
        "{found:?}"
    );
    assert_eq!(app.revision(), revision);
    let batch = of_the_resulting_c(&app, &function, batch);
    assert!(of(&batch).is_none());
    submit(&mut app, &function, batch).unwrap();
    run(&mut app, Edit::Undo);
    // Saved before: naming the variable needs its old reason removed, in the same batch.
    submit(&mut app, &function, open.clone()).unwrap();
    let found = issues(submit(&mut app, &function, named.clone()));
    assert!(
        found
            .iter()
            .any(|i| i.why.contains("orphan") && i.item == SubmitItem::Reading { key: key.into() }),
        "{found:?}"
    );
    let mut removal = open[at].clone();
    if let Edit::ReadingOpen { reason, .. } = &mut removal {
        *reason = None;
    }
    let mended = std::iter::once(removal).chain(named).collect();
    submit(&mut app, &function, mended).unwrap();
    assert!(app.reading(app.revision(), &function).unwrap().may_submit());
}

#[test]
fn unknown_images_refuse_submission_and_nested_edits_with_base_controls() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    for function in [internal(), f(tiny::TINY_PAGE)] {
        let edits = reasons(&app, &function, !function.function.starts_with("fn_"));
        assert!(!edits.is_empty());
        let alternate = FunctionId::in_image(
            function.library.clone(),
            function.function.clone(),
            "alternate-synthetic.sprx",
        );
        let revision = app.revision();
        let refused = submit(&mut app, &alternate, edits.clone());
        assert!(matches!(refused, Err(SubmitRefusal::Request { why })
            if why.to_string().contains("no measured image for alternate-synthetic.sprx")));
        let mut nested = edits.clone();
        let Edit::ReadingOpen {
            function: changed, ..
        } = &mut nested[0]
        else {
            panic!("a sourced open reason")
        };
        *changed = alternate;
        let refused = submit(&mut app, &function, vec![Edit::Batch { edits: nested }]);
        assert!(matches!(refused, Err(SubmitRefusal::Items { items })
            if items.iter().any(|i| i.why.contains("one submission changes only its function"))));
        assert_eq!(app.revision(), revision);
        // Control: removing the image from the same function and edits passes the gate.
        submit(&mut app, &function, edits).unwrap();
    }
}

#[test]
fn complete_submission_is_one_revision_and_one_undo_restores_every_choice() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = internal();
    let before = app.reading(app.revision(), &function).unwrap();
    let c = app.function_c(app.revision(), &function).unwrap();
    let edits = complete_internal(&app);
    assert!(
        edits.len() > 1,
        "name, prototype, description and local choices"
    );
    let revision = app.revision();
    submit(&mut app, &function, edits).unwrap();
    assert_eq!(app.revision(), Revision(revision.0 + 1));
    assert_eq!(app.history(app.revision()).unwrap().undo.len(), 1);
    assert!(app.reading(app.revision(), &function).unwrap().complete());
    assert_ne!(app.function_c(app.revision(), &function).unwrap(), c);
    run(&mut app, Edit::Undo);
    assert_eq!(app.reading(app.revision(), &function).unwrap(), before);
    assert_eq!(app.function_c(app.revision(), &function).unwrap(), c);
    assert!(app.unsaved(app.revision()).unwrap().files.is_empty());
    // Control: redo restores all the choices in the same history entry.
    run(&mut app, Edit::Redo);
    assert!(app.reading(app.revision(), &function).unwrap().complete());
}

#[test]
fn incomplete_names_every_missing_item_and_rolls_back_the_whole_batch() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = internal();
    let before = app.reading(app.revision(), &function).unwrap();
    let mut edits = complete_internal(&app);
    let Edit::Label {
        prototype,
        description,
        ..
    } = &mut edits[0]
    else {
        unreachable!()
    };
    *prototype = None;
    *description = None;
    edits.truncate(1);
    // Ordinary edits are the control: a person may keep partial work in the session.
    run(
        &mut app,
        Edit::Batch {
            edits: edits.clone(),
        },
    );
    let missing = app.reading(app.revision(), &function).unwrap();
    run(&mut app, Edit::Undo);
    let at = app.revision();
    let refused = issues(submit(&mut app, &function, edits));
    for item in missing.items.iter().filter(|i| !i.settled()) {
        assert!(
            refused.iter().any(|r| r.item
                == SubmitItem::Reading {
                    key: item.key.clone()
                }
                && r.label == words::reading_label(item)
                && Some(r.why.clone()) == words::reading_needs(item)),
            "{item:?}: {refused:?}"
        );
    }
    assert_eq!(app.revision(), at);
    assert_eq!(app.reading(at, &function).unwrap(), before);
    assert!(app.history(at).unwrap().undo.is_empty());
    assert!(app.unsaved(at).unwrap().files.is_empty());
    let complete = complete_internal(&app);
    submit(&mut app, &function, complete).unwrap();
}

#[test]
fn explicit_reading_and_form_reasons_pass_but_stay_open_with_removal_controls() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    for (function, forms) in [(internal(), false), (f(tiny::TINY_PAGE), true)] {
        let before = app.reading(app.revision(), &function).unwrap();
        let edits = reasons(&app, &function, forms);
        assert!(!edits.is_empty());
        if forms {
            let missing = app.steps(app.revision(), &function).unwrap();
            let refused = issues(submit(&mut app, &function, edits[..1].to_vec()));
            let Edit::ReadingOpen { item: reasoned, .. } = &edits[0] else {
                unreachable!()
            };
            for step in missing.steps.iter().filter(|s| {
                s.form
                    && s.state != StepState::Done
                    && s.kind != "ready"
                    && words::step_key(s) != *reasoned
            }) {
                assert!(
                    refused.iter().any(|i| i.item
                        == SubmitItem::Step {
                            kind: step.kind.clone(),
                            position: step.position
                        }
                        && i.label == words::step(step)),
                    "{step:?}: {refused:?}"
                );
            }
        }
        // Control: withholding one reason reports that still-open identity.
        if edits.len() > 1 {
            assert!(!issues(submit(
                &mut app,
                &function,
                edits[..edits.len() - 1].to_vec()
            ))
            .is_empty());
        }
        submit(&mut app, &function, edits.clone()).unwrap();
        let read = app.reading(app.revision(), &function).unwrap();
        assert_eq!(read.open(), before.open());
        assert!(read.may_submit());
        if forms {
            let steps = app.steps(app.revision(), &function).unwrap();
            for edit in &edits {
                let Edit::ReadingOpen { item, .. } = edit else {
                    unreachable!()
                };
                if let Some(step) = steps.steps.iter().find(|s| words::step_key(s) == *item) {
                    assert_ne!(step.state, StepState::Done);
                    assert!(step.notes.iter().any(|n| n.starts_with("Left open: ")));
                }
            }
        } else {
            assert!(!read.complete());
        }
        run(&mut app, Edit::Undo);
        let mut blank = edits;
        let Edit::ReadingOpen { reason, .. } = &mut blank[0] else {
            unreachable!()
        };
        *reason = Some(" ".into());
        assert!(!issues(submit(&mut app, &function, blank)).is_empty());
    }
}

#[test]
fn every_refused_source_is_reported_and_the_repaired_sources_pass() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = internal();
    let edits = complete_internal(&app);
    let good = source(&app, &function);
    let mut broken_sources = Vec::new();
    for field in ["at", "image", "insn", "model", "kind"] {
        let mut value = serde_json::to_value(&good).unwrap();
        value[field] = serde_json::json!(match field {
            "at" => "0xffffffffffffffff",
            "image" => "absent.sprx",
            "insn" => "nop",
            "model" => "another/model",
            _ => "reading",
        });
        // The person source has no model or quote fields in the typed API.
        if field == "kind" {
            value.as_object_mut().unwrap().remove("model");
            value.as_object_mut().unwrap().remove("insn");
        }
        broken_sources.push(serde_json::from_value::<Source>(value).unwrap());
    }
    for broken in broken_sources {
        let mut invalid = edits.clone();
        let Edit::Label { source, .. } = &mut invalid[0] else {
            unreachable!()
        };
        *source = broken.clone();
        let at = app.revision();
        let found = issues(submit(&mut app, &function, invalid));
        assert!(
            found.iter().any(|i| i.source.as_ref() == Some(&broken)),
            "{found:?}"
        );
        assert_eq!(app.revision(), at);
        // Control: the exact batch with the valid evidence is accepted, then undone.
        submit(&mut app, &function, edits.clone()).unwrap();
        run(&mut app, Edit::Undo);
    }
    let mut two = edits;
    for edit in &mut two {
        match edit {
            Edit::Label { source, .. } => {
                *source = Source::ModelReading {
                    model: "wrong/model".into(),
                    image: "absent.sprx".into(),
                    at: "0x0".into(),
                    insn: "nop".into(),
                }
            }
            Edit::Local(local) => {
                local.source = Source::ModelReading {
                    model: "wrong/model".into(),
                    image: "absent.sprx".into(),
                    at: "0x0".into(),
                    insn: "nop".into(),
                }
            }
            _ => {}
        }
    }
    let count = two.len();
    assert_eq!(
        issues(submit(&mut app, &function, two))
            .iter()
            .filter(|i| i.source.is_some())
            .count(),
        count
    );
}

#[test]
fn nested_ready_paths_are_refused_with_the_same_batch_without_them_as_control() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = internal();
    let good = complete_internal(&app);
    for ready in [
        Edit::Ready {
            function: function.clone(),
            ready: true,
        },
        Edit::Ready {
            function: function.clone(),
            ready: false,
        },
        Edit::StructureReady {
            layout: format!("{}:{}:arg0", function.library, function.function),
            ready: true,
        },
        Edit::TakeThere {
            function: function.clone(),
            to: "ps5".into(),
        },
    ] {
        let mut edits = good.clone();
        edits.push(Edit::Batch { edits: vec![ready] });
        let at = app.revision();
        let found = issues(submit(&mut app, &function, edits));
        assert!(found.iter().any(|i| i.why.contains("never sets ready")
            && matches!(&i.item, SubmitItem::Edit { path, .. } if path.len() == 2)));
        assert_eq!(app.revision(), at);
        submit(&mut app, &function, good.clone()).unwrap();
        run(&mut app, Edit::Undo);
    }
}

#[test]
fn unsourced_choices_block_even_with_an_open_reason_and_repair_passes() {
    let dir = project();
    let path = dir
        .join(tiny::REPO)
        .join(format!("names/{}.yaml", tiny::TINY));
    let text = std::fs::read_to_string(&path).unwrap();
    let mut names = atlas_choices::names::read(&text).unwrap();
    let function = f(tiny::TINY_PAGE);
    let entry = names["functions"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|e| e["function"] == tiny::TINY_PAGE)
        .unwrap();
    entry["doc"] = serde_json::json!("Unsourced synthetic description.");
    std::fs::write(path, atlas_choices::names::write(&names, "")).unwrap();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let mut edits = reasons(&app, &function, true);
    let before = app.revision();
    let refused = issues(submit(&mut app, &function, edits.clone()));
    assert!(
        refused
            .iter()
            .any(|i| matches!(&i.item, SubmitItem::Step { kind, .. } if kind == "doc")),
        "{refused:?}"
    );
    assert_eq!(app.revision(), before);
    edits.push(Edit::Doc {
        function: function.clone(),
        param: None,
        text: "Sourced synthetic description.".into(),
        source: source(&app, &function),
        also: vec![],
    });
    submit(&mut app, &function, edits).unwrap();
}

#[test]
fn waiting_measurements_and_console_runs_do_not_block_but_forms_do() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = f(tiny::TINY_ERRNO);
    let steps = app.steps(app.revision(), &function).unwrap();
    let waiting: Vec<_> = steps
        .steps
        .iter()
        .filter(|s| s.state == StepState::Waiting)
        .map(words::step_key)
        .collect();
    assert!(
        !waiting.is_empty(),
        "fixture waits for console runs or new callers"
    );
    let edits = reasons(&app, &function, true);
    assert!(edits.iter().all(|e| match e {
        Edit::ReadingOpen { item, .. } => !waiting.contains(item),
        _ => false,
    }));
    // Control: an open form still blocks, while the waiting item is not listed as missing.
    let refused = issues(submit(
        &mut app,
        &function,
        edits[..edits.len() - 1].to_vec(),
    ));
    assert!(refused
        .iter()
        .any(|i| matches!(i.item, SubmitItem::Step { .. })));
    for issue in &refused {
        if let SubmitItem::Step { kind, position } = &issue.item {
            assert!(!steps.steps.iter().any(|s| s.kind == *kind
                && s.position == *position
                && s.state == StepState::Waiting));
        }
    }
    submit(&mut app, &function, edits).unwrap();
    assert!(app
        .steps(app.revision(), &function)
        .unwrap()
        .steps
        .iter()
        .any(|s| s.state == StepState::Waiting));
}

#[test]
fn public_names_and_annotations_share_one_history_entry_and_are_not_saved() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = f(tiny::TINY_PAGE);
    let before = app.steps(app.revision(), &function).unwrap();
    let names = dir
        .join(tiny::REPO)
        .join(format!("names/{}.yaml", tiny::TINY));
    let disk = std::fs::read(&names).unwrap();
    let mut edits = reasons(&app, &function, true);
    edits.push(Edit::Doc {
        function: function.clone(),
        param: None,
        text: "Reads the synthetic path.".into(),
        source: source(&app, &function),
        also: vec![],
    });
    let at = app.revision();
    submit(&mut app, &function, edits).unwrap();
    assert_eq!(app.revision(), Revision(at.0 + 1));
    assert_eq!(app.history(app.revision()).unwrap().undo.len(), 1);
    let unsaved = app.unsaved(app.revision()).unwrap();
    assert_eq!(unsaved.files.len(), 2, "names and annotations: {unsaved:?}");
    assert_eq!(
        std::fs::read(&names).unwrap(),
        disk,
        "acceptance saves nothing"
    );
    run(&mut app, Edit::Undo);
    assert_eq!(app.steps(app.revision(), &function).unwrap(), before);
    assert!(app.unsaved(app.revision()).unwrap().files.is_empty());
}

#[test]
fn request_revision_model_batch_and_function_scope_have_repaired_controls() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = internal();
    let good = SubmitFunction {
        against: app.revision(),
        function: function.clone(),
        model: "synthetic/model".into(),
        batch: Edit::Batch {
            edits: complete_internal(&app),
        },
    };
    for variant in ["stale", "model", "batch", "empty"] {
        let mut bad = good.clone();
        match variant {
            "stale" => bad.against = Revision(999),
            "model" => bad.model = " ".into(),
            "batch" => bad.batch = Edit::Save { confirmed: vec![] },
            _ => bad.batch = Edit::Batch { edits: vec![] },
        }
        assert!(matches!(
            app.submit_function(bad),
            Err(SubmitRefusal::Request { .. })
        ));
        assert_eq!(app.revision(), good.against);
    }
    let mut edits = complete_internal(&app);
    edits.push(Edit::Doc {
        function: f(tiny::TINY_PAGE),
        param: None,
        text: "Another function.".into(),
        source: source(&app, &f(tiny::TINY_PAGE)),
        also: vec![],
    });
    assert!(issues(submit(&mut app, &function, edits))
        .iter()
        .any(|i| i.why.contains("only its function")));
    app.submit_function(good).unwrap();
}

#[test]
fn existing_evidence_is_checked_after_the_batch_with_a_repaired_source_control() {
    let dir = project();
    let function = f(tiny::TINY_PAGE);
    let seed = tiny::open(&dir, &support::settings()).unwrap();
    let good = source(&seed, &function);
    let mut broken = serde_json::to_value(&good).unwrap();
    broken["at"] = serde_json::json!("0xffffffffffffffff");
    let broken_source: Source = serde_json::from_value(broken.clone()).unwrap();
    broken["for"] = serde_json::json!(["doc"]);
    let path = dir
        .join(tiny::REPO)
        .join(format!("names/{}.yaml", tiny::TINY));
    let mut names = atlas_choices::names::read(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let entry = names["functions"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|e| e["function"] == tiny::TINY_PAGE)
        .unwrap();
    entry["doc"] = serde_json::json!("A description with invalid evidence.");
    entry["sources"].as_array_mut().unwrap().push(broken);
    std::fs::write(path, atlas_choices::names::write(&names, "")).unwrap();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let mut edits = reasons(&app, &function, true);
    let found = issues(submit(&mut app, &function, edits.clone()));
    assert!(
        found
            .iter()
            .any(|i| matches!(i.item, SubmitItem::Choice { .. })
                && i.source.as_ref() == Some(&broken_source)),
        "{found:?}"
    );
    edits.push(Edit::Doc {
        function: function.clone(),
        param: None,
        text: "A description with repaired evidence.".into(),
        source: good,
        also: vec![],
    });
    submit(&mut app, &function, edits).unwrap();
}

#[test]
fn unsourced_arity_is_refused_despite_every_open_reason_with_sourced_control() {
    let dir = project();
    let function = f(tiny::TINY_PAGE);
    let path = dir
        .join(tiny::REPO)
        .join(format!("names/{}.yaml", tiny::TINY));
    let mut names = atlas_choices::names::read(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let entry = names["functions"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|e| e["function"] == tiny::TINY_PAGE)
        .unwrap();
    entry["arity"] = serde_json::json!({"value": 1});
    std::fs::write(&path, atlas_choices::names::write(&names, "")).unwrap();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let mut edits = reasons(&app, &function, true);
    let revision = app.revision();
    let before = app.reading(revision, &function).unwrap();
    let found = issues(submit(&mut app, &function, edits.clone()));
    assert!(
        found.iter().any(|i| matches!(&i.item,
        SubmitItem::Choice { key } if key.contains(".arity"))
            && i.source.is_none()),
        "{found:?}"
    );
    assert_eq!(app.revision(), revision);
    assert_eq!(app.reading(revision, &function).unwrap(), before);
    assert!(app.unsaved(revision).unwrap().files.is_empty());
    // Control: keep every reason and the same choice, supplying only its missing provenance.
    edits.push(Edit::Arity {
        function: function.clone(),
        arity: 1,
        source: source(&app, &function),
        also: vec![],
    });
    submit(&mut app, &function, edits).unwrap();
}

#[test]
fn forged_global_context_is_refused_and_the_referenced_target_passes() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let owner = f(tiny::TINY_NO_ARGUMENTS);
    let c = app.function_c(app.revision(), &owner).unwrap();
    let address = c
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .find_map(|t| match t.subject {
            Some(Subject::Global { address }) => Some(address),
            _ => None,
        })
        .expect("synthetic state getter references module data");
    let function = internal();
    assert!(!app
        .function_c(app.revision(), &function)
        .unwrap()
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .any(|t| t.subject == Some(Subject::Global { address })));
    let global = |function: FunctionId, source| Edit::GlobalVariable {
        function,
        at: address,
        size: 4,
        name: "g_synthetic_state".into(),
        ty: Some("int32_t".into()),
        source,
        structure: None,
    };
    let mut edits = complete_internal(&app);
    let index = edits.len();
    edits.push(Edit::Batch {
        edits: vec![global(function.clone(), source(&app, &function))],
    });
    let revision = app.revision();
    let before = app.function_c(revision, &function).unwrap();
    let found = issues(submit(&mut app, &function, edits));
    assert!(
        found.iter().any(|i| matches!(&i.item,
        SubmitItem::Edit { path, .. } if path == &[index, 0])
            && i.why.contains(&format!("global {address:#x}"))
            && i.why.contains("not referenced")),
        "{found:?}"
    );
    assert_eq!(app.revision(), revision);
    assert_eq!(app.function_c(revision, &function).unwrap(), before);
    assert!(app.unsaved(revision).unwrap().files.is_empty());
    // Control: the same global is editable in the function whose C actually references it.
    let mut edits = reasons(&app, &owner, true);
    edits.push(global(owner.clone(), source(&app, &owner)));
    submit(&mut app, &owner, edits).unwrap();
    assert!(app
        .function_c(app.revision(), &owner)
        .unwrap()
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .any(|t| t.text.contains("g_synthetic_state")));
}

#[test]
fn unreferenced_callee_local_and_type_are_each_named_with_repaired_controls() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = internal();
    let complete = complete_internal(&app);
    let source = source(&app, &function);
    let mut label = complete[0].clone();
    let Edit::Label { address, .. } = &mut label else {
        unreachable!()
    };
    *address = app
        .function_c(app.revision(), &f(tiny::TINY_PAGE))
        .unwrap()
        .address;
    let mut local = complete
        .iter()
        .find(|e| matches!(e, Edit::Local(_)))
        .unwrap()
        .clone();
    let Edit::Local(value) = &mut local else {
        unreachable!()
    };
    value.local.storage = Storage::Stack {
        offset: "-0x1234".into(),
    };
    let ty = Edit::ImageStructure {
        function: function.clone(),
        name: tiny::TINY_PAIR.into(),
        size: 8,
        source,
    };
    let mut edits = complete.clone();
    let first = edits.len();
    edits.extend([
        label,
        local,
        ty,
        Edit::ImageStructure {
            function: function.clone(),
            name: "SyntheticUnused".into(),
            size: 8,
            source: crate::source(&app, &function),
        },
    ]);
    let revision = app.revision();
    let found = issues(submit(&mut app, &function, edits));
    for (offset, target) in ["function", "local", "type TinyPair", "type SyntheticUnused"]
        .into_iter()
        .enumerate()
    {
        assert!(
            found.iter().any(|i| matches!(&i.item,
            SubmitItem::Edit { path, .. } if path == &[first + offset])
                && i.why.contains(target)
                && i.why.contains("not referenced")),
            "{found:?}"
        );
    }
    assert_eq!(app.revision(), revision);
    // Controls: the actual callee and local are accepted; a fresh image type may be created
    // before assigning it to a local, just as in the GUI's customize form.
    let mut edits = complete;
    let Edit::Local(local) = &mut edits[1] else {
        unreachable!()
    };
    local.ty = "struct SceSyntheticFresh *".into();
    edits.insert(
        0,
        Edit::ImageStructure {
            function: function.clone(),
            name: "SceSyntheticFresh".into(),
            size: 8,
            source: crate::source(&app, &function),
        },
    );
    submit(&mut app, &function, edits).unwrap();
    let annotation = |saved: Vec<(String, Vec<u8>)>| {
        let (_, bytes) = saved
            .into_iter()
            .find(|(path, _)| path.starts_with("annotations/"))
            .unwrap();
        atlas_choices::annotations::read(std::str::from_utf8(&bytes).unwrap()).unwrap()
    };
    let before = annotation(saved_choices(&mut app, &dir));
    let entry = before["structures"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["name"] == "SceSyntheticFresh")
        .unwrap();
    let id = entry["id"].clone();
    assert!(atlas_choices::structure_id::valid(id.as_str().unwrap()));
    let fields = entry.get("fields").cloned();
    let rename = Edit::Restructure {
        function: function.clone(),
        structure: "SceSyntheticFresh".into(),
        change: StructureChange::Rename {
            name: "SceSyntheticRenamed".into(),
            source: crate::source(&app, &function),
        },
    };
    submit(&mut app, &function, vec![rename]).unwrap();
    let after = annotation(saved_choices(&mut app, &dir));
    let entry = after["structures"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["name"] == "SceSyntheticRenamed")
        .unwrap();
    assert_eq!(entry["id"], id);
    assert_eq!(entry.get("fields"), fields.as_ref());
    assert!(after["locals"]
        .as_array()
        .unwrap()
        .iter()
        .any(|entry| entry["type"] == "struct SceSyntheticRenamed *"));
}

fn global_address(app: &App, function: &FunctionId) -> u64 {
    app.function_c(app.revision(), function)
        .unwrap()
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .find_map(|t| match t.subject {
            Some(Subject::Global { address }) => Some(address),
            _ => None,
        })
        .expect("synthetic function references a global")
}

#[test]
fn first_submission_loads_clean_imported_annotations_with_outside_edit_control() {
    let dir = project();
    let function = FunctionId::base(tiny::TINY_CALLER, atlas_shared::nid("sceTinyCallerOne"));
    let open = || {
        App::open(
            tiny::inputs(&support::settings()),
            Some(tiny::STORE.into()),
            tiny::TINY_CALLER,
            "fresh caller submission",
        )
        .unwrap()
    };
    // Prepare the model's answer in a separate session. The receiving session has never read C.
    let author = open();
    let edits = reasons(&author, &function, true);
    assert!(!edits.is_empty());
    let other = FunctionId::base(tiny::TINY_CALLER, atlas_shared::nid("sceTinyCallerNone"));
    let outside = Edit::GlobalVariable {
        function: function.clone(),
        at: global_address(&author, &other),
        size: 4,
        name: "unreferenced_caller_counter".into(),
        ty: Some("int32_t".into()),
        structure: None,
        source: source(&author, &function),
    };
    let imported = dir
        .join(tiny::REPO)
        .join(format!("annotations/ps4/11.00/{}.yaml", tiny::TINY));
    let imported_bytes = std::fs::read(&imported).unwrap();
    let mut app = open();
    submit(&mut app, &function, edits.clone()).expect("first try accepts dependency loading");
    assert_eq!(app.history(app.revision()).unwrap().undo.len(), 1);
    assert_eq!(std::fs::read(&imported).unwrap(), imported_bytes);

    // Control: a real edit to an unreferenced entry is still a difference, even on a fresh try.
    let mut app = open();
    let before = app.revision();
    let mut changed = edits;
    changed.push(outside);
    let found = issues(submit(&mut app, &function, changed));
    assert!(
        found
            .iter()
            .any(|issue| matches!(issue.item, SubmitItem::Choice { .. })
                && issue.why.contains("not referenced")),
        "{found:?}"
    );
    assert_eq!(app.revision(), before);
    assert!(app.unsaved(before).unwrap().is_empty());
    assert_eq!(std::fs::read(imported).unwrap(), imported_bytes);
}

#[test]
fn unchanged_shared_global_keeps_its_subject_with_new_out_of_scope_source_control() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let setter = f("sceTinyStateSet");
    let getter = f("sceTinyStateGet");
    let at = global_address(&app, &setter);
    assert!(app
        .function_c(app.revision(), &getter)
        .unwrap()
        .lines
        .iter()
        .flat_map(|line| &line.tokens)
        .any(|token| token.subject == Some(Subject::Global { address: at })));
    let evidence = source(&app, &setter);
    let global = |function, name: &str, source| Edit::GlobalVariable {
        function,
        at,
        size: 4,
        name: name.into(),
        ty: Some("int32_t".into()),
        structure: None,
        source,
    };
    run(
        &mut app,
        global(setter, "g_synthetic_state", evidence.clone()),
    );
    // Saving uses the ordinary persisted-evidence checker: this source has no function subject.
    run(&mut app, Edit::Save { confirmed: vec![] });
    assert!(app.unsaved(app.revision()).unwrap().files.is_empty());
    let before = app.image_structures(app.revision(), &getter).unwrap();
    let edits = reasons(&app, &getter, true);
    submit(&mut app, &getter, edits.clone()).unwrap();
    assert_eq!(
        app.image_structures(app.revision(), &getter).unwrap(),
        before
    );
    run(&mut app, Edit::Undo);

    // Control: supplying that same evidence for a changed global goes through the editor's
    // submission scope. The setter is outside the getter and its callees.
    let mut changed = edits.clone();
    changed.push(global(getter.clone(), "g_changed_state", evidence.clone()));
    let revision = app.revision();
    let found = issues(submit(&mut app, &getter, changed));
    assert!(
        found
            .iter()
            .any(|issue| issue.source.as_ref() == Some(&evidence) && issue.why.contains("outside")),
        "{found:?}"
    );
    assert_eq!(app.revision(), revision);
    assert_eq!(app.image_structures(revision, &getter).unwrap(), before);
    // Repair the supplied source for the rename, leaving the type and its setter evidence.
    // This also exercises persisted evidence in the difference checker for a changed entry.
    let mut repaired = edits;
    repaired.push(Edit::GlobalScalar {
        function: getter.clone(),
        at,
        size: 4,
        part: Part::Name,
        text: "g_changed_state".into(),
        source: source(&app, &getter),
    });
    submit(&mut app, &getter, repaired).unwrap();
    run(&mut app, Edit::Save { confirmed: vec![] });
    assert!(app.unsaved(app.revision()).unwrap().files.is_empty());
    let path = dir
        .join(tiny::REPO)
        .join(format!("annotations/ps4/11.00/{}.yaml", tiny::TINY));
    let annotations =
        atlas_choices::annotations::read(&std::fs::read_to_string(path).unwrap()).unwrap();
    let global = annotations["globals"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["at"] == format!("{at:#x}"))
        .unwrap();
    assert!(global["sources"].as_array().unwrap().iter().any(|source| {
        source["for"] == serde_json::json!(["type"])
            && serde_json::from_value::<Source>(source.clone()).unwrap() == evidence
    }));
}

#[test]
fn cascading_type_deletion_names_every_removed_foreign_instance_and_control_passes() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let a = f("sceTinyLoneA");
    let b = f("sceTinyLoneB");
    let ga = global_address(&app, &a);
    let gb = global_address(&app, &b);
    assert_ne!(ga, gb);
    let source_a = source(&app, &a);
    let source_b = source(&app, &b);
    run(
        &mut app,
        Edit::Global {
            function: a.clone(),
            at: ga,
            size: 4,
            name: "SyntheticShared".into(),
            source: source_a,
        },
    );
    run(
        &mut app,
        Edit::GlobalInstance {
            function: b.clone(),
            at: gb,
            structure: "SyntheticShared".into(),
            name: "g_b".into(),
            count: 1,
            source: source_b,
        },
    );
    let scalar = |app: &App, function: &FunctionId, at, name: &str| Edit::GlobalVariable {
        function: function.clone(),
        at,
        size: 4,
        name: name.into(),
        ty: Some("int32_t".into()),
        source: source(app, function),
        structure: None,
    };
    let mut edits = reasons(&app, &a, true);
    edits.extend([
        Edit::Restructure {
            function: a.clone(),
            structure: "SyntheticShared".into(),
            change: StructureChange::Delete { instances: true },
        },
        scalar(&app, &a, ga, "g_a"),
    ]);
    let before = app.image_structures(app.revision(), &a).unwrap();
    let revision = app.revision();
    let found = issues(submit(&mut app, &a, edits.clone()));
    assert!(
        found
            .iter()
            .any(|i| matches!(i.item, SubmitItem::Choice { .. })
                && i.label.contains("g_b")
                && i.label.contains(&format!("{gb:#x}"))
                && i.why.contains("removed")
                && i.why.contains("not referenced")),
        "{found:?}"
    );
    assert_eq!(app.revision(), revision);
    assert_eq!(app.image_structures(revision, &a).unwrap(), before);
    // Control: B's global stays, but no longer instantiates the deleted type.
    let repair = scalar(&app, &b, gb, "g_b");
    run(&mut app, repair);
    let before = app.image_structures(app.revision(), &a).unwrap();
    let revision = app.revision();
    let history = app.history(revision).unwrap().undo.len();
    submit(&mut app, &a, edits).unwrap();
    assert_eq!(app.revision(), Revision(revision.0 + 1));
    assert_eq!(app.history(app.revision()).unwrap().undo.len(), history + 1);
    let after = app.image_structures(app.revision(), &a).unwrap();
    assert!(!after.structures.iter().any(|s| s.name == "SyntheticShared"));
    assert!(after.globals.iter().any(|g| g.at == gb && g.name == "g_b"));
    run(&mut app, Edit::Undo);
    assert_eq!(app.image_structures(app.revision(), &a).unwrap(), before);
    run(&mut app, Edit::Redo);
    assert_eq!(app.image_structures(app.revision(), &a).unwrap(), after);
}

#[test]
fn removing_an_unreferenced_entry_names_it_and_referenced_removal_is_the_control() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let owner = f("sceTinyLoneB");
    let function = f("sceTinyLoneA");
    let at = global_address(&app, &owner);
    let mut removal = Edit::GlobalVariable {
        function: owner.clone(),
        at,
        size: 4,
        name: "g_b".into(),
        ty: Some("int32_t".into()),
        source: source(&app, &owner),
        structure: None,
    };
    run(&mut app, removal.clone());
    let before = app.image_structures(app.revision(), &owner).unwrap();
    if let Edit::GlobalVariable {
        function: context,
        name,
        source: evidence,
        ..
    } = &mut removal
    {
        *context = function.clone();
        name.clear();
        *evidence = source(&app, &function);
    }
    let mut edits = reasons(&app, &function, true);
    edits.push(removal.clone());
    let revision = app.revision();
    let found = issues(submit(&mut app, &function, edits));
    assert!(
        found
            .iter()
            .any(|i| matches!(i.item, SubmitItem::Choice { .. })
                && i.label.contains("g_b")
                && i.why.contains("removed")
                && i.why.contains("not referenced")),
        "{found:?}"
    );
    assert_eq!(app.revision(), revision);
    assert_eq!(app.image_structures(revision, &owner).unwrap(), before);
    // Control: removing the same entry in its referencing function passes with its open reason.
    if let Edit::GlobalVariable {
        function,
        source: evidence,
        ..
    } = &mut removal
    {
        *function = owner.clone();
        *evidence = source(&app, &owner);
    }
    let mut edits = reasons(&app, &owner, true);
    edits.push(removal);
    edits.push(Edit::ReadingOpen {
        function: owner.clone(),
        item: format!("global:{at:#x}"),
        reason: Some("Needs a caller that shows the meaning".into()),
        source: source(&app, &owner),
    });
    submit(&mut app, &owner, edits).unwrap();
    assert!(!app
        .image_structures(app.revision(), &owner)
        .unwrap()
        .globals
        .iter()
        .any(|g| g.at == at));
}

/// Save only this test's synthetic project, returning the complete names/annotations documents.
fn saved_choices(app: &mut App, root: &std::path::Path) -> Vec<(String, Vec<u8>)> {
    let paths = [
        format!("names/{}.yaml", tiny::TINY),
        format!("annotations/ps4/11.00/{}.yaml", tiny::TINY),
    ];
    let repo = root.join(tiny::REPO);
    run(app, Edit::Save { confirmed: vec![] });
    // These sessions deliberately share synthetic files. Confirm the already reported disk
    // changes when saving the next session's independently computed result for comparison.
    if !app.unsaved(app.revision()).unwrap().files.is_empty() {
        run(
            app,
            Edit::Save {
                confirmed: paths.to_vec(),
            },
        );
    }
    assert!(app.unsaved(app.revision()).unwrap().files.is_empty());
    paths
        .into_iter()
        .map(|path| {
            let bytes = std::fs::read(repo.join(&path)).unwrap();
            (path, bytes)
        })
        .collect()
}

#[test]
fn sequential_local_types_accept_exact_trial_state_and_second_resolution_control_differs() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = internal();
    let good = complete_internal(&app);
    let Edit::Local(mut local) = good
        .iter()
        .find(|e| matches!(e, Edit::Local(_)))
        .unwrap()
        .clone()
    else {
        unreachable!()
    };
    local.ty = "int32_t".into();
    run(&mut app, Edit::Local(local.clone()));
    // Pin the original chosen type on disk so three independent sessions start identically.
    let _ = saved_choices(&mut app, &dir);
    let mut trial = tiny::open(&dir, &support::settings()).unwrap();
    let mut second_resolution = tiny::open(&dir, &support::settings()).unwrap();
    let before = app.customize_form(app.revision(), &local.local).unwrap();
    let mut edits = good;
    local.ty = "uint32_t".into();
    edits.push(Edit::Local(local.clone()));
    local.ty = "int32_t".into();
    edits.push(Edit::Local(local.clone()));
    // The trial's ordinary edit path resolves each edit against the preceding result.
    for edit in &edits {
        run(&mut trial, edit.clone());
    }
    let revision = app.revision();
    let history = app.history(revision).unwrap().undo.len();
    submit(&mut app, &function, edits.clone()).unwrap();
    assert_eq!(app.revision(), Revision(revision.0 + 1));
    assert_eq!(app.history(app.revision()).unwrap().undo.len(), history + 1);
    assert_eq!(
        app.customize_form(app.revision(), &local.local).unwrap().ty,
        "int32_t"
    );
    // One undo restores every accepted choice, even with pre-existing local annotations.
    run(&mut app, Edit::Undo);
    assert_eq!(
        app.customize_form(app.revision(), &local.local).unwrap(),
        before
    );
    assert!(app.unsaved(app.revision()).unwrap().files.is_empty());
    run(&mut app, Edit::Redo);
    let expected = saved_choices(&mut trial, &dir);
    assert_eq!(
        saved_choices(&mut app, &dir),
        expected,
        "all applied documents equal the sequential trial"
    );
    // Planted old acceptance path: resolving the whole batch against the original state
    // elides the restoring int32_t assignment. This must differ from the validated trial.
    run(&mut second_resolution, Edit::Batch { edits });
    assert_eq!(
        second_resolution
            .customize_form(second_resolution.revision(), &local.local)
            .unwrap()
            .ty,
        "uint32_t"
    );
    assert_ne!(saved_choices(&mut second_resolution, &dir), expected);
}

#[test]
fn unchanged_unreferenced_type_is_no_difference_with_changed_type_control() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = internal();
    let mut ty = Edit::ImageStructure {
        function: function.clone(),
        name: "SyntheticUnreferenced".into(),
        size: 8,
        source: source(&app, &function),
    };
    // A person's existing unrelated type is not owned by the submitted function.
    run(&mut app, ty.clone());
    let before = app.image_structures(app.revision(), &function).unwrap();
    let good = complete_internal(&app);
    let mut edits = good.clone();
    edits.push(ty.clone());
    // Reasserting the exact entry changes nothing there; target descriptions cannot refuse it.
    submit(&mut app, &function, edits).unwrap();
    run(&mut app, Edit::Undo);
    assert_eq!(
        app.image_structures(app.revision(), &function).unwrap(),
        before
    );
    // Control: the same request with a changed size now has an out-of-scope difference.
    if let Edit::ImageStructure { size, .. } = &mut ty {
        *size = 16;
    }
    let mut edits = good;
    edits.push(ty);
    let revision = app.revision();
    let found = issues(submit(&mut app, &function, edits));
    assert!(
        found
            .iter()
            .any(|i| matches!(i.item, SubmitItem::Choice { .. })
                && i.label.contains("SyntheticUnreferenced")
                && i.why.contains("changed")
                && i.why.contains("not referenced")),
        "{found:?}"
    );
    assert_eq!(app.revision(), revision);
    assert_eq!(app.image_structures(revision, &function).unwrap(), before);
}

#[test]
fn measured_field_submission_uses_the_binding_even_when_c_does_not_name_the_type() {
    let dir = project();
    let names = dir
        .join(tiny::REPO)
        .join(format!("names/{}.yaml", tiny::TINY));
    let original = std::fs::read_to_string(&names).unwrap();
    let function = f(tiny::TINY_LAYOUT_FUNCTION);
    // Both encodings go through the ordinary selected structure lookup.
    for list in [false, true] {
        let text = if list {
            original.replace(
                &format!("measured: \"{}\"", tiny::tiny_layout()),
                &format!("measured: [\"{}\"]", tiny::tiny_layout()),
            )
        } else {
            original.clone()
        };
        std::fs::write(&names, &text).unwrap();
        let mut app = tiny::open(&dir, &support::settings()).unwrap();
        assert!(!app
            .function_c(app.revision(), &function)
            .unwrap()
            .lines
            .iter()
            .flat_map(|l| &l.tokens)
            .any(|t| t.text.contains("TinyObject")));
        let mut edits = reasons(&app, &function, true);
        let mut field_source = source(&app, &function);
        if list {
            let data = global_address(&app, &f(tiny::TINY_OBJECT_READER));
            if let Source::ModelReading { at, insn, .. } = &mut field_source {
                *at = format!("{data:#x}");
                *insn = "synthetic mapped data".into();
            }
        }
        edits.push(Edit::Field {
            layout: tiny::tiny_layout(),
            index: 1,
            part: Part::Name,
            text: "synthetic_mode".into(),
            source: field_source,
        });
        submit(&mut app, &function, edits).unwrap();
        let layout = app.layout(app.revision(), &tiny::tiny_layout()).unwrap();
        assert_eq!(layout.fields[1].name, "synthetic_mode");
        run(&mut app, Edit::Undo);
        assert!(app.unsaved(app.revision()).unwrap().files.is_empty());
    }
}

#[test]
fn object_data_evidence_passes_with_unmapped_and_unrelated_evidence_controls() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = f(tiny::TINY_OBJECT_READER);
    let at = global_address(&app, &function);
    let mut data = source(&app, &function);
    if let Source::ModelReading {
        at: address, insn, ..
    } = &mut data
    {
        *address = format!("{at:#x}");
        *insn = "synthetic counter bytes".into();
    }
    let object = |source| Edit::Object {
        function: function.clone(),
        nid: atlas_shared::nid(tiny::TINY_OBJECT),
        library: None,
        name: "synthetic_counter".into(),
        ty: Some("int32_t".into()),
        structure: None,
        source,
    };
    // Control: data evidence must still name mapped bytes; code evidence must belong to scope.
    for broken in [
        {
            let mut broken = data.clone();
            if let Source::ModelReading { at, .. } = &mut broken {
                *at = "0xffffffffffffffff".into();
            }
            broken
        },
        source(&app, &internal()),
    ] {
        let mut edits = reasons(&app, &function, true);
        edits.push(object(broken.clone()));
        let revision = app.revision();
        let found = issues(submit(&mut app, &function, edits));
        assert!(
            found.iter().any(|i| i.source.as_ref() == Some(&broken)),
            "{found:?}"
        );
        assert_eq!(app.revision(), revision);
        assert!(app.unsaved(app.revision()).unwrap().files.is_empty());
    }
    let mut edits = reasons(&app, &function, true);
    edits.push(object(data));
    submit(&mut app, &function, edits).unwrap();
    assert!(app
        .function_c(app.revision(), &function)
        .unwrap()
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .any(|t| t.text.contains("synthetic_counter")));
    run(&mut app, Edit::Undo);
    assert!(app.unsaved(app.revision()).unwrap().files.is_empty());
}

#[test]
fn variant_first_field_submission_preserves_id_and_ready_with_default_first_and_ready_change_controls(
) {
    use serde_json::json;
    let dir = project();
    let path = dir
        .join(tiny::REPO)
        .join(format!("names/{}.yaml", tiny::TINY));
    let original = atlas_choices::names::read(&std::fs::read_to_string(&path).unwrap()).unwrap();
    // The inactive variant must still cover a real synthetic measurement for Save.
    let measured = dir.join(tiny::REPO).join("measured/ps4");
    let mut older = atlas_format::layout::read(&measured, tiny::TINY).unwrap();
    older["image"]["firmware"] = json!("1.00");
    // The older synthetic root retains fewer observations, so the opaque variant
    // covers different facts without inventing accesses absent from the binary.
    let accesses = older["structures"][tiny::tiny_layout()]["accesses"]
        .as_array_mut()
        .unwrap();
    let omitted = accesses.last().unwrap()["offset"].clone();
    accesses.retain(|access| access["offset"] != omitted);
    atlas_format::layout::write(
        &measured.join("firmware/1.00").join(tiny::TINY),
        &older,
        atlas_format::layout::Family::Library,
        &atlas_format::layout::unmeasured,
        None,
    )
    .unwrap();
    let old_store = dir.join("store/ps4/firmware/1.00/system/common/lib");
    std::fs::create_dir_all(&old_store).unwrap();
    std::fs::copy(
        dir.join("store/ps4/firmware/11.00/system/common/lib/libSceTiny.sprx"),
        old_store.join("libSceTiny.sprx"),
    )
    .unwrap();
    let function = f(tiny::TINY_LAYOUT_FUNCTION);
    for variant_first in [true, false] {
        let mut doc = original.clone();
        let mut default = doc["structures"][0].clone();
        default["ready"] = json!(true);
        assert!(default.get("id").is_some());
        let mut variant = default.clone();
        variant["when"] = json!({"firmware":["1.00"]});
        variant.as_object_mut().unwrap().remove("fields");
        variant["opaque"] = json!(true);
        let entries = if variant_first {
            vec![variant, default]
        } else {
            vec![default, variant]
        };
        let ids: Vec<_> = entries.iter().map(|entry| entry["id"].clone()).collect();
        doc.insert("structures".into(), json!(entries));
        std::fs::write(&path, atlas_choices::names::write(&doc, "")).unwrap();
        let mut app = tiny::open(&dir, &support::settings()).unwrap();
        let mut edits = reasons(&app, &function, true);
        edits.push(Edit::Field {
            layout: tiny::tiny_layout(),
            index: 1,
            part: Part::Name,
            text: "synthetic_mode".into(),
            source: source(&app, &function),
        });
        submit(&mut app, &function, edits).unwrap();
        assert_eq!(
            app.layout(app.revision(), &tiny::tiny_layout())
                .unwrap()
                .fields[1]
                .name,
            "synthetic_mode"
        );
        // A genuine change of ready still refuses and restores the accepted snapshot.
        let revision = app.revision();
        let ready = issues(submit(
            &mut app,
            &function,
            vec![Edit::StructureReady {
                ready: false,
                layout: tiny::tiny_layout(),
            }],
        ));
        assert!(
            ready.iter().any(|issue| issue.why.contains("ready")),
            "{ready:?}"
        );
        assert_eq!(app.revision(), revision);
        // The field edit is one undo; the document retains its original IDs.
        run(&mut app, Edit::Undo);
        assert!(app.unsaved(app.revision()).unwrap().files.is_empty());
        assert!(ids.iter().all(|id| id == &ids[0]));
    }
}

#[test]
fn model_name_styles_refuse_and_repaired_internal_local_and_parameter_batches_pass() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = internal();
    let complete = complete_internal(&app);
    for (kind, bad, good) in [
        ("internal function", "syntheticWorker", "synthetic_worker"),
        ("local", "syntheticValue", "synthetic_value"),
        ("parameter", "inputValue", "input_value"),
    ] {
        let change = |edits: &mut Vec<Edit>, name: &str| {
            for edit in edits {
                match edit {
                    Edit::Label { name: label, .. } if kind == "internal function" => {
                        *label = name.into()
                    }
                    Edit::Label {
                        prototype: Some(p), ..
                    } if kind == "parameter" => p.params[0].name = name.into(),
                    Edit::Local(local) if kind == "local" => {
                        local.name = name.into();
                        break;
                    }
                    _ => {}
                }
            }
        };
        let mut edits = complete.clone();
        change(&mut edits, bad);
        let revision = app.revision();
        let before = app.function_c(revision, &function).unwrap();
        let found = issues(submit(&mut app, &function, vec![Edit::Batch { edits }]));
        assert!(
            found
                .iter()
                .any(|issue| issue.label == format!("{kind} {bad}")
                    && issue.why.contains(&format!("snake_case; use {good}"))
                    && matches!(issue.item, SubmitItem::Choice { .. })
                    && matches!(issue.source, Some(Source::ModelReading { .. }))),
            "{found:?}"
        );
        assert_eq!(app.revision(), revision);
        assert_eq!(app.function_c(revision, &function).unwrap(), before);
        let mut edits = complete.clone();
        change(&mut edits, good);
        submit(&mut app, &function, vec![Edit::Batch { edits }]).unwrap();
        run(&mut app, Edit::Undo);
    }
}

#[test]
fn label_keeps_personal_camel_case_when_changing_prototype_with_rename_control() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = internal();
    let complete = complete_internal(&app);
    // A person's spelling remains valid when a model edits this function's other choices.
    let mut personal = complete.clone();
    for edit in &mut personal {
        if let Edit::Label {
            name,
            source: cited,
            ..
        } = edit
        {
            *name = "personalWorker".into();
            let Source::ModelReading { image, at, .. } = cited.clone() else {
                unreachable!()
            };
            *cited = Source::Reading {
                corpus: None,
                image,
                at,
            };
        }
    }
    run(&mut app, Edit::Batch { edits: personal });
    let mut remaining = complete[1..].to_vec();
    let Edit::Local(local) = &mut remaining[0] else {
        unreachable!()
    };
    local.name.push_str("_control");
    submit(&mut app, &function, remaining).unwrap();
    assert_eq!(
        app.internal(app.revision(), &function)
            .unwrap()
            .name
            .as_deref(),
        Some("personalWorker")
    );
    let mut label = complete[0].clone();
    let Edit::Label {
        name,
        prototype: Some(prototype),
        ..
    } = &mut label
    else {
        unreachable!()
    };
    *name = "newModelWorker".into();
    prototype.returns = "uint32_t".into();
    let revision = app.revision();
    let before = app.internal(revision, &function).unwrap();
    let found = issues(submit(&mut app, &function, vec![label.clone()]));
    assert!(
        found
            .iter()
            .any(|issue| issue.label == "internal function newModelWorker"
                && issue.why.contains("snake_case; use new_model_worker")),
        "{found:?}"
    );
    assert_eq!(app.revision(), revision);
    assert_eq!(app.internal(revision, &function).unwrap(), before);

    let Edit::Label { name, .. } = &mut label else {
        unreachable!()
    };
    *name = "personalWorker".into();
    submit(&mut app, &function, vec![label]).unwrap();
    let after = app.internal(app.revision(), &function).unwrap();
    assert_eq!(after.name.as_deref(), Some("personalWorker"));
    assert_eq!(after.prototype.as_ref().unwrap().returns, "uint32_t");
    run(&mut app, Edit::Undo);
    assert_eq!(app.internal(app.revision(), &function).unwrap(), before);
    run(&mut app, Edit::Redo);
    let saved = saved_choices(&mut app, &dir);
    let (_, bytes) = saved
        .iter()
        .find(|(path, _)| path.starts_with("annotations/"))
        .unwrap();
    let doc = atlas_choices::annotations::read(std::str::from_utf8(bytes).unwrap()).unwrap();
    let entry = doc["functions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["address"] == "0x600")
        .unwrap();
    // Label re-cites both parts as the model, including its unchanged keep of the name.
    for part in ["name", "prototype"] {
        let cited = entry["sources"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| {
                s["for"]
                    .as_array()
                    .unwrap()
                    .contains(&serde_json::json!(part))
            })
            .unwrap();
        assert_eq!(cited["kind"], "model-reading");
        assert_eq!(cited["model"], "synthetic/model");
    }
}

#[test]
fn model_global_and_structure_names_refuse_with_repaired_submission_controls() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    for structure in [false, true] {
        let function = if structure {
            internal()
        } else {
            f(tiny::TINY_NO_ARGUMENTS)
        };
        let (bad, good, rule) = if structure {
            (
                "synthetic_context",
                "SceSyntheticContext",
                "SceXxx PascalCase",
            )
        } else {
            ("g_syntheticState", "g_synthetic_state", "g_snake_case")
        };
        let build = |name: &str| {
            let mut edits = reasons(&app, &function, !structure);
            let cited = source(&app, &function);
            if structure {
                edits.push(Edit::ImageStructure {
                    function: function.clone(),
                    name: name.into(),
                    size: 8,
                    source: cited.clone(),
                });
                let local = complete_internal(&app)
                    .into_iter()
                    .find_map(|e| {
                        if let Edit::Local(mut l) = e {
                            l.ty = format!("struct {name} *");
                            Some(Edit::Local(l))
                        } else {
                            None
                        }
                    })
                    .unwrap();
                edits.push(local);
            } else {
                edits.push(Edit::GlobalVariable {
                    function: function.clone(),
                    at: global_address(&app, &function),
                    size: 4,
                    name: name.into(),
                    ty: Some("int32_t".into()),
                    source: cited,
                    structure: None,
                });
            }
            edits
        };
        let edits = build(bad);
        let repaired = build(good);
        let revision = app.revision();
        let found = issues(submit(&mut app, &function, edits));
        assert!(
            found.iter().any(|i| i.why.contains(bad)
                && i.why.contains(rule)
                && i.why.contains(&format!("use {good}"))),
            "{found:?}"
        );
        assert_eq!(app.revision(), revision);
        submit(&mut app, &function, repaired).unwrap();
        run(&mut app, Edit::Undo);
    }
}

#[test]
fn public_parameters_and_structures_use_their_own_model_sources_with_repaired_controls() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = f(tiny::TINY_LAYOUT_FUNCTION);
    let cited = source(&app, &function);
    // Keep the baseline persistable while testing parameter and structure provenance.
    run(
        &mut app,
        Edit::Batch {
            edits: vec![
                Edit::FunctionName {
                    function: function.clone(),
                    name: tiny::TINY_LAYOUT_FUNCTION.into(),
                },
                Edit::Arity {
                    function: function.clone(),
                    arity: 1,
                    source: cited.clone(),
                    also: vec![],
                },
                Edit::Returns {
                    function: function.clone(),
                    ty: "int32_t".into(),
                    source: cited.clone(),
                    also: vec![],
                },
                Edit::Param {
                    function: function.clone(),
                    index: 0,
                    part: Part::Type,
                    text: "void *".into(),
                    source: cited,
                    also: vec![],
                },
            ],
        },
    );
    for structure in [false, true] {
        let (bad, good, rule) = if structure {
            (
                "synthetic_object",
                "SceSyntheticObject",
                "SceXxx PascalCase",
            )
        } else {
            ("inputValue", "input_value", "snake_case")
        };
        let build = |name: &str| {
            let mut edits = reasons(&app, &function, true);
            let cited = source(&app, &function);
            edits.push(if structure {
                Edit::Structure {
                    layout: tiny::tiny_layout(),
                    name: name.into(),
                    source: cited,
                }
            } else {
                Edit::Param {
                    function: function.clone(),
                    index: 0,
                    part: Part::Name,
                    text: name.into(),
                    source: cited,
                    also: vec![],
                }
            });
            edits
        };
        let edits = build(bad);
        let repaired = build(good);
        let revision = app.revision();
        let found = issues(submit(&mut app, &function, edits));
        assert!(
            found.iter().any(|i| i.why.contains(bad)
                && i.why.contains(rule)
                && i.why.contains(&format!("use {good}"))
                && i.source.is_some()),
            "{found:?}"
        );
        assert_eq!(app.revision(), revision);
        let repaired = of_the_resulting_c(&app, &function, repaired);
        submit(&mut app, &function, repaired).unwrap();
        run(&mut app, Edit::Undo);
    }
    // A layout is of its accesses, wherever the calls lead to them: a function that this one does
    // not call is evidence of its fields, and of nothing else that is said of this one.
    let elsewhere = source(&app, &internal());
    let mut edits = reasons(&app, &function, true);
    edits.push(Edit::Structure {
        layout: tiny::tiny_layout(),
        name: "SceSyntheticObject".into(),
        source: elsewhere.clone(),
    });
    let edits = of_the_resulting_c(&app, &function, edits);
    submit(&mut app, &function, edits).unwrap();
    run(&mut app, Edit::Undo);
    let mut edits = reasons(&app, &function, true);
    edits.push(Edit::Param {
        function: function.clone(),
        index: 0,
        part: Part::Name,
        text: "input_value".into(),
        source: elsewhere,
        also: vec![],
    });
    let refused = format!("{:?}", submit(&mut app, &function, edits));
    assert!(refused.contains("and its direct callees"), "{refused}");
}

fn project_files(
    root: &std::path::Path,
) -> std::collections::BTreeMap<std::path::PathBuf, Vec<u8>> {
    fn walk(
        root: &std::path::Path,
        at: &std::path::Path,
        files: &mut std::collections::BTreeMap<std::path::PathBuf, Vec<u8>>,
    ) {
        for entry in std::fs::read_dir(at).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_dir() {
                walk(root, &entry.path(), files);
            } else if entry.file_type().unwrap().is_file() {
                files.insert(
                    entry.path().strip_prefix(root).unwrap().to_path_buf(),
                    std::fs::read(entry.path()).unwrap(),
                );
            }
        }
    }
    let mut files = std::collections::BTreeMap::new();
    walk(root, root, &mut files);
    files
}

#[test]
fn dry_run_previews_prototype_locals_and_same_gate_with_real_submit_and_save_controls() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = internal();
    // A pending owner edit must survive both accepted and refused previews.
    let mut existing = complete_internal(&app).remove(0);
    let Edit::Label {
        name,
        prototype,
        description,
        ..
    } = &mut existing
    else {
        unreachable!()
    };
    *name = "existing_worker".into();
    *prototype = None;
    *description = None;
    run(&mut app, existing);
    let at = app.revision();
    let original_c = app.function_c(at, &function).unwrap();
    let original_reading = app.reading(at, &function).unwrap();
    let history = app.history(at).unwrap();
    let files = project_files(&dir.join(tiny::REPO));
    let mut label = complete_internal(&app).remove(0);
    let Edit::Label {
        prototype: Some(prototype),
        ..
    } = &mut label
    else {
        unreachable!()
    };
    prototype.returns = "int64_t".into();
    prototype.params.push(Param {
        name: "context".into(),
        ty: "void *".into(),
    });
    let mut submission = SubmitFunction {
        against: at,
        function: function.clone(),
        model: "synthetic/model".into(),
        batch: Edit::Batch { edits: vec![label] },
    };
    let decompiled = app.built().1;
    let preview = app.preview_submit_function(submission.clone()).unwrap();
    let preview_decompilations = app.built().1 - decompiled;
    assert!(
        preview_decompilations > 0,
        "the prototype change must recompile its C"
    );
    let keys = |reading: &Reading| {
        reading
            .items
            .iter()
            .map(|i| i.key.clone())
            .collect::<Vec<_>>()
    };
    assert_ne!(
        keys(&preview.reading),
        keys(&original_reading),
        "prototype control must produce different reading keys"
    );
    assert!(
        preview.reading.items.iter().any(|item| !item.settled()
            && !original_reading.items.iter().any(|old| old.key == item.key)),
        "the changed return prototype must introduce an open generated local, not only named parameters"
    );
    assert!(preview.reading.items.iter().any(|i| i.label == "input"));
    assert!(
        !original_reading.items.iter().any(|i| i.label == "input"),
        "the parameter was unnamed before the prototype"
    );
    assert!(
        preview.c.contains("input") && preview.c.contains("context"),
        "{}",
        preview.c
    );
    let decompiled = app.built().1;
    assert_eq!(
        app.submit_function(submission.clone()).unwrap_err(),
        preview.refusal.clone().unwrap(),
        "refused dry run is the real gate's exact structured refusal"
    );
    assert_eq!(
        app.built().1 - decompiled,
        preview_decompilations,
        "returning preview C must add no decompilation to the ordinary gate"
    );
    assert_eq!(app.revision(), at);
    assert_eq!(app.history(at).unwrap(), history);
    assert_eq!(app.function_c(at, &function).unwrap(), original_c);
    assert_eq!(app.reading(at, &function).unwrap(), original_reading);
    assert_eq!(project_files(&dir.join(tiny::REPO)), files);

    // Repair against the pending reading, including keys unavailable before the prototype.
    let source = source(&app, &function);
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
                source: source.clone(),
            }),
    );
    let accepted = app.preview_submit_function(submission.clone()).unwrap();
    assert!(accepted.refusal.is_none(), "{:?}", accepted.refusal);
    assert_eq!(keys(&accepted.reading), keys(&preview.reading));
    assert_eq!(app.revision(), at);
    assert_eq!(app.function_c(at, &function).unwrap(), original_c);
    assert_eq!(app.reading(at, &function).unwrap(), original_reading);
    assert_eq!(app.history(at).unwrap(), history);
    assert_eq!(project_files(&dir.join(tiny::REPO)), files);
    // Control: a real submission adopts the same pending C/reading and advances history.
    app.submit_function(submission).unwrap();
    assert_eq!(app.revision(), Revision(at.0 + 1));
    assert_eq!(
        app.reading(app.revision(), &function).unwrap(),
        accepted.reading
    );
    let c = app.function_c(app.revision(), &function).unwrap();
    assert_eq!(
        atlas_app::api::code::model_c(&app, app.revision(), &c).unwrap(),
        accepted.c
    );
    assert_eq!(
        project_files(&dir.join(tiny::REPO)),
        files,
        "gate acceptance itself does not save"
    );
    run(&mut app, Edit::Save { confirmed: vec![] });
    assert_ne!(
        project_files(&dir.join(tiny::REPO)),
        files,
        "control: real Save must change working files"
    );
}

#[test]
fn shared_tail_model_evidence_passes_submit_with_address_image_and_quote_controls() {
    let root = atlas_testkit::temp::TempDir::new().unwrap();
    let base = atlas_testkit::sce::build_copy_as(
        &root.join("base"),
        &[
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
            "-DTINY_OUTSIDE_CODE",
        ],
        &["fnNoArgs"],
        tiny::TINY,
    )
    .unwrap();
    let alternate = atlas_testkit::sce::build_copy_as(
        &root.join("alternate"),
        &[
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
            "-DTINY_SDK_REACH",
        ],
        &["fnBumps"],
        tiny::TINY,
    )
    .unwrap();
    let (stub, _) = tiny::outside_stub(&base).unwrap();
    let fixture = tiny::image_reads(&root, &base, &alternate, &support::settings()).unwrap();
    let mut app = fixture.app;
    let function = fixture.base;
    let listing = app
        .assembly_range(
            app.revision(),
            &AssemblyRange {
                library: tiny::TINY.into(),
                image: None,
                address: stub,
                count: Some(1),
                end: None,
            },
        )
        .unwrap();
    let source = Source::ModelReading {
        model: "synthetic/model".into(),
        image: listing.image,
        at: format!("{stub:#x}"),
        insn: listing.lines[0].instruction.clone(),
    };
    let at = app.revision();
    let mut edits = reasons(&app, &function, true);
    assert!(!edits.is_empty());
    for edit in &mut edits {
        let Edit::ReadingOpen {
            source: replace, ..
        } = edit
        else {
            unreachable!()
        };
        *replace = source.clone();
    }
    let good = SubmitFunction {
        against: at,
        function: function.clone(),
        model: "synthetic/model".into(),
        batch: Edit::Batch { edits },
    };
    assert!(app
        .preview_submit_function(good.clone())
        .unwrap()
        .refusal
        .is_none());
    for broken in ["interior", "outside", "image", "quote"] {
        let mut bad = good.clone();
        let Edit::Batch { edits } = &mut bad.batch else {
            unreachable!()
        };
        let Edit::ReadingOpen {
            source:
                Source::ModelReading {
                    image,
                    at: address,
                    insn,
                    ..
                },
            ..
        } = &mut edits[0]
        else {
            unreachable!()
        };
        match broken {
            "interior" => *address = format!("{:#x}", stub + 1),
            "outside" => *address = format!("{:#x}", u64::MAX),
            "image" => *image = "libSceTiny_sys.sprx".into(),
            _ => *insn = "mov eax, 1".into(),
        }
        let preview = app.preview_submit_function(bad.clone()).unwrap();
        let refused = app.submit_function(bad).expect_err(broken);
        assert_eq!(preview.refusal, Some(refused), "{broken}");
        assert_eq!(app.revision(), at);
        assert!(app.unsaved(at).unwrap().files.is_empty());
    }
    assert!(app.submit_function(good).is_ok());
    assert_ne!(app.revision(), at);
}

/// ATL-107.66: a submission may cite the function a conditional jump of its subject leads to, and
/// neither the one that function alone calls nor the one jumped into the middle of.
#[test]
fn conditional_tail_evidence_passes_submit_with_transitive_and_middle_controls() {
    let own = "sceTinyConditionalTail";
    let root = atlas_testkit::temp::TempDir::new().unwrap();
    let flags = ["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"];
    let build = |dir: &str, flag, also: &[&str]| {
        let flags: Vec<_> = flags.into_iter().chain([flag]).collect();
        atlas_testkit::sce::build_copy_as(&root.join(dir), &flags, also, tiny::TINY).unwrap()
    };
    let base = build("base", "-DTINY_CONDITIONAL_TAIL", &["fnNoArgs", own]);
    let alternate = build("alternate", "-DTINY_SDK_REACH", &["fnBumps"]);
    let image = atlas_image::image::Image::read(std::fs::read(&base).unwrap()).unwrap();
    let app = tiny::image_reads(&root, &base, &alternate, &support::settings())
        .unwrap()
        .app;
    let nid = atlas_shared::nid(own);
    let function = FunctionId::base(tiny::TINY, nid.clone());
    let jumps = |lines: Vec<atlas_decomp::listing::Line>| -> Vec<_> {
        lines.into_iter().filter_map(|l| l.jump).collect()
    };
    use atlas_decomp::listing::{list_export, list_range, Jump};
    let led = jumps(list_export(&image, &nid, &Default::default()).unwrap());
    let [_, Jump::Function {
        address: callee,
        end,
        ..
    }, Jump::Address(middle), _] = led[..]
    else {
        panic!("inside, a start, a middle, its own start: {led:?}")
    };
    let led = jumps(list_range(&image, callee, end, &Default::default()).unwrap());
    let [Jump::Function {
        address: second, ..
    }] = led[..]
    else {
        panic!("the callee calls one function: {led:?}")
    };
    // The callee's one caller is the conditional jump: its card, the list, its Name dialog and its
    // call sites count it alike. Controls: the function called once, and the one never reached at
    // its start, only jumped into.
    let third = image
        .unexported_starts()
        .filter(|at| *at <= middle)
        .max()
        .unwrap();
    assert_ne!(third, middle);
    let at = app.revision();
    let list = app
        .function_list(
            at,
            &ListQuery {
                view: ListView::Internal,
                ..ListQuery::of(tiny::TINY)
            },
        )
        .unwrap();
    for (address, sites) in [(callee, 1), (second, 1), (third, 0)] {
        let id = FunctionId::base(tiny::TINY, format!("fn_{address:x}"));
        let direct = app.summary(at, &id).unwrap().direct;
        if sites == 0 {
            assert_eq!(direct, Some(DirectCalls::NotCalled { passed: 0 }));
        } else {
            assert_eq!(direct, Some(DirectCalls::Called { sites }));
        }
        let mut rows = list.groups.iter().flat_map(|g| &g.rows);
        let row = rows.find(|r| r.function == id).unwrap();
        assert_eq!(row.callers, Some(sites));
        assert_eq!(app.internal(at, &id).unwrap().callers, sites);
    }
    for (address, accepted) in [(callee, true), (second, false), (middle, false)] {
        let listing = app
            .assembly_range(
                app.revision(),
                &AssemblyRange {
                    library: tiny::TINY.into(),
                    image: None,
                    address,
                    count: Some(1),
                    end: None,
                },
            )
            .unwrap();
        let mut edits = reasons(&app, &function, true);
        assert!(!edits.is_empty());
        for edit in &mut edits {
            let Edit::ReadingOpen { source, .. } = edit else {
                unreachable!()
            };
            *source = Source::ModelReading {
                model: "synthetic/model".into(),
                image: listing.image.clone(),
                at: format!("{address:#x}"),
                insn: listing.lines[0].instruction.clone(),
            };
        }
        let preview = app
            .preview_submit_function(SubmitFunction {
                against: app.revision(),
                function: function.clone(),
                model: "synthetic/model".into(),
                batch: Edit::Batch { edits },
            })
            .unwrap();
        assert_eq!(
            preview.refusal.is_none(),
            accepted,
            "{address:#x}: {:?}",
            preview.refusal
        );
        if !accepted {
            let why = format!("{:?}", preview.refusal);
            assert!(why.contains("and its direct callees"), "{why}");
        }
    }
}
