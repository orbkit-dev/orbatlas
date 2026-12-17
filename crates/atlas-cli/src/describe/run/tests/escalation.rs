//! Tool escalation over tiny, using native completion messages and no network.
use std::collections::VecDeque;

use crate::describe::{answer, batch, context, escalation as engine, instructions};

use super::retries::{commits, corrected, target, without_reasons};
use super::*;

const MODEL: &str = "synthetic/escalation";

struct Tools {
    responses: RefCell<VecDeque<Value>>,
    requests: RefCell<Vec<Value>>,
}

impl Tools {
    fn new(responses: impl IntoIterator<Item = Value>) -> Self {
        Self {
            responses: RefCell::new(responses.into_iter().collect()),
            requests: RefCell::new(Vec::new()),
        }
    }
}

impl Transport for Tools {
    fn complete(&self, request: &Value) -> Result<String, crate::describe::transport::Failure> {
        self.requests.borrow_mut().push(request.clone());
        let response = self
            .responses
            .borrow_mut()
            .pop_front()
            .expect("tool script exhausted");
        Ok(response.to_string())
    }
}

pub(super) fn typed(answer: &Value) -> Value {
    json!({"choices":[{"message":{"content":answer.to_string()},"finish_reason":"stop"}]})
}

pub(super) fn calls(calls: Vec<Value>) -> Value {
    json!({"choices":[{"message":{"role":"assistant","content":null,"tool_calls":calls},
        "finish_reason":"tool_calls"}],"usage":{"total_tokens":42}})
}

fn call(id: &str, name: &str, args: Value) -> Value {
    json!({"id":id,"type":"function","function":{"name":name,"arguments":args.to_string()}})
}

pub(super) fn steps(id: &ReviewFunctionId, call_id: &str) -> Value {
    call(
        call_id,
        "function_steps",
        json!({"library":id.function.library,"function":id.function.function}),
    )
}

pub(super) fn submit(
    fixture: &Fixture,
    id: &ReviewFunctionId,
    good: &Value,
    call_id: &str,
) -> Value {
    let c = context(&fixture.source, &id.function).unwrap();
    let proposal = batch::convert(
        answer::parse(&good.to_string(), &instructions(&c.assembly)).unwrap(),
        &id.function,
        MODEL,
        c.c.image.as_deref().unwrap(),
    )
    .unwrap();
    call(
        call_id,
        "submit_function",
        json!({"library":id.function.library,
        "function":id.function.function,"model":MODEL,"batch":proposal.batch}),
    )
}

pub(super) fn config(writable: bool, max_calls: usize, max_refusals: usize) -> engine::Config {
    engine::Config {
        model: MODEL.into(),
        writable,
        max_tool_calls: max_calls.try_into().unwrap(),
        max_refusals: max_refusals.try_into().unwrap(),
    }
}

fn fresh(request: &Value) -> bool {
    let messages = request["messages"].as_array().unwrap();
    messages.len() == 2 && messages[0]["role"] == "system" && messages[1]["role"] == "user"
}

