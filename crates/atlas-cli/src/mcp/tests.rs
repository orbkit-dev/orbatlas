use super::*;
use atlas_fake::Fake;

fn initialized(atlas: &dyn Atlas) -> Server<'_> {
    let mut s = Server::new(atlas);
    let r = s.request("initialize", &json!({"protocolVersion":VERSION,"capabilities":{},"clientInfo":{"name":"test","version":"1"}})).unwrap();
    assert_eq!(r["protocolVersion"], VERSION);
    assert!(s
        .message(json!({"jsonrpc":"2.0","method":"notifications/initialized"}))
        .is_none());
    s
}

fn payload(reply: &Value) -> &str {
    reply["content"][0]["text"]
        .as_str()
        .unwrap()
        .split_once('\n')
        .unwrap()
        .1
}

fn collect(s: &mut Server<'_>, name: &str, mut args: Value) -> String {
    let mut pages = Vec::new();
    let mut start = 1;
    loop {
        args["start_line"] = json!(start);
        let r = s.call(&json!({"name":name,"arguments":args})).unwrap();
        assert_eq!(r["isError"], false, "{name}: {r}");
        assert!(r["_meta"]["end_line"].as_u64().unwrap() < start + 200);
        pages.push(payload(&r).to_string());
        match r["_meta"]["next_line"].as_u64() {
            Some(next) => start = next,
            None => break,
        }
    }
    pages.join("\n")
}

#[test]
fn every_tool_reads_the_api_and_refuses_a_missing_subject() {
    let fake = Fake::tiny();
    let revision = fake.revision();
    let f = fake
        .functions()
        .into_iter()
        .find(|(f, _)| fake.function_c(revision, f).is_ok() && fake.listing(revision, f).is_ok())
        .unwrap()
        .0;
    let library = &f.library;
    let mut s = initialized(&fake);
    let c = fake.function_c(revision, &f).unwrap();
    let expected_c = c
        .lines
        .iter()
        .map(|l| l.tokens.iter().map(|t| t.text.as_str()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(
        collect(
            &mut s,
            "function_c",
            json!({"library":library,"function":f.function})
        ),
        expected_c
    );
    let asm = fake.listing(revision, &f).unwrap();
    let expected_asm = asm
        .lines
        .iter()
        .map(|l| {
            l.line
                .tokens
                .iter()
                .map(|t| t.text.as_str())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(
        collect(
            &mut s,
            "function_asm",
            json!({"library":library,"function":f.function})
        ),
        expected_asm
    );
    for (name, expected) in [
        (
            "list_functions",
            json!(fake
                .function_list(revision, &ListQuery::of(library))
                .unwrap()),
        ),
        ("types", json!(fake.layouts(revision, library).unwrap())),
        (
            "globals",
            json!(fake.module_state(revision, library).unwrap()),
        ),
    ] {
        assert_eq!(
            serde_json::from_str::<Value>(&collect(&mut s, name, json!({"library":library})))
                .unwrap(),
            expected
        );
    }
    let recording: atlas_fake::Recording = serde_json::from_str(atlas_fake::TINY).unwrap();
    let ((xref_library, address), found) = recording
        .code_views
        .functions_at
        .iter()
        .find(|(_, r)| {
            r.as_ref()
                .is_ok_and(|f| fake.call_sites(revision, &f.function).is_ok())
        })
        .unwrap();
    let sites = fake
        .call_sites(revision, &found.as_ref().unwrap().function)
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&collect(
            &mut s,
            "xrefs",
            json!({"library":xref_library,"address":format!("0x{address:x}")})
        ))
        .unwrap(),
        json!(sites)
    );
    // Controls: each query's subject removed, rather than a second successful rendering.
    for name in [
        "function_c",
        "function_asm",
        "list_functions",
        "types",
        "globals",
        "xrefs",
    ] {
        let r = s.call(&json!({"name":name,"arguments":{"library":"absent","function":"absent","address":"0x0"}}));
        // Strict schemas refuse extra arguments before touching the backend.
        assert!(r.is_err());
        let mut args = json!({"library":"absent"});
        if name == "function_c" || name == "function_asm" {
            args["function"] = json!("absent");
        }
        if name == "xrefs" {
            args["address"] = json!("0x0");
        }
        assert_eq!(
            s.call(&json!({"name":name,"arguments":args})).unwrap()["isError"],
            true
        );
    }
    assert_eq!(fake.revision(), revision);
    assert!(fake.unsaved(revision).unwrap().files.is_empty());
}

#[test]
fn stdio_round_trip_negotiates_and_recovers_from_protocol_errors() {
    let fake = Fake::tiny();
    let messages = [
        json!({"jsonrpc":"2.0","id":"early","method":"tools/list"}),
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"future","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
        json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":99,"reason":"test"}}),
        json!({"jsonrpc":"2.0","id":3,"method":"unknown"}),
        json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"save","arguments":{}}}),
        json!({"jsonrpc":"2.0","id":5,"method":"ping"}),
    ];
    let input = String::from("{broken\n")
        + &messages
            .iter()
            .map(Value::to_string)
            .collect::<Vec<_>>()
            .join("\n")
        + "\n[]\n";
    let mut output = Vec::new();
    serve(&fake, input.as_bytes(), &mut output).unwrap();
    let replies: Vec<Value> = String::from_utf8(output)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(replies.len(), 8); // notifications have no reply
    assert_eq!(replies[0]["error"]["code"], -32700);
    assert_eq!(replies[1]["id"], "early");
    assert_eq!(replies[1]["error"]["code"], -32000);
    assert_eq!(replies[2]["result"]["protocolVersion"], VERSION);
    assert_eq!(replies[3]["result"]["tools"].as_array().unwrap().len(), 7);
    assert_eq!(replies[4]["error"]["code"], -32601);
    assert_eq!(replies[5]["error"]["code"], -32602);
    assert_eq!(replies[6]["result"], json!({}));
    assert_eq!(replies[7]["error"]["code"], -32600);
    // Control: oversized input is refused before an unbounded allocation.
    assert!(serve(
        &fake,
        vec![b'x'; MAX_REQUEST as usize + 1].as_slice(),
        &mut Vec::new()
    )
    .is_err());
}

