//! Retry acceptance and controls over synthetic tiny modules, with no HTTP.
use std::collections::VecDeque;

use super::super::super::{answer, batch, context, instructions};
use super::*;

pub(super) struct Corrections {
    answers: RefCell<VecDeque<Value>>,
    requests: RefCell<Vec<Value>>,
}

impl Corrections {
    pub(super) fn new(answers: impl IntoIterator<Item = Value>) -> Self {
        Self {
            answers: RefCell::new(answers.into_iter().collect()),
            requests: RefCell::new(Vec::new()),
        }
    }
}

impl Transport for Corrections {
    fn complete(&self, request: &Value) -> Result<String, super::super::super::transport::Failure> {
        self.requests.borrow_mut().push(request.clone());
        let answer = self
            .answers
            .borrow_mut()
            .pop_front()
            .expect("script exhausted");
        Ok(
            json!({"choices":[{"message":{"content":answer.to_string()},"finish_reason":"stop"}],
            "usage":{"prompt_tokens":120,"completion_tokens":40,"total_tokens":160}})
            .to_string(),
        )
    }
}

pub(super) fn target(fixture: &Fixture) -> (Scope, ReviewFunctionId, Value) {
    let scope = Scope::read(&fixture.source, tiny::TINY).unwrap();
    let (id, answer) = fixture
        .script(&scope)
        .into_iter()
        .find(|(id, answer)| {
            id.function.function.starts_with("fn_")
                && answer["open_items"].as_array().unwrap().len() >= 2
        })
        .expect("tiny has an internal function with multiple open reading items");
    let scope = Scope {
        selection: None,
        members: Some(BTreeSet::from([id.function.clone()])),
        ..scope
    };
    let answer = corrected(fixture, &id, answer).expect("target has missing reading items");
    (scope, id, answer)
}

/// A canned correction uses the actual gate's missing keys after the proposed
/// prototype, not the pre-edit decompiler's parameter spellings. Nothing is saved.
pub(super) fn corrected(
    fixture: &Fixture,
    id: &ReviewFunctionId,
    mut answer: Value,
) -> Option<Value> {
    let mut app = fixture
        .app_at(&fixture.dir.path().join(tiny::REPO), id, 1000)
        .unwrap();
    let context = context(&app, &id.function).unwrap();
    answer["open_items"] = json!([]);
    let proposed = batch::convert(
        answer::parse(&answer.to_string(), &instructions(&context.assembly)).unwrap(),
        &id.function,
        "synthetic/model",
        context.c.image.as_deref().unwrap(),
    )
    .unwrap();
    let refusal = app
        .submit_function(SubmitFunction {
            against: app.revision(),
            function: id.function.clone(),
            model: "synthetic/model".into(),
            batch: proposed.batch,
        })
        .err()?;
    let SubmitRefusal::Items { items } = refusal else {
        panic!("{refusal:?}")
    };
    let mut reason = answer["name"].clone();
    reason["value"] = json!("Synthetic evidence does not establish this meaning.");
    answer["open_items"] = json!(items
        .into_iter()
        .map(|issue| {
            let key = match issue.item {
                atlas_api::SubmitItem::Reading { key } => key,
                atlas_api::SubmitItem::Step { kind, position } => {
                    position.map_or_else(|| format!("step:{kind}"), |p| format!("step:{kind}:{p}"))
                }
                _ => panic!("{issue:?}"),
            };
            let mut reason = reason.clone();
            if key.starts_with("function:")
                || key
                    .strip_prefix("step:")
                    .is_some_and(atlas_api::words::documentation)
            {
                reason["value"] = json!("documentation pass");
            }
            json!({"item":key,"reason":reason})
        })
        .collect::<Vec<_>>());
    Some(answer)
}

pub(super) fn without_reasons(answer: &Value) -> Value {
    let mut broken = answer.clone();
    broken["open_items"] = json!([]);
    broken
}

fn submission(refused: &Refused) -> &SubmitRefusal {
    let Failure::Submission(refusal) = &refused.refusal else {
        panic!("expected a gate refusal: {refused:?}");
    };
    refusal
}

pub(super) fn commits(path: &Path) -> usize {
    git_at(path, &["rev-list", "--count", "fixture-base..HEAD"])
        .parse()
        .unwrap()
}

