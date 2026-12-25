//! The second pass uses committed synthetic data and the ordinary gate/commit/review path.
use super::documentation::public_target;
use super::*;
use crate::describe::{doc, Pass};

pub(super) fn first_pass(f: &Fixture) -> (Scope, ReviewFunctionId, Value, PathBuf) {
    let (scope, id, answer) = public_target(f);
    let (report, _, paths) = execute(f, &scope, &[(id.clone(), answer.clone())], None, false);
    assert_eq!(report.accepted.len(), 1, "{report:#?}");
    (scope, id, answer, paths[0].clone())
}

pub(super) fn merge(f: &Fixture) {
    git_at(
        &f.dir.path().join(tiny::REPO),
        &["merge", "--ff-only", "models/scripted-1"],
    );
}

pub(super) fn snapshot(f: &Fixture, id: &ReviewFunctionId) -> (Reference, App) {
    let reference = Reference::read(&f.dir.path().join(tiny::REPO), "fixture-base").unwrap();
    let app = f.app_at(&reference.path, id, 800).unwrap();
    (reference, app)
}

pub(super) fn answer(source: &App, id: &ReviewFunctionId, first: &Value) -> Value {
    let context = crate::describe::context(source, &id.function).unwrap();
    let insns = crate::describe::instructions(&context.assembly);
    let (&address, instruction) = insns.iter().next().unwrap();
    let choice = |value: &str| json!({"value":value,"confidence":0.8,"evidence":[{"address":address,"instruction":instruction}]});
    json!({"description":choice("Performs the synthetic operation."),
        "parameters":first["parameters"].as_array().unwrap().iter().map(|p| json!({"position":p["position"],"description":choice("Synthetic input.")})).collect::<Vec<_>>(),
        "errors":[],
        "open_items":[{"item":"step:errors","reason":choice("The code does not establish error meanings.")},
            {"item":"step:see_also","reason":choice("The code does not establish related pages.")}]})
}

pub(super) fn run_doc(
    f: &Fixture,
    reference: &Reference,
    source: &App,
    scope: &Scope,
    transport: &dyn Transport,
    tool: bool,
) -> (Report, Vec<PathBuf>) {
    run_doc_within(f, reference, source, scope, transport, tool, None)
}

pub(super) fn run_doc_within(
    f: &Fixture,
    reference: &Reference,
    source: &App,
    scope: &Scope,
    transport: &dyn Transport,
    tool: bool,
    limit: Option<usize>,
) -> (Report, Vec<PathBuf>) {
    let publication = RefCell::new(Publication::default());
    let mut paths = Vec::new();
    let mut open = |id: &ReviewFunctionId, serial: usize, model: &str| {
        let destination = f.dir.path().join(format!("doc-{serial}"));
        let batch = Batch::create_at(
            &f.dir.path().join(tiny::REPO),
            &destination,
            Config {
                model: model.into(),
                author_email: "model@example.invalid".into(),
                branch: format!("models/doc-{serial}"),
                base: "fixture-base".into(),
                library: id.function.library.clone(),
                functions_per_batch: 50.try_into().unwrap(),
            },
            Some(&reference.commit),
        )?;
        let app = f.app_at(batch.worktree(), id, serial + 900)?;
        paths.push(destination);
        Ok(Session { app, batch })
    };
    let mut report = Report {
        model: "synthetic/model".into(),
        ..Default::default()
    };
    drive(
        source,
        scope,
        limit,
        1.try_into().unwrap(),
        &mut Services {
            pass: Pass::Doc,
            transport,
            escalation_models: vec![],
            confidence_threshold: if tool { 0.9 } else { 0.0 },
            escalation: tool.then(|| super::tools::config(true, 4, 1)),
            open: &mut open,
            publisher: &mut Publishing(&publication),
            prs: &mut Prs(&publication),
        },
        &mut report,
        &mut Io {
            out: &mut Vec::new(),
            err: &mut Vec::new(),
        },
    )
    .unwrap();
    (report, paths)
}

pub(super) fn scripted(id: &ReviewFunctionId, answer: Value) -> Scripted {
    Scripted {
        answers: BTreeMap::from([(id.function.clone(), answer)]),
        requests: RefCell::new(vec![]),
        reuse: false,
    }
}

