use std::cell::RefCell;

use atlas_fake::Fake;

use super::*;

mod platform;
mod project;

#[test]
fn libc_parameter_reading_and_source_reach_describe_unchanged() {
    let fake = Fake::tiny();
    let id = fake
        .recording()
        .readings
        .iter()
        .find(|r| r.items.iter().any(|i| i.label.starts_with("scp (libc's `")))
        .expect("libc export reading recorded")
        .function
        .clone();
    let reading = fake.reading(fake.revision(), &id).unwrap();
    let item = reading
        .items
        .iter()
        .find(|i| i.label.starts_with("scp (libc's `"))
        .expect("libc parameter source recorded");
    assert!(item.settled());
    let sent = serde_json::to_value(context(&fake, &id).unwrap()).unwrap();
    assert_eq!(sent["reading"], json!(reading));
    // Control: opening that same item in the API must remain open in the prompt.
    let mut less = fake.recording().clone();
    let r = less.readings.iter_mut().find(|r| r.function == id).unwrap();
    r.items
        .iter_mut()
        .find(|i| i.key == item.key)
        .unwrap()
        .needs
        .push(atlas_api::ReadingNeed::Name);
    let open = serde_json::to_value(context(&Fake::new(less), &id).unwrap()).unwrap();
    assert_ne!(open["reading"], sent["reading"]);
    assert!(open["reading"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|i| i["key"] == item.key && i["needs"] == json!(["name"])));
}

#[test]
fn caller_context_is_bounded_and_keeps_measurements_with_removal_controls() {
    let fake = Fake::tiny();
    let id = function(&fake, "sceTinyTakesPath");
    let mut recording = fake.recording().clone();
    let (_, sites) = recording
        .code_views
        .call_sites
        .iter_mut()
        .find(|(f, _)| f == &id)
        .unwrap();
    let sites = sites.as_mut().unwrap();
    let reached = sites
        .groups
        .iter()
        .flat_map(|g| &g.sites)
        .find(|s| matches!(s.record, atlas_api::SiteRecord::Reached { .. }))
        .unwrap()
        .clone();
    let group = &mut sites.groups[0];
    group.sites = (0..atlas_api::CALLERS_PER_SOURCE + 2)
        .map(|i| atlas_api::CallSite {
            at: reached.at + i as u64,
            ..reached.clone()
        })
        .collect();
    let expected = sites.caller_summary();
    let ctx = context(&Fake::new(recording.clone()), &id).unwrap();
    let sent = serde_json::to_value(&ctx).unwrap();
    assert_eq!(sent["callers"], json!(expected));
    assert_eq!(expected.groups[0].total, atlas_api::CALLERS_PER_SOURCE + 2);
    assert_eq!(
        expected.groups[0].sites.len(),
        atlas_api::CALLERS_PER_SOURCE
    );
    assert_eq!(expected.groups[0].sites[0].record, reached.record);
    let mut unbounded = sent.clone();
    unbounded["callers"] = json!(Fake::new(recording.clone())
        .call_sites(fake.revision(), &id)
        .unwrap());
    assert_ne!(
        unbounded["callers"], sent["callers"],
        "control: rich unbounded API rows cannot replace the summary"
    );
    recording
        .code_views
        .call_sites
        .iter_mut()
        .find(|(f, _)| f == &id)
        .unwrap()
        .1
        .as_mut()
        .unwrap()
        .groups[0]
        .sites
        .clear();
    let removed =
        serde_json::to_value(context(&Fake::new(recording.clone()), &id).unwrap()).unwrap();
    assert_ne!(
        removed["callers"], sent["callers"],
        "control: removing callers changes the prompt"
    );
    recording.code_views.call_sites.clear();
    let unavailable = context(&Fake::new(recording), &id).unwrap();
    assert!(unavailable.callers.groups.is_empty());
    assert!(
        !unavailable.callers.problems.is_empty(),
        "control: an unavailable caller query stays explicit"
    );
}

#[test]
fn context_keeps_unknown_images_refused_with_base_context_as_control() {
    let fake = Fake::tiny();
    let base = function(&fake, "sceTinyTakesPath");
    let alternate = FunctionId::in_image(&base.library, &base.function, "alternate.sprx");
    // The recorded fake remains base-only; an unrecorded image must still refuse.
    assert!(context(&fake, &alternate).is_err());
    assert_eq!(context(&fake, &base).unwrap().function, base);
}

#[test]
fn internal_context_uses_annotations_and_missing_address_is_refused() {
    let fake = Fake::tiny();
    let f = FunctionId::base("libSceTiny", "fn_600");
    assert!(
        fake.declaration(fake.revision(), &f).is_err(),
        "control: public declaration cannot read an internal function"
    );
    let ctx = context(&fake, &f).unwrap();
    assert!(ctx.nids.is_empty());
    assert!(
        matches!(ctx.declaration, Declaration::Internal(ref internal) if *internal == fake.internal(fake.revision(), &f).unwrap())
    );
    assert_eq!(
        ctx.callers,
        fake.call_sites(fake.revision(), &f)
            .unwrap()
            .caller_summary()
    );
    assert!(ctx.callers.groups.iter().any(|g| !g.sites.is_empty()));
    let mut missing_callers = fake.recording().clone();
    missing_callers
        .code_views
        .call_sites
        .retain(|(id, _)| id != &f);
    let missing_callers = context(&Fake::new(missing_callers), &f).unwrap();
    assert!(missing_callers.callers.groups.is_empty());
    assert!(
        !missing_callers.callers.problems.is_empty(),
        "control: removing the internal caller recording cannot silently erase evidence"
    );
    let mut r = fake.recording().clone();
    r.code_views.internals.retain(|(id, _)| id != &f);
    assert!(
        context(&Fake::new(r), &f).is_err(),
        "control: internal declaration is required even with C and assembly present"
    );
    let absent = FunctionId::base(f.library, "fn_ffffffff");
    assert!(context(&fake, &absent).is_err());
}