#[test]
fn refusal_feedback_and_corrected_commit_with_repeat_control() {
    for correct in [true, false] {
        let fixture = Fixture::new();
        let (scope, id, good) = target(&fixture);
        let broken = without_reasons(&good);
        let transport = Corrections::new([
            broken.clone(),
            if correct {
                good.clone()
            } else {
                broken.clone()
            },
        ]);
        let (report, paths) =
            execute_with_transport(&fixture, &scope, &transport, None, 2.try_into().unwrap());
        let requests = transport.requests.borrow();
        assert_eq!(requests.len(), 2);
        let first = requests[0]["messages"].as_array().unwrap();
        let second = requests[1]["messages"].as_array().unwrap();
        assert_eq!(first.len(), 2);
        assert_eq!(second.len(), 4);
        assert_eq!(&second[..2], first);
        assert_eq!(
            second[2],
            json!({"role":"assistant","content":broken.to_string()})
        );
        assert_eq!(second[3]["role"], "user");
        let feedback: Value = serde_json::from_str(second[3]["content"].as_str().unwrap()).unwrap();
        let refusal = submission(&report.refused[0]);
        assert_eq!(
            feedback,
            json!(refusal),
            "identical to MCP structuredContent"
        );
        let SubmitRefusal::Items { items } = refusal else {
            panic!("{refusal:?}")
        };
        let missing: BTreeSet<_> = items
            .iter()
            .filter_map(|issue| {
                assert!(!issue.label.is_empty());
                assert!(!issue.why.is_empty());
                if let atlas_api::SubmitItem::Reading { key } = &issue.item {
                    Some(key.as_str())
                } else {
                    None
                }
            })
            .collect();
        for item in good["open_items"].as_array().unwrap() {
            assert!(
                missing.contains(item["item"].as_str().unwrap()),
                "every missing item: {feedback}"
            );
        }
        assert_eq!(report.refused.len(), if correct { 1 } else { 2 });
        assert_eq!(report.accepted.len(), usize::from(correct));
        assert_eq!(report.escalated.len(), usize::from(!correct));
        assert_eq!(commits(&paths[0]), usize::from(correct));
        assert!(git_at(&paths[0], &["status", "--porcelain"]).is_empty());
        assert!(report
            .refused
            .iter()
            .all(|r| r.usage["total_tokens"] == 160));
        if correct {
            assert_eq!(report.accepted[0].id, id);
            assert_eq!(report.accepted[0].usage["total_tokens"], 160);
            let diff = git_at(&paths[0], &["show", "--format=", "HEAD"]);
            assert!(diff.contains(good["name"]["value"].as_str().unwrap()));
            assert!(!diff.contains("ready: true"));
        } else {
            // Control: ignoring feedback does not bypass the ordinary gate on retry.
            assert_eq!(submission(&report.refused[1]), refusal);
            assert_eq!(report.escalated[0].last_refusal, *refusal);
            assert!(report.pull_requests.is_empty());
            assert!(git_at(&paths[0], &["diff", "fixture-base"]).is_empty());
        }
    }
}

