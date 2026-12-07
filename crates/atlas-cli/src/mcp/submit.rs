//! Interactive submission is only an API gate call followed by the ordinary save.
use super::{invalid, pretty, string, Access, RpcResult, Server};
use atlas_api::{words, Command, Edit, FunctionId, Refusal, StepState, SubmitFunction};
use serde_json::{json, Value};

pub(super) fn definition() -> Value {
    json!({
        "name":"submit_function",
        "description":"Submit one function's whole sourced names/ and annotations/ batch, including ReadingOpen reasons for items left open. Calls the same Atlas gate as the GUI, then saves accepted edits to the current working tree. Never commits or sets ready. model is the model id, not MCP clientInfo. Every ModelReading source must name that model. Returns structured gate refusals unchanged, or applied choices, open items and the ordinary save report.",
        "inputSchema":{"type":"object","properties":{
            "library":{"type":"string","minLength":1},
            "function":{"type":"string","minLength":1,"description":"NID or fn_<address>, as returned by next_function/function_steps; optional image selects the measured binary."},
            "image":{"type":"string","minLength":1},
            "model":{"type":"string","minLength":1},
            "batch":{"type":"object","description":"Atlas Edit::Batch JSON. Each choice uses the ordinary API edit and its source; reading_open uses function, item, reason and source. Model evidence: {kind: model-reading, model, image, at, insn}. See docs/mcp.md for examples.",
                "properties":{"edit":{"const":"batch"},"edits":{"type":"array","minItems":1,
                    "items":{"type":"object","properties":{"edit":{"type":"string"}},"required":["edit"]}}},
                "required":["edit","edits"],"additionalProperties":false}
        },"required":["library","function","model","batch"],"additionalProperties":false},
        "annotations":{"readOnlyHint":false,"destructiveHint":true,"idempotentHint":false,"openWorldHint":false}
    })
}

fn result(value: Value, is_error: bool) -> Value {
    json!({"content":[{"type":"text","text":pretty(value.clone())}],
        "structuredContent":value,"isError":is_error})
}

impl Server<'_> {
    pub(super) fn submit(&mut self, args: &Value) -> RpcResult {
        for key in args.as_object().expect("validated object").keys() {
            if !["library", "function", "image", "model", "batch"].contains(&key.as_str()) {
                return Err(invalid(format!("Unknown argument: {key}")));
            }
        }
        let function = FunctionId {
            library: string(args, "library")?.into(),
            function: string(args, "function")?.into(),
            image: args
                .get("image")
                .map(|_| string(args, "image").map(str::to_string))
                .transpose()?,
        };
        let model = string(args, "model")?.into();
        let batch: Edit = serde_json::from_value(args["batch"].clone())
            .map_err(|e| invalid(format!("batch needs Atlas Edit JSON: {e}")))?;
        let Access::Write(atlas) = &mut self.atlas else {
            return Err(invalid("submit_function requires atlas-cli mcp --rw"));
        };
        let submission = SubmitFunction {
            against: atlas.revision(),
            function: function.clone(),
            model,
            batch: batch.clone(),
        };
        let applied = match atlas.submit_function(submission) {
            Ok(applied) => applied,
            Err(refusal) => return Ok(result(json!(refusal), true)),
        };
        // These are view queries, not a second completeness or provenance gate.
        let details = (|| -> Result<Value, Refusal> {
            let at = atlas.revision();
            let changes = atlas.unsaved(at)?;
            let reading = atlas.reading(at, &function)?;
            let reading: Vec<_> = reading
                .items
                .iter()
                .filter(|i| !i.settled())
                .map(|i| {
                    json!({"key":i.key,"label":words::reading_label(i),
                    "needs":words::reading_needs(i),"reason":i.left_open})
                })
                .collect();
            let names: Vec<_> = if function.function.starts_with("fn_") {
                Vec::new()
            } else {
                let steps = match atlas.steps(at, &function) {
                    Ok(steps) => steps.steps,
                    // A shared export can have code and annotations in this image without
                    // public names measurements. Reading above already resolved the function.
                    Err(Refusal::NotFound { .. }) if function.image.is_some() => Vec::new(),
                    Err(why) => return Err(why),
                };
                steps
                    .iter()
                    .filter(|s| s.kind != "ready" && s.state != StepState::Done)
                    .map(|s| {
                        json!({"key":words::step_key(s),"label":words::step_row_label(s),
                        "value":words::step_row_value(s, s.state),"notes":s.notes})
                    })
                    .collect()
            };
            Ok(json!({"applied":applied,"batch":batch,"changes":changes,
                "open":{"names":names,"reading":reading}}))
        })();
        let mut answer = match details {
            Ok(answer) => answer,
            Err(why) => json!({"applied":applied,"batch":batch,"details_refusal":why}),
        };
        if self.coordinated {
            return Ok(result(answer, false));
        }
        // Save is deliberately unconfirmed: an on-disk change belongs to the owner.
        if let Err(why) = atlas.command(Command {
            against: atlas.revision(),
            edit: Edit::Save { confirmed: vec![] },
        }) {
            answer["save_refusal"] = json!(why);
            return Ok(result(answer, true));
        }
        match atlas.history(atlas.revision()) {
            Ok(history) => {
                let report = history.last_save.unwrap_or_default();
                let refused = !report.refused.is_empty();
                answer["save"] = json!(report);
                let is_error = refused || answer.get("details_refusal").is_some();
                Ok(result(answer, is_error))
            }
            Err(why) => {
                answer["save_refusal"] = json!(why);
                Ok(result(answer, true))
            }
        }
    }
}