#[test]
fn ranges_are_exact_and_c_is_reused_only_for_the_same_identity_and_revision() {
    let fake = Fake::tiny();
    let at = fake.revision();
    let f = fake
        .functions()
        .into_iter()
        .find(|(f, _)| fake.function_c(at, f).is_ok())
        .unwrap()
        .0;
    let mut s = initialized(&fake);
    let args = json!({"library":f.library,"function":f.function,"start_line":2,"end_line":3});
    let r = s
        .call(&json!({"name":"function_c","arguments":args}))
        .unwrap();
    let c = fake.function_c(at, &f).unwrap();
    let lines: Vec<String> = c
        .lines
        .iter()
        .map(|l| l.tokens.iter().map(|t| t.text.as_str()).collect())
        .collect();
    assert_eq!(payload(&r), lines[1..3].join("\n"));
    assert_eq!(r["_meta"]["total_lines"], lines.len());
    assert_ne!(payload(&r), lines[..2].join("\n"));
    // Replace the cached value: the next read must use it rather than ask the fake again.
    s.c.insert((at, f.clone()), "cache sentinel".into());
    let args = json!({"library":f.library,"function":f.function});
    assert_eq!(
        payload(
            &s.call(&json!({"name":"function_c","arguments":args}))
                .unwrap()
        ),
        "cache sentinel"
    );
    s.c.clear();
    s.c.insert((Revision(at.0 + 1), f.clone()), "stale sentinel".into());
    assert_ne!(
        payload(
            &s.call(&json!({"name":"function_c","arguments":args}))
                .unwrap()
        ),
        "stale sentinel"
    );
    for range in [
        json!({"start_line":0}),
        json!({"start_line":3,"end_line":2}),
        json!({"end_line":201}),
        json!({"start_line":1.5}),
    ] {
        let mut bad = args.clone();
        bad.as_object_mut()
            .unwrap()
            .extend(range.as_object().unwrap().clone());
        assert_eq!(
            s.call(&json!({"name":"function_c","arguments":bad}))
                .unwrap_err()
                .0,
            -32602
        );
    }
    let mut beyond = args;
    beyond["start_line"] = json!(100000);
    let r = s
        .call(&json!({"name":"function_c","arguments":beyond}))
        .unwrap();
    assert_eq!(payload(&r), "");
    assert!(r["_meta"]["next_line"].is_null());
}