#[test]
fn refusal_limit_escalates_and_next_function_starts_fresh_with_n_plus_one_control() {
    const N: usize = 2;
    for max_refusals in [N, N + 1] {
        let fixture = Fixture::new();
        let scope = Scope::read(&fixture.source, tiny::TINY).unwrap();
        let script = fixture.script(&scope);
        // The ordinary queue determines the functions' order.
        let candidates: Vec<_> = script
            .iter()
            .filter(|(id, answer)| {
                id.function.function.starts_with("fn_")
                    && !answer["open_items"].as_array().unwrap().is_empty()
            })
            .filter_map(|(id, answer)| {
                corrected(&fixture, id, answer.clone()).map(|answer| (id.clone(), answer))
            })
            .take(2)
            .collect();
        assert_eq!(candidates.len(), 2);
        let (first, good) = &candidates[0];
        let (next, next_good) = &candidates[1];
        let scope = Scope {
            selection: None,
            members: Some(
                candidates
                    .iter()
                    .map(|(id, _)| id.function.clone())
                    .collect(),
            ),
            ..scope
        };
        let broken = without_reasons(good);
        let answers = [broken.clone(), broken, good.clone(), next_good.clone()];
        // At N the correction is never requested; the next request belongs to #2.
        let answers = if max_refusals == N {
            vec![answers[0].clone(), answers[1].clone(), next_good.clone()]
        } else {
            answers.to_vec()
        };
        let transport = Corrections::new(answers);
        let (report, paths) = execute_with_transport(
            &fixture,
            &scope,
            &transport,
            Some(2),
            max_refusals.try_into().unwrap(),
        );
        assert_eq!(report.refused.len(), N);
        let requests = transport.requests.borrow();
        assert_eq!(requests.len(), if max_refusals == N { 3 } else { 4 });
        for (index, request) in requests[..requests.len() - 1].iter().enumerate() {
            let messages = request["messages"].as_array().unwrap();
            assert_eq!(messages.len(), 2 + 2 * index);
            if index > 0 {
                let previous = requests[index - 1]["messages"].as_array().unwrap();
                assert_eq!(&messages[..previous.len()], previous);
                let feedback: Value =
                    serde_json::from_str(messages.last().unwrap()["content"].as_str().unwrap())
                        .unwrap();
                assert_eq!(feedback, json!(submission(&report.refused[index - 1])));
            }
        }
        let fresh = requests.last().unwrap();
        assert_eq!(fresh["messages"].as_array().unwrap().len(), 2);
        assert_eq!(fresh["messages"][0], requests[0]["messages"][0]);
        let expected = super::super::super::Prompt::new(
            &super::super::super::context(&fixture.source, &next.function).unwrap(),
        )
        .request("synthetic/model");
        if max_refusals == N {
            assert_eq!(*fresh, expected, "no answer or refusal crosses functions");
        }
        assert!(report.accepted.iter().any(|a| a.id == *next));
        let committed: usize = paths.iter().map(|p| commits(p)).sum();
        if max_refusals == N {
            assert_eq!(report.escalated.len(), 1);
            let escalation = &report.escalated[0];
            assert_eq!(escalation.id, *first);
            assert_eq!(escalation.refusals, N);
            assert_eq!(escalation.last_refusal, *submission(&report.refused[N - 1]));
            assert_eq!(committed, 1);
            assert_eq!(report.accepted.len(), 1);
            for path in &paths {
                assert!(git_at(path, &["status", "--porcelain"]).is_empty());
                let diff = git_at(path, &["diff", "fixture-base..HEAD"]);
                assert!(
                    !diff.contains(good["name"]["value"].as_str().unwrap()),
                    "nothing of the escalated function was saved"
                );
            }
        } else {
            // Control: the exact same initial refusals with one more permitted attempt
            // let the (N+1)th corrected answer reach acceptance and its own commit.
            assert!(report.escalated.is_empty());
            assert_eq!(report.accepted.len(), 2);
            assert_eq!(committed, 2);
            assert!(report.accepted.iter().any(|a| a.id == *first));
        }
        assert!(transport.answers.borrow().is_empty());
    }
}