fn assert_review(f: &Fixture, id: &ReviewFunctionId, path: &Path) {
    use atlas_api::{Job, JobState, StartJob};
    let mut reviewer = f.app_at(&f.dir.path().join(tiny::REPO), id, 999).unwrap();
    let started = reviewer
        .start_job(StartJob {
            against: reviewer.revision(),
            job: Job::Review {
                pr: git_at(path, &["branch", "--show-current"]),
            },
        })
        .unwrap();
    let since = std::time::Instant::now();
    loop {
        let progress = started.watch.progress();
        if progress.state.ended() {
            assert!(
                matches!(progress.state, JobState::Succeeded { .. }),
                "{progress:?}"
            );
            break;
        }
        assert!(since.elapsed().as_secs() < 600);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    reviewer.finish_job(started.id).unwrap();
    let functions = reviewer.review_functions(reviewer.revision()).unwrap();
    assert_eq!(functions.len(), 1);
    assert_eq!(functions[0].id, *id);
    assert!(functions[0].model_run.is_some());
    let review = reviewer.review(reviewer.revision()).unwrap();
    assert!(serde_json::to_string(&review)
        .unwrap()
        .contains("Performs the synthetic operation."));
}

#[test]
fn doc_pass_requires_merged_reference_with_dirty_tree_and_merge_controls() {
    let f = Fixture::new();
    let (scope, id, first, model) = first_pass(&f);
    // Even copying every accepted model file into the source working tree is not acceptance.
    let root = f.dir.path().join(tiny::REPO);
    for file in git_at(&model, &["diff", "--name-only", "fixture-base..HEAD"]).lines() {
        std::fs::create_dir_all(root.join(file).parent().unwrap()).unwrap();
        std::fs::copy(model.join(file), root.join(file)).unwrap();
    }
    let (reference, source) = snapshot(&f, &id);
    let mut report = Report::default();
    assert!(documentation_queue(&source, &scope, &mut report)
        .unwrap()
        .is_empty());
    assert_eq!(report.skipped.len(), 1);
    assert!(report.skipped[0].reason.contains("accepted reference"));
    // A project opened from the model worktree has that model commit at HEAD.
    // Resolving HEAD instead of the accepted branch would incorrectly select it.
    let model_reference = Reference::read(&model, "fixture-base").unwrap();
    let model_source = f.app_at(&model_reference.path, &id, 801).unwrap();
    assert!(
        documentation_queue(&model_source, &scope, &mut Report::default())
            .unwrap()
            .is_empty()
    );
    // Restore only the synthetic files copied above, then merge that exact model commit.
    git_at(&root, &["restore", "."]);
    merge(&f);
    let (accepted, source) = snapshot(&f, &id);
    assert_ne!(reference.commit, accepted.commit);
    let good = answer(&source, &id, &first);
    let transport = scripted(&id, good);
    let (report, paths) = run_doc(&f, &accepted, &source, &scope, &transport, false);
    assert_eq!(report.accepted.len(), 1, "{report:#?}");
    let saved = f.app_at(&paths[0], &id, 1001).unwrap();
    let steps = saved.steps(saved.revision(), &id.function).unwrap();
    assert_eq!(
        steps.steps.iter().find(|s| s.kind == "doc").unwrap().state,
        atlas_api::StepState::Done
    );
    assert!(!git_at(&paths[0], &["show", "--format=", "HEAD"]).contains("ready: true"));
    assert_eq!(
        git_at(&paths[0], &["rev-list", "--count", "fixture-base..HEAD"]),
        "1"
    );
    assert!(
        git_at(&paths[0], &["show", "-s", "--format=%B", "HEAD"]).contains("Atlas-Model-Run-v1:")
    );
    assert!(git_at(&paths[0], &["show", "--format=", "HEAD"]).contains("model-reading"));
    assert_eq!(report.pull_requests.len(), 1);
    let request = &transport.requests.borrow()[0];
    let sent: Value = serde_json::from_str(
        request["messages"][1]["content"]
            .as_str()
            .unwrap()
            .strip_prefix("FUNCTION_CONTEXT\n")
            .unwrap(),
    )
    .unwrap();
    assert!(sent["declaration"].to_string().contains(tiny::TINY_LONE));
    assert!(sent["c"].as_str().is_some_and(|v| !v.is_empty()));
    assert!(sent["assembly"].as_str().is_some_and(|v| v.contains("0x")));
    assert_review(&f, &id, &paths[0]);
}

fn set_reason(f: &Fixture, id: &ReviewFunctionId, kind: &str, reason: &str) {
    let root = f.dir.path().join(tiny::REPO);
    let mut app = f.app_at(&root, id, 2000).unwrap();
    let context = crate::describe::context(&app, &id.function).unwrap();
    let insns = crate::describe::instructions(&context.assembly);
    let (&at, _) = insns.iter().next().unwrap();
    app.command(atlas_api::Command {
        against: app.revision(),
        edit: atlas_api::Edit::ReadingOpen {
            function: id.function.clone(),
            item: format!("step:{kind}"),
            reason: Some(reason.into()),
            source: atlas_api::Source::Reading {
                image: context.c.image.unwrap(),
                at: format!("{at:#x}"),
                corpus: None,
            },
        },
    })
    .unwrap();
    app.command(atlas_api::Command {
        against: app.revision(),
        edit: atlas_api::Edit::Save { confirmed: vec![] },
    })
    .unwrap();
    git_at(&root, &["add", "."]);
    git_at(&root, &["commit", "-m", "A person's documentation reason"]);
}

#[test]
fn doc_pass_preserves_a_persons_step_with_deferred_reason_control() {
    for deferred in [false, true] {
        let f = Fixture::new();
        let (scope, id, first, _) = first_pass(&f);
        merge(&f);
        set_reason(
            &f,
            &id,
            "doc",
            if deferred {
                "documentation pass"
            } else {
                "Needs a hardware observation"
            },
        );
        let (reference, source) = snapshot(&f, &id);
        let mut good = answer(&source, &id, &first);
        if !deferred {
            // Other deferred steps can be written, but this person's description stays open.
            good.as_object_mut().unwrap().remove("description");
            good["parameters"] = json!([]);
        }
        let transport = scripted(&id, good);
        let (report, paths) = run_doc(&f, &reference, &source, &scope, &transport, false);
        assert_eq!(report.accepted.len(), 1, "{report:#?}");
        let saved = f.app_at(&paths[0], &id, 1001).unwrap();
        let steps = saved.steps(saved.revision(), &id.function).unwrap();
        let description = steps.steps.iter().find(|s| s.kind == "doc").unwrap();
        assert_eq!(description.state == atlas_api::StepState::Done, deferred);
        if !deferred {
            assert!(description
                .notes
                .contains(&atlas_api::words::left_open("Needs a hardware observation")));
        }
        let diff = git_at(&paths[0], &["show", "--format=", "HEAD"]);
        let changed: String = diff
            .lines()
            .filter(|line| line.starts_with('+') || line.starts_with('-'))
            .collect();
        assert!(!changed.contains("Needs a hardware observation"));
        assert_eq!(
            changed.contains("Performs the synthetic operation."),
            deferred
        );
    }
}

#[test]
fn doc_pass_name_edits_are_refused_on_both_rungs_with_documentation_only_controls() {
    for tools in [false, true] {
        for rename in [false, true] {
            let f = Fixture::new();
            let (scope, id, first, _) = first_pass(&f);
            merge(&f);
            let (reference, source) = snapshot(&f, &id);
            let mut good = answer(&source, &id, &first);
            if !tools {
                if rename {
                    good["name"] = first["name"].clone();
                }
                let (report, _) =
                    run_doc(&f, &reference, &source, &scope, &scripted(&id, good), false);
                assert_eq!(report.accepted.len(), usize::from(!rename), "{report:#?}");
                assert_eq!(report.refused.len(), usize::from(rename));
            } else {
                let mut context = crate::describe::context(&source, &id.function).unwrap();
                context.documentation_items = Some(
                    doc::items(&source.steps(source.revision(), &id.function).unwrap().steps)
                        .unwrap(),
                );
                let proposal = doc::convert(
                    doc::parse(
                        &good.to_string(),
                        &crate::describe::instructions(&context.assembly),
                    )
                    .unwrap(),
                    &context,
                    "synthetic/escalation",
                )
                .unwrap();
                let mut batch = serde_json::to_value(proposal.batch).unwrap();
                if rename {
                    batch["edits"].as_array_mut().unwrap().push(json!({"edit":"batch","edits":[{"edit":"function_name","function":id.function,"name":tiny::TINY_LONE}]}));
                }
                let call = json!({"id":"doc-submit", "type":"function","function":{"name":"submit_function","arguments":json!({"library":id.function.library,"function":id.function.function,"model":"synthetic/escalation","batch":batch}).to_string()}});
                let transport = Turns::new(vec![
                    super::tools::typed(&good),
                    super::tools::calls(vec![call]),
                ]);
                let (report, _) = run_doc(&f, &reference, &source, &scope, &transport, true);
                assert_eq!(report.accepted.len(), usize::from(!rename), "{report:#?}");
                if rename {
                    assert_eq!(
                        report.functions[0].rungs[1].tool_outcome.as_ref().unwrap()["refused"][0]
                            ["error"]["message"],
                        doc::REFUSAL
                    );
                }
            }
        }
    }
}

struct Turns(RefCell<std::collections::VecDeque<Value>>);
impl Turns {
    fn new(responses: Vec<Value>) -> Self {
        Self(RefCell::new(responses.into()))
    }
}
impl Transport for Turns {
    fn complete(&self, _: &Value) -> Result<String, crate::describe::transport::Failure> {
        Ok(self
            .0
            .borrow_mut()
            .pop_front()
            .expect("script exhausted")
            .to_string())
    }
}

#[test]
fn doc_pass_typed_checks_stored_reasons_with_distinct_reason_controls() {
    stored_reasons(false);
}

#[test]
fn doc_pass_tool_checks_stored_reasons_with_distinct_reason_controls() {
    stored_reasons(true);
}

fn stored_reasons(tools: bool) {
    for (reason, stored, accepted) in [
        ("documentation pass", "documentation pass", false),
        ("documentation pass ", "documentation pass", false),
        (
            " \tdocumentation pass\r\n\u{2003}",
            "documentation pass",
            false,
        ),
        (" Documentation pass ", "Documentation pass", true),
        (" documentation  pass ", "documentation  pass", true),
        (" documentation\tpass ", "documentation\tpass", true),
        (
            " More evidence is needed. ",
            "More evidence is needed.",
            true,
        ),
    ] {
        let f = Fixture::new();
        let (scope, id, first, _) = first_pass(&f);
        merge(&f);
        let (reference, source) = snapshot(&f, &id);
        let good = answer(&source, &id, &first);
        let (report, paths) = if tools {
            let mut context = crate::describe::context(&source, &id.function).unwrap();
            context.documentation_items = Some(
                doc::items(&source.steps(source.revision(), &id.function).unwrap().steps).unwrap(),
            );
            // Convert an allowed control first, then supply the changed reason directly
            // as native tool JSON, so the typed converter cannot hide a tool-policy bug.
            let proposal = doc::convert(
                doc::parse(
                    &good.to_string(),
                    &crate::describe::instructions(&context.assembly),
                )
                .unwrap(),
                &context,
                "synthetic/escalation",
            )
            .unwrap();
            let mut batch = serde_json::to_value(proposal.batch).unwrap();
            let open = batch["edits"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|e| e["edit"] == "reading_open" && e["item"] == "step:errors")
                .unwrap();
            open["reason"] = json!(reason);
            *open = json!({"edit":"batch", "edits":[open.clone()]});
            let call = json!({"id":"stored-reason", "type":"function", "function":{
                "name":"submit_function", "arguments":json!({"library":id.function.library,
                    "function":id.function.function, "model":"synthetic/escalation",
                    "batch":batch}).to_string()}});
            let transport = Turns::new(vec![
                super::tools::typed(&good),
                super::tools::calls(vec![call]),
            ]);
            run_doc(&f, &reference, &source, &scope, &transport, true)
        } else {
            let mut changed = good;
            changed["open_items"][0]["reason"]["value"] = json!(reason);
            run_doc(
                &f,
                &reference,
                &source,
                &scope,
                &scripted(&id, changed),
                false,
            )
        };
        assert_eq!(
            report.accepted.len(),
            usize::from(accepted),
            "{reason:?}: {report:#?}"
        );
        if accepted {
            let saved = f.app_at(paths.last().unwrap(), &id, 1000).unwrap();
            let steps = saved.steps(saved.revision(), &id.function).unwrap();
            let errors = steps.steps.iter().find(|s| s.kind == "errors").unwrap();
            assert!(errors.notes.contains(&atlas_api::words::left_open(stored)));
        } else {
            if tools {
                assert_eq!(
                    report.functions[0].rungs[1].tool_outcome.as_ref().unwrap()["refused"][0]
                        ["error"]["message"],
                    doc::REFUSAL
                );
            } else {
                assert!(
                    matches!(&report.refused[0].refusal, Failure::Answer(why) if why == doc::REFUSAL)
                );
            }
            for path in paths {
                assert_eq!(git_at(&path, &["rev-parse", "HEAD"]), reference.commit);
                assert!(git_at(&path, &["status", "--porcelain"]).is_empty());
            }
        }
    }
}

#[test]
fn doc_pass_selection_requires_every_signature_step_and_exact_deferred_reason() {
    let f = Fixture::new();
    let (scope, id, _, _) = first_pass(&f);
    merge(&f);
    let (_reference, source) = snapshot(&f, &id);
    let steps = source.steps(source.revision(), &id.function).unwrap().steps;
    assert!(doc::items(&steps).is_ok());
    for (index, step) in steps
        .iter()
        .enumerate()
        .filter(|(_, s)| matches!(s.kind.as_str(), "name" | "arity" | "returns" | "param"))
    {
        let mut broken = steps.clone();
        broken[index].state = atlas_api::StepState::Current;
        assert!(doc::items(&broken).is_err(), "{}", step.kind);
        broken[index] = step.clone();
        assert!(doc::items(&broken).is_ok());
    }
    // This export has no parameters. Add a synthetic parameter step so removing
    // only the parameter part of the selection rule is caught too.
    let mut with_parameter = steps.clone();
    let mut parameter = steps[0].clone();
    parameter.kind = "param".into();
    parameter.position = Some(0);
    parameter.state = atlas_api::StepState::Current;
    with_parameter.push(parameter);
    assert!(doc::items(&with_parameter).is_err());
    with_parameter.last_mut().unwrap().state = atlas_api::StepState::Done;
    assert!(doc::items(&with_parameter).is_ok());
    let kinds: BTreeSet<_> = atlas_api::words::manual_sections()
        .iter()
        .filter_map(|(_, kind)| *kind)
        .collect();
    for kind in kinds {
        let mut only = steps.clone();
        for step in &mut only {
            if atlas_api::words::documentation(&step.kind) {
                step.state = if step.kind == kind {
                    atlas_api::StepState::Current
                } else {
                    atlas_api::StepState::Done
                };
                step.notes = vec![atlas_api::words::left_open("A person's reason")];
            }
        }
        assert!(doc::items(&only).is_err(), "{kind}");
        let step = only.iter_mut().find(|s| s.kind == kind).unwrap();
        step.notes = vec![atlas_api::words::left_open("documentation pass")];
        assert_eq!(doc::items(&only).unwrap(), [format!("step:{kind}")]);
        only.iter_mut().find(|s| s.kind == kind).unwrap().state = atlas_api::StepState::Done;
        assert!(doc::items(&only).is_err());
    }
    // Set restriction is applied before selection and never opens an out-of-set worktree.
    let outside = Scope {
        selection: None,
        members: Some(BTreeSet::new()),
        ..scope
    };
    assert!(
        documentation_queue(&source, &outside, &mut Report::default())
            .unwrap()
            .is_empty()
    );
}

#[test]
fn doc_pass_cannot_reuse_deferral_or_inherit_it_past_the_gate_with_sourced_reason_control() {
    for leave_open in [false, true] {
        let f = Fixture::new();
        let (scope, id, first, _) = first_pass(&f);
        merge(&f);
        let (reference, source) = snapshot(&f, &id);
        let mut good = answer(&source, &id, &first);
        let reason = good["open_items"][0]["reason"].clone();
        good.as_object_mut().unwrap().remove("description");
        good["parameters"] = json!([]);
        if leave_open {
            good["open_items"]
                .as_array_mut()
                .unwrap()
                .push(json!({"item":"step:doc","reason":reason}));
        }
        let (report, _) = run_doc(
            &f,
            &reference,
            &source,
            &scope,
            &scripted(&id, good.clone()),
            false,
        );
        assert_eq!(
            report.accepted.len(),
            usize::from(leave_open),
            "{report:#?}"
        );
        if !leave_open {
            assert!(
                matches!(&report.refused[0].refusal, Failure::Submission(SubmitRefusal::Items { items })
                if items.iter().any(|issue| matches!(&issue.item, atlas_api::SubmitItem::Step { kind, .. } if kind == "doc")))
            );
        }
        let mut context = crate::describe::context(&source, &id.function).unwrap();
        context.documentation_items = Some(
            doc::items(&source.steps(source.revision(), &id.function).unwrap().steps).unwrap(),
        );
        for open in good["open_items"].as_array_mut().unwrap() {
            open["reason"]["value"] = json!("documentation pass");
        }
        let parsed = doc::parse(
            &good.to_string(),
            &crate::describe::instructions(&context.assembly),
        )
        .unwrap();
        assert_eq!(
            doc::convert(parsed, &context, "synthetic/model").unwrap_err(),
            doc::REFUSAL
        );
    }
}

#[test]
fn committed_reference_is_pinned_with_updated_reference_control() {
    let f = Fixture::new();
    let (_, id, _, _) = first_pass(&f);
    let (before, _) = snapshot(&f, &id);
    merge(&f);
    let root = f.dir.path().join(tiny::REPO);
    let config = Config {
        model: "synthetic/model".into(),
        author_email: "model@example.invalid".into(),
        branch: "models/pinned".into(),
        base: "fixture-base".into(),
        library: id.function.library.clone(),
        functions_per_batch: 50.try_into().unwrap(),
    };
    let path = f.dir.path().join("pinned");
    assert!(
        Batch::create_at(&root, &path, config.clone(), Some(&before.commit))
            .err()
            .unwrap()
            .contains("reference moved")
    );
    assert!(!path.exists());
    let (current, _) = snapshot(&f, &id);
    let batch = Batch::create_at(&root, &path, config, Some(&current.commit)).unwrap();
    assert_eq!(
        git_at(batch.worktree(), &["rev-parse", "HEAD"]),
        current.commit
    );
    assert_eq!(git_at(&root, &["branch", "--show-current"]), "fixture-base");
    assert!(Reference::read(&root, "../models/scripted-1").is_err());
    assert!(Reference::read(&root, "--help").is_err());
}

#[test]
fn doc_pass_policy_is_recursive_and_preserves_every_other_kind_with_restored_controls() {
    let f = Fixture::new();
    let (_, id, first) = public_target(&f);
    let mut context = crate::describe::context(&f.source, &id.function).unwrap();
    context.documentation_items = Some(
        atlas_api::words::manual_sections()
            .iter()
            .filter_map(|(_, kind)| kind.map(|kind| format!("step:{kind}")))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect(),
    );
    let insns = crate::describe::instructions(&context.assembly);
    let mut good = answer(&f.source, &id, &first);
    good["parameters"] = json!([{"position":0,"description":good["description"]}]);
    let mut repeated = good.clone();
    repeated["parameters"]
        .as_array_mut()
        .unwrap()
        .push(good["parameters"][0].clone());
    assert!(doc::parse(&repeated.to_string(), &insns)
        .unwrap_err()
        .contains("repeat a position"));
    repeated["parameters"].as_array_mut().unwrap().pop();
    assert!(doc::parse(&repeated.to_string(), &insns).is_ok());
    let proposal = doc::convert(
        doc::parse(&good.to_string(), &insns).unwrap(),
        &context,
        "synthetic/model",
    )
    .unwrap();
    // Use real converter sources, rather than a second evidence spelling in this test.
    let batch = serde_json::to_value(&proposal.batch).unwrap();
    let source = &batch["edits"][0]["source"];
    for mut edit in [
        json!({"edit":"function_name","name":tiny::TINY_LONE}),
        json!({"edit":"returns","ty":"int","source":source}),
        json!({"edit":"arity","arity":0,"source":source}),
        json!({"edit":"param","index":0,"part":"name","text":"input","source":source}),
        json!({"edit":"param","index":0,"part":"type","text":"int","source":source}),
        json!({"edit":"structure","layout":"synthetic:arg0","name":"Synthetic","source":source}),
        json!({"edit":"constant_new","library":id.function.library,"set":"Synthetic","kind":"enum"}),
        json!({"edit":"take","from":"ps5"}),
        json!({"edit":"label","address":256,"name":"helper","description":"Prose cannot smuggle a name.","source":source}),
        json!({"edit":"ready","ready":true}),
        json!({"edit":"doc","param":null,"text":"Prose","also":["name"],"source":source}),
    ] {
        if !matches!(edit["edit"].as_str().unwrap(), "structure" | "constant_new") {
            edit["function"] = json!(id.function);
        }
        let edit: atlas_api::Edit =
            serde_json::from_value(edit.clone()).unwrap_or_else(|e| panic!("{edit}: {e}"));
        let rejected = atlas_api::Edit::Batch {
            edits: vec![
                proposal.batch.clone(),
                atlas_api::Edit::Batch { edits: vec![edit] },
            ],
        };
        assert!(
            !crate::describe::batch::allowed(&context, Pass::Doc, &rejected),
            "{rejected:?}"
        );
        assert!(crate::describe::batch::allowed(
            &context,
            Pass::Doc,
            &proposal.batch
        ));
    }
    for item in context.documentation_items.clone().unwrap() {
        let edit = atlas_api::Edit::ReadingOpen {
            function: id.function.clone(),
            item: item.clone(),
            reason: Some("documentation pass".into()),
            source: serde_json::from_value(source.clone()).unwrap(),
        };
        assert!(!doc::allowed(
            &context,
            &atlas_api::Edit::Batch {
                edits: vec![proposal.batch.clone(), edit]
            }
        ));
        context
            .documentation_items
            .as_mut()
            .unwrap()
            .retain(|key| key != &item);
        assert!(
            !doc::allowed(&context, &proposal.batch),
            "a person's protected {item} cannot be edited"
        );
        context.documentation_items.as_mut().unwrap().push(item);
        assert!(doc::allowed(&context, &proposal.batch));
    }
    let prefix = crate::describe::Prompt::for_pass(&context, Pass::Doc).prefix;
    assert!(prefix.contains(doc::SCHEMA));
    assert_ne!(prefix, crate::describe::Prompt::new(&context).prefix);
    context.function.function = "DifferentSyntheticFunction".into();
    assert_eq!(
        prefix,
        crate::describe::Prompt::for_pass(&context, Pass::Doc).prefix
    );
    // Typed documentation never accepts declarations, including nested parameter choices.
    for (path, field) in [
        ("", "name"),
        ("", "signature"),
        ("", "locals"),
        ("", "globals"),
        ("", "structures"),
        ("", "constants"),
        ("", "ready"),
        ("/parameters/0", "ty"),
    ] {
        let mut changed = good.clone();
        changed
            .pointer_mut(path)
            .expect("every tested schema path exists")[field] = first["name"].clone();
        assert!(
            doc::parse(&changed.to_string(), &insns).is_err(),
            "{path}/{field}"
        );
        at_remove(&mut changed, path, field);
        assert!(doc::parse(&changed.to_string(), &insns).is_ok());
    }
}

fn at_remove(value: &mut Value, path: &str, field: &str) {
    value
        .pointer_mut(path)
        .unwrap()
        .as_object_mut()
        .unwrap()
        .remove(field);
}
