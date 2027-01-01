//! The actual MCP wire over recorded answers, with missing-answer and repaired controls.
use atlas_api::*;
use atlas_fake::Fake;
use serde_json::{json, Value};

fn wire(atlas: &mut dyn Atlas, rw: bool, calls: Vec<Value>) -> Vec<Value> {
    let mut messages = vec![
        json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{
            "protocolVersion":"2025-11-25","capabilities":{},
            "clientInfo":{"name":"synthetic-client-not-the-model","version":"1"}}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
    ];
    messages.extend(calls);
    let input = messages
        .iter()
        .map(Value::to_string)
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    let mut out = Vec::new();
    if rw {
        super::serve_rw(atlas, input.as_bytes(), &mut out).unwrap();
    } else {
        super::serve(atlas, input.as_bytes(), &mut out).unwrap();
    }
    String::from_utf8(out)
        .unwrap()
        .lines()
        .skip(1)
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn call(submission: &SubmitFunction) -> Value {
    let mut args = json!({"library":submission.function.library,
        "function":submission.function.function,"model":submission.model,"batch":submission.batch});
    if let Some(image) = &submission.function.image {
        args["image"] = json!(image);
    }
    json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{
        "name":"submit_function","arguments":args}})
}

pub(crate) fn submitted(atlas: &mut dyn Atlas, submission: &SubmitFunction) -> Value {
    let reply = wire(atlas, true, vec![call(submission)]).remove(0);
    assert!(
        reply.get("error").is_none(),
        "gate/save refusals are tool results: {reply}"
    );
    let result = &reply["result"];
    assert_eq!(
        serde_json::from_str::<Value>(result["content"][0]["text"].as_str().unwrap()).unwrap(),
        result["structuredContent"],
        "the text fallback retains the entire structured result"
    );
    result.clone()
}

pub(crate) fn previewed(atlas: &mut dyn Atlas, submission: &SubmitFunction, rw: bool) -> Value {
    let mut dry = call(submission);
    dry["params"]["arguments"]["dry_run"] = json!(true);
    wire(atlas, rw, vec![dry]).remove(0)["result"].clone()
}

fn recorded() -> SubmitFunction {
    Fake::tiny()
        .recording()
        .submissions
        .iter()
        .find(|(_, a)| a.is_ok())
        .unwrap()
        .0
        .clone()
}