#[test]
fn escalation_inspects_submits_and_commits_once_with_permission_and_history_controls() {
    for writable in [false, true] {
        let fixture = Fixture::new();
        let (scope, id, good) = target(&fixture);
        let broken = without_reasons(&good);
        let transport = Tools::new([
            typed(&broken),
            calls(vec![steps(&id, "inspect-unchanged-id")]),
            calls(vec![submit(&fixture, &id, &good, "submit-unchanged-id")]),
        ]);
        let (report, paths) = execute_configured(
            &fixture,
            &scope,
            &transport,
            None,
            1.try_into().unwrap(),
            Some(config(writable, 4, 1)),
        );
        let requests = transport.requests.borrow();
        assert_eq!(requests.len(), 3);
        let first = &requests[1];
        assert!(fresh(first));
        assert_ne!(first["messages"][0], requests[0]["messages"][0]);
        assert_eq!(first["model"], MODEL);
        assert!(first.get("response_format").is_none());
        assert!(!first.to_string().contains(&broken.to_string()));
        let function_context: Value = serde_json::from_str(
            first["messages"][1]["content"]
                .as_str()
                .unwrap()
                .strip_prefix("FUNCTION_CONTEXT\n")
                .unwrap(),
        )
        .unwrap();
        assert_eq!(
            function_context["context"],
            json!(context(&fixture.source, &id.function).unwrap())
        );
        // Control: replaying either earlier conversation turn violates the same check.
        let mut leaked = first.clone();
        leaked["messages"]
            .as_array_mut()
            .unwrap()
            .push(json!({"role":"assistant","content":broken.to_string()}));
        leaked["messages"]
            .as_array_mut()
            .unwrap()
            .push(json!({"role":"user","content":report.refused[0].refusal}));
        assert!(!fresh(&leaked));
        let messages = requests[2]["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 4);
        assert_eq!(messages[2]["tool_calls"][0]["id"], "inspect-unchanged-id");
        assert_eq!(messages[3]["role"], "tool");
        assert_eq!(messages[3]["tool_call_id"], "inspect-unchanged-id");
        let result: Value = serde_json::from_str(messages[3]["content"].as_str().unwrap()).unwrap();
        assert_eq!(result["isError"], false);
        assert!(result["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("reading"));
        assert_eq!(report.accepted.len(), usize::from(writable));
        assert_eq!(
            paths.iter().map(|p| commits(p)).sum::<usize>(),
            usize::from(writable)
        );
        let escalation = &report.escalated[0];
        assert_eq!(escalation.model.as_deref(), Some(MODEL));
        let outcome = escalation.outcome.as_ref().unwrap();
        assert_eq!(outcome.accepted, writable);
        assert_eq!(outcome.tool_calls, 2);
        assert_eq!(outcome.usage, vec![json!({"total_tokens":42}); 2]);
        if writable {
            let accepted = &report.accepted[0];
            assert_eq!(accepted.id, id);
            assert_eq!(accepted.model, MODEL);
            assert_eq!(
                git_at(&paths[1], &["show", "-s", "--format=%an", "HEAD"]),
                MODEL
            );
            let diff = git_at(&paths[1], &["show", "--format=", "HEAD"]);
            assert!(diff.contains(MODEL));
            assert!(!diff.contains("ready: true"));
            assert!(outcome.failure.is_none());
        } else {
            assert_eq!(outcome.refusals, 1);
            assert!(outcome.refused[0]["error"]["message"]
                .as_str()
                .unwrap()
                .contains("mcp --rw"));
            assert_eq!(
                outcome.failure.as_deref(),
                Some("escalation refusal limit reached")
            );
            assert!(report.pull_requests.is_empty());
        }
        for path in &paths {
            assert!(git_at(path, &["status", "--porcelain"]).is_empty());
        }
    }
}

#[test]
fn tool_bound_stops_a_non_submitting_model_with_one_more_call_control() {
    for bound in [2, 3] {
        let fixture = Fixture::new();
        let (scope, id, good) = target(&fixture);
        let transport = Tools::new([
            typed(&without_reasons(&good)),
            calls(vec![steps(&id, "read-1"), steps(&id, "read-2")]),
            calls(vec![submit(&fixture, &id, &good, "submit-3")]),
        ]);
        let (report, paths) = execute_configured(
            &fixture,
            &scope,
            &transport,
            None,
            1.try_into().unwrap(),
            Some(config(true, bound, 3)),
        );
        let outcome = report.escalated[0].outcome.as_ref().unwrap();
        assert_eq!(outcome.tool_calls, bound);
        assert_eq!(report.accepted.len(), usize::from(bound == 3));
        assert_eq!(
            paths.iter().map(|p| commits(p)).sum::<usize>(),
            usize::from(bound == 3)
        );
        if bound == 2 {
            assert_eq!(transport.requests.borrow().len(), 2);
            assert_eq!(outcome.failure.as_deref(), Some("tool-call limit reached"));
            assert!(report.pull_requests.is_empty());
            for path in &paths {
                assert!(git_at(path, &["diff", "fixture-base"]).is_empty());
                assert!(git_at(path, &["status", "--porcelain"]).is_empty());
            }
        } else {
            assert!(outcome.accepted);
        }
    }
}

#[test]
fn escalation_returns_structured_refusal_and_has_its_own_limit_with_correction_control() {
    for refusals in [1, 2] {
        let fixture = Fixture::new();
        let (scope, id, good) = target(&fixture);
        let broken = without_reasons(&good);
        let transport = Tools::new([
            typed(&broken),
            calls(vec![submit(&fixture, &id, &broken, "bad-submission")]),
            calls(vec![submit(&fixture, &id, &good, "corrected-submission")]),
        ]);
        let (report, paths) = execute_configured(
            &fixture,
            &scope,
            &transport,
            None,
            1.try_into().unwrap(),
            Some(config(true, 4, refusals)),
        );
        let outcome = report.escalated[0].outcome.as_ref().unwrap();
        assert_eq!(outcome.refusals, 1);
        assert!(serde_json::from_value::<SubmitRefusal>(outcome.refused[0].clone()).is_ok());
        assert_eq!(report.accepted.len(), usize::from(refusals == 2));
        assert_eq!(
            paths.iter().map(|p| commits(p)).sum::<usize>(),
            usize::from(refusals == 2)
        );
        if refusals == 2 {
            let requests = transport.requests.borrow();
            let feedback = &requests[2]["messages"][3];
            assert_eq!(feedback["tool_call_id"], "bad-submission");
            let content: Value =
                serde_json::from_str(feedback["content"].as_str().unwrap()).unwrap();
            assert_eq!(
                content, outcome.refused[0],
                "MCP structuredContent unchanged"
            );
            assert!(content.get("structuredContent").is_none());
        } else {
            assert_eq!(
                outcome.failure.as_deref(),
                Some("escalation refusal limit reached")
            );
            assert!(paths
                .iter()
                .all(|p| git_at(p, &["diff", "fixture-base"]).is_empty()));
        }
    }
}

#[test]
fn tool_acceptance_defers_every_write_to_the_existing_coordinator() {
    let fixture = Fixture::new();
    let (_, id, good) = target(&fixture);
    let mut session = fixture.open_model(&id, 1, MODEL).unwrap();
    let c = context(&session.app, &id.function).unwrap();
    let transport = Tools::new([calls(vec![submit(&fixture, &id, &good, "accepted")])]);
    let outcome = engine::run(
        &mut session.app,
        &c,
        &config(true, 2, 2),
        &transport,
        &mut Io {
            out: &mut Vec::new(),
            err: &mut Vec::new(),
        },
    );
    assert!(outcome.accepted);
    assert_eq!(commits(session.batch.worktree()), 0);
    assert!(git_at(session.batch.worktree(), &["status", "--porcelain"]).is_empty());
    let publication = RefCell::new(Publication::default());
    // Control: only the ordinary journalled acceptance path writes and commits.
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
    assert!(!git_at(session.batch.worktree(), &["diff", "fixture-base..HEAD"]).is_empty());
}

#[test]
fn escalation_prefix_and_tools_are_identical_across_functions_with_contaminated_control() {
    let fixture = Fixture::new();
    let scope = Scope::read(&fixture.source, tiny::TINY).unwrap();
    let ids: Vec<_> = fixture
        .script(&scope)
        .into_iter()
        .map(|(id, _)| id)
        .take(2)
        .collect();
    assert_eq!(ids.len(), 2);
    let transport = Tools::new(ids.iter().map(|id| calls(vec![steps(id, "inspect")])));
    for (serial, id) in ids.iter().enumerate() {
        let mut session = fixture.open_model(id, serial + 1, MODEL).unwrap();
        let c = context(&session.app, &id.function).unwrap();
        let outcome = engine::run(
            &mut session.app,
            &c,
            &config(true, 1, 3),
            &transport,
            &mut Io {
                out: &mut Vec::new(),
                err: &mut Vec::new(),
            },
        );
        assert_eq!(outcome.failure.as_deref(), Some("tool-call limit reached"));
        assert_eq!(commits(session.batch.worktree()), 0);
        assert!(git_at(session.batch.worktree(), &["status", "--porcelain"]).is_empty());
    }
    let requests = transport.requests.borrow();
    assert!(requests.iter().all(fresh));
    let stable =
        |a: &Value, b: &Value| a["messages"][0] == b["messages"][0] && a["tools"] == b["tools"];
    assert!(stable(&requests[0], &requests[1]));
    assert_ne!(requests[0]["messages"][1], requests[1]["messages"][1]);
    let mut contaminated = requests[1].clone();
    contaminated["messages"][0]["content"] = json!(format!(
        "{} {}",
        contaminated["messages"][0]["content"].as_str().unwrap(),
        ids[0].function.function
    ));
    assert!(!stable(&requests[0], &contaminated));
    let names: BTreeSet<_> = requests[0]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["function"]["name"].as_str().unwrap())
        .collect();
    let mut session = fixture.open_model(&ids[0], 3, MODEL).unwrap();
    let server = crate::mcp::Server::writing(&mut session.app, true);
    let definitions = server.tools();
    let expected: BTreeSet<_> = definitions
        .iter()
        .filter(|t| t["annotations"]["readOnlyHint"] == true || t["name"] == "submit_function")
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, expected, "tools come from the MCP registry");
}

#[test]
fn failed_escalation_advances_to_the_next_function_with_acceptance_control() {
    let fixture = Fixture::new();
    let scope = Scope::read(&fixture.source, tiny::TINY).unwrap();
    let candidates: Vec<_> = fixture
        .script(&scope)
        .into_iter()
        .filter(|(id, answer)| {
            id.function.function.starts_with("fn_")
                && !answer["open_items"].as_array().unwrap().is_empty()
        })
        .filter_map(|(id, answer)| corrected(&fixture, &id, answer).map(|answer| (id, answer)))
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
    let transport = Tools::new([
        typed(&without_reasons(good)),
        calls(vec![steps(first, "never-submit")]),
        typed(next_good),
    ]);
    let (report, paths) = execute_configured(
        &fixture,
        &scope,
        &transport,
        None,
        1.try_into().unwrap(),
        Some(config(true, 1, 3)),
    );
    assert_eq!(report.accepted.len(), 1);
    assert_eq!(report.accepted[0].id, *next);
    assert_eq!(report.accepted[0].model, "synthetic/model");
    assert_eq!(report.escalated[0].id, *first);
    assert!(!report.escalated[0].outcome.as_ref().unwrap().accepted);
    assert_eq!(paths.iter().map(|p| commits(p)).sum::<usize>(), 1);
    let requests = transport.requests.borrow();
    let expected = crate::describe::Prompt::new(&context(&fixture.source, &next.function).unwrap())
        .request("synthetic/model");
    assert_eq!(
        requests[2], expected,
        "no failed escalation message crosses functions"
    );
    for path in &paths {
        assert!(git_at(path, &["status", "--porcelain"]).is_empty());
        assert!(!git_at(path, &["diff", "fixture-base..HEAD"])
            .contains(good["name"]["value"].as_str().unwrap()));
    }
}

#[test]
fn first_pass_tool_documentation_is_refused_with_names_only_control() {
    let fixture = Fixture::new();
    let (_, id, good) = super::documentation::public_target(&fixture);
    let control = submit(&fixture, &id, &good, "first-pass");
    let args: Value =
        serde_json::from_str(control["function"]["arguments"].as_str().unwrap()).unwrap();
    let source = args["batch"]["edits"][1]["source"].clone();
    let mut documentation = vec![
        json!({"edit":"doc", "param":null, "text":"Documentation must wait.", "source":source}),
        json!({"edit":"doc", "param":0, "text":"Parameter prose.", "source":source}),
        json!({"edit":"returns_doc", "text":"Return prose.", "source":source}),
        json!({"edit":"error", "code":"0x80020016", "text":"Error prose.", "source":source}),
        json!({"edit":"error_name", "code":"0x80020016", "name":"SCE_SYNTHETIC_ERROR", "source":source, "returned":source}),
        json!({"edit":"freebsd_page", "page":{"name":"invented", "section":"3"}, "source":source}),
        json!({"edit":"see_also", "page":"invented(3)", "listed":true}),
        json!({"edit":"take", "from":"ps5"}),
        json!({"edit":"take_there", "to":"ps5"}),
        json!({"edit":"label", "address":256, "name":"invented_helper", "description":"Internal prose.", "source":source}),
        // Even removing documentation is outside this pass.
        json!({"edit":"label", "address":256, "name":"invented_helper", "description":"", "source":source}),
    ];
    for section in ["description", "return-values", "errors"] {
        documentation.push(json!({"edit":"carry", "section":section, "carried":true}));
        documentation.push(json!({"edit":"paragraph", "section":section, "paragraph":"Synthetic paragraph", "ticked":true}));
    }
    for (serial, mut edit) in documentation.into_iter().enumerate() {
        edit["function"] = json!(id.function);
        let mut session = fixture.open(&id, serial + 1).unwrap();
        // Test the same kind directly and two batches deep. A refusal must come from
        // the first-pass policy, not from an unrelated ordinary-gate validation error.
        for nested in [false, true] {
            let mut args = args.clone();
            let edit = if nested {
                json!({"edit":"batch", "edits":[{"edit":"batch", "edits":[edit]}]})
            } else {
                edit.clone()
            };
            args["batch"]["edits"].as_array_mut().unwrap().push(edit);
            let mut submission = control.clone();
            submission["function"]["arguments"] = json!(args.to_string());
            assert_first_pass_refusal(&mut session, &id, submission);
        }
        // Control for each edit kind: remove only the forbidden edit. The otherwise
        // identical names/signature batch now passes the actual tool dispatcher/gate.
        let outcome = run_submission(&mut session, &id, control.clone());
        assert!(outcome.accepted, "{edit}: {outcome:?}");
        assert!(!session
            .app
            .unsaved(session.app.revision())
            .unwrap()
            .is_empty());
    }
}

fn run_submission(
    session: &mut Session,
    id: &ReviewFunctionId,
    submission: Value,
) -> engine::Outcome {
    let transport = Tools::new([calls(vec![submission])]);
    let context = context(&session.app, &id.function).unwrap();
    engine::run(
        &mut session.app,
        &context,
        &config(true, 1, 1),
        &transport,
        &mut Io {
            out: &mut Vec::new(),
            err: &mut Vec::new(),
        },
    )
}

fn assert_first_pass_refusal(session: &mut Session, id: &ReviewFunctionId, submission: Value) {
    let revision = session.app.revision();
    let outcome = run_submission(session, id, submission);
    assert!(!outcome.accepted, "{outcome:?}");
    assert_eq!(outcome.refusals, 1, "{outcome:?}");
    assert_eq!(
        outcome.refused[0]["error"]["message"],
        batch::FIRST_PASS_REFUSAL
    );
    assert_eq!(session.app.revision(), revision);
    assert!(session.app.unsaved(revision).unwrap().is_empty());
    assert!(git_at(session.batch.worktree(), &["diff", "fixture-base"]).is_empty());
}

#[test]
fn first_pass_tool_doc_reason_is_exact_with_restored_control() {
    documentation_reason("step:doc", false);
}

#[test]
fn first_pass_tool_covers_every_manual_step_without_a_describe_list() {
    let fixture = Fixture::new();
    let (_, id, good) = super::documentation::public_target(&fixture);
    let control = submit(&fixture, &id, &good, "manual-steps");
    let args: Value =
        serde_json::from_str(control["function"]["arguments"].as_str().unwrap()).unwrap();
    let source = args["batch"]["edits"][1]["source"].clone();
    // Enumerate the app's definition, including kinds added after this test was written.
    let keys: BTreeSet<_> = atlas_api::words::manual_sections()
        .iter()
        .filter_map(|(_, kind)| *kind)
        .flat_map(|kind| [format!("step:{kind}"), format!("step:{kind}:0")])
        .collect();
    for (serial, key) in keys.into_iter().enumerate() {
        let mut session = fixture.open(&id, serial + 1).unwrap();
        let mut args = args.clone();
        let mut open = json!({"edit":"reading_open", "function":id.function,
            "item":key, "reason":"Needs documentation", "source":source});
        args["batch"]["edits"]
            .as_array_mut()
            .unwrap()
            .push(json!({"edit":"batch", "edits":[open.clone()]}));
        let mut submission = control.clone();
        submission["function"]["arguments"] = json!(args.to_string());
        assert_first_pass_refusal(&mut session, &id, submission);
        // Restoring the exact reason passes the shared policy, even for a newly defined
        // kind whose form is not present in this synthetic function's ordinary gate.
        open["reason"] = json!("documentation pass");
        let edit: atlas_api::Edit = serde_json::from_value(open).unwrap();
        assert!(batch::first_pass(&edit), "{key}");
        // Control: removing only the extra reason permits the original batch through
        // the actual tool dispatcher and ordinary gate on the unchanged session.
        let outcome = run_submission(&mut session, &id, control.clone());
        assert!(outcome.accepted, "{key}: {outcome:?}");
    }
}

#[test]
fn first_pass_tool_errors_reason_is_exact_with_restored_control() {
    documentation_reason("step:errors", false);
}

#[test]
fn first_pass_tool_see_also_reason_is_exact_with_restored_control() {
    documentation_reason("step:see_also", false);
}

#[test]
fn first_pass_tool_internal_description_reason_is_exact_with_restored_control() {
    documentation_reason("function:", true);
}

fn documentation_reason(key: &str, internal: bool) {
    let fixture = Fixture::new();
    let (_, id, good) = if internal {
        target(&fixture)
    } else {
        super::documentation::public_target(&fixture)
    };
    let (id, good) = (&id, &good);
    let control = submit(&fixture, id, good, "doc-reason");
    let args: Value =
        serde_json::from_str(control["function"]["arguments"].as_str().unwrap()).unwrap();
    let doc = args["batch"]["edits"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| {
            e["edit"] == "reading_open"
                && if internal {
                    e["item"].as_str().unwrap().starts_with(key)
                } else {
                    e["item"] == key
                }
        })
        .unwrap();
    for (serial, (reason, deferral)) in [
        (json!("Needs documentation"), false),
        (json!("Documentation pass"), false),
        (json!("documentation  pass"), false),
        (json!("documentation pass "), true),
        (json!(" \tdocumentation pass\r\n\u{2003}"), true),
        (Value::Null, false),
    ]
    .into_iter()
    .enumerate()
    {
        let mut session = fixture.open(id, serial + 1).unwrap();
        let mut args = args.clone();
        args["batch"]["edits"]
            .as_array_mut()
            .unwrap()
            .retain(|e| e != doc);
        let mut doc = doc.clone();
        doc["reason"] = reason.clone();
        args["batch"]["edits"]
            .as_array_mut()
            .unwrap()
            .push(json!({"edit":"batch", "edits":[doc]}));
        let mut submission = control.clone();
        submission["function"]["arguments"] = json!(args.to_string());
        if deferral {
            let outcome = run_submission(&mut session, id, submission);
            assert!(outcome.accepted, "{reason:?}: {outcome:?}");
            continue;
        } else if reason.is_null() {
            // Removing the reason still reaches the ordinary completeness gate.
            let outcome = run_submission(&mut session, id, submission);
            assert!(!outcome.accepted, "{outcome:?}");
            let refusal: SubmitRefusal =
                serde_json::from_value(outcome.refused[0].clone()).unwrap();
            assert!(matches!(refusal, SubmitRefusal::Items { .. }));
            assert!(session
                .app
                .unsaved(session.app.revision())
                .unwrap()
                .is_empty());
        } else {
            assert_first_pass_refusal(&mut session, id, submission);
        }
        // Control: restoring the exact reason permits submission on the same app.
        let outcome = run_submission(&mut session, id, control.clone());
        assert!(outcome.accepted, "{outcome:?}");
    }
}

#[test]
fn accepted_dry_run_continues_to_real_submit_with_call_limit_control() {
    for bound in [1, 2] {
        let fixture = Fixture::new();
        let (scope, id, good) = target(&fixture);
        let real = submit(&fixture, &id, &good, "real-submit");
        let mut dry = real.clone();
        dry["id"] = json!("preview-submit");
        let mut args: Value =
            serde_json::from_str(dry["function"]["arguments"].as_str().unwrap()).unwrap();
        args["dry_run"] = json!(true);
        dry["function"]["arguments"] = json!(args.to_string());
        let transport = Tools::new([
            typed(&without_reasons(&good)),
            calls(vec![dry]),
            calls(vec![real]),
        ]);
        let (report, paths) = execute_configured(
            &fixture,
            &scope,
            &transport,
            None,
            1.try_into().unwrap(),
            Some(config(true, bound, 3)),
        );
        let outcome = report.escalated[0].outcome.as_ref().unwrap();
        assert_eq!(outcome.tool_calls, bound);
        assert_eq!(outcome.refusals, 0);
        assert_eq!(report.accepted.len(), usize::from(bound == 2));
        assert_eq!(
            paths.iter().map(|p| commits(p)).sum::<usize>(),
            usize::from(bound == 2)
        );
        let requests = transport.requests.borrow();
        let definition = requests[1]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["function"]["name"] == "submit_function")
            .unwrap();
        assert_eq!(
            definition["function"]["parameters"]["properties"]["dry_run"]["type"],
            "boolean"
        );
        if bound == 1 {
            assert_eq!(outcome.failure.as_deref(), Some("tool-call limit reached"));
            for path in &paths {
                assert!(git_at(path, &["diff", "fixture-base"]).is_empty());
                assert!(git_at(path, &["status", "--porcelain"]).is_empty());
            }
        } else {
            let message = requests[2]["messages"].as_array().unwrap().last().unwrap();
            assert_eq!(message["tool_call_id"], "preview-submit");
            let preview: Value =
                serde_json::from_str(message["content"].as_str().unwrap()).unwrap();
            assert_eq!(preview["dry_run"], true);
            assert_eq!(preview["accepted"], true);
            assert!(preview["c"].is_string());
            assert!(preview["function_steps"]["reading"]["items"].is_array());
            assert!(preview.get("applied").is_none());
            assert!(outcome.accepted);
        }
    }
}
