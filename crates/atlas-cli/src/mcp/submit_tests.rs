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
fn writing_is_hidden_and_refused_without_rw_with_rw_and_removed_recording_controls() {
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
        .all(|t| t["name"] != "submit_function"));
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