#[test]
fn batch_conversion_keeps_model_provenance_and_refuses_unrepresentable_choices() {
    let insns = BTreeMap::from([(256, "mov eax, edi".into()), (258, "ret".into())]);
    let value = sample(&insns);
    let function = FunctionId::base("libInvented", "AAAAAAAAAAA");
    let convert = |value: &Value, function: &FunctionId, model: &str, image: &str| {
        batch::convert(
            answer::parse(&value.to_string(), &insns)?,
            function,
            model,
            image,
        )
    };
    let proposal = convert(&value, &function, "invented/model", "invented.sprx").unwrap();
    let atlas_api::Edit::Batch { edits } = &proposal.batch else {
        panic!("expected a batch")
    };
    assert_eq!(edits.len(), 8);
    let expected = json!({"kind":"model-reading","model":"invented/model","image":"invented.sprx","at":"0x100","insn":"mov eax, edi"});
    let correct = |batch: &Value| {
        batch["edits"].as_array().is_some_and(|edits| {
            edits.len() == 8
                && edits
                    .iter()
                    .all(|edit| edit["edit"] == "function_name" || edit["source"] == expected)
        })
    };
    let serialized = serde_json::to_value(&proposal.batch).unwrap();
    assert!(correct(&serialized));
    for key in ["model", "image", "at", "insn"] {
        let mut broken = serialized.clone();
        broken["edits"][1]["source"]
            .as_object_mut()
            .unwrap()
            .remove(key);
        assert!(!correct(&broken), "control: missing {key} provenance");
    }
    let mut empty = serialized.clone();
    empty["edits"] = json!([]);
    assert!(!correct(&empty), "control: an answer without conversion");
    assert!(batch::first_pass(&proposal.batch));
    assert!(edits.iter().any(|e| matches!(e, atlas_api::Edit::Local(_))));
    assert!(edits
        .iter()
        .any(|e| matches!(e, atlas_api::Edit::Returns { ty, .. } if ty == "int")));
    assert!(edits
        .iter()
        .any(|e| matches!(e, atlas_api::Edit::Arity { arity: 1, .. })));
    assert!(edits.iter().any(|e| matches!(e, atlas_api::Edit::Param { index: 0, part: atlas_api::Part::Name, text, .. } if text == "value")));
    assert!(edits.iter().any(|e| matches!(e, atlas_api::Edit::Param { index: 0, part: atlas_api::Part::Type, text, .. } if text == "int")));
    for index in 0..edits.len() {
        let mut missing = serialized.clone();
        missing["edits"].as_array_mut().unwrap().remove(index);
        assert!(
            !correct(&missing),
            "control: a dropped choice fails conversion check"
        );
    }
    assert!(edits
        .iter()
        .any(|e| matches!(e, atlas_api::Edit::Label { address: 512, .. })));
    assert!(edits.iter().any(|e| matches!(
        e,
        atlas_api::Edit::GlobalVariable {
            at: 768,
            size: 4,
            ..
        }
    )));
    assert!(!serialized.to_string().contains("ready"));
    assert_eq!(
        serde_json::to_value(&proposal.answer).unwrap(),
        value,
        "confidence is retained beside the batch"
    );
    for (pointer, replacement, why) in [
        (
            "/internal_functions/0/signature/value/variadic",
            json!(true),
            "variadic",
        ),
        (
            "/internal_functions/0/parameter_names",
            json!([]),
            "parameter names",
        ),
        ("/globals/0/size", json!(0), "minimum"),
        ("/name/evidence/0/address", json!(999), "does not match"),
        (
            "/locals/0/ty/evidence/0",
            json!({"address":258,"instruction":"ret"}),
            "same instruction",
        ),
        ("/name", Value::Null, "expected object"),
    ] {
        let mut broken = value.clone();
        *broken.pointer_mut(pointer).unwrap() = replacement;
        assert!(
            convert(&broken, &function, "invented/model", "invented.sprx")
                .unwrap_err()
                .contains(why),
            "{pointer}"
        );
    }
    // A variadic signature gives the ellipsis and no count; a fixed one, above, the count alone.
    let mut variadic = value.clone();
    variadic["signature"]["value"]["variadic"] = json!(true);
    let proposal = convert(&variadic, &function, "invented/model", "invented.sprx").unwrap();
    let batch = serde_json::to_value(&proposal.batch).unwrap();
    let made = |kind: &str| {
        let edits = batch["edits"].as_array().unwrap();
        edits.iter().filter(|e| e["edit"] == kind).count()
    };
    assert_eq!((made("variadic"), made("arity"), made("param")), (1, 0, 2));
    assert!(correct(&batch), "its source is the signature's: {batch}");
    assert!(batch::first_pass(&proposal.batch));
    variadic["signature"]["value"]["parameter_types"] = json!([]);
    variadic["parameters"] = json!([]);
    assert!(
        convert(&variadic, &function, "invented/model", "invented.sprx")
            .unwrap_err()
            .contains("fixed parameters")
    );
    let mut extra = value.clone();
    extra["signature"]["evidence"]
        .as_array_mut()
        .unwrap()
        .push(json!({"address":258,"instruction":"ret"}));
    assert!(
        convert(&extra, &function, "invented/model", "invented.sprx")
            .unwrap_err()
            .contains("exactly one")
    );
    for (model, image) in [("", "invented.sprx"), ("invented/model", "")] {
        assert!(convert(&value, &function, model, image).is_err());
    }
    for (ty, why) in [
        ("double", "zero integer arity for a nonempty parameter list"),
        ("struct Invented", "parameter 0"),
        ("InventedType", "parameter 0"),
        ("int [2]", "parameter 0"),
    ] {
        let mut unsupported = value.clone();
        unsupported["signature"]["value"]["parameter_types"] = json!([ty]);
        unsupported["parameters"][0]["ty"]["value"] = json!(ty);
        assert!(
            convert(&unsupported, &function, "invented/model", "invented.sprx")
                .unwrap_err()
                .contains(why),
            "{ty} must be refused explicitly; the original integer signature is the control"
        );
    }
    let mut no_args = value.clone();
    no_args["parameters"] = json!([]);
    no_args["signature"]["value"]["parameter_types"] = json!([]);
    let no_args = convert(&no_args, &function, "invented/model", "invented.sprx").unwrap();
    let atlas_api::Edit::Batch { edits } = no_args.batch else {
        panic!("expected batch")
    };
    assert!(edits
        .iter()
        .any(|edit| matches!(edit, atlas_api::Edit::Arity { arity: 0, .. })));
    assert!(!edits
        .iter()
        .any(|edit| matches!(edit, atlas_api::Edit::NoArguments { .. })));
    let internal = FunctionId::base(function.library, "fn_100");
    let proposal = convert(&value, &internal, "invented/model", "invented.sprx").unwrap();
    assert!(batch::first_pass(&proposal.batch));
    let atlas_api::Edit::Batch { edits } = proposal.batch else {
        panic!("expected batch")
    };
    assert!(
        edits.iter().all(|edit| matches!(
            edit,
            atlas_api::Edit::Label { .. }
                | atlas_api::Edit::Local(_)
                | atlas_api::Edit::GlobalVariable { .. }
        )),
        "an internal function writes only annotations"
    );
}

