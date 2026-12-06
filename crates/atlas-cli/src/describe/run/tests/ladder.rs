//! AC1: ordered model rungs over tiny, with scripted responses and controls.
use std::collections::VecDeque;

use crate::describe::config::Ladder;

use super::retries::{commits, target, without_reasons};
use super::tools::{calls, config, steps, submit, typed};
use super::*;

const FIRST: &str = "synthetic/model";
const NEXT: &str = "synthetic/next";
const TOOL: &str = "synthetic/escalation";

#[test]
fn committed_provenance_omits_response_usage_and_refused_source_text() {
    let secret = "SYNTHETIC_PRIVATE_RESPONSE_MARKER";
    let run = FunctionRun {
        id: ReviewFunctionId {
            platform: "ps4".into(),
            firmware: "1.00".into(),
            function: FunctionId {
                library: "libSynthetic".into(),
                function: "fn_100".into(),
            },
        },
        rungs: vec![Rung {
            model: FIRST.into(),
            mode: "typed",
            failure: None,
            usage: vec![json!({"provider_metadata": secret})],
            tool_outcome: None,
            escalation: Some(Reason::Refusals {
                count: 2,
                last_refusal: SubmitRefusal::Items {
                    items: vec![atlas_api::SubmitIssue {
                        item: atlas_api::SubmitItem::Choice { key: secret.into() },
                        label: "description".into(),
                        why: secret.into(),
                        source: Some(atlas_api::Source::ModelReading {
                            model: FIRST.into(),
                            image: "synthetic.sprx".into(),
                            at: "0x100".into(),
                            insn: secret.into(),
                        }),
                    }],
                },
            }),
        }],
        failed: false,
    };
    let provenance = run.committed_run(NEXT);
    let trailer = atlas_app::model_batch::model_run_trailer(&provenance).unwrap();
    assert!(trailer.contains("description"));
    assert!(!trailer.contains(secret));
    // Control: serializing the report rung directly would leak these fields.
    assert!(serde_json::to_string(&run).unwrap().contains(secret));
}

struct Models {
    responses: RefCell<BTreeMap<String, VecDeque<Value>>>,
    requests: RefCell<Vec<Value>>,
}