#[test]
fn writing_is_refused_without_rw_with_rw_and_removed_recording_controls() {
    let mut fake = Fake::tiny();
    let mut submission = recorded();
    submission.against = fake.revision();
    let at = fake.revision();
    let list = json!({"jsonrpc":"2.0","id":1,"method":"tools/list"});
    let replies = wire(&mut fake, false, vec![list.clone(), call(&submission)]);
    assert!(replies[0]["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .any(|t| t["name"] == "submit_function"));
    assert!(replies[1]["error"]["message"]
        .as_str()
        .unwrap()
        .contains("--rw"));
    assert_eq!(fake.revision(), at);
    assert!(fake.history(at).unwrap().undo.is_empty());

    // Control: the identical call with write access reaches the recorded gate and saves.
    let replies = wire(&mut fake, true, vec![list, call(&submission)]);
    let tool = replies[0]["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "submit_function")
        .unwrap();
    assert_eq!(tool["annotations"]["readOnlyHint"], false);
    assert_eq!(tool["annotations"]["destructiveHint"], true);
    assert_eq!(
        tool["inputSchema"]["required"],
        json!(["library", "function", "model", "batch"])
    );
    assert_eq!(replies[1]["result"]["isError"], false, "{replies:?}");
    let answer = &replies[1]["result"]["structuredContent"];
    assert_eq!(answer["batch"], json!(submission.batch));
    let reading = fake.reading(fake.revision(), &submission.function).unwrap();
    assert!(reading.may_submit());
    assert!(!reading.complete());
    assert_eq!(
        answer["open"]["reading"].as_array().unwrap().len(),
        reading.open()
    );
    for (row, item) in answer["open"]["reading"]
        .as_array()
        .unwrap()
        .iter()
        .zip(reading.items.iter().filter(|i| !i.settled()))
    {
        assert_eq!(row["key"], item.key);
        assert_eq!(row["reason"], json!(item.left_open));
    }
    assert!(
        fake.unsaved(fake.revision()).unwrap().is_empty(),
        "Save must follow acceptance"
    );

    let mut less = Fake::tiny().recording().clone();
    less.submissions.clear();
    let mut less = Fake::new(less);
    let refused = submitted(&mut less, &submission);
    assert_eq!(refused["isError"], true);
    assert_eq!(refused["structuredContent"]["refusal"], "request");
    assert_eq!(less.revision(), at);
}

#[test]
fn recorded_refusals_cross_the_wire_unchanged_with_missing_answer_control() {
    let recording = Fake::tiny().recording().clone();
    for (submission, answer) in recording.submissions.iter().filter(|(_, a)| a.is_err()) {
        let mut fake = Fake::new(recording.clone());
        let at = fake.revision();
        let result = submitted(&mut fake, submission);
        assert_eq!(result["isError"], true);
        assert_eq!(
            result["structuredContent"],
            json!(answer.as_ref().unwrap_err())
        );
        assert_eq!(fake.revision(), at);
        assert!(fake.history(at).unwrap().undo.is_empty());
        let mut less = recording.clone();
        less.submissions.clear();
        assert_ne!(
            submitted(&mut Fake::new(less), submission)["structuredContent"],
            result["structuredContent"],
            "the wire must call the gate, not invent its refusals"
        );
    }
}

#[test]
fn malformed_submission_arguments_are_protocol_errors_with_valid_submission_control() {
    let request = recorded();
    let valid = call(&request);
    let mut calls = Vec::new();
    for key in ["library", "function", "model", "batch"] {
        let mut missing = valid.clone();
        missing["params"]["arguments"]
            .as_object_mut()
            .unwrap()
            .remove(key);
        calls.push(missing);
    }
    for (key, value) in [
        ("model", json!("")),
        ("library", json!(1)),
        ("batch", json!({"edit":"absent"})),
        ("extra", json!(true)),
        ("dry_run", json!("true")),
        ("dry_run", Value::Null),
    ] {
        let mut bad = valid.clone();
        bad["params"]["arguments"][key] = value;
        calls.push(bad);
    }
    let mut fake = Fake::tiny();
    let at = fake.revision();
    for reply in wire(&mut fake, true, calls) {
        assert_eq!(reply["error"]["code"], -32602, "{reply}");
    }
    assert_eq!(fake.revision(), at);
    // Control: restoring all four typed arguments reaches the gate and Save.
    assert_eq!(submitted(&mut fake, &request)["isError"], false);
}

#[test]
fn dry_runs_work_without_rw_and_project_pending_c_and_reading_with_recording_controls() {
    let recording = Fake::tiny().recording().clone();
    assert!(!recording.submission_previews.is_empty());
    for (submission, expected) in &recording.submission_previews {
        let preview = expected.as_ref().unwrap();
        let mut fake = Fake::new(recording.clone());
        let at = fake.revision();
        let before = fake.reading(at, &submission.function).unwrap();
        let mut dry = call(submission);
        dry["params"]["arguments"]["dry_run"] = json!(true);
        let result = previewed(&mut fake, submission, false);
        let answer = &result["structuredContent"];
        assert_eq!(result["isError"], preview.refusal.is_some());
        assert_eq!(answer["c"], preview.c);
        assert_eq!(
            answer["function_steps"],
            super::function_steps_value(preview.steps.as_ref(), &preview.reading)
        );
        assert_eq!(answer.get("applied"), None);
        assert_eq!(answer.get("save"), None);
        if let Some(refusal) = &preview.refusal {
            let mut gate = answer.clone();
            for key in ["dry_run", "c", "function_steps"] {
                gate.as_object_mut().unwrap().remove(key);
            }
            assert_eq!(gate, json!(refusal));
            assert_eq!(submitted(&mut fake, submission)["structuredContent"], gate);
        } else {
            assert_eq!(answer["accepted"], true);
        }
        assert_eq!(fake.revision(), at);
        assert_eq!(fake.reading(at, &submission.function).unwrap(), before);
        assert!(fake.history(at).unwrap().undo.is_empty());
        let mut less = recording.clone();
        less.submission_previews.clear();
        let missing = wire(&mut Fake::new(less), false, vec![dry]).remove(0);
        assert_eq!(missing["result"]["isError"], true);
        assert_ne!(missing["result"]["structuredContent"], *answer);
    }
}

/// What a run leaves out is in the dry run's answer (atl-107.119). The control has nothing to say.
#[test]
fn a_dry_run_gives_the_notes_of_the_preview() {
    let mut recording = Fake::tiny().recording().clone();
    let at = recording
        .submission_previews
        .iter()
        .position(|(_, p)| p.as_ref().is_ok_and(|p| p.refusal.is_none()))
        .unwrap();
    let submission = recording.submission_previews[at].0.clone();
    let answer = |recording| {
        previewed(&mut Fake::new(recording), &submission, false)["structuredContent"].clone()
    };
    assert!(answer(recording.clone()).get("notes").is_none());
    let preview = recording.submission_previews[at].1.as_mut().unwrap();
    preview.notes = vec!["the record of run synth-a leaves out broken".into()];
    assert_eq!(
        answer(recording)["notes"],
        json!(["the record of run synth-a leaves out broken"])
    );
}

#[test]
fn save_refusal_reports_whole_submission_rollback_with_successful_save_control() {
    let request = recorded();
    let mut recording = Fake::tiny().recording().clone();
    recording.save_refused = vec![FileRefused {
        library: request.function.library.clone(),
        file: "annotations".into(),
        platform: None,
        path: "annotations/synthetic.yaml".into(),
        why: "synthetic disk race after acceptance".into(),
        changed_on_disk: true,
        faults: vec![],
        edit: None,
    }];
    let mut fake = Fake::new(recording);
    let result = submitted(&mut fake, &request);
    assert_eq!(result["isError"], true, "{result}");
    let answer = &result["structuredContent"];
    assert!(answer["applied"].is_object());
    assert_eq!(answer["rolled_back"], true, "{result}");
    assert!(answer["message"].as_str().unwrap().contains("rolled back"));
    assert_eq!(answer["save"]["refused"][0]["changed_on_disk"], true);
    assert!(fake.unsaved(fake.revision()).unwrap().is_empty());
    assert!(fake.history(fake.revision()).unwrap().undo.is_empty());
    assert!(fake.history(fake.revision()).unwrap().redo.is_empty());
    let mut control = Fake::tiny();
    assert_eq!(
        submitted(&mut control, &request)["structuredContent"]["rolled_back"],
        false
    );
}

/// The wire takes the edit that declares a function variadic and hands it to the gate, here to a
/// recording that holds no answer to it; an edit of no such kind never leaves the wire.
#[test]
fn a_variadic_edit_reaches_the_gate_with_an_unknown_edit_control() {
    let mut fake = Fake::tiny();
    let mut submission = recorded();
    submission.batch = Edit::Batch {
        edits: vec![Edit::Variadic {
            function: submission.function.clone(),
            source: Source::ModelReading {
                model: submission.model.clone(),
                image: "invented.sprx".into(),
                at: "0x100".into(),
                insn: "test al, al".into(),
            },
            also: vec![],
        }],
    };
    let mut dry = call(&submission);
    dry["params"]["arguments"]["dry_run"] = json!(true);
    let edit = &dry["params"]["arguments"]["batch"]["edits"][0];
    assert_eq!(edit["edit"], "variadic");
    let list = json!({"jsonrpc":"2.0","id":1,"method":"tools/list"});
    let tools = wire(&mut fake, false, vec![list]).remove(0).to_string();
    assert!(
        tools.contains("{edit: variadic, function, source}"),
        "a model is told of it"
    );
    let reply = wire(&mut fake, false, vec![dry.clone()]).remove(0);
    assert!(reply.get("error").is_none(), "{reply}");
    dry["params"]["arguments"]["batch"]["edits"][0]["edit"] = json!("variadics");
    let reply = wire(&mut fake, false, vec![dry]).remove(0);
    assert!(
        reply["error"]["message"]
            .as_str()
            .unwrap()
            .contains("unknown variant"),
        "{reply}"
    );
}