fn function(fake: &Fake, name: &str) -> FunctionId {
    fake.recording()
        .c
        .iter()
        .find(|c| c.name == name)
        .unwrap()
        .function
        .clone()
}

fn sample(instructions: &BTreeMap<u64, String>) -> Value {
    let (&address, instruction) = instructions.iter().next().unwrap();
    let choice = |value: Value| json!({"value":value,"confidence":0.75,"evidence":[{"address":address,"instruction":instruction}]});
    let signature = choice(json!({"return_type":"int","parameter_types":["int"],"variadic":false}));
    json!({"name":choice(json!("sceInventedFunction")),"signature":signature,
        "parameters":[{"position":0,"name":choice(json!("value")),"ty":choice(json!("int"))}],
        "locals":[{"storage":{"register":{"register":"rax","at":"0x100"}},"name":choice(json!("invented_value")),"ty":choice(json!("int"))}],
        "internal_functions":[{"address":512,"parameter_names":[choice(json!("value"))],"name":choice(json!("invented_helper")),"signature":signature}],
        "globals":[{"address":768,"size":4,"name":choice(json!("invented_value")),"ty":choice(json!("int"))}]})
}

fn completion(answer: &Value) -> Value {
    json!({"choices":[{"message":{"content":answer.to_string()},"finish_reason":"stop"}],
        "usage":{"prompt_tokens":120,"completion_tokens":40,"total_tokens":160,
            "prompt_tokens_details":{"cached_tokens":80,"cache_write_tokens":20}}})
}

struct FakeTransport {
    response: Value,
    requests: RefCell<Vec<Value>>,
}
impl Transport for FakeTransport {
    fn complete(&self, request: &Value) -> Result<String, transport::Failure> {
        self.requests.borrow_mut().push(request.clone());
        Ok(self.response.to_string())
    }
}