impl Models {
    fn new(responses: impl IntoIterator<Item = (&'static str, Vec<Value>)>) -> Self {
        Self {
            responses: RefCell::new(
                responses
                    .into_iter()
                    .map(|(m, r)| (m.into(), r.into()))
                    .collect(),
            ),
            requests: RefCell::new(vec![]),
        }
    }
}

impl Transport for Models {
    fn complete(&self, request: &Value) -> Result<String, crate::describe::transport::Failure> {
        self.requests.borrow_mut().push(request.clone());
        let model = request["model"].as_str().unwrap();
        Ok(self
            .responses
            .borrow_mut()
            .get_mut(model)
            .unwrap_or_else(|| panic!("unexpected model {model}"))
            .pop_front()
            .unwrap_or_else(|| panic!("script exhausted for {model}"))
            .to_string())
    }
}

fn ladder(threshold: f64, refusals: usize, calls: usize) -> Ladder {
    Ladder {
        model: FIRST.into(),
        escalation_models: vec![NEXT.into()],
        tool: Some(config(true, calls, 2)),
        confidence_threshold: threshold,
        max_refusals: refusals.try_into().unwrap(),
    }
}

fn fresh_typed_rung(request: &Value, initial: &Value) {
    assert_eq!(request["messages"].as_array().unwrap().len(), 2);
    assert_eq!(
        request["messages"], initial["messages"],
        "only model changes between these independent contexts"
    );
}

fn model_sources(value: &Value, models: &mut Vec<String>) {
    match value {
        Value::Object(object) => {
            if object.get("kind").and_then(Value::as_str) == Some("model-reading") {
                models.push(object["model"].as_str().unwrap().into());
                for key in ["image", "at", "insn"] {
                    assert!(!object[key].as_str().unwrap().is_empty());
                }
            }
            for value in object.values() {
                model_sources(value, models);
            }
        }
        Value::Array(values) => {
            for value in values {
                model_sources(value, models);
            }
        }
        _ => {}
    }
}

fn accepted_sources(path: &Path) -> Vec<String> {
    let mut models = vec![];
    for file in git_at(
        path,
        &[
            "diff",
            "--name-only",
            "fixture-base..HEAD",
            "--",
            "annotations",
        ],
    )
    .lines()
    {
        // Inspect the writer's JSON entry payloads within the annotations YAML envelope.
        let text = std::fs::read_to_string(path.join(file)).unwrap();
        for entry in text.lines().filter_map(|line| line.strip_prefix("- ")) {
            let value: Value = serde_json::from_str(entry).unwrap();
            model_sources(&value, &mut models);
        }
    }
    assert!(
        !models.is_empty(),
        "the accepted internal function writes model sources"
    );
    models
}

fn confidence(value: &mut Value, level: f64) {
    match value {
        Value::Object(object) => {
            if object.contains_key("confidence") {
                object.insert("confidence".into(), json!(level));
            }
            for value in object.values_mut() {
                confidence(value, level);
            }
        }
        Value::Array(values) => {
            for value in values {
                confidence(value, level);
            }
        }
        _ => {}
    }
}

/// Open the real review through Atlas after the run has finished. Its only ladder input is git.
fn committed_review(
    fixture: &Fixture,
    id: &ReviewFunctionId,
    accepted: &Path,
) -> atlas_api::ModelRun {
    let message = git_at(accepted, &["show", "-s", "--format=%B"]);
    assert!(message.contains("Model: "));
    assert!(
        !message.contains("answer marker"),
        "no raw answer in the commit"
    );
    assert!(!message.contains("insn"), "no quoted sources in the commit");
    let branch = git_at(accepted, &["branch", "--show-current"]);
    let root = fixture.dir.path().join(tiny::REPO);
    let mut reviewer = fixture.app_at(&root, id, 100).unwrap();
    let started = reviewer
        .start_job(atlas_api::StartJob {
            against: reviewer.revision(),
            job: atlas_api::Job::Review { pr: branch },
        })
        .unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    loop {
        let progress = started.watch.progress();
        if progress.state.ended() {
            assert!(
                matches!(progress.state, atlas_api::JobState::Succeeded { .. }),
                "{progress:?}"
            );
            break;
        }
        assert!(std::time::Instant::now() < deadline, "review timed out");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    reviewer.finish_job(started.id).unwrap();
    let functions = reviewer.review_functions(reviewer.revision()).unwrap();
    let function = functions.iter().find(|f| f.id == *id).unwrap();
    assert_eq!(function.head, git_at(accepted, &["rev-parse", "HEAD"]));
    function.model_run.clone().expect("model commit provenance")
}

#[test]
fn low_confidence_escalates_before_submission_with_at_threshold_control() {
    for level in [0.69, 0.7] {
        let fixture = Fixture::new();
        let (scope, id, mut first) = target(&fixture);
        confidence(&mut first, 0.9);
        // All other choices are stronger; even an open-item reason participates in the minimum.
        first["open_items"][0]["reason"]["confidence"] = json!(level);
        first["description"]["value"] = json!("First rung answer marker.");
        let mut next = first.clone();
        next["open_items"][0]["reason"]["confidence"] = json!(0.9);
        next["description"]["value"] = json!("Next rung answer marker.");
        let transport = Models::new([(FIRST, vec![typed(&first)]), (NEXT, vec![typed(&next)])]);
        let (report, paths) = execute_ladder(&fixture, &scope, &transport, None, ladder(0.7, 2, 4));
        let escalated = level < 0.7;
        let winner = if escalated { NEXT } else { FIRST };
        assert_eq!(report.accepted.len(), 1, "{report:#?}");
        assert_eq!(report.accepted[0].id, id);
        assert_eq!(report.accepted[0].model, winner);
        assert!(
            report.refused.is_empty(),
            "low confidence never reaches the submission gate"
        );
        assert_eq!(report.functions.len(), 1);
        let function = &report.functions[0];
        assert!(!function.failed);
        assert_eq!(function.rungs.len(), if escalated { 2 } else { 1 });
        let requests = transport.requests.borrow();
        assert_eq!(requests.len(), function.rungs.len());
        if escalated {
            assert!(
                matches!(function.rungs[0].escalation, Some(Reason::LowConfidence { confidence: c, threshold: 0.7 }) if c == level)
            );
            fresh_typed_rung(&requests[1], &requests[0]);
            assert_eq!(commits(&paths[0]), 0);
            assert!(git_at(&paths[0], &["diff", "fixture-base"]).is_empty());
        } else {
            assert!(
                function.rungs[0].escalation.is_none(),
                "equality is submitted at the first rung"
            );
        }
        let accepted = paths.last().unwrap();
        assert_eq!(commits(accepted), 1);
        let sources = accepted_sources(accepted);
        assert!(
            sources.iter().all(|model| model == winner),
            "every ModelReading uses the accepting rung: {sources:?}"
        );
        let diff = git_at(accepted, &["show", "--format=", "HEAD"]);
        assert!(diff.contains(if escalated {
            "Next rung answer marker."
        } else {
            "First rung answer marker."
        }));
        assert!(!diff.contains(if escalated {
            "First rung answer marker."
        } else {
            "Next rung answer marker."
        }));
        assert!(!diff.contains("ready: true"));
        let run = committed_review(&fixture, &id, accepted);
        assert_eq!(run.model, winner);
        if escalated {
            assert_eq!(
                run.escalations,
                vec![atlas_api::ModelEscalation {
                    model: FIRST.into(),
                    reason: atlas_api::ModelEscalationReason::LowConfidence {
                        confidence: "0.69".into(),
                        threshold: "0.7".into(),
                    },
                }]
            );
            // Control: keep exactly the same choices and Model field, remove only the block.
            let message = git_at(accepted, &["show", "-s", "--format=%B"]);
            let legacy = message
                .lines()
                .filter(|l| !l.starts_with("Atlas-Model-Run-v1: "))
                .collect::<Vec<_>>()
                .join("\n");
            git_at(accepted, &["commit", "--amend", "-m", &legacy]);
            let legacy = committed_review(&fixture, &id, accepted);
            assert_eq!(legacy.model, winner);
            assert!(legacy.escalations.is_empty());
            assert_eq!(
                atlas_api::words::model_run(&legacy),
                [format!("Chosen by {winner}")]
            );
        } else {
            assert!(
                run.escalations.is_empty(),
                "a non-escalated function has no path"
            );
        }
    }
}

#[test]
fn n_refusals_escalate_with_fresh_counter_and_n_plus_one_control() {
    const N: usize = 2;
    for allowed in [N, N + 1] {
        let fixture = Fixture::new();
        let (scope, id, good) = target(&fixture);
        let broken = without_reasons(&good);
        let transport = Models::new([
            (FIRST, vec![typed(&broken), typed(&broken), typed(&good)]),
            (NEXT, vec![typed(&broken), typed(&good)]),
        ]);
        let (report, paths) =
            execute_ladder(&fixture, &scope, &transport, None, ladder(0.0, allowed, 4));
        assert_eq!(report.accepted.len(), 1, "{report:#?}");
        let function = &report.functions[0];
        assert!(!function.failed);
        let requests = transport.requests.borrow();
        if allowed == N {
            assert_eq!(report.accepted[0].model, NEXT);
            assert_eq!(report.refused.len(), 3);
            assert_eq!(function.rungs.len(), 2);
            let Some(Reason::Refusals {
                count,
                last_refusal,
            }) = &function.rungs[0].escalation
            else {
                panic!("{report:#?}")
            };
            assert_eq!(*count, N);
            let Failure::Submission(expected) = &report.refused[1].refusal else {
                panic!()
            };
            assert_eq!(last_refusal, expected);
            fresh_typed_rung(&requests[N], &requests[0]);
            assert_eq!(
                requests[N + 1]["messages"].as_array().unwrap().len(),
                4,
                "new rung has one refusal, not N+1"
            );
            assert!(function.rungs[1].escalation.is_none());
            assert_eq!(commits(&paths[0]), 0);
            assert!(git_at(&paths[0], &["diff", "fixture-base"]).is_empty());
        } else {
            assert_eq!(report.accepted[0].model, FIRST);
            assert_eq!(report.refused.len(), N);
            assert_eq!(function.rungs.len(), 1);
            assert_eq!(requests.len(), N + 1);
            assert!(function.rungs[0].escalation.is_none());
        }
        assert_eq!(paths.iter().map(|p| commits(p)).sum::<usize>(), 1);
        assert!(accepted_sources(paths.last().unwrap())
            .iter()
            .all(|m| m == &report.accepted[0].model));
        let run = committed_review(&fixture, &id, paths.last().unwrap());
        assert_eq!(run.model, report.accepted[0].model);
        if allowed == N {
            assert_eq!(run.escalations.len(), 1);
            assert_eq!(run.escalations[0].model, FIRST);
            let atlas_api::ModelEscalationReason::Refusals { count, items } =
                &run.escalations[0].reason
            else {
                panic!("{run:?}")
            };
            assert_eq!(*count, N);
            let Failure::Submission(SubmitRefusal::Items { items: expected }) =
                &report.refused[1].refusal
            else {
                panic!()
            };
            assert_eq!(
                items,
                &expected
                    .iter()
                    .map(|i| atlas_api::words::plain(&i.label))
                    .collect::<Vec<_>>()
            );
        } else {
            assert!(run.escalations.is_empty());
        }
    }
}

#[test]
fn final_tool_rung_fails_without_writes_with_one_more_call_control() {
    for bound in [2, 3] {
        let fixture = Fixture::new();
        let (scope, id, good) = target(&fixture);
        let broken = without_reasons(&good);
        let transport = Models::new([
            (FIRST, vec![typed(&broken)]),
            (NEXT, vec![typed(&broken)]),
            (
                TOOL,
                vec![
                    calls(vec![steps(&id, "one"), steps(&id, "two")]),
                    calls(vec![submit(&fixture, &id, &good, "three")]),
                ],
            ),
        ]);
        let (report, paths) =
            execute_ladder(&fixture, &scope, &transport, None, ladder(0.0, 1, bound));
        let function = &report.functions[0];
        assert_eq!(
            function
                .rungs
                .iter()
                .map(|r| (r.model.as_str(), r.mode))
                .collect::<Vec<_>>(),
            vec![(FIRST, "typed"), (NEXT, "typed"), (TOOL, "tools")]
        );
        assert_eq!(function.failed, bound == 2);
        let requests = transport.requests.borrow();
        fresh_typed_rung(&requests[1], &requests[0]);
        assert_eq!(requests[2]["messages"].as_array().unwrap().len(), 2);
        assert_ne!(requests[2]["messages"][0], requests[0]["messages"][0]);
        for rung in &function.rungs[..2] {
            assert!(matches!(
                rung.escalation,
                Some(Reason::Refusals { count: 1, .. })
            ));
        }
        let tool = &function.rungs[2];
        assert_eq!(tool.tool_outcome.as_ref().unwrap()["tool_calls"], bound);
        assert_eq!(report.accepted.len(), usize::from(bound == 3));
        assert_eq!(
            paths.iter().map(|p| commits(p)).sum::<usize>(),
            usize::from(bound == 3)
        );
        for (index, path) in paths.iter().enumerate() {
            assert!(git_at(path, &["status", "--porcelain"]).is_empty());
            if bound == 2 || index < 2 {
                assert!(git_at(path, &["diff", "fixture-base"]).is_empty());
            }
        }
        if bound == 2 {
            assert_eq!(tool.failure.as_deref(), Some("tool-call limit reached"));
            assert!(report.pull_requests.is_empty());
            assert_eq!(requests.len(), 3, "failure ends the ladder");
        } else {
            assert_eq!(report.accepted[0].model, TOOL);
            assert!(accepted_sources(paths.last().unwrap())
                .iter()
                .all(|m| m == TOOL));
            assert!(tool.failure.is_none());
            let run = committed_review(&fixture, &id, paths.last().unwrap());
            assert_eq!(run.model, TOOL);
            assert_eq!(
                run.escalations
                    .iter()
                    .map(|r| r.model.as_str())
                    .collect::<Vec<_>>(),
                [FIRST, NEXT]
            );
            assert!(run.escalations.iter().all(|r| matches!(
                r.reason,
                atlas_api::ModelEscalationReason::Refusals { count: 1, .. }
            )));
        }
    }
}
