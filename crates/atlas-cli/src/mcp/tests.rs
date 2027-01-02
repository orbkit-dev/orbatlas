use super::*;
use atlas_fake::Fake;

#[test]
fn data_xrefs_projects_the_shared_api_and_refuses_invalid_combinations_with_removed_answer_control()
{
    let fake = Fake::tiny();
    let (ask, expected) = fake
        .recording()
        .code_views
        .data_xrefs
        .iter()
        .find(|(ask, answer)| {
            ask.limit == atlas_api::DEFAULT_DATA_XREFS && answer.as_ref().is_ok_and(|a| a.total > 1)
        })
        .expect("data xrefs recorded");
    let args = json!({"library":ask.library,"data":true,"address":format!("{:#x}", ask.address),"size":ask.size.to_string()});
    let mut server = initialized(&fake);
    let answer: Value = serde_json::from_str(&collect(&mut server, "xrefs", args.clone())).unwrap();
    assert_eq!(answer, json!(expected.as_ref().unwrap()));
    let mut decimal = args.clone();
    decimal["address"] = json!(ask.address.to_string());
    decimal["size"] = json!(format!("{:#x}", ask.size));
    decimal["limit"] = json!(ask.limit);
    assert_eq!(
        serde_json::from_str::<Value>(&collect(&mut server, "xrefs", decimal)).unwrap(),
        answer
    );
    let bounded_ask = atlas_api::DataXrefsAsk {
        limit: 1,
        ..ask.clone()
    };
    let bounded = fake.data_xrefs(fake.revision(), &bounded_ask).unwrap();
    let mut cut_args = args.clone();
    cut_args["limit"] = json!(1);
    let cut: Value =
        serde_json::from_str(&collect(&mut server, "xrefs", cut_args.clone())).unwrap();
    assert_eq!(cut, json!(bounded));
    assert_eq!(cut["total"], answer["total"]);
    assert_eq!(cut["accesses"].as_array().unwrap().len(), 1);
    assert!(cut["notes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|note| note.as_str().unwrap().contains("Showing 1 of")));
    // Control: a missing bounded answer must not fall back to the full recorded range.
    let mut no_bound = fake.recording().clone();
    no_bound
        .code_views
        .data_xrefs
        .retain(|(key, _)| key != &bounded_ask);
    let no_bound = Fake::new(no_bound);
    assert_eq!(
        initialized(&no_bound)
            .call(&json!({"name":"xrefs","arguments":cut_args}))
            .unwrap()["isError"],
        true
    );
    for (key, value) in [
        ("function", json!("fn_1000")),
        ("size", json!("0")),
        ("size", json!("18446744073709551616")),
        ("size", json!(8)),
        ("address", json!("0xffffffffffffffff")),
        ("address", json!("invalid")),
        ("data", json!("true")),
        ("data", json!(false)),
        ("limit", json!(0)),
        ("limit", json!(1001)),
        ("limit", json!(-1)),
    ] {
        let mut bad = args.clone();
        bad[key] = value;
        assert!(
            server
                .call(&json!({"name":"xrefs","arguments":bad}))
                .is_err(),
            "{bad}"
        );
    }
    for key in ["address", "size"] {
        let mut bad = args.clone();
        bad.as_object_mut().unwrap().remove(key);
        assert!(server
            .call(&json!({"name":"xrefs","arguments":bad}))
            .is_err());
    }
    // Removing the recorded API answer must produce an error, never a successful empty scan.
    let mut removed = fake.recording().clone();
    removed.code_views.data_xrefs.clear();
    let removed = Fake::new(removed);
    assert_eq!(
        initialized(&removed)
            .call(&json!({"name":"xrefs","arguments":args}))
            .unwrap()["isError"],
        true
    );
    let definition = tools().into_iter().find(|t| t["name"] == "xrefs").unwrap();
    assert_eq!(
        definition["inputSchema"]["properties"]["data"]["type"],
        "boolean"
    );
    assert_eq!(
        definition["inputSchema"]["properties"]["limit"]["maximum"],
        atlas_api::MAX_DATA_XREFS
    );
}

#[test]
fn function_steps_retains_libc_parameter_settlement_and_its_source() {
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
    let args = json!({"library":id.library,"function":id.function});
    let mut server = initialized(&fake);
    let shown: Value =
        serde_json::from_str(&collect(&mut server, "function_steps", args.clone())).unwrap();
    let row = shown["reading"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["key"] == item.key)
        .unwrap();
    assert_eq!(row["label"], atlas_api::words::reading_label(item));
    assert!(row["needs"].is_null());
    // Control: the same query must show a name need when the API no longer settles it.
    let mut less = fake.recording().clone();
    less.readings
        .iter_mut()
        .find(|r| r.function == id)
        .unwrap()
        .items
        .iter_mut()
        .find(|i| i.key == item.key)
        .unwrap()
        .needs
        .push(atlas_api::ReadingNeed::Name);
    let less = Fake::new(less);
    let mut server = initialized(&less);
    let open: Value = serde_json::from_str(&collect(&mut server, "function_steps", args)).unwrap();
    let row = open["reading"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["key"] == item.key)
        .unwrap();
    assert_eq!(row["needs"], "Needs a chosen name");
    assert_ne!(shown, open);
}

#[test]
fn function_c_maps_builtin_types_with_c_spelling_and_identifier_controls() {
    use atlas_api::{Token, TokenKind, TypeAt, TypeShape};

    let fake = Fake::tiny();
    let mut recording = fake.recording().clone();
    let c = recording.c.first_mut().unwrap();
    let id = c.function.clone();
    c.lines.truncate(1);
    let input = "int4 xunknown1 xunknown2 xunknown4 xunknown8 float4 float8 undefined8 *";
    c.lines[0].tokens = [
        (TokenKind::Type, input),
        (TokenKind::Syntax, " "),
        (TokenKind::Variable, "int4"),
        (TokenKind::Syntax, "; "),
        (TokenKind::Type, "uint64_t bool char *"),
        (TokenKind::Comment, " /* xunknown8 */"),
    ]
    .into_iter()
    .map(|(kind, text)| Token {
        text: text.into(),
        kind,
        subject: None,
        value: None,
        said: None,
    })
    .collect();
    let base = recording
        .code_views
        .types
        .iter()
        .find_map(|(_, card)| card.as_ref().ok())
        .unwrap()
        .clone();
    for name in atlas_app::api::code::model_c_type_names(&recording.c[0]) {
        recording
            .code_views
            .types
            .retain(|(at, _)| at.function != id || at.name != name);
        let mut card = base.clone();
        card.name = name.clone();
        card.shape = TypeShape::Base;
        recording.code_views.types.push((
            TypeAt {
                function: id.clone(),
                name,
            },
            Ok(card),
        ));
    }
    let args = json!({"library":id.library,"function":id.function});
    for (shape, mapped) in [
        (TypeShape::Base, "uint64_t"),
        (TypeShape::Structure, "undefined8"),
        (TypeShape::Typedef, "undefined8"),
    ] {
        let mut recording = recording.clone();
        recording
            .code_views
            .types
            .iter_mut()
            .find(|(at, _)| at.function == id && at.name == "undefined8")
            .unwrap()
            .1
            .as_mut()
            .unwrap()
            .shape = shape;
        let fake = Fake::new(recording);
        let mut server = initialized(&fake);
        let expected = format!("int32_t uint8_t uint16_t uint32_t uint64_t float double {mapped} * int4; uint64_t bool char * /* xunknown8 */");
        assert_eq!(collect(&mut server, "function_c", args.clone()), expected);
        assert_eq!(
            collect(&mut server, "function_c", args.clone()),
            expected,
            "cached output retains the declared identity too"
        );
        assert_eq!(
            fake.function_c(fake.revision(), &id).unwrap().lines[0].tokens[0].text,
            input,
            "control: the API retains the original built-in and declared names"
        );
    }
}

#[test]
fn alternate_image_read_tools_use_the_full_identity_with_dropped_image_controls() {
    use atlas_app::{settings::Settings, tiny};
    let root = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let base = atlas_testkit::sce::build_copy_as(
        &root.join("base"),
        &[
            "-DTINY_VERSIONS",
            "-DTINY_VERSIONS_NEWER",
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
        ],
        &["fnNoArgs"],
        tiny::TINY,
    )
    .unwrap();
    let alternate = atlas_testkit::sce::build_copy_as(
        &root.join("alternate"),
        &[
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
            "-DTINY_SDK_REACH",
        ],
        &[
            "fnBumps",
            "fnNoArgs",
            "sceTinySdkGate",
            "sceKernelGetCompiledSdkVersion",
        ],
        tiny::TINY,
    )
    .unwrap();
    let fixture =
        tiny::image_reads(&root, &base, &alternate, &Settings::located().unwrap()).unwrap();
    let mut server = initialized(&fixture.app);
    let at = fixture.app.revision();
    for (id, view) in [
        (&fixture.export, None),
        (&fixture.internal, Some("internal")),
    ] {
        let mut args = json!({"library":id.library});
        if let Some(view) = view {
            args["view"] = json!(view);
        }
        let listed: atlas_api::FunctionList =
            serde_json::from_str(&collect(&mut server, "list_functions", args)).unwrap();
        assert!(listed
            .groups
            .iter()
            .flat_map(|g| &g.rows)
            .any(|r| r.function == *id));
        let dropped = FunctionId::base(&id.library, &id.function);
        assert!(!listed
            .groups
            .iter()
            .flat_map(|g| &g.rows)
            .any(|r| r.function == dropped));
    }
    let unsaved = fixture.app.unsaved(at).unwrap();
    let base_args = json!({"library":fixture.base.library,"function":fixture.base.function});
    let base_asm = collect(&mut server, "function_asm", base_args.clone());
    let gate_args = json!({"library":tiny::TINY,"function":fixture.app.nid_of(at, "sceTinySdkGate").unwrap(),"image":"libSceTiny_sys.sprx"});
    let gate_asm = collect(&mut server, "function_asm", gate_args);
    assert!(gate_asm.contains("SDK gate: branch taken"), "{gate_asm}");
    assert!(gate_asm.contains("rsi = arg1"), "{gate_asm}");
    assert_eq!(collect(&mut server, "function_asm", base_args), base_asm);
    // A shared export can be present in the other binary without measurements there.
    // Keep its slice-2 reading available; no base names/ form facts may be borrowed.
    let mut shared = fixture.base.clone();
    shared.image = Some("libSceTiny_sys.sprx".into());
    let shared_steps: Value = serde_json::from_str(&collect(
        &mut server,
        "function_steps",
        json!({"library":shared.library,"function":shared.function,"image":shared.image}),
    ))
    .unwrap();
    assert!(shared_steps["names"].is_null());
    assert_eq!(shared_steps["reading"]["image"], json!(shared.image));
    // Control: dropping the image selects the base's measured public form and reading.
    let base_steps: Value = serde_json::from_str(&collect(
        &mut server,
        "function_steps",
        json!({"library":shared.library,"function":shared.function}),
    ))
    .unwrap();
    assert!(!base_steps["names"].is_null());
    assert_ne!(
        base_steps["reading"]["image"],
        shared_steps["reading"]["image"]
    );
    for id in [&fixture.export, &fixture.internal] {
        let c = fixture.app.function_c(at, id).unwrap();
        let expected = atlas_app::api::code::model_c(&fixture.app, at, &c).unwrap();
        let args = json!({"library":id.library,"function":id.function,"image":id.image});
        assert_eq!(collect(&mut server, "function_c", args.clone()), expected);
        let steps: Value =
            serde_json::from_str(&collect(&mut server, "function_steps", args.clone())).unwrap();
        assert_eq!(steps["function"], json!(id));
        assert_eq!(steps["reading"]["image"], json!(id.image));
        assert_eq!(steps["reading"]["address"], c.address);
        assert_eq!(
            steps["reading"]["items"].as_array().unwrap().len(),
            fixture.app.reading(at, id).unwrap().items.len()
        );
        let listing = fixture.app.listing(at, id).unwrap();
        let asm = listing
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
        assert_eq!(collect(&mut server, "function_asm", args.clone()), asm);
        for tool in ["function_c", "function_steps", "function_asm"] {
            let mut dropped = args.clone();
            dropped.as_object_mut().unwrap().remove("image");
            let response = server
                .call(&json!({"name":tool,"arguments":dropped}))
                .unwrap();
            assert_eq!(response["isError"], true, "{tool}: {response}");
            assert!(
                response["content"][0]["text"]
                    .as_str()
                    .unwrap()
                    .contains("no "),
                "{response}"
            );
            let mut unknown = args.clone();
            unknown["image"] = json!("missing-synthetic.sprx");
            let response = server
                .call(&json!({"name":tool,"arguments":unknown}))
                .unwrap();
            assert_eq!(response["isError"], true);
            assert!(response["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("no measured image for missing-synthetic.sprx"));
        }
        // A failed base read must not poison the explicit-image C cache.
        assert_eq!(collect(&mut server, "function_c", args), expected);
    }
    // Find an internal start with callers in this binary and a different base answer at
    // the same address. This is a genuine address-context query, including inside the function.
    let image = atlas_testkit::sce::functions(&root.join("alternate/tiny.so"))
        .unwrap()
        .into_values();
    let (address, expected, base_sites) = image
        .into_iter()
        .find_map(|address| {
            let sites = fixture
                .app
                .call_sites_at(at, tiny::TINY, Some("libSceTiny_sys.sprx"), address + 1)
                .ok()?;
            let base = fixture
                .app
                .call_sites_at(at, tiny::TINY, None, address + 1)
                .ok()?;
            let callers = |s: &atlas_api::CallSites| {
                s.groups
                    .iter()
                    .flat_map(|g| &g.sites)
                    .map(|s| (s.at, s.caller.clone()))
                    .collect::<Vec<_>>()
            };
            (!callers(&sites).is_empty() && callers(&sites) != callers(&base)).then_some((
                address + 1,
                sites,
                base,
            ))
        })
        .expect("alternate image has callers different from the base at the same address");
    let args = json!({"library":tiny::TINY,"address":format!("0x{address:x}"),"image":"libSceTiny_sys.sprx"});
    let answer: Value = serde_json::from_str(&collect(&mut server, "xrefs", args.clone())).unwrap();
    assert_eq!(answer, json!(expected));
    let by_function = json!({"library":expected.function.library,
        "function":expected.function.function,"image":expected.function.image});
    assert_eq!(
        serde_json::from_str::<Value>(&collect(&mut server, "xrefs", by_function)).unwrap(),
        answer,
        "identity and interior-address xrefs share the selected image"
    );
    assert!(expected
        .groups
        .iter()
        .flat_map(|g| &g.sites)
        .all(|s| s.image == "libSceTiny_sys.sprx" && s.opens.is_none()));
    let mut dropped = args.clone();
    dropped.as_object_mut().unwrap().remove("image");
    let answer: Value = serde_json::from_str(&collect(&mut server, "xrefs", dropped)).unwrap();
    assert_eq!(answer, json!(base_sites));
    assert_ne!(answer, json!(expected));
    let mut unknown = args;
    unknown["image"] = json!("missing-synthetic.sprx");
    assert_eq!(
        server
            .call(&json!({"name":"xrefs","arguments":unknown}))
            .unwrap()["isError"],
        true
    );
    let base_args = json!({"library":fixture.base.library,"function":fixture.base.function});
    assert_gui_function_steps(&fixture.app, &fixture.base);
    assert!(!collect(&mut server, "function_c", base_args).is_empty());
    assert_eq!(fixture.app.revision(), at);
    assert_eq!(fixture.app.unsaved(at).unwrap(), unsaved);
}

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
    let expected_c = atlas_app::api::code::model_c(&fake, revision, &c).unwrap();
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
    let by_function = json!({"library":sites.function.library,"function":sites.function.function});
    assert_eq!(
        serde_json::from_str::<Value>(&collect(&mut s, "xrefs", by_function.clone())).unwrap(),
        json!(sites)
    );
    let mut missing = by_function.clone();
    missing["function"] = json!("synthetic-absent");
    assert_eq!(
        s.call(&json!({"name":"xrefs","arguments":missing}))
            .unwrap()["isError"],
        true,
        "control: a missing identity cannot return another function's callers"
    );
    for args in [
        json!({"library":xref_library}),
        json!({"library":xref_library,"function":sites.function.function,"address":"0x0"}),
    ] {
        assert!(s.call(&json!({"name":"xrefs","arguments":args})).is_err());
    }
    assert!(
        matches!(fake.call_sites_at(Revision(revision.0 + 1), xref_library,
        Some("unknown-synthetic.sprx"), *address),
        Err(atlas_api::Refusal::Stale { now }) if now == revision)
    );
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
    assert_eq!(replies[3]["result"]["tools"].as_array().unwrap().len(), 12);
    assert!(replies[3]["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .any(
            |tool| tool["name"] == "assembly_range" && tool["annotations"]["readOnlyHint"] == true
        ));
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
    let rendered = atlas_app::api::code::model_c(&fake, at, &c).unwrap();
    let lines: Vec<_> = rendered.lines().collect();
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
    for args in [
        json!({"set":"tiny", "functions":[{"library":"libSceTiny","function":"fn_1"}]}),
        json!({"set":""}),
        json!({"functions":[]}),
        json!({"functions":[3]}),
        json!({"functions":[{"library":"libSceTiny","function":""}]}),
        json!({"functions":[{"library":"libSceTiny","function":"fn_1","image":null}]}),
        json!({"functions":[{"library":"libSceTiny","function":"fn_1","extra":"ignored"}]}),
    ] {
        assert!(server
            .call(&json!({"name":"next_function","arguments":args}))
            .is_err());
    }
    for ((selection, attempted), expected) in &fake.recording().selected_function_runs {
        if !attempted.is_empty() {
            continue;
        }
        let args = match selection {
            atlas_api::NextFunctionSelection::Set(name) => json!({"set":name}),
            atlas_api::NextFunctionSelection::Functions(functions) => {
                json!({"functions":functions})
            }
            _ => unreachable!(),
        };
        let text = collect(&mut server, "next_function", args);
        assert_eq!(
            serde_json::from_str::<Value>(&text).unwrap(),
            json!(expected.as_ref().unwrap())
        );
    }
    // Remove the recorded app answer: the CLI must refuse, never invent a second ordering.
    let mut recording: atlas_fake::Recording = serde_json::from_str(atlas_fake::TINY).unwrap();
    recording.next_functions.clear();
    recording.selected_function_runs.clear();
    let missing = Fake::new(recording);
    assert_eq!(
        initialized(&missing)
            .call(&json!({"name":"next_function","arguments":{"set":"tiny"}}))
            .unwrap()["isError"],
        true
    );
    assert_eq!(
        initialized(&missing)
            .call(&json!({"name":"next_function","arguments":{"library":"libSceTiny"}}))
            .unwrap()["isError"],
        true
    );
    assert_eq!(fake.revision(), at);
}

#[test]
fn xrefs_and_queue_summary_keep_project_export_names_and_nids_with_address_controls() {
    let fake = Fake::tiny();
    let function = fake
        .functions()
        .into_iter()
        .find(|(_, name)| name == "sceTinyTakesPath")
        .unwrap()
        .0;
    let read = |fake: &Fake| {
        let mut server = initialized(fake);
        let sites: atlas_api::CallSites = serde_json::from_str(&collect(
            &mut server,
            "xrefs",
            json!({"library":function.library,"function":function.function}),
        ))
        .unwrap();
        let next: atlas_api::NextFunction = serde_json::from_str(&collect(
            &mut server,
            "next_function",
            json!({"library":"libSceTinyCaller"}),
        ))
        .unwrap();
        let names = sites
            .groups
            .iter()
            .filter(|g| {
                matches!(
                    g.source,
                    atlas_api::SiteSource::Own | atlas_api::SiteSource::Libraries
                )
            })
            .flat_map(|g| &g.sites)
            .map(|s| s.caller.as_ref().unwrap().0.clone())
            .collect::<Vec<_>>();
        let caller = next.functions[0].callers.groups[0].sites[0].clone();
        (names, caller)
    };
    let expected = [
        "sceTinyPassesSecond",
        "JC2T1OVVGgc",
        "ojRZtAEqu7w",
        "B93woHfYt+A",
    ];
    let (names, caller) = read(&fake);
    assert_eq!(names, expected, "the GUI's existing export names and NIDs");
    assert_eq!(caller.caller.as_ref().unwrap().0, "B93woHfYt+A");
    assert_eq!(caller.nid.as_deref(), Some("B93woHfYt+A"));

    // Plant exactly the regression: retain each export's NID but replace its display name.
    let mut broken = fake.recording().clone();
    for (_, sites) in &mut broken.code_views.call_sites {
        if let Ok(sites) = sites {
            for site in sites.groups.iter_mut().flat_map(|g| &mut g.sites) {
                if let (Some(_), Some((name, start))) = (&site.caller_nid, &mut site.caller) {
                    *name = format!("fn_{start:x}");
                }
            }
        }
    }
    for (_, next) in &mut broken.next_functions {
        if let Ok(next) = next {
            for site in next
                .functions
                .iter_mut()
                .flat_map(|f| f.callers.groups.iter_mut().flat_map(|g| &mut g.sites))
            {
                if let (Some(_), Some((name, start))) = (&site.nid, &mut site.caller) {
                    *name = format!("fn_{start:x}");
                }
            }
        }
    }
    let (names, regressed) = read(&Fake::new(broken));
    assert_ne!(
        names, expected,
        "control: xrefs exposes the wrong export names"
    );
    assert_ne!(
        regressed.caller, caller.caller,
        "control: the MCP summary exposes the wrong export name"
    );
    assert_eq!(regressed.nid, caller.nid);
}

#[test]
fn queue_counts_reach_mcp_with_changed_recording_control() {
    let fake = Fake::tiny();
    let mut recording = fake.recording().clone();
    let libraries = vec!["libSceTiny".into()];
    let expected = fake.next_function(fake.revision(), &libraries).unwrap();
    let ask = |fake: &Fake| {
        serde_json::from_str::<Value>(&collect(
            &mut initialized(fake),
            "next_function",
            json!({"library":"libSceTiny"}),
        ))
        .unwrap()["counts"]
            .clone()
    };
    let counts = ask(&fake);
    assert_eq!(counts, json!(expected.counts));
    assert!(counts["pending_candidates"].as_u64().unwrap() > 0);
    assert!(counts["total"].as_u64().unwrap() >= counts["pending_candidates"].as_u64().unwrap());
    assert!(
        counts["pending"].is_null(),
        "the recorded queue has unread candidates"
    );
    // Control: MCP must carry the API counts rather than count just its answered group.
    let mut changed = expected;
    changed.counts = atlas_api::NextFunctionCounts {
        pending: Some(0),
        pending_candidates: 0,
        returned: 7,
        total: 11,
    };
    recording.next_functions = vec![(libraries, Ok(changed.clone()))];
    let altered = ask(&Fake::new(recording));
    assert_eq!(altered, json!(changed.counts));
    assert_ne!(altered, counts);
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

/// These are the text functions used by FunctionView's list and ReadingView, not MCP's
/// projection. Changing one word in that shared GUI source must change this answer too.
fn assert_gui_function_steps(fake: &dyn Atlas, function: &FunctionId) -> Value {
    use atlas_api::{words, StepState};
    let at = fake.revision();
    let answer: Value = serde_json::from_str(&collect(
        &mut initialized(fake),
        "function_steps",
        json!({"library":function.library,"function":function.function}),
    ))
    .unwrap();
    assert_eq!(answer["function"], json!(function));
    match fake.steps(at, function) {
        Ok(steps) => {
            let names = &answer["names"];
            assert_eq!(names["name"], steps.name);
            assert_eq!(names["group"], words::group(&steps.group));
            assert_eq!(names["done"], steps.done);
            assert_eq!(names["total"], steps.total);
            assert_eq!(names["percent"], steps.percent);
            let shown = words::next_step(&steps, |_| false);
            assert_eq!(names["current"], json!(shown));
            assert_eq!(names["steps"].as_array().unwrap().len(), steps.steps.len());
            for (i, step) in steps.steps.iter().enumerate() {
                let state = match (step.state, shown == Some(i)) {
                    (StepState::Done, _) => StepState::Done,
                    (_, true) => StepState::Current,
                    (StepState::Current, false) => StepState::Todo,
                    (state, false) => state,
                };
                assert_eq!(names["steps"][i]["label"], words::step_row_label(step));
                assert_eq!(
                    names["steps"][i]["value"],
                    words::step_row_value(step, state)
                );
                assert_eq!(names["steps"][i]["state"], json!(step.state));
                assert_eq!(names["steps"][i]["kind"], step.kind);
                assert_eq!(names["steps"][i]["position"], json!(step.position));
            }
        }
        Err(_) => {
            assert!(function.function.starts_with("fn_"));
            assert!(answer["names"].is_null());
        }
    }
    let reading = fake.reading(at, function).unwrap();
    let shown = &answer["reading"];
    assert_eq!(shown["title"], words::reading_title(&reading));
    assert_eq!(shown["image"], reading.image);
    assert_eq!(shown["address"], reading.address);
    assert_eq!(shown["complete"], reading.complete());
    assert_eq!(shown["may_submit"], reading.may_submit());
    assert_eq!(
        shown["items"].as_array().unwrap().len(),
        reading.items.len()
    );
    for (row, item) in shown["items"]
        .as_array()
        .unwrap()
        .iter()
        .zip(&reading.items)
    {
        assert_eq!(row["key"], item.key);
        assert_eq!(row["label"], words::reading_label(item));
        assert_eq!(row["needs"], json!(words::reading_needs(item)));
        assert_eq!(row["reason"], json!(words::reading_reason(item)));
    }
    answer
}

#[test]
fn function_steps_uses_the_gui_text_for_pending_complete_and_internal_readings() {
    let fake = Fake::tiny();
    let at = fake.revision();
    let export = |complete| {
        fake.recording()
            .readings
            .iter()
            .find(|r| {
                r.complete() == complete
                    && !r.items.is_empty()
                    && fake.steps(at, &r.function).is_ok()
            })
            .unwrap()
            .function
            .clone()
    };
    let pending = export(false);
    let complete = export(true);
    let internal = fake
        .recording()
        .readings
        .iter()
        .find(|r| r.function.function.starts_with("fn_"))
        .unwrap()
        .function
        .clone();
    let before = assert_gui_function_steps(&fake, &pending);
    assert_gui_function_steps(&fake, &complete);
    assert_gui_function_steps(&fake, &internal);
    // Control: remove a pending need and change its displayed word in the recorded API
    // input. Both the shared GUI text and the wire answer must follow, without a new cache.
    let mut changed = fake.recording().clone();
    let r = changed
        .readings
        .iter_mut()
        .find(|r| r.function == pending)
        .unwrap();
    let item = r.items.iter_mut().find(|i| !i.settled()).unwrap();
    item.needs.clear();
    item.label.push_str(" changed");
    assert_ne!(
        before,
        assert_gui_function_steps(&Fake::new(changed), &pending)
    );
    assert_eq!(fake.revision(), at);
    assert!(fake.unsaved(at).unwrap().files.is_empty());
}

#[test]
fn function_steps_refuses_unknown_functions_and_missing_api_answers() {
    let fake = Fake::tiny();
    let at = fake.revision();
    let f = fake
        .recording()
        .readings
        .iter()
        .find(|r| fake.steps(at, &r.function).is_ok())
        .unwrap()
        .function
        .clone();
    assert_gui_function_steps(&fake, &f);
    for function in ["absent", "fn_ffffffffffffffff"] {
        let answer = initialized(&fake)
            .call(&json!({"name":"function_steps","arguments":{
            "library":f.library,"function":function}}))
            .unwrap();
        assert_eq!(answer["isError"], true);
    }
    // Controls: each of the two answers is necessary for an export. No partial success.
    for remove_reading in [true, false] {
        let mut less = fake.recording().clone();
        if remove_reading {
            less.readings.retain(|r| r.function != f);
        } else {
            less.steps.retain(|s| s.function != f);
        }
        let less = Fake::new(less);
        let answer = initialized(&less)
            .call(&json!({"name":"function_steps","arguments":{
            "library":f.library,"function":f.function}}))
            .unwrap();
        assert_eq!(answer["isError"], true);
    }
}

#[test]
fn function_steps_pages_exactly_and_rejects_bad_ranges_and_extra_arguments() {
    let fake = Fake::tiny();
    let f = &fake.recording().steps[0].function;
    let mut s = initialized(&fake);
    let full = collect(
        &mut s,
        "function_steps",
        json!({"library":f.library,"function":f.function}),
    );
    let lines: Vec<_> = full.lines().collect();
    assert!(lines.len() > 3);
    let page = s
        .call(&json!({"name":"function_steps","arguments":{
        "library":f.library,"function":f.function,"start_line":2,"end_line":3}}))
        .unwrap();
    assert_eq!(payload(&page), lines[1..3].join("\n"));
    assert_eq!(page["_meta"]["next_line"], 4);
    assert_eq!(page["_meta"]["total_lines"], lines.len());
    // Controls: a shifted range differs; invalid ranges and extra fields never reach Atlas.
    assert_ne!(payload(&page), lines[..2].join("\n"));
    for extra in [
        json!({"start_line":0}),
        json!({"start_line":3,"end_line":2}),
        json!({"end_line":201}),
        json!({"function":""}),
        json!({"write":true}),
    ] {
        let mut args = json!({"library":f.library,"function":f.function});
        args.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        assert!(s
            .call(&json!({"name":"function_steps","arguments":args}))
            .is_err());
    }
    let definition = tools()
        .into_iter()
        .find(|t| t["name"] == "function_steps")
        .unwrap();
    assert_eq!(
        definition["inputSchema"]["required"],
        json!(["library", "function"])
    );
    assert_eq!(definition["annotations"]["readOnlyHint"], true);
}

#[test]
fn function_steps_keeps_recorded_open_reasons_and_undo_removes_them() {
    let mut fake = Fake::tiny();
    let edit = fake
        .recording()
        .commands
        .iter()
        .find_map(|(e, a)| {
            matches!(
                e,
                atlas_api::Edit::ReadingOpen {
                    reason: Some(_),
                    ..
                }
            )
            .then_some((e, a))
            .filter(|(_, a)| a.is_ok())
            .map(|(e, _)| e.clone())
        })
        .unwrap();
    let atlas_api::Edit::ReadingOpen {
        function,
        item,
        reason,
        ..
    } = &edit
    else {
        unreachable!()
    };
    let (function, item, reason) = (function.clone(), item.clone(), reason.clone().unwrap());
    let before = assert_gui_function_steps(&fake, &function);
    fake.command(atlas_api::Command {
        against: fake.revision(),
        edit,
    })
    .unwrap();
    let after = assert_gui_function_steps(&fake, &function);
    let row = after["reading"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["key"] == item)
        .unwrap();
    assert_eq!(row["reason"], format!("Left open: {reason}"));
    assert!(!row["needs"].is_null());
    assert_eq!(after["reading"]["complete"], false);
    assert_ne!(before, after);
    // Control: undo the recorded edit and the old text must return at the new revision.
    fake.command(atlas_api::Command {
        against: fake.revision(),
        edit: atlas_api::Edit::Undo,
    })
    .unwrap();
    assert_eq!(assert_gui_function_steps(&fake, &function), before);
}

#[test]
fn image_loops_keep_mcp_rows_with_both_present_and_each_binary_removed_controls() {
    use super::image_availability as images;
    use std::collections::{BTreeMap, BTreeSet};
    let mut expected = BTreeMap::new();
    images::table(|app, removed| {
        let mut server = initialized(app);
        for view in ["all", "internal"] {
            let list: atlas_api::FunctionList = serde_json::from_str(&collect(
                &mut server,
                "list_functions",
                json!({"library":"libSceTiny", "view":view}),
            ))
            .unwrap();
            images::diagnostics(&list.unavailable_images, removed);
            let rows: BTreeSet<_> = list
                .groups
                .into_iter()
                .flat_map(|g| g.rows)
                .map(|r| r.function)
                .collect();
            if removed.is_none() {
                assert!(rows.iter().any(|id| id.image.is_none()));
                assert!(rows
                    .iter()
                    .any(|id| id.image.as_deref() == Some(images::ALTERNATE)));
                expected.insert(view, rows.clone());
            }
            let wanted = if view == "all" {
                expected[view].clone()
            } else {
                images::readable(&expected[view], removed)
            };
            assert_eq!(rows, wanted, "{view}: {removed:?}");
        }
        let next: atlas_api::NextFunction = serde_json::from_str(&collect(
            &mut server,
            "next_function",
            json!({"library":"libSceTiny"}),
        ))
        .unwrap();
        images::diagnostics(&next.unavailable_images, removed);
        let queued = images::queue(app, removed);
        if removed.is_none() {
            expected.insert("queue", queued.clone());
        }
        assert_eq!(queued, images::readable(&expected["queue"], removed));
        assert!(!next.functions.is_empty());
        assert!(next
            .functions
            .iter()
            .all(|f| Some(f.id.function.image.as_deref().unwrap_or(images::BASE)) != removed));
    });
    // An image with no enumerable functions still prevents a false “nothing left”.
    let mut next = atlas_api::NextFunction::default();
    next.unavailable_images.push(atlas_api::UnavailableImage {
        library: "libSynthetic".into(),
        platform: "ps4".into(),
        firmware: "11.00".into(),
        image: "synthetic.sprx".into(),
        reason: "synthetic binary not found".into(),
    });
    assert_ne!(next_text(next.clone()), "nothing left");
    next.unavailable_images.clear();
    // Nor is it nothing where a pull request with returned functions could not be read.
    next.unread_pull_requests
        .push(atlas_api::UnreadPullRequest {
            pr: "7".into(),
            reason: "synthetic service away".into(),
        });
    assert!(next_text(next.clone()).contains("synthetic service away"));
    next.unread_pull_requests.clear();
    assert_eq!(next_text(next), "nothing left");
}

#[test]
fn assembly_range_reads_shared_tails_and_refuses_interiors_or_wrong_images() {
    use atlas_app::{settings::Settings, tiny};
    let root = atlas_testkit::temp::TempDir::new().unwrap();
    let base = atlas_testkit::sce::build_copy_as(
        &root.join("base"),
        &["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"],
        &["fnNoArgs"],
        tiny::TINY,
    )
    .unwrap();
    let alternate = atlas_testkit::sce::build_copy_as(
        &root.join("alternate"),
        &[
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
            "-DTINY_OUTSIDE_CODE",
        ],
        &["fnBumps"],
        tiny::TINY,
    )
    .unwrap();
    let (stub, following) = tiny::outside_stub(&alternate).unwrap();
    assert!(
        tiny::outside_stub(&base).is_err(),
        "control removes the shared tail"
    );
    let fixture =
        tiny::image_reads(&root, &base, &alternate, &Settings::located().unwrap()).unwrap();
    let at = fixture.app.revision();
    let mut server = initialized(&fixture.app);
    let args = json!({"library":tiny::TINY,"image":"libSceTiny_sys.sprx","address":format!("{stub:#x}"),"count":2});
    let shown = collect(&mut server, "assembly_range", args.clone());
    assert!(shown.contains("Image: libSceTiny_sys.sprx"), "{shown}");
    assert!(
        atlas_app::reading::normalize_instruction(&shown).contains(&format!("{stub:#x} mov eax,")),
        "{shown}"
    );
    assert_eq!(shown.matches("outside any function").count(), 2);
    assert!(shown.contains("cut after 2 instructions"));
    let mut decimal = args.clone();
    decimal["address"] = json!(stub.to_string());
    assert_eq!(collect(&mut server, "assembly_range", decimal), shown);
    for address in [stub + 1, u64::MAX] {
        let mut bad = args.clone();
        bad["address"] = json!(format!("{address:#x}"));
        assert_eq!(
            server
                .call(&json!({"name":"assembly_range","arguments":bad}))
                .unwrap()["isError"],
            true
        );
    }
    let mut capped = args.clone();
    capped["count"] = json!(u32::MAX);
    let page = server
        .call(&json!({"name":"assembly_range","arguments":capped}))
        .unwrap();
    assert_eq!(page["isError"], false);
    assert!(
        page["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("cut after 200 instructions"),
        "the cut note must be visible on the first page"
    );
    assert_eq!(page["_meta"]["next_line"], 201);
    let mut missing = args.clone();
    missing["image"] = json!("missing.sprx");
    assert_eq!(
        server
            .call(&json!({"name":"assembly_range","arguments":missing}))
            .unwrap()["isError"],
        true
    );
    for bad in [
        json!({"library":tiny::TINY,"address":"0x10000000000000000"}),
        json!({"library":tiny::TINY,"address":"-1"}),
        json!({"library":tiny::TINY,"address":stub}),
        json!({"library":tiny::TINY,"address":"0x1","count":0}),
        json!({"library":tiny::TINY,"address":"0x1","count":1,"end":"0x2"}),
    ] {
        assert!(server
            .call(&json!({"name":"assembly_range","arguments":bad}))
            .is_err());
    }
    let boundary = collect(
        &mut server,
        "assembly_range",
        json!({
            "library":tiny::TINY,"image":"libSceTiny_sys.sprx","address":format!("{:#x}", following - 1),"end":u64::MAX.to_string()
        }),
    );
    assert!(boundary.contains(&format!("function begins at {following:#x}")));
    // Existing function-based readers keep their ownership requirement.
    for (tool, selector) in [
        ("xrefs", json!({"address":format!("{stub:#x}")})),
        ("function_asm", json!({"function":format!("fn_{stub:x}")})),
    ] {
        let mut args = selector.as_object().unwrap().clone();
        args.insert("library".into(), json!(tiny::TINY));
        args.insert("image".into(), json!("libSceTiny_sys.sprx"));
        assert_eq!(
            server.call(&json!({"name":tool,"arguments":args})).unwrap()["isError"],
            true
        );
    }
    assert_eq!(fixture.app.revision(), at);
    assert!(fixture.app.unsaved(at).unwrap().files.is_empty());
}

#[test]
fn assembly_range_renders_recorded_answers_with_a_removed_recording_control() {
    let fake = Fake::tiny();
    let (range, answer) = fake
        .recording()
        .code_views
        .assembly_ranges
        .iter()
        .find(|(_, answer)| answer.is_ok())
        .expect("assembly range recorded");
    let expected = answer.as_ref().unwrap();
    let args = json!({"library":range.library,"address":range.address.to_string(),"count":range.count.unwrap()});
    let mut server = initialized(&fake);
    let shown = collect(&mut server, "assembly_range", args.clone());
    assert!(shown.contains(&format!("Image: {}", expected.image)));
    assert!(shown.contains(&expected.note));
    for line in &expected.lines {
        assert!(shown.contains(&format!("{:#x}  {}", line.address, line.instruction)));
    }
    let mut recording = fake.recording().clone();
    recording.code_views.assembly_ranges.clear();
    let missing = Fake::new(recording);
    let mut server = initialized(&missing);
    assert_eq!(
        server
            .call(&json!({"name":"assembly_range","arguments":args}))
            .unwrap()["isError"],
        true
    );
    assert_eq!(fake.revision(), missing.revision());
}

#[test]
fn function_steps_retains_stale_reasons_without_applying_them_with_repaired_control() {
    use atlas_api::{ReadingOpenStatus as Status, StaleReadingOpen};
    let mut recording = Fake::tiny().recording().clone();
    let function = recording.readings[0].function.clone();
    recording.readings[0].items.truncate(1);
    for status in [Status::Orphan, Status::Moved, Status::Unverified] {
        let item = &mut recording.readings[0].items[0];
        item.left_open = None;
        item.stale = Some(StaleReadingOpen {
            status,
            reason: "Earlier synthetic reason".into(),
        });
        let fake = Fake::new(recording.clone());
        let shown = assert_gui_function_steps(&fake, &function);
        assert_eq!(shown["reading"]["may_submit"], false);
        let row = &shown["reading"]["items"][0];
        assert_eq!(row["stale"]["status"], json!(status));
        assert!(row["reason"]
            .as_str()
            .unwrap()
            .contains("Earlier synthetic reason"));
        assert!(row["reason"].as_str().unwrap().contains("Stale reason"));
    }
    let item = &mut recording.readings[0].items[0];
    item.stale = None;
    item.left_open = Some("Current verified reason".into());
    let fake = Fake::new(recording);
    let shown = assert_gui_function_steps(&fake, &function);
    assert_eq!(shown["reading"]["may_submit"], true);
    assert!(shown["reading"]["items"][0]["stale"].is_null());
    assert_eq!(
        shown["reading"]["items"][0]["reason"],
        "Left open: Current verified reason"
    );
}

/// atl-107.57: over the wire the arity's row says what a count above six rests on. The controls: a
/// count of six chosen, and seven the measurement gave, carry no such text.
#[test]
fn function_steps_says_what_a_count_above_six_rests_on() {
    let recording = Fake::tiny().recording().clone();
    let at = recording
        .steps
        .iter()
        .position(|s| s.steps.iter().any(|x| x.kind == "arity"))
        .unwrap();
    let function = recording.steps[at].function.clone();
    let row = |count: u64, measured: bool| {
        let mut r = recording.clone();
        let step = r.steps[at]
            .steps
            .iter_mut()
            .find(|x| x.kind == "arity")
            .unwrap();
        step.held = Some(atlas_api::Held::Count { count, measured });
        step.text = "synthetic basis of the count".into();
        let fake = Fake::new(r);
        let args = json!({"library":function.library,"function":function.function});
        let text = collect(&mut initialized(&fake), "function_steps", args);
        let answer: Value = serde_json::from_str(&text).unwrap();
        answer["names"]["steps"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["kind"] == "arity")
            .unwrap()
            .clone()
    };
    assert_eq!(row(7, false)["basis"], "synthetic basis of the count");
    assert_eq!(row(6, false).get("basis"), None);
    assert_eq!(row(7, true).get("basis"), None);
}

/// atl-107.73: every line of the answer, in pages, against the API's own answer.
#[test]
fn code_pairs_lists_every_pair_and_reference_over_pages_with_refusals_and_removed_control() {
    use atlas_api::{CodeBeside, CodePairs, InstructionPair, ReferencePair, SameTarget};
    let mut recording = Fake::both().recording().clone();
    // A recorded answer with references of its own, made longer than one page.
    let ((function, other), answer) = recording
        .code_pairs
        .iter_mut()
        .find(|(_, a)| {
            matches!(a, Ok(CodePairs { code: CodeBeside::Paired { differs, .. }, .. })
                if differs.iter().any(|d| matches!(d.here.target, SameTarget::Data { .. })))
        })
        .expect("a pair of functions with a global recorded");
    let (function, other) = (function.clone(), other.clone());
    let answer = answer.as_mut().unwrap();
    let CodeBeside::Paired {
        pairs,
        texts,
        differs,
        ..
    } = &mut answer.code
    else {
        unreachable!()
    };
    // And a text taken as the same on both sides.
    let mut text = differs[0].clone();
    for side in [&mut text.here, &mut text.there] {
        side.target = SameTarget::String { address: 0x4a0 };
        side.text = Some("invented".into());
    }
    texts.push(text);
    let one = pairs[0].clone();
    pairs.resize(450, one);
    let expected = answer.clone();
    let CodeBeside::Paired {
        pairs,
        texts,
        differs,
        ..
    } = &expected.code
    else {
        unreachable!()
    };
    let fake = Fake::new(recording.clone());
    let args = json!({"library":function.library,"function":function.function,"other":other});
    let mut server = initialized(&fake);
    let text = collect(&mut server, "code_pairs", args.clone());
    let lines: Vec<Value> = text
        .lines()
        .map(|l| serde_json::from_str(l).expect("one object a line"))
        .collect();
    let head = &lines[0];
    assert_eq!(
        (&head["function"], &head["here"], &head["there"]),
        (
            &json!(function),
            &json!(expected.here),
            &json!(expected.there)
        )
    );
    assert_eq!(head["code"]["is"], "paired");
    assert_eq!(head["code"]["pairs"], 450);
    assert_eq!(head["code"]["references_differ"], differs.len());
    let shown: Vec<InstructionPair> = lines
        .iter()
        .filter(|l| l["pair"].is_object())
        .map(|l| serde_json::from_value(l["pair"].clone()).unwrap())
        .collect();
    assert_eq!(&shown, pairs);
    // An address of a target is written in hexadecimal, as every other address is.
    let listed = |of: &str| -> Vec<ReferencePair> {
        let rows = lines.iter().filter(|l| l[of].is_object());
        rows.map(|l| {
            let mut pair = l[of].clone();
            for side in ["here", "there"] {
                let at = &mut pair[side]["target"]["address"];
                if let Some(hex) = at.as_str() {
                    let hex = hex.strip_prefix("0x").expect("hexadecimal");
                    *at = json!(u64::from_str_radix(hex, 16).unwrap());
                }
            }
            serde_json::from_value(pair).unwrap()
        })
        .collect()
    };
    assert_eq!(&listed("reference"), differs);
    assert_eq!(&listed("same_text"), texts);
    assert_eq!(head["code"]["same_texts"], texts.len());
    assert_eq!(lines.len(), 1 + differs.len() + texts.len() + pairs.len());

    // Code that differs is its first line alone.
    let mut different = recording.clone();
    for (_, a) in &mut different.code_pairs {
        if let Ok(a) = a {
            a.code = CodeBeside::Different;
        }
    }
    let different = Fake::new(different);
    let text = collect(&mut initialized(&different), "code_pairs", args.clone());
    assert_eq!(text.lines().count(), 1);
    assert!(text.contains(r#""code":{"is":"different"}"#), "{text}");

    // No other platform named, an image, and a field it does not know are refused.
    for (key, value) in [
        ("other", Value::Null),
        ("image", json!("libSceTiny_sys.sprx")),
        ("platform", json!("ps4")),
    ] {
        let mut bad = args.clone();
        bad[key] = value.clone();
        if value.is_null() {
            bad.as_object_mut().unwrap().remove(key);
        }
        let call = json!({"name":"code_pairs","arguments":bad});
        assert!(server.call(&call).is_err(), "{bad}");
    }
    // The control: with no answer in the API there is an error, never an empty comparison.
    let mut removed = recording;
    removed.code_pairs.clear();
    let removed = Fake::new(removed);
    let call = json!({"name":"code_pairs","arguments":args});
    assert_eq!(initialized(&removed).call(&call).unwrap()["isError"], true);
    let tool = tools()
        .into_iter()
        .find(|t| t["name"] == "code_pairs")
        .unwrap();
    assert_eq!(tool["annotations"]["readOnlyHint"], true);
    // The description is all a client sees of what the comparison does not cover.
    let said = tool["description"].as_str().unwrap();
    for limit in [
        "what a callee, an import or the kernel does is not compared",
        "the side of its own platform only",
        "fewer than instructions",
        "up to its first NUL",
    ] {
        assert!(said.contains(limit), "{limit}");
    }
}

/// atl-107.91: the code of a library that nothing measures says so in its first line, as its C does.
/// The control is a measured library's code, which has no such line.
#[test]
fn the_assembly_of_an_unmeasured_library_says_so_first() {
    let mut recording = Fake::tiny().recording().clone();
    let of = recording.code_views.listings.iter().find_map(|(f, l)| {
        let l = l.as_ref().ok()?;
        (l.banner.is_none() && !l.lines.is_empty()).then(|| f.clone())
    });
    let of = of.expect("a measured library's listing");
    let mut args = json!({"library":of.library,"function":of.function});
    if let Some(image) = &of.image {
        args["image"] = json!(image);
    }
    let fake = Fake::new(recording.clone());
    let plain = collect(&mut initialized(&fake), "function_asm", args.clone());
    assert!(!plain.starts_with(';'), "{plain}");
    for (f, l) in &mut recording.code_views.listings {
        if let (true, Ok(l)) = (*f == of, l) {
            l.banner = Some("libSynthetic is not measured".into());
        }
    }
    let fake = Fake::new(recording);
    let said = collect(&mut initialized(&fake), "function_asm", args);
    assert_eq!(format!("; libSynthetic is not measured\n{plain}"), said);
}

/// atl-107.91: an id comes from a model, so a path in it is held to the system libraries' two
/// directories: no other file of the disk is read through the tools. The control is a library's own
/// file by its path.
#[test]
fn a_path_in_an_id_reads_no_file_but_a_system_library_s() {
    use atlas_app::{settings::Settings, tiny};
    let root = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let build = |dir: &str, flags: &[&str], exports: &[&str]| {
        let flags = [
            &["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"],
            flags,
        ]
        .concat();
        atlas_testkit::sce::build_copy_as(&root.join(dir), &flags, exports, tiny::TINY).unwrap()
    };
    let newer = ["-DTINY_VERSIONS", "-DTINY_VERSIONS_NEWER"];
    let base = build("base", &newer, &["fnNoArgs"]);
    let exports = [
        "fnBumps",
        "fnNoArgs",
        "sceTinySdkGate",
        "sceKernelGetCompiledSdkVersion",
    ];
    let alternate = build("alternate", &["-DTINY_SDK_REACH"], &exports);
    let fixture =
        tiny::image_reads(&root, &base, &alternate, &Settings::located().unwrap()).unwrap();
    let firmware = root.join("store/ps4/firmware/11.00");
    let lib = firmware.join("system/common/lib");
    std::fs::create_dir_all(lib.join("deeper")).unwrap();
    for file in [
        lib.join("deeper/a.sprx"),
        firmware.join("a.sprx"),
        root.join("a.sprx"),
    ] {
        std::fs::copy(&base, file).unwrap();
    }
    let mut server = initialized(&fixture.app);
    collect(
        &mut server,
        "list_functions",
        json!({"library": tiny::TINY}),
    );
    let mut ask = |tool: &str, args: Value| {
        let r = server
            .call(&json!({"name": tool, "arguments": args}))
            .unwrap();
        let said = r["content"][0]["text"].as_str().unwrap();
        (r["isError"] == true, said.to_string())
    };
    let code =
        |path: &str| json!({"library": format!("image:{path}"), "function": fixture.base.function});
    let outside = root.join("a.sprx").display().to_string();
    for tool in ["function_asm", "function_c"] {
        for path in [
            "/system/common/lib/deeper/a.sprx",
            "/system/common/lib/../../../a.sprx",
            "/a.sprx",
            "/../../../../a.sprx",
            outside.as_str(),
        ] {
            let (refused, said) = ask(tool, code(path));
            assert!(refused, "{tool} {path}: {said}");
            assert!(said.contains("is no image of a system library"), "{said}");
        }
        let (refused, said) = ask(tool, code("/system/common/lib/libSceTiny.sprx"));
        assert!(!refused, "{tool}: {said}");
    }
    // Nothing of a file but its code: the tools that ask for a library say so.
    for library in [
        "image:/system/common/lib/libSceTiny.sprx",
        "corpus:npxs/NPXS99999/eboot.bin",
    ] {
        for (tool, args) in [
            ("list_functions", json!({"library": library})),
            (
                "assembly_range",
                json!({"library": library, "address": "0x0", "count": 1}),
            ),
        ] {
            let (refused, said) = ask(tool, args);
            assert!(refused && said.contains("is read only"), "{tool}: {said}");
        }
    }
}