#[test]
fn two_functions_have_identical_prefix_bytes_and_function_last_with_controls() {
    let fake = Fake::tiny();
    let a = Prompt::new(&context(&fake, &function(&fake, "sceTinyPassesSecond")).unwrap());
    let b = Prompt::new(&context(&fake, &function(&fake, "sceTinyTakesPath")).unwrap());
    assert_eq!(a.prefix.as_bytes(), b.prefix.as_bytes());
    assert_ne!(a.function.as_bytes(), b.function.as_bytes());
    let correct = |request: &Value| {
        request["messages"]
            .as_array()
            .is_some_and(|messages| messages.len() == 2)
            && request["messages"][0] == json!({"role":"system","content":a.prefix})
            && request["messages"][1]["role"] == "user"
            && request["messages"][1]["content"]
                .as_str()
                .is_some_and(|s| s.starts_with("FUNCTION_CONTEXT\n"))
    };
    for prompt in [&a, &b] {
        let request = prompt.request("invented/model");
        assert!(correct(&request));
        let bytes = format!("{}\n{}", prompt.prefix, prompt.function).into_bytes();
        assert!(bytes.starts_with(a.prefix.as_bytes()));
        assert!(bytes.ends_with(prompt.function.as_bytes()));
        let mut reordered = request.clone();
        reordered["messages"].as_array_mut().unwrap().reverse();
        assert!(!correct(&reordered), "control: function before prefix");
        let mut missing = request.clone();
        missing["messages"].as_array_mut().unwrap().remove(0);
        assert!(!correct(&missing), "control: no prefix");
        let mut polluted = request;
        polluted["messages"][0]["content"] = json!(format!("{}{}", prompt.prefix, prompt.function));
        assert!(!correct(&polluted), "control: function-specific prefix");
    }
}

#[test]
fn context_reads_c_assembly_nid_types_layouts_and_accepted_callees_with_controls() {
    let fake = Fake::tiny();
    let f = function(&fake, "sceTinyPassesSecond");
    let at = fake.revision();
    let ctx = context(&fake, &f).unwrap();
    assert_eq!(ctx.c, fake.function_c(at, &f).unwrap());
    assert_eq!(ctx.assembly, fake.listing(at, &f).unwrap());
    assert_eq!(ctx.nids.as_slice(), std::slice::from_ref(&f.function));
    assert!(!ctx.types.is_empty());
    for ty in &ctx.types {
        assert_eq!(
            *ty,
            fake.type_card(
                at,
                &TypeAt {
                    function: f.clone(),
                    name: ty.name.clone()
                }
            )
            .unwrap()
        );
    }
    let callee = function(&fake, "sceTinyTakesPath");
    assert!(ctx
        .accepted_callees
        .iter()
        .any(|c| c["function"] == json!(callee)
            && c["choices"].as_array().is_some_and(|c| !c.is_empty())));
    let layout_ctx = context(&fake, &callee).unwrap();
    assert!(!layout_ctx.layouts.is_empty());
    for layout in &layout_ctx.layouts {
        assert_eq!(*layout, fake.layout(at, &layout.key).unwrap());
    }
    for remove in ["c", "assembly", "types", "image"] {
        let mut r = fake.recording().clone();
        match remove {
            "c" => r.c.retain(|c| c.function != f),
            "assembly" => r.code_views.listings.retain(|(id, _)| id != &f),
            "types" => r.code_views.types.clear(),
            "image" => r.c.iter_mut().find(|c| c.function == f).unwrap().image = None,
            _ => unreachable!(),
        }
        assert!(context(&Fake::new(r), &f).is_err(), "removed {remove}");
    }
    let mut r = fake.recording().clone();
    r.layout.clear();
    assert!(context(&Fake::new(r), &callee).is_err());
    let mut r = fake.recording().clone();
    for (_, list) in &mut r.function_views.lists {
        if let Ok(list) = list {
            for row in list.groups.iter_mut().flat_map(|g| &mut g.rows) {
                if row.function == callee {
                    row.named = false;
                    row.description = None;
                }
            }
        }
    }
    for (_, fill) in &mut r.function_views.fill_ins {
        if let Ok(fill) = fill {
            for field in &mut fill.fields {
                field.source = None;
            }
        }
    }
    assert!(
        context(&Fake::new(r), &f)
            .unwrap()
            .accepted_callees
            .is_empty(),
        "unaccepted guesses must not become accepted context"
    );
}

#[test]
fn typed_answer_round_trips_every_category_and_missing_fields_are_refused_with_paths() {
    let insns = BTreeMap::from([(256, "mov eax, edi".into())]);
    let value = sample(&insns);
    let parsed = answer::parse(&value.to_string(), &insns).unwrap();
    assert_eq!(serde_json::to_value(parsed).unwrap(), value);
    fn required_paths(value: &Value, path: String, paths: &mut Vec<(String, String)>) {
        match value {
            Value::Object(object) => {
                for (key, child) in object {
                    paths.push((path.clone(), key.clone()));
                    required_paths(child, format!("{path}/{key}"), paths);
                }
            }
            Value::Array(array) => {
                for (i, child) in array.iter().enumerate() {
                    required_paths(child, format!("{path}/{i}"), paths);
                }
            }
            _ => {}
        }
    }
    let mut paths = Vec::new();
    required_paths(&value, String::new(), &mut paths);
    for (path, key) in paths {
        let mut missing = value.clone();
        missing
            .pointer_mut(&path)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .remove(&key);
        let refusal = answer::parse(&missing.to_string(), &insns).unwrap_err();
        assert!(
            refusal.contains("missing field") || refusal.contains("storage identity"),
            "{path}/{key}: {refusal}"
        );
        // Control: restoring the field restores a typed answer.
        assert!(answer::parse(&value.to_string(), &insns).is_ok());
    }
}