#[test]
fn next_function_reads_the_recorded_queue_for_a_library_or_set_with_removal_control() {
    let fake = Fake::tiny();
    let at = fake.revision();
    let mut server = initialized(&fake);
    for (libraries, args) in [
        (
            vec!["libSceTiny".to_string()],
            json!({"library":"libSceTiny"}),
        ),
        (
            vec!["libSceTiny".to_string(), "libSceTinyCaller".to_string()],
            json!({"libraries":["libSceTiny", "libSceTinyCaller"]}),
        ),
    ] {
        let next = fake.next_function(at, &libraries).unwrap();
        assert!(!next.functions.is_empty());
        assert_eq!(
            serde_json::from_str::<Value>(&collect(&mut server, "next_function", args)).unwrap(),
            json!(next)
        );
        for f in next.functions {
            assert!(!f.id.platform.is_empty());
            assert!(!f.id.firmware.is_empty());
        }
    }
    assert_eq!(
        server
            .call(&json!({"name":"next_function","arguments":{"library":"absent"}}))
            .unwrap()["isError"],
        true
    );
    for args in [
        json!({}),
        json!({"libraries":[]}),
        json!({"libraries":[""]}),
        json!({"libraries":[3]}),
        json!({"library":"libSceTiny","libraries":["libSceTiny"]}),
    ] {
        assert!(server
            .call(&json!({"name":"next_function","arguments":args}))
            .is_err());
    }
    // Remove the recorded app answer: the CLI must refuse, never invent a second ordering.
    let mut recording: atlas_fake::Recording = serde_json::from_str(atlas_fake::TINY).unwrap();
    recording.next_functions.clear();
    let missing = Fake::new(recording);
    assert_eq!(
        initialized(&missing)
            .call(&json!({"name":"next_function","arguments":{"library":"libSceTiny"}}))
            .unwrap()["isError"],
        true
    );
    assert_eq!(fake.revision(), at);
}

#[test]
fn an_empty_queue_says_nothing_left_with_nonempty_control() {
    assert_eq!(
        next_text(atlas_api::NextFunction::default()),
        "nothing left"
    );
    let fake = Fake::tiny();
    let next = fake
        .next_function(fake.revision(), &["libSceTiny".into()])
        .unwrap();
    assert!(!next.functions.is_empty());
    assert_ne!(next_text(next), "nothing left");
}

#[test]
fn unanswerable_returns_keep_comments_in_mcp_even_when_queue_is_empty_with_list_control() {
    let fake = Fake::tiny();
    let next = fake
        .next_function(fake.revision(), &["libSceTiny".into()])
        .unwrap();
    let mut recording: atlas_fake::Recording = serde_json::from_str(atlas_fake::TINY).unwrap();
    let mut unavailable = atlas_api::NextFunction::default();
    unavailable
        .not_answerable
        .push(atlas_api::NextFunctionUnavailable {
            id: next.functions[0].id.clone(),
            returned: vec![atlas_api::FunctionReturn {
                pr: "synthetic-pull".into(),
                comment: "Explain this alternate function".into(),
            }],
            reason: "image identity: opening and edits resolve in the base image".into(),
        });
    recording.next_functions = vec![(vec!["libSceTiny".into()], Ok(unavailable.clone()))];
    let fake = Fake::new(recording);
    let result = collect(
        &mut initialized(&fake),
        "next_function",
        json!({"library":"libSceTiny"}),
    );
    assert_eq!(
        serde_json::from_str::<Value>(&result).unwrap(),
        json!(unavailable)
    );
    // Control: omitting the list would turn the return into silent exhaustion.
    unavailable.not_answerable.clear();
    assert_eq!(next_text(unavailable), "nothing left");
    assert_ne!(result, "nothing left");
}