#[test]
fn refused_sources_keep_identity_and_reason_with_repaired_control() {
    let fixture = Fixture::new();
    let (_, id, good) = target(&fixture);
    let mut session = fixture.open(&id, 1).unwrap();
    let context = super::super::super::context(&session.app, &id.function).unwrap();
    let mut conversation = super::super::super::Conversation::new(context, "synthetic/model");
    let transport = Corrections::new([good.clone(), good]);
    let mut io = Io {
        out: &mut Vec::new(),
        err: &mut Vec::new(),
    };
    let proposal = conversation
        .proposal(&session.app, &transport, &mut io, &mut Value::Null)
        .unwrap();
    let mut submission = SubmitFunction {
        against: session.app.revision(),
        function: id.function.clone(),
        model: "synthetic/model".into(),
        batch: proposal.batch,
    };
    // Inject two distinct bad sources below conversion to exercise the actual gate's
    // source diagnostics. The typed-answer converter itself always uses the run's id.
    let atlas_api::Edit::Batch { edits } = &mut submission.batch else {
        unreachable!()
    };
    let mut broken = Vec::new();
    for (index, edit) in edits.iter_mut().enumerate() {
        let source = match edit {
            atlas_api::Edit::Label { source, .. } | atlas_api::Edit::ReadingOpen { source, .. } => {
                source
            }
            _ => continue,
        };
        let atlas_api::Source::ModelReading { model, .. } = source else {
            unreachable!()
        };
        *model = format!("wrong/model-{index}");
        broken.push(source.clone());
    }
    assert!(broken.len() >= 2);
    let refusal = session.app.submit_function(submission.clone()).unwrap_err();
    let SubmitRefusal::Items { items } = &refusal else {
        panic!("{refusal:?}")
    };
    for source in &broken {
        let item = items
            .iter()
            .find(|i| i.source.as_ref() == Some(source))
            .unwrap();
        assert!(matches!(item.item, atlas_api::SubmitItem::Edit { .. }));
        assert!(!item.label.is_empty());
        assert!(!item.why.is_empty());
    }
    // Unrepaired sources still fail, without changing revision, files, or history.
    assert_eq!(
        session.app.submit_function(submission).unwrap_err(),
        refusal
    );
    assert_eq!(commits(session.batch.worktree()), 0);
    assert!(git_at(session.batch.worktree(), &["status", "--porcelain"]).is_empty());
    conversation.refused(&refusal);
    let repaired = conversation
        .proposal(&session.app, &transport, &mut io, &mut Value::Null)
        .unwrap();
    let feedback: Value = serde_json::from_str(
        transport.requests.borrow()[1]["messages"][3]["content"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(feedback, json!(refusal));
    session
        .app
        .submit_function(SubmitFunction {
            against: session.app.revision(),
            function: id.function.clone(),
            model: "synthetic/model".into(),
            batch: repaired.batch,
        })
        .unwrap();
    let publication = RefCell::new(Publication::default());
    session
        .batch
        .accepted(
            &mut session.app,
            &id.function,
            true,
            &mut Publishing(&publication),
            &mut Prs(&publication),
        )
        .unwrap();
    assert_eq!(commits(session.batch.worktree()), 1);
}

#[test]
fn compact_assembly_answer_reaches_evidence_gate_with_operand_and_instruction_start_controls() {
    let fixture = Fixture::new();
    let (_, id, mut answer) = target(&fixture);
    let mut app = fixture
        .app_at(&fixture.dir.path().join(tiny::REPO), &id, 5000)
        .unwrap();
    let context = context(&app, &id.function).unwrap();
    let sent = serde_json::to_value(&context).unwrap();
    let insns = instructions(&context.assembly);
    let (address, instruction) = sent["assembly"]
        .as_str()
        .unwrap()
        .lines()
        .filter_map(|line| line.split_once("  "))
        .filter_map(|(at, instruction)| {
            Some((
                u64::from_str_radix(at.strip_prefix("0x")?, 16).ok()?,
                instruction,
            ))
        })
        .find(|(at, instruction)| instruction.contains(' ') && !insns.contains_key(&(at + 1)))
        .expect("synthetic function has an instruction with operands and multiple bytes");
    fn cite(value: &mut Value, address: u64, instruction: &str) {
        match value {
            Value::Object(object) => {
                if object.contains_key("evidence") {
                    object.insert(
                        "evidence".into(),
                        json!([{"address":address,"instruction":instruction}]),
                    );
                } else {
                    for value in object.values_mut() {
                        cite(value, address, instruction);
                    }
                }
            }
            Value::Array(values) => {
                for value in values {
                    cite(value, address, instruction);
                }
            }
            _ => {}
        }
    }
    cite(&mut answer, address, instruction);
    let proposed = batch::convert(
        answer::parse(&answer.to_string(), &insns).unwrap(),
        &id.function,
        "synthetic/model",
        sent["image"].as_str().unwrap(),
    )
    .unwrap();
    // Bypass the answer parser for controls too: the ordinary API gate itself must refuse.
    fn corrupt(value: &mut Value, at: u64, instruction: &str) {
        match value {
            Value::Object(object) => {
                if object
                    .get("kind")
                    .is_some_and(|kind| kind == "model-reading")
                {
                    object.insert("at".into(), json!(format!("{at:#x}")));
                    object.insert("insn".into(), json!(instruction));
                } else {
                    for value in object.values_mut() {
                        corrupt(value, at, instruction);
                    }
                }
            }
            Value::Array(values) => {
                for value in values {
                    corrupt(value, at, instruction);
                }
            }
            _ => {}
        }
    }
    for (at, quote) in [
        (
            address,
            format!(
                "{} invented_operand",
                instruction.split_once(' ').unwrap().0
            ),
        ),
        (address + 1, instruction.into()),
    ] {
        let mut bad_answer = answer.clone();
        cite(&mut bad_answer, at, &quote);
        assert!(answer::parse(&bad_answer.to_string(), &insns).is_err());
        let mut batch = serde_json::to_value(&proposed.batch).unwrap();
        corrupt(&mut batch, at, &quote);
        let refusal = app
            .submit_function(SubmitFunction {
                against: app.revision(),
                function: id.function.clone(),
                model: "synthetic/model".into(),
                batch: serde_json::from_value(batch).unwrap(),
            })
            .unwrap_err();
        let text = serde_json::to_string(&refusal).unwrap();
        assert!(
            text.contains("instruction") || text.contains("listing"),
            "{text}"
        );
    }
    app.submit_function(SubmitFunction {
        against: app.revision(),
        function: id.function,
        model: "synthetic/model".into(),
        batch: proposed.batch,
    })
    .expect("copied compact instruction passes the ordinary evidence and completeness gate");
}