#[test]
fn malformed_json_unknown_fields_confidence_and_false_evidence_are_refused_with_controls() {
    let insns = BTreeMap::from([(256, "mov eax, edi".into())]);
    let value = sample(&insns);
    for text in ["{", "```json\n{}\n```", "null", "[]"] {
        assert!(answer::parse(text, &insns).is_err());
    }
    for (pointer, replacement, expected) in [
        ("/name", json!("missing choice object"), "expected object"),
        ("/name/confidence", json!(1.01), "confidence"),
        ("/name/confidence", json!(-0.1), "confidence"),
        ("/name/evidence", json!([]), "evidence must not be empty"),
        ("/name/evidence/0/address", json!(257), "does not match"),
        (
            "/name/evidence/0/instruction",
            json!("ret"),
            "does not match",
        ),
        ("/name/value", json!(" "), "nonempty string"),
        (
            "/parameters/0/position",
            json!(1),
            "disagrees with signature",
        ),
    ] {
        let mut broken = value.clone();
        *broken.pointer_mut(pointer).unwrap() = replacement;
        assert!(
            answer::parse(&broken.to_string(), &insns)
                .unwrap_err()
                .contains(expected),
            "{pointer}"
        );
    }
    let mut repeated = value.clone();
    repeated["parameters"] = json!([value["parameters"][0], value["parameters"][0]]);
    assert!(answer::parse(&repeated.to_string(), &insns)
        .unwrap_err()
        .contains("repeat a position"));
    let mut absent = value.clone();
    absent["parameters"] = json!([]);
    assert!(answer::parse(&absent.to_string(), &insns)
        .unwrap_err()
        .contains("describe every signature parameter"));
    absent["signature"]["value"]["parameter_types"] = json!([]);
    assert!(
        answer::parse(&absent.to_string(), &insns).is_ok(),
        "control: a zero-parameter signature"
    );
    let mut stack = value.clone();
    stack["locals"][0]["storage"] = json!({"stack":{"offset":"-0x40"}});
    stack["name"]["confidence"] = json!(0.0);
    stack["signature"]["confidence"] = json!(1.0);
    assert!(answer::parse(&stack.to_string(), &insns).is_ok());
    stack["locals"][0]["storage"]["register"] = json!({"register":"rax","at":"0x100"});
    assert!(answer::parse(&stack.to_string(), &insns)
        .unwrap_err()
        .contains("storage identity"));
    let mut ready = value.clone();
    ready["ready"] = json!(true);
    assert!(answer::parse(&ready.to_string(), &insns)
        .unwrap_err()
        .contains("unsupported field"));
    let duplicate = value.to_string().replacen("{", "{\"name\":{},", 1);
    assert!(answer::parse(&duplicate, &insns)
        .unwrap_err()
        .contains("duplicate"));
    assert!(answer::parse(&value.to_string(), &insns).is_ok());
    assert!(
        answer::parse(&value.to_string(), &BTreeMap::new()).is_err(),
        "control: remove the assembly"
    );
}

#[test]
fn one_fake_call_reports_usage_and_writes_no_project_state_even_when_answer_refused() {
    let fake = Fake::tiny();
    let before = serde_json::to_value(fake.recording()).unwrap();
    let f = function(&fake, "sceTinyTakesPath");
    let insns = instructions(&fake.listing(fake.revision(), &f).unwrap());
    let good = sample(&insns);
    let mut missing = good.clone();
    missing.as_object_mut().unwrap().remove("signature");
    for (response, success) in [(completion(&good), true), (completion(&missing), false)] {
        let transport = FakeTransport {
            response,
            requests: RefCell::new(vec![]),
        };
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let result = dry_run(
            &fake,
            &f,
            "invented/model",
            &transport,
            &mut Io {
                out: &mut out,
                err: &mut err,
            },
        );
        assert_eq!(result.is_ok(), success);
        assert_eq!(transport.requests.borrow().len(), 1);
        assert_eq!(transport.requests.borrow()[0]["model"], "invented/model");
        assert!(out.is_empty());
        assert_eq!(String::from_utf8(err).unwrap().trim(), "tokens: prompt=120 completion=40 total=160; provider cache: hit_tokens=80 write_tokens=20");
        assert_eq!(before, serde_json::to_value(fake.recording()).unwrap());
    }
}

