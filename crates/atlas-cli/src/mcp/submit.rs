//! Interactive submission is only an API gate call followed by the ordinary save.
use super::{invalid, pretty, string, Access, RpcResult, Server};
use atlas_api::{words, Edit, FunctionId, Refusal, SubmitFunction};
use serde_json::{json, Value};

pub(super) fn definition() -> Value {
    json!({
        "name":"submit_function",
        "description":"Submit one function's whole sourced names/ and annotations/ batch, including ReadingOpen reasons for items left open. Calls the same Atlas gate as the GUI, then saves accepted edits to the current working tree. A preflight refusal writes nothing and undoes and forgets the submission. A later write failure retains changes and reports written and unwritten files with rolled_back=false. Never commits or sets ready. model is the model id, not MCP clientInfo. Every ModelReading or ModelRun source must name that model. Optional dry_run=true works without --rw: inspect the same gate, resulting function_c C and function_steps reading without applying or saving anything. Returns structured gate refusals unchanged, or applied choices, open items and the ordinary save report.",
        "inputSchema":{"type":"object","properties":{
            "library":{"type":"string","minLength":1},
            "function":{"type":"string","minLength":1,"description":"NID or fn_<address>, as returned by next_function/function_steps; optional image selects the measured binary."},
            "image":{"type":"string","minLength":1},
            "model":{"type":"string","minLength":1},
            "dry_run":{"type":"boolean","default":false,"description":"Preview the batch through the ordinary gate; return resulting C and reading even on item refusals. Writes nothing; no --rw required."},
            "batch":{"type":"object","description":"Atlas Edit::Batch JSON. Each choice uses the ordinary API edit and its source; reading_open uses function, item, reason and source; reason null removes one. A public function measured variadic takes {edit: variadic, function, source} instead of arity, with only the parameters before its variable list, at least one: how many there are is your reading, each sourced, since no measured bound says it. A new set of constants goes with the function that returns or takes it: {edit: constant_own, library, set: SceTinyMode, kind: enum, base: int32_t, of: {of: returns, function}, rows: [{value: '0', name: SCE_TINY_MODE_NONE, source}], source}; for a parameter of is {of: param, function, index}, for a field of a structure it is given {of: field, function, layout, index}. A row's source is an instruction of the function or of a direct callee, or data that one of them refers to: at is the address in the operand, insn the bytes there ('01 00 00 00'). The instruction names the row's number: a compare for equal, a test of its one bit, a bt of a constant mask by the value, the jump of a switch or the load of a table indexed by the value, the lea of a table searched for it, or the mov that makes it where it is returned; the bytes of a table count only for the rows that the code compares the value with or returns; a range (cmp x, 2 and ja), a copy or a call names none and is refused, and so is a number asked of something that is not followed to the value. A row of a field's set may instead cite another image that gives the structure to a function of the library: image is its file name, at and insn the instruction there that tests the field with that value. The new set's name is one that nothing has as a type yet. Another function uses the set by its name as the type of a param, returns or field edit. constant_value adds a value to a set the function uses. It also replaces the source of a value that is there, with the value and the name as they are, also where other functions use the set; a person's source is never replaced, and a value that has one is not removed or moved. An edit that leaves out name_source or note keeps it; note \"\" removes the note. Beside source, a row and constant_value may have name_source, a constant of the system's own files that the name is taken from, as sony_constants answers it, with your model id added as model: {kind: sony-constant, model, image, platform, firmware, type, field, value, integer}. It backs the name only, and is held to the store at once. Where its number is not the value's, the value needs a note that says why it is the same constant. A value that is there already may get a name_source by constant_value with its value, name and source unchanged, also where other functions use the set. A stale (orphan or moved) reason, of any kind of key, must be removed before a new one is given under its key. A variable: reason follows its variable by type and first use when the decompiler renumbers. Where the variables of one type and first use are not as many as their reasons, all those reasons are stale: read the C, remove every stale one with reason null, orphans too, and give each variable still open a new reason; never carry an old text over by its key. A reason is taken only for what function_steps shows open. A variable: or local: key is of the resulting C, as dry_run shows it: give no reason for a variable the batch names, a local its choices take out of the C or a global that one it types covers. Model evidence: {kind: model-reading, model, image, at, insn}. The type of a structure's field may instead cite a console run, {kind: model-run, model, run, tag}, where a value known of that observation shows a field of that width at its offset; its name still needs a model-reading. The number of a constant, in constant_value or a row of constant_own, may cite a run the same way, where the observation tag holds that number beside what a person at the console did or saw and is of a field that has the set as its type. Where no measurement gives a structure's size and the types tool says that the library hands on a constant number with its pointer, {edit: structure_size, layout, size, source} sets it after the structure edit that names it: the source is a model-reading of the instruction that sets the number, and by citing it you say that you read the number as the length in bytes, not as a count, a command or a flag. The name of an error code is Sony's own: {edit: error_name, function, code, name, source}, with the name and source function_steps shows under error_names and your model id added to the source as model; a code the function's errors do not hold needs `returned` too, a model-reading of where it is returned. It is held to the store's table at once, and a person's name stays. Only returns, arity and parameter name/type choices for an export measured as one indirect jmp may cite another image, beside the rows of a field's set: set source.image to a measured caller on the same platform and firmware, in a function whose import binding calls this NID. The name and the type of a parameter that the function passes on unchanged to a system call, on every way through it, may cite a call of the function in another system image of that platform and firmware, measured or not: image is its file name, at and insn the call. Other steps and functions retain the entry-image rule. See docs/mcp.md for examples.",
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
            if !["library", "function", "image", "model", "batch", "dry_run"]
                .contains(&key.as_str())
            {
                return Err(invalid(format!("Unknown argument: {key}")));
            }
        }
        let dry_run = match args.get("dry_run") {
            None => false,
            Some(Value::Bool(value)) => *value,
            Some(_) => return Err(invalid("dry_run needs a boolean")),
        };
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
        let submission = SubmitFunction {
            against: self.atlas.revision(),
            function: function.clone(),
            model,
            batch: batch.clone(),
        };
        if dry_run {
            return Ok(match self.atlas.preview_submit_function(submission) {
                Ok(preview) => {
                    let mut answer = preview
                        .refusal
                        .as_ref()
                        .map_or_else(|| json!({"accepted":true}), |refusal| json!(refusal));
                    answer["dry_run"] = json!(true);
                    answer["c"] = json!(preview.c);
                    if !preview.notes.is_empty() {
                        answer["notes"] = json!(preview.notes);
                    }
                    answer["function_steps"] =
                        super::function_steps_value(preview.steps.as_ref(), &preview.reading);
                    result(answer, preview.refusal.is_some())
                }
                Err(refusal) => result(json!(refusal), true),
            });
        }
        let Access::Write(atlas) = &mut self.atlas else {
            return Err(invalid(
                "submit_function requires atlas-cli mcp --rw unless dry_run is true",
            ));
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
                    "needs":words::reading_needs(i),"reason":i.left_open,"stale":i.stale})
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
                    .filter(|s| s.takes_reason())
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
        match atlas.save_submission(atlas.revision()) {
            Ok(report) => {
                let rolled_back = report.rolled_back;
                let refused = !report.save.refused.is_empty();
                answer["save"] = json!(report.save);
                answer["written"] = json!(report.written);
                answer["not_written"] = json!(report.not_written);
                answer["rolled_back"] = json!(rolled_back);
                answer["revision"] = json!(atlas.revision());
                if rolled_back {
                    answer["message"] = json!("Save refused; the whole submission was rolled back in the session. See the save report for file outcomes.");
                }
                if refused && !rolled_back {
                    answer["message"] = json!("Save failed while writing; no rollback was attempted. Written files and pending session changes are retained.");
                    answer["surviving_changes"] = json!(atlas.unsaved(atlas.revision()).ok());
                }
                let is_error = refused || answer.get("details_refusal").is_some();
                Ok(result(answer, is_error))
            }
            Err(why) => {
                answer["save_refusal"] = json!(why);
                answer["rolled_back"] = json!(false);
                answer["revision"] = json!(atlas.revision());
                answer["surviving_changes"] = json!(atlas.unsaved(atlas.revision()).ok());
                Ok(result(answer, true))
            }
        }
    }
}
