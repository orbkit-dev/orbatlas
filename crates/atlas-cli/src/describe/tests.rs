use std::cell::RefCell;

use atlas_fake::Fake;

use super::*;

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
    let text = choice(json!("invented description"));
    let signature = choice(json!({"return_type":"int","parameter_types":["int"],"variadic":false}));
    json!({"name":choice(json!("sceInventedFunction")),"description":text,"signature":signature,
        "parameters":[{"position":0,"name":choice(json!("value")),"ty":choice(json!("int")),"description":text}],
        "return":text,"errors":[text],"side_effects":[text],
        "locals":[{"storage":{"register":{"register":"rax","at":"0x100"}},"name":text,"ty":text}],
        "internal_functions":[{"address":512,"name":text,"signature":signature,"description":text}],
        "globals":[{"address":768,"name":text,"ty":text}]})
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
    let result = fake.result(at, &callee).unwrap();
    assert!(!result.manual.is_empty());
    assert!(ctx
        .accepted_callees
        .iter()
        .any(|c| c["function"] == json!(callee) && c["manual"] == json!(result.manual)));
    let layout_ctx = context(&fake, &callee).unwrap();
    assert!(!layout_ctx.layouts.is_empty());
    for layout in &layout_ctx.layouts {
        assert_eq!(*layout, fake.layout(at, &layout.key).unwrap());
    }
    for remove in ["c", "assembly", "types", "result", "image"] {
        let mut r = fake.recording().clone();
        match remove {
            "c" => r.c.retain(|c| c.function != f),
            "assembly" => r.code_views.listings.retain(|(id, _)| id != &f),
            "types" => r.code_views.types.clear(),
            "result" => r.results.retain(|(id, _)| id != &callee),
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
    stack["return"]["confidence"] = json!(1.0);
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
    missing.as_object_mut().unwrap().remove("return");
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
        sources: vec![],
    });
    let described = context(&Fake::new(r), &caller).unwrap();
    assert!(described
        .accepted_callees
        .iter()
        .any(|c| c["function"] == json!(target)
            && c["description"]["text"] == "invented accepted helper description"));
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
            && c["descriptions"][0]["value"]
                == json!(["invented accepted description before its name"])));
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