#[test]
fn provider_usage_missing_zero_and_cache_hits_are_distinct_with_refusal_controls() {
    let good = completion(&json!({}));
    let parse =
        |value: &Value| serde_json::from_value::<transport::Completion>(value.clone()).unwrap();
    assert!(transport::usage_report(&good).contains("hit_tokens=80"));
    let mut zero = good.clone();
    zero["usage"]["prompt_tokens_details"]["cached_tokens"] = json!(0);
    assert!(transport::usage_report(&zero).contains("hit_tokens=0"));
    let mut missing = good.clone();
    missing["usage"]
        .as_object_mut()
        .unwrap()
        .remove("prompt_tokens_details");
    assert!(transport::usage_report(&missing).contains("hit_tokens=unknown"));
    missing.as_object_mut().unwrap().remove("usage");
    assert!(transport::usage_report(&missing)
        .contains("prompt=unknown completion=unknown total=unknown"));
    assert!(parse(&good).answer().is_ok());
    for reason in ["length", "content_filter", "tool_calls", "error"] {
        let mut broken = good.clone();
        broken["choices"][0]["finish_reason"] = json!(reason);
        assert!(parse(&broken).answer().is_err());
    }
    let mut refusal = good.clone();
    refusal["choices"][0]["message"]["refusal"] = json!("untrusted provider text");
    assert_eq!(
        parse(&refusal).answer().unwrap_err(),
        "model refused the request"
    );
    for choices in [json!([]), json!([good["choices"][0], good["choices"][0]])] {
        let mut broken = good.clone();
        broken["choices"] = choices;
        assert!(parse(&broken).answer().is_err());
    }
}

#[test]
fn accepted_internal_descriptions_come_from_annotations_with_removal_control() {
    let fake = Fake::tiny();
    let mut r = fake.recording().clone();
    let caller =
        r.c.iter()
            .find(|c| {
                c.lines.iter().any(|l| {
                    l.calls
                        .iter()
                        .any(|call| call.target.as_ref().is_some_and(|t| t.function == "fn_600"))
                })
            })
            .unwrap()
            .function
            .clone();
    let (target, internal) = r
        .code_views
        .internals
        .iter_mut()
        .find(|(f, _)| f.function == "fn_600")
        .unwrap();
    let target = target.clone();
    let internal = internal.as_mut().unwrap();
    internal.description = Some(atlas_api::Description {
        text: "invented accepted helper description".into(),
        sources: vec![atlas_api::Cited {
            kind: "model".into(),
            label: "synthetic source".into(),
            text: "synthetic evidence".into(),
        }],
    });
    let described = context(&Fake::new(r.clone()), &caller).unwrap();
    // Control: an identical description without a source is not accepted context.
    let (_, internal) = r
        .code_views
        .internals
        .iter_mut()
        .find(|(f, _)| f == &target)
        .unwrap();
    internal
        .as_mut()
        .unwrap()
        .description
        .as_mut()
        .unwrap()
        .sources
        .clear();
    assert!(!context(&Fake::new(r), &caller)
        .unwrap()
        .accepted_callees
        .iter()
        .any(|c| c["function"] == json!(target)));
    assert!(described
        .accepted_callees
        .iter()
        .any(|c| c["function"] == json!(target)
            && c["choices"]
                .as_array()
                .unwrap()
                .iter()
                .any(|c| c["of"] == json!({"field":"doc","param":null})
                    && c["value"] == json!(["invented accepted helper description"]))));
    let undescribed = context(&fake, &caller).unwrap();
    assert!(!undescribed
        .accepted_callees
        .iter()
        .any(|c| c["function"] == json!(target)));
}

#[test]
fn usage_is_reported_for_transport_and_malformed_completion_failures_with_success_control() {
    struct Fails;
    impl Transport for Fails {
        fn complete(&self, _: &Value) -> Result<String, transport::Failure> {
            Err(transport::Failure::Http(401))
        }
    }
    struct Malformed;
    impl Transport for Malformed {
        fn complete(&self, _: &Value) -> Result<String, transport::Failure> {
            Ok("{untrusted response".into())
        }
    }
    let fake = Fake::tiny();
    let f = function(&fake, "sceTinyTakesPath");
    let wire = FakeTransport {
        response: json!({"usage":{"prompt_tokens":12}}),
        requests: RefCell::new(vec![]),
    };
    for transport in [&Fails as &dyn Transport, &Malformed, &wire] {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let error = dry_run(
            &fake,
            &f,
            "invented/model",
            transport,
            &mut Io {
                out: &mut out,
                err: &mut err,
            },
        )
        .unwrap_err();
        assert!(!error.contains("untrusted"));
        let report = String::from_utf8(err).unwrap();
        assert!(report.contains("tokens: prompt="));
        assert!(report.contains("hit_tokens=unknown"));
        assert!(out.is_empty());
    }
    let insns = instructions(&fake.listing(fake.revision(), &f).unwrap());
    let success = FakeTransport {
        response: completion(&sample(&insns)),
        requests: RefCell::new(vec![]),
    };
    assert!(dry_run(
        &fake,
        &f,
        "invented/model",
        &success,
        &mut Io {
            out: &mut Vec::new(),
            err: &mut Vec::new()
        }
    )
    .is_ok());
}

#[test]
fn assembly_only_calls_are_included_and_notes_are_not_instruction_evidence_with_controls() {
    let fake = Fake::tiny();
    let f = function(&fake, "sceTinyPassesSecond");
    let callee = function(&fake, "sceTinyTakesPath");
    let mut r = fake.recording().clone();
    let c = r.c.iter_mut().find(|c| c.function == f).unwrap();
    let call = c
        .lines
        .iter()
        .flat_map(|l| &l.calls)
        .find(|call| call.target.as_ref() == Some(&callee))
        .unwrap()
        .clone();
    for line in &mut c.lines {
        line.calls.clear();
    }
    let listing = r
        .code_views
        .listings
        .iter_mut()
        .find(|(id, _)| id == &f)
        .unwrap()
        .1
        .as_mut()
        .unwrap();
    let line = listing
        .lines
        .iter_mut()
        .find(|line| line.address.is_some())
        .unwrap();
    line.line.calls = vec![call];
    let address = line.address.unwrap();
    let original = instructions(listing)[&address].clone();
    assert_eq!(original.split_whitespace().next(), Some("push"));
    let rendered = listing
        .lines
        .iter()
        .find(|line| line.address == Some(address))
        .unwrap();
    assert_ne!(
        original,
        line_text_for_test(&rendered.line).trim(),
        "control: the rendered address column is not instruction evidence"
    );
    let line = listing
        .lines
        .iter_mut()
        .find(|line| line.address == Some(address))
        .unwrap();
    line.line
        .tokens
        .truncate(line.note_at.unwrap_or(line.line.tokens.len()));
    line.note_at = Some(line.line.tokens.len());
    let mut note = line.line.tokens[0].clone();
    note.text = " invented note excluded from evidence".into();
    line.line.tokens.push(note);
    assert_eq!(instructions(listing)[&address], original);
    let with_note = line_text_for_test(
        &listing
            .lines
            .iter()
            .find(|line| line.address == Some(address))
            .unwrap()
            .line,
    );
    assert_ne!(original, with_note.trim());
    let ctx = context(&Fake::new(r.clone()), &f).unwrap();
    assert!(ctx
        .accepted_callees
        .iter()
        .any(|c| c["function"] == json!(callee)));
    for (_, listing) in &mut r.code_views.listings {
        if let Ok(listing) = listing {
            for line in &mut listing.lines {
                line.line.calls.clear();
            }
        }
    }
    assert!(context(&Fake::new(r), &f)
        .unwrap()
        .accepted_callees
        .is_empty());
}

fn line_text_for_test(line: &atlas_api::CodeLine) -> String {
    line.tokens.iter().map(|t| t.text.as_str()).collect()
}

#[test]
fn a_sourced_callee_description_needs_no_public_name_and_unsourced_fields_are_excluded() {
    let fake = Fake::tiny();
    let caller = function(&fake, "sceTinyPassesSecond");
    let callee = function(&fake, "sceTinyTakesPath");
    let mut r = fake.recording().clone();
    for (_, list) in &mut r.function_views.lists {
        if let Ok(list) = list {
            for row in list.groups.iter_mut().flat_map(|group| &mut group.rows) {
                if row.function == callee {
                    row.named = false;
                }
            }
        }
    }
    let source = r
        .function_views
        .fill_ins
        .iter()
        .filter_map(|(_, fill)| fill.as_ref().ok())
        .flat_map(|fill| &fill.fields)
        .find_map(|field| field.source.clone())
        .unwrap();
    let (_, fill) = r
        .function_views
        .fill_ins
        .iter_mut()
        .find(|(at, fill)| {
            at.function == callee
                && fill.as_ref().is_ok_and(|fill| {
                    fill.fields
                        .iter()
                        .any(|field| matches!(field.of, atlas_api::FieldOf::Doc { param: None }))
                })
        })
        .unwrap();
    let field = fill
        .as_mut()
        .unwrap()
        .fields
        .iter_mut()
        .find(|field| matches!(field.of, atlas_api::FieldOf::Doc { param: None }))
        .unwrap();
    field.value = vec!["invented accepted description before its name".into()];
    field.source = Some(source);
    field.unsourced = false;
    let accepted = context(&Fake::new(r.clone()), &caller).unwrap();
    assert!(accepted
        .accepted_callees
        .iter()
        .any(|c| c["function"] == json!(callee)
            && c["choices"]
                .as_array()
                .unwrap()
                .iter()
                .any(|c| c["value"] == json!(["invented accepted description before its name"]))));
    for (_, fill) in &mut r.function_views.fill_ins {
        if let Ok(fill) = fill {
            for field in &mut fill.fields {
                field.unsourced = true;
            }
        }
    }
    assert!(context(&Fake::new(r.clone()), &caller)
        .unwrap()
        .accepted_callees
        .is_empty());
    for (_, fill) in &mut r.function_views.fill_ins {
        if let Ok(fill) = fill {
            for field in &mut fill.fields {
                field.unsourced = false;
                field.source = None;
            }
        }
    }
    assert!(context(&Fake::new(r), &caller)
        .unwrap()
        .accepted_callees
        .is_empty());
}

#[test]
fn first_pass_answer_refuses_documentation_fields_with_name_signature_control() {
    let insns = BTreeMap::from([(256, "mov eax, edi".into())]);
    let value = sample(&insns);
    let function = FunctionId::base("libInvented", "AAAAAAAAAAA");
    let convert = |value: &Value| {
        batch::convert(
            answer::parse(&value.to_string(), &insns)?,
            &function,
            "invented/model",
            "invented.sprx",
        )
    };
    for (path, field) in [
        ("", "description"),
        ("", "doc"),
        ("", "return"),
        ("", "returns_doc"),
        ("", "errors"),
        ("", "error_name"),
        ("", "side_effects"),
        ("", "examples"),
        ("", "freebsd_page"),
        ("", "carry"),
        ("", "paragraph"),
        ("", "see_also"),
        ("", "take"),
        ("", "take_there"),
        ("/parameters/0", "description"),
        ("/parameters/0", "doc"),
        ("/internal_functions/0", "description"),
    ] {
        let mut documented = value.clone();
        documented.pointer_mut(path).unwrap()[field] = value["name"].clone();
        let why = convert(&documented).unwrap_err();
        assert!(why.contains("unsupported field"), "{path}/{field}: {why}");
        // Control: remove just the documentation field; names/signatures still convert.
        documented
            .pointer_mut(path)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .remove(field);
        assert!(convert(&documented).is_ok(), "{path}/{field}");
    }
    assert!(PREFIX.contains("documentation pass"));
    let schema: Value = serde_json::from_str(SCHEMA).unwrap();
    assert!(schema["properties"].get("description").is_none());
}

#[test]
fn first_pass_conversion_requires_exact_documentation_reasons_with_other_reading_control() {
    let insns = BTreeMap::from([(256, "mov eax, edi".into())]);
    let value = sample(&insns);
    let function = FunctionId::base("libInvented", "AAAAAAAAAAA");
    // Enumerate the manual's definition, so a newly added documentation step is exercised
    // without adding a case here or in describe's policy.
    let items: BTreeSet<_> = atlas_api::words::manual_sections()
        .iter()
        .filter_map(|(_, kind)| *kind)
        .flat_map(|kind| [format!("step:{kind}"), format!("step:{kind}:0")])
        .chain(["function:0x100".into(), "local:invented".into()])
        .collect();
    for item in items {
        for (reason, deferral) in [
            ("documentation pass", true),
            ("documentation pass ", true),
            (" \tdocumentation pass\r\n\u{2003}", true),
            ("Needs documentation", false),
            ("Documentation pass", false),
            ("documentation  pass", false),
            ("documentation\tpass", false),
        ] {
            let mut answer = value.clone();
            let mut choice = answer["name"].clone();
            choice["value"] = json!(reason);
            answer["open_items"] = json!([{"item":item, "reason":choice}]);
            let result = batch::convert(
                answer::parse(&answer.to_string(), &insns).unwrap(),
                &function,
                "invented/model",
                "invented.sprx",
            );
            let allowed = deferral || item == "local:invented";
            assert_eq!(result.is_ok(), allowed, "{item}: {reason:?}: {result:?}");
            // Native tools supply Edit JSON directly. Exercise their policy recursively,
            // including every kind newly introduced by the manual's definition.
            let edit = atlas_api::Edit::ReadingOpen {
                function: function.clone(),
                item: item.clone(),
                reason: Some(reason.into()),
                source: atlas_api::Source::ModelReading {
                    model: "invented/model".into(),
                    image: "invented.sprx".into(),
                    at: "0x100".into(),
                    insn: "mov eax, edi".into(),
                },
            };
            assert_eq!(batch::first_pass(&edit), allowed, "{item}: {reason:?}");
            assert_eq!(
                batch::first_pass(&atlas_api::Edit::Batch {
                    edits: vec![atlas_api::Edit::Batch { edits: vec![edit] }],
                }),
                allowed,
                "nested {item}: {reason:?}"
            );
            if !allowed {
                assert_eq!(result.unwrap_err(), batch::FIRST_PASS_REFUSAL);
            }
        }
    }
}

#[test]
fn one_naming_text_reaches_mcp_and_both_describe_rungs_with_changed_text_control() {
    let fake = Fake::tiny();
    let context = context(&fake, &function(&fake, "sceTinyTakesPath")).unwrap();
    let rules = crate::mcp::MODEL_RULES;
    let changed = rules.replace("snake_case", "synthetic_replacement");
    assert_ne!(changed, rules);
    // Exercise the real initialize reply as well as the assembler used below.
    let input = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
        "protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"synthetic","version":"1"}}});
    let mut output = Vec::new();
    crate::mcp::serve(
        &fake,
        std::io::Cursor::new(format!("{input}\n")),
        &mut output,
    )
    .unwrap();
    let reply: Value = serde_json::from_slice(&output).unwrap();
    let original = crate::mcp::instructions(rules);
    assert_eq!(reply["result"]["instructions"], original);
    assert!(original.contains(rules));
    assert_eq!(
        crate::mcp::instructions(&changed),
        original.replace(rules, &changed)
    );
    for pass in [Pass::First, Pass::Doc] {
        let prompt = Prompt::for_pass(&context, pass);
        assert!(prompt.prefix.contains(rules));
        let replaced = Prompt::with_rules(&context, pass, &changed);
        assert_eq!(replaced.prefix, prompt.prefix.replace(rules, &changed));
        assert!(!replaced.prefix.contains(rules));
        let server = crate::mcp::Server::new(&fake);
        let request = escalation::request(&context, "synthetic/model", &server, pass);
        let replaced =
            escalation::request_with_rules(&context, "synthetic/model", &server, pass, &changed);
        let prefix = request["messages"][0]["content"].as_str().unwrap();
        assert!(prefix.contains(rules));
        assert_eq!(
            replaced["messages"][0]["content"],
            prefix.replace(rules, &changed)
        );
        assert!(!replaced["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains(rules));
    }
}
