// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-22: a step whose value has a best proposal carries it, with the one edit that takes it:
//! ps4libdoc's name hashing to the NID for a function with no names entry, the first suggestion
//! for an argument the entry does not name. Taken, it is one edit and one undo step. Over a
//! project of atlas_app::tiny of this test's own. Every check with its control.

mod support;

use std::path::PathBuf;

use atlas_api::{Atlas, Command, Edit, FunctionId, Refusal, StepAt, StepState, Steps};
use atlas_app::tiny;

/// The project, built in a directory of this test's own.
fn project(_tag: &str) -> atlas_testkit::temp::TempDir {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let out = dir.join("build");
    let (flags, also) = tiny::flags();
    let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
    let apart = out.join("unmeasured");
    let sce = |r: Result<PathBuf, String>| r.unwrap_or_else(|e| panic!("{e}"));
    let modules = tiny::Modules {
        copy: None,
        shells: Vec::new(),
        ps5: Some(sce(support::sce_module::build_ps5(
            &out.join("ps5"),
            &flags,
        ))),
        tiny: sce(support::sce_module::build_exporting(&out, &flags, &also)),
        caller: sce(support::sce_module::build_caller(&out)),
        unmeasured: sce(support::sce_module::build_exporting_as(
            &apart,
            &[],
            &[],
            tiny::TINY_UNMEASURED,
        )),
        outer: sce(support::sce_module::build_caller_as(
            &apart,
            tiny::TINY_OUTER,
            tiny::TINY_UNMEASURED,
        )),
    };
    tiny::build(&dir, &modules, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    dir
}

/// ⚠ One test: a project open is the working directory (atlas_app::tiny), so the two run in turn.
#[test]
fn a_step_s_best_proposal_is_taken_in_one_edit() {
    a_proposal_is_taken_from_its_step_in_one_edit_and_one_undo();
    an_unnamed_parameter_s_first_suggestion_is_taken_from_its_step();
    a_cross_platform_take_opens_each_part_until_read_here();
    a_reading_uses_only_the_applicable_structure_variant();
    a_retained_structure_blocks_ready_until_its_fields_are_read();
    a_take_uses_the_destinations_annotation_reading_with_missing_file_control();
}

fn f(name: &str) -> FunctionId {
    FunctionId::base(tiny::TINY, atlas_shared::nid(name))
}

fn steps(app: &atlas_app::api::App, f: &FunctionId) -> Steps {
    app.steps(app.revision(), f)
        .unwrap_or_else(|r| panic!("{r}"))
}

fn run(app: &mut atlas_app::api::App, edit: Edit) -> Result<String, Refusal> {
    let against = app.revision();
    app.command(Command { against, edit }).map(|a| a.message)
}

fn a_proposal_is_taken_from_its_step_in_one_edit_and_one_undo() {
    let dir = project("name");
    let mut app = tiny::open(&dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    let second = f(tiny::TINY_FUNCTION);

    // ps4libdoc's name, on the name step: the edit names the function, and says where it is from.
    let s = steps(&app, &second);
    let name = &s.steps[0];
    assert_eq!(name.kind, "name");
    let take = name.take.clone().expect("the name step's proposal");
    assert_eq!(take.value, tiny::TINY_FUNCTION);
    assert_eq!(
        take.edit,
        Edit::FunctionName {
            function: second.clone(),
            name: tiny::TINY_FUNCTION.into()
        }
    );
    assert!(
        take.from.iter().any(|x| x.contains("ps4libdoc")
            && x.contains("known-names.json")
            && x.contains(&second.function)),
        "{:?}",
        take.from
    );
    // Its Fill in carries the same proposal.
    let fill = app
        .fill_in(
            app.revision(),
            &StepAt {
                function: second.clone(),
                step: 0,
            },
        )
        .unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(fill.take.as_ref(), Some(&take));
    // No argument proposal before the names entry the parameters hang on.
    assert!(s
        .steps
        .iter()
        .filter(|x| x.kind == "param")
        .all(|x| x.take.is_none()));
    // ATL-37: nor in its Fill in, which offers no Take a refusal would answer, and says why.
    let arg = s
        .steps
        .iter()
        .position(|x| x.kind == "param" && x.position == Some(1))
        .expect("arg 1's step");
    let fill = app
        .fill_in(
            app.revision(),
            &StepAt {
                function: second.clone(),
                step: arg,
            },
        )
        .unwrap_or_else(|r| panic!("{r}"));
    assert!(
        fill.suggestions.is_empty() && fill.flow.is_none(),
        "{fill:?}"
    );
    // ATL-55.12: why, once, for the card's no-proposal box, not a note beside it.
    assert!(
        fill.untakeable
            .as_deref()
            .is_some_and(|w| w.starts_with("name the function first")),
        "{:?}",
        fill.untakeable
    );
    assert!(fill.notes.is_empty(), "{:?}", fill.notes);
    // Control: a function no list names (ps4libdoc, nor tiny's sce_symbols, ATL-65) has no
    // proposal anywhere.
    let unknown = app
        .functions()
        .into_iter()
        .map(|(f, _)| f)
        .find(|g| {
            g.library == tiny::TINY
                && g.function != atlas_shared::nid(tiny::TINY_LONE)
                && steps(&app, g)
                    .steps
                    .first()
                    .is_some_and(|x| x.text == "unnamed")
        })
        .expect("a function ps4libdoc does not name");
    assert!(steps(&app, &unknown).steps.iter().all(|x| x.take.is_none()));
    // Control: a function named already has no proposal for its name (ATL-55.4: its other steps
    // may have theirs).
    let paged = steps(&app, &f(tiny::TINY_PAGE));
    assert!(
        paged
            .steps
            .iter()
            .filter(|x| x.kind == "name")
            .all(|x| x.take.is_none()),
        "{paged:?}"
    );

    // Taken: one edit, the name step done, its proposal gone; one undo restores it.
    let before = app.history(app.revision()).expect("history").undo.len();
    run(&mut app, take.edit.clone()).unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(
        app.history(app.revision()).expect("history").undo.len(),
        before + 1
    );
    let s = steps(&app, &second);
    assert_eq!(s.steps[0].state, StepState::Done);
    assert!(s.steps[0].take.is_none());
    assert_eq!(s.name, tiny::TINY_FUNCTION);

    // ATL-37: the entry just written holds no parameter, and arg 1's suggestion is offered all
    // the same: taken, arg 0 is added unnamed and arg 1 named, in one edit and one undo step.
    let at = s
        .steps
        .iter()
        .position(|x| x.kind == "param" && x.position == Some(1))
        .expect("arg 1's step");
    let arg = s.steps[at].take.clone().expect("arg 1's proposal");
    assert_eq!(arg.value, "path");
    assert_eq!(
        arg.edit,
        Edit::TakeSuggestion {
            function: second.clone(),
            index: 1,
            rank: 1
        }
    );
    // Its Fill in offers the same, and the flow's.
    let fill = app
        .fill_in(
            app.revision(),
            &StepAt {
                function: second.clone(),
                step: at,
            },
        )
        .unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(
        fill.suggestions.first().map(|x| x.name.as_str()),
        Some("path")
    );
    assert_eq!(fill.flow.as_deref(), Some("path"));
    let named = app.history(app.revision()).expect("history").undo.len();
    run(&mut app, arg.edit.clone()).unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(
        app.history(app.revision()).expect("history").undo.len(),
        named + 1
    );
    let s = steps(&app, &second);
    let one = s
        .steps
        .iter()
        .find(|x| x.kind == "param" && x.position == Some(1))
        .expect("arg 1's step");
    assert!(one.text.starts_with("path"), "{}", one.text);
    assert!(one.take.is_none(), "{one:?}");
    let zero = s
        .steps
        .iter()
        .find(|x| x.kind == "param" && x.position == Some(0))
        .expect("arg 0's step");
    assert!(!zero.text.contains("not declared"), "{}", zero.text);
    // One undo: the entry holds no parameter again, and the proposal is back.
    run(&mut app, Edit::Undo).unwrap_or_else(|r| panic!("{r}"));
    let s = steps(&app, &second);
    assert_eq!(s.steps[at].take.as_ref(), Some(&arg));
    assert_eq!(s.steps[at].text, "not declared");

    // One undo: the name's proposal back.
    run(&mut app, Edit::Undo).unwrap_or_else(|r| panic!("{r}"));
    let s = steps(&app, &second);
    assert_eq!(s.steps[0].take.as_ref(), Some(&take));
    assert_ne!(s.steps[0].state, StepState::Done);

    // Control: a name that does not hash to the NID is refused at the name field.
    let wrong = run(
        &mut app,
        Edit::FunctionName {
            function: second.clone(),
            name: format!("{}Wrong", tiny::TINY_FUNCTION),
        },
    );
    assert!(
        matches!(&wrong, Err(Refusal::Refused { field: Some(f), .. }) if f == "name"),
        "{wrong:?}"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// The names file of the project with sceTinyTakesPath's parameter left unnamed, its type kept.
fn unnamed_path(dir: &std::path::Path) {
    let file = dir
        .join(tiny::REPO)
        .join(format!("names/{}.yaml", tiny::TINY));
    let text = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{e}"));
    let named = r#"{"name": "path", "type": "const char *", "sources": [{"for": ["name", "type"]"#;
    assert_eq!(text.matches(named).count(), 1, "{text}");
    let unnamed = r#"{"type": "const char *", "sources": [{"for": ["type"]"#;
    std::fs::write(&file, text.replace(named, unnamed)).unwrap_or_else(|e| panic!("{e}"));
}

fn an_unnamed_parameter_s_first_suggestion_is_taken_from_its_step() {
    let dir = project("param");
    let paged = f(tiny::TINY_PAGE);
    // Control first: named, the parameter's step has no proposal.
    {
        let app = tiny::open(&dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
        let s = steps(&app, &paged);
        assert!(
            s.steps
                .iter()
                .filter(|x| x.kind == "param")
                .all(|x| x.take.is_none()),
            "{s:?}"
        );
    }
    unnamed_path(&dir);
    let mut app = tiny::open(&dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    let s = steps(&app, &paged);
    let arg = s
        .steps
        .iter()
        .find(|x| x.kind == "param" && x.take.is_some())
        .expect("the unnamed parameter's proposal");
    assert_eq!((arg.kind.as_str(), arg.position), ("param", Some(0)));
    let p = arg.take.clone().expect("the proposal");
    assert_eq!(p.value, "path");
    assert_eq!(
        p.edit,
        Edit::TakeSuggestion {
            function: paged.clone(),
            index: 0,
            rank: 1
        }
    );
    assert!(p.from.iter().any(|x| x.contains("FreeBSD")), "{:?}", p.from);
    // The same suggestion its Fill in lists first.
    let fill = app
        .fill_in(
            app.revision(),
            &StepAt {
                function: paged.clone(),
                step: s.steps.iter().position(|x| x == arg).expect("its index"),
            },
        )
        .unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(
        fill.suggestions.first().map(|x| x.name.as_str()),
        Some("path")
    );

    let before = app.history(app.revision()).expect("history").undo.len();
    run(&mut app, p.edit.clone()).unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(
        app.history(app.revision()).expect("history").undo.len(),
        before + 1
    );
    let s = steps(&app, &paged);
    let named = s
        .steps
        .iter()
        .find(|x| x.kind == "param" && x.position == Some(0))
        .expect("the parameter's step");
    assert!(named.take.is_none(), "{named:?}");
    assert!(named.text.starts_with("path"), "{}", named.text);
    // Its source is the suggestion's own: FreeBSD's page, on the name.
    let d = app
        .declaration(app.revision(), &paged)
        .unwrap_or_else(|r| panic!("{r}"));
    assert!(
        d.sources.iter().any(|c| c.kind == "freebsd"),
        "{:?}",
        d.sources
    );
    run(&mut app, Edit::Undo).unwrap_or_else(|r| panic!("{r}"));
    let s = steps(&app, &paged);
    assert!(s.steps.iter().any(|x| x.take.as_ref() == Some(&p)));
    std::fs::remove_dir_all(&dir).ok();
}

/// ATL-107.13, both directions over tiny: foreign evidence is never copied, the offer's
/// open rows are the reading's rows, and the whole take has one revision and one Undo.
/// Controls: keeping the foreign address is refused; restoring one source settles only
/// that row, even though changing a taken part drops `from`; Undo removes the entire take.
fn a_cross_platform_take_opens_each_part_until_read_here() {
    use atlas_api::{ReadingNeed, Select, Selection};
    use serde_json::json;
    let dir = project("foreign-evidence");
    let function = f(tiny::TAKE_FROM_PS5);
    for (from, to) in [("ps5", "ps4"), ("ps4", "ps5")] {
        let both = tiny::both(&dir).unwrap();
        let names = |platform: &str| {
            both.join(tiny::REPO).join(if platform == "ps4" {
                format!("names/{}.yaml", tiny::TINY)
            } else {
                format!("names/{platform}/{}.yaml", tiny::TINY)
            })
        };
        // A syntactically valid address outside either tiny image: if retained, the
        // ordinary gate refuses it. No console image or address enters this fixture.
        let mut foreign =
            json!({"kind": "reading", "image": "libSceTiny.sprx", "at": "0xffffffffffffffff"});
        if from == "ps4" {
            foreign["kind"] = json!("model-reading");
            foreign["model"] = json!("example/synthetic-model");
            foreign["insn"] = json!("ret");
        }
        let source = |parts: &[&str]| {
            let mut s = foreign.clone();
            s["for"] = json!(parts);
            s
        };
        let doc = json!({"schema": atlas_choices::names::SCHEMA, "library": tiny::TINY,
            "functions": [{"function": tiny::TAKE_FROM_PS5, "ready": true, "returns": "int32_t",
                "doc": "A synthetic description.", "returns_doc": "A synthetic result.",
                "params": [{"name": "value", "type": "int32_t", "doc": "The synthetic value.",
                    "sources": [source(&["name", "type", "doc"])]}],
                "arity": {"value": 1, "sources": [source(&["arity"])]},
                "sources": [source(&["returns", "doc", "returns_doc"])]}]});
        std::fs::write(
            names(from),
            atlas_choices::names::write(doc.as_object().unwrap(), ""),
        )
        .unwrap();
        let empty = json!({"schema": atlas_choices::names::SCHEMA, "library": tiny::TINY, "functions": [{"function": tiny::TAKE_FROM_PS5}]});
        std::fs::write(
            names(to),
            atlas_choices::names::write(empty.as_object().unwrap(), ""),
        )
        .unwrap();
        let mut app = tiny::open_both(&both, &support::settings()).unwrap();
        if to != "ps4" {
            app.select(Select {
                against: app.revision(),
                selection: Selection {
                    platform: to.into(),
                },
            })
            .unwrap();
        }
        let offered = app.other_sides(app.revision(), &function).unwrap()[0]
            .entry
            .clone()
            .unwrap();
        let open_there = offered.reading.open().expect("ready there, so checked");
        assert_eq!(
            open_there
                .iter()
                .filter(|i| i.key.starts_with("taken:"))
                .count(),
            7,
            "{offered:?}"
        );
        assert!(offered.holds.returns && offered.holds.arity && offered.holds.documentation);
        assert_eq!(offered.holds.params, 1);
        // Control: an ordinary edit retaining this source cannot pass the image gate.
        let keep = run(
            &mut app,
            Edit::Returns {
                function: function.clone(),
                ty: "int32_t".into(),
                source: serde_json::from_value(foreign).unwrap(),
                also: vec![],
            },
        );
        assert!(
            matches!(&keep, Err(Refusal::Refused { field: Some(field), why }) if field == "source" && why.contains("outside every mapped segment")),
            "foreign address passed the ordinary gate: {keep:?}"
        );
        let revision = app.revision();
        let history = app.history(revision).unwrap().undo.len();
        let message = run(
            &mut app,
            Edit::Take {
                function: function.clone(),
                from: from.into(),
            },
        )
        .unwrap();
        assert_eq!(app.revision().0, revision.0 + 1);
        assert_eq!(app.history(app.revision()).unwrap().undo.len(), history + 1);
        assert!(
            message.contains(&atlas_api::words::take_reading(
                &offered.reading,
                &from.to_uppercase(),
                &to.to_uppercase()
            )),
            "{message}"
        );
        let reading = app.reading(app.revision(), &function).unwrap();
        let taken = reading
            .items
            .iter()
            .filter(|i| i.key.starts_with("taken:"))
            .cloned()
            .collect::<Vec<_>>();
        let mut expected = open_there
            .iter()
            .filter(|i| i.key.starts_with("taken:"))
            .cloned()
            .collect::<Vec<_>>();
        expected.sort_by(|a, b| a.key.cmp(&b.key));
        assert_eq!(taken, expected);
        assert_eq!(
            reading
                .items
                .iter()
                .filter(|i| !i.settled())
                .cloned()
                .collect::<Vec<_>>(),
            open_there
        );
        assert!(taken.iter().all(|i| !i.settled()
            && i.needs == [ReadingNeed::ImageReading]
            && atlas_api::words::reading_needs(i)
                .unwrap()
                .contains("this platform's image")));
        assert!(!reading.complete() && !reading.may_submit());
        // A single Undo removes values and open rows together; Redo restores both.
        run(&mut app, Edit::Undo).unwrap();
        assert!(app
            .reading(app.revision(), &function)
            .unwrap()
            .items
            .iter()
            .all(|i| !i.key.starts_with("taken:")));
        run(&mut app, Edit::Redo).unwrap();
        let here = support::reading(&app, &function);
        run(
            &mut app,
            Edit::Returns {
                function: function.clone(),
                ty: "int32_t".into(),
                source: here,
                also: vec![],
            },
        )
        .unwrap();
        let remaining = app.reading(app.revision(), &function).unwrap();
        assert!(remaining
            .items
            .iter()
            .all(|i| i.key != "taken:function:returns"));
        assert_eq!(
            remaining
                .items
                .iter()
                .filter(|i| i.key.starts_with("taken:"))
                .count(),
            6
        );
        // The "take it there" path shares the plan and remains one edit even though
        // it cannot copy readiness while evidence still needs reading there.
        drop(app);
        let mut app = tiny::open_both(&both, &support::settings()).unwrap();
        if from != "ps4" {
            app.select(Select {
                against: app.revision(),
                selection: Selection {
                    platform: from.into(),
                },
            })
            .unwrap();
        }
        let sent = app.other_sides(app.revision(), &function).unwrap()[0]
            .send
            .clone()
            .expect("send offered");
        assert_eq!(sent.reading, offered.reading);
        assert!(!sent.ready, "a send with open evidence copied ready");
        let revision = app.revision();
        let history = app.history(revision).unwrap().undo.len();
        let message = run(
            &mut app,
            Edit::TakeThere {
                function: function.clone(),
                to: to.into(),
            },
        )
        .unwrap();
        assert_eq!(app.revision().0, revision.0 + 1);
        assert_eq!(app.history(app.revision()).unwrap().undo.len(), history + 1);
        assert!(
            message.starts_with(&format!("This entry taken to {}:", to.to_uppercase())),
            "{message}"
        );
        assert!(message.contains(&atlas_api::words::take_reading(
            &sent.reading,
            &from.to_uppercase(),
            &to.to_uppercase()
        )));
        assert!(app.other_sides(app.revision(), &function).unwrap()[0]
            .send
            .is_none());
        run(&mut app, Edit::Undo).unwrap();
        assert_eq!(
            app.other_sides(app.revision(), &function).unwrap()[0]
                .send
                .as_ref()
                .unwrap()
                .reading,
            sent.reading
        );
    }
    std::fs::remove_dir_all(dir).ok();
}

/// Shared synthetic layouts on two simple functions. The measurements are planted by the
/// test, independently of the C; no reference data or console identity is used.
fn structure_project(tag: &str) -> (atlas_testkit::temp::TempDir, PathBuf, serde_json::Value) {
    use serde_json::json;
    let dir = project(tag);
    let both = tiny::both(&dir).unwrap();
    let first = f(tiny::TINY_PAGE);
    let second = f(tiny::TINY_ERRORS);
    let keys = [
        format!("{}:{}:arg0", tiny::TINY, first.function),
        format!("{}:{}:arg0", tiny::TINY, second.function),
    ];
    for platform in ["ps4", "ps5"] {
        let measured_dir = both
            .join(tiny::REPO)
            .join(format!("measured/{platform}/{}", tiny::TINY));
        let mut measured = support::ime::read_doc(&measured_dir);
        let mut layout = measured["structures"][tiny::tiny_layout()].clone();
        assert!(layout.is_object(), "tiny's measured layout");
        // Plant starts for all three synthetic fields; the layout check still holds the
        // take to these facts instead of accepting arbitrary field boundaries.
        for (offset, width) in [(0, 4), (8, 16)] {
            let mut access = layout["accesses"][0].clone();
            access["offset"] = json!(offset);
            access["width"] = json!(width);
            access["access"] = json!("read");
            access["zero"] = serde_json::Value::Null;
            layout["accesses"].as_array_mut().unwrap().push(access);
        }
        for key in &keys {
            measured["structures"][key] = layout.clone();
        }
        support::ime::write_doc(&measured_dir, &measured);
    }
    let source_measurement = support::ime::read_doc(
        &both
            .join(tiny::REPO)
            .join(format!("measured/ps5/{}", tiny::TINY)),
    );
    let source_at = source_measurement["functions"][&first.function]["address"].clone();
    let portable = |parts: &[&str]| json!({"kind": "freebsd", "commit": "0123456789ab", "at": "synthetic-take-reading.h:1", "for": parts});
    let function = |name| {
        json!({"function": name, "returns": "int32_t", "ready": true,
        "params": [{"name": "path", "type": "const char *", "sources": [portable(&["name", "type"])]}],
        "arity": {"value": 1, "sources": [portable(&["arity"])]}, "sources": [portable(&["returns"])]})
    };
    let mut doc = json!({"schema": atlas_choices::names::SCHEMA, "library": tiny::TINY,
        "functions": [function(tiny::TINY_PAGE), function(tiny::TINY_ERRORS)],
        "structures": [{"id":"str_87f04ec951a3447c0b793440113f9f7017e71bba1718bbb3b99d03513dd161f8", "structure": "SharedTake", "measured": keys,
            "fields": [
                {"offset": 0, "name": "head", "type": "uint32_t"},
                {"offset": 4, "name": "mode", "type": "int32_t"},
                {"offset": 8, "name": "tail", "type": "uint8_t[16]"}],
            "sources": [portable(&["structure"]), {"kind": "freebsd", "commit": "0123456789ab", "at": "synthetic-take-reading.h:1", "for": ["binding"], "key": keys[1]}]}]});
    for field in doc["structures"][0]["fields"].as_array_mut().unwrap() {
        field["sources"] = json!([{"kind": "reading", "image": "libSceTiny.sprx", "at": source_at, "for": ["name", "type"]}]);
    }
    write_names(&both, "ps5", &doc);
    let empty =
        json!({"schema": atlas_choices::names::SCHEMA, "library": tiny::TINY, "functions": []});
    write_names(&both, "ps4", &empty);
    (dir, both, doc)
}

fn write_names(both: &std::path::Path, platform: &str, doc: &serde_json::Value) {
    let path = if platform == "ps4" {
        format!("names/{}.yaml", tiny::TINY)
    } else {
        format!("names/{platform}/{}.yaml", tiny::TINY)
    };
    std::fs::write(
        both.join(tiny::REPO).join(path),
        atlas_choices::names::write(doc.as_object().unwrap(), ""),
    )
    .unwrap();
}

/// The current firmware's evidence settles its reading even while another variant remains
/// unsourced. Control: evidence on the inactive variant alone leaves the current reading open.
fn a_reading_uses_only_the_applicable_structure_variant() {
    use serde_json::json;
    let (dir, both, mut doc) = structure_project("structure-variant");
    doc["functions"] = json!([doc["functions"][0].clone()]);
    for field in doc["structures"][0]["fields"].as_array_mut().unwrap() {
        field.as_object_mut().unwrap().remove("sources");
    }
    let mut inactive = doc["structures"][0].clone();
    inactive["structure"] = json!("InactiveTake");
    inactive["when"] = json!({"firmware": ["9.00"]});
    for field in inactive["fields"].as_array_mut().unwrap() {
        field["sources"] =
            json!([{"kind": "console-run", "run": "synthetic-inactive", "for": ["name", "type"]}]);
    }
    doc["structures"].as_array_mut().unwrap().push(inactive);
    write_names(&both, "ps4", &doc);
    let mut app = tiny::open_both(&both, &support::settings()).unwrap();
    let function = f(tiny::TINY_PAGE);
    let open = app.reading(app.revision(), &function).unwrap();
    assert!(
        !open.complete(),
        "inactive evidence settled the current variant: {open:?}"
    );
    let layout = format!("{}:{}:arg0", tiny::TINY, function.function);
    let source = support::reading(&app, &function);
    for (index, (name, ty)) in [
        ("head", "uint32_t"),
        ("mode", "int32_t"),
        ("tail", "uint8_t[16]"),
    ]
    .into_iter()
    .enumerate()
    {
        for (part, text) in [(atlas_api::Part::Name, name), (atlas_api::Part::Type, ty)] {
            run(
                &mut app,
                Edit::Field {
                    layout: layout.clone(),
                    index,
                    part,
                    text: text.into(),
                    source: source.clone(),
                },
            )
            .unwrap();
        }
    }
    assert!(app.reading(app.revision(), &function).unwrap().complete());
    // Remove inactive evidence entirely: it still cannot recreate current open rows.
    drop(app);
    for field in doc["structures"][0]["fields"].as_array_mut().unwrap() {
        field["sources"] =
            json!([{"kind": "console-run", "run": "synthetic-current", "for": ["name", "type"]}]);
    }
    for field in doc["structures"][1]["fields"].as_array_mut().unwrap() {
        field.as_object_mut().unwrap().remove("sources");
    }
    write_names(&both, "ps4", &doc);
    let app = tiny::open_both(&both, &support::settings()).unwrap();
    assert!(app.reading(app.revision(), &function).unwrap().complete());
    drop(app);
    std::fs::remove_dir_all(dir).ok();
}

/// Take a shared structure, source a field locally (dropping from), then send another ready
/// function. Its retained open fields block ready. Control: settle those fields, ready travels.
fn a_retained_structure_blocks_ready_until_its_fields_are_read() {
    use atlas_api::{Part, Select, Selection};
    let (dir, both, mut fixture) = structure_project("retained-structure");
    let first = f(tiny::TINY_PAGE);
    let second = f(tiny::TINY_ERRORS);
    let mut app = tiny::open_both(&both, &support::settings()).unwrap();
    let offered = app.other_sides(app.revision(), &first).unwrap()[0]
        .entry
        .clone()
        .unwrap();
    assert_eq!(offered.holds.structures, 1);
    run(
        &mut app,
        Edit::Take {
            function: first.clone(),
            from: "ps5".into(),
        },
    )
    .unwrap();
    let layout = format!("{}:{}:arg0", tiny::TINY, first.function);
    let source = support::reading(&app, &first);
    for (part, text) in [(Part::Name, "head"), (Part::Type, "uint32_t")] {
        run(
            &mut app,
            Edit::Field {
                layout: layout.clone(),
                index: 0,
                part,
                text: text.into(),
                source: source.clone(),
            },
        )
        .unwrap();
    }
    // Reopen from the source side with the equivalent retained destination fixture: the
    // field edit's evidence, other fields still unsourced, and no from marker. A platform
    // switch refuses unsaved edits, and Save refuses this incomplete reading.
    let mut retained = serde_json::json!({"schema": atlas_choices::names::SCHEMA, "library": tiny::TINY,
        "functions": [fixture["functions"][0].clone()], "structures": []});
    retained["functions"][0]
        .as_object_mut()
        .unwrap()
        .remove("ready");
    let mut field_source = serde_json::to_value(&source).unwrap();
    field_source["for"] = serde_json::json!(["name", "type"]);
    for field in fixture["structures"][0]["fields"].as_array_mut().unwrap() {
        field.as_object_mut().unwrap().remove("sources");
    }
    fixture["structures"][0]["fields"][0]["sources"] = serde_json::json!([field_source]);
    retained["structures"] = fixture["structures"].clone();
    drop(app);
    write_names(&both, "ps4", &retained);
    for settled in [false, true] {
        if settled {
            for field in retained["structures"][0]["fields"].as_array_mut().unwrap() {
                field["sources"] = serde_json::json!([{"kind": "console-run", "run": "synthetic-local", "for": ["name", "type"]}]);
            }
            write_names(&both, "ps4", &retained);
        }
        let mut app = tiny::open_both(&both, &support::settings()).unwrap();
        app.select(Select {
            against: app.revision(),
            selection: Selection {
                platform: "ps5".into(),
            },
        })
        .unwrap();
        let before = app.revision();
        let sent = app.other_sides(before, &second).unwrap()[0]
            .send
            .clone()
            .unwrap();
        assert_eq!(
            sent.holds.structures, 0,
            "the locally owned structure must be retained"
        );
        assert_eq!(sent.ready, settled, "{sent:?}");
        let open = sent.reading.open().expect("ready here, so checked");
        assert_eq!(open.is_empty(), settled, "{sent:?}");
        assert_eq!(app.revision(), before, "offer changed revision");
        assert_eq!(
            app.unsaved(before).unwrap().edits(),
            0,
            "offer leaked its trial"
        );
        let message = run(
            &mut app,
            Edit::TakeThere {
                function: second.clone(),
                to: "ps4".into(),
            },
        )
        .unwrap();
        assert!(message.starts_with("This entry taken to PS4:"), "{message}");
        let unsaved = app.unsaved(app.revision()).unwrap();
        assert_eq!(unsaved.edits(), 1);
        // Inspect the exact produced state via Save only in the settled control. An open
        // reading must remain an unsaved edit and never acquire a ready flag.
        if settled {
            assert!(message.contains("ready there"));
            let saved = run(&mut app, Edit::Save { confirmed: vec![] }).unwrap();
            assert!(!saved.contains("not saved"), "{saved}");
            let text = std::fs::read_to_string(
                both.join(tiny::REPO)
                    .join(format!("names/{}.yaml", tiny::TINY)),
            )
            .unwrap();
            let saved = atlas_choices::names::read(&text).unwrap();
            let entry = saved["functions"]
                .as_array()
                .unwrap()
                .iter()
                .find(|e| e["function"] == tiny::TINY_ERRORS)
                .unwrap();
            assert_eq!(entry["ready"], true);
            app.select(Select {
                against: app.revision(),
                selection: Selection {
                    platform: "ps4".into(),
                },
            })
            .unwrap();
            assert!(app.reading(app.revision(), &second).unwrap().complete());
        } else {
            assert!(!message.contains("ready there"));
        }
    }
    std::fs::remove_dir_all(dir).ok();
}

/// The destination's already sourced globals settle its reading, even while the viewer
/// has no such annotations. Control: remove that destination file; the same send stays open.
fn a_take_uses_the_destinations_annotation_reading_with_missing_file_control() {
    use atlas_api::{Select, Selection, Subject};
    use serde_json::json;
    let dir = project("destination-annotations");
    let both = tiny::both(&dir).unwrap();
    let function = f(tiny::TAKE_FROM_PS5);
    let mut target = tiny::open_both(&both, &support::settings()).unwrap();
    target
        .select(Select {
            against: target.revision(),
            selection: Selection {
                platform: "ps5".into(),
            },
        })
        .unwrap();
    let c = target.function_c(target.revision(), &function).unwrap();
    let addresses: std::collections::BTreeSet<_> = c
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .filter_map(|t| match t.subject {
            Some(Subject::Global { address }) => Some(address),
            _ => None,
        })
        .collect();
    assert_eq!(addresses.len(), 2, "tiny_state.a and tiny_state.c");
    let source = support::reading(&target, &function);
    for (index, address) in addresses.into_iter().enumerate() {
        let (size, ty) = if index == 0 {
            (4, "int32_t")
        } else {
            (8, "int64_t")
        };
        run(
            &mut target,
            Edit::GlobalVariable {
                function: function.clone(),
                at: address,
                size,
                name: format!("destination_state_{index}"),
                ty: Some(ty.into()),
                source: source.clone(),
                structure: None,
            },
        )
        .unwrap();
    }
    assert!(target
        .reading(target.revision(), &function)
        .unwrap()
        .complete());
    let saved = run(&mut target, Edit::Save { confirmed: vec![] }).unwrap();
    assert!(!saved.contains("not saved"), "{saved}");
    drop(target);
    let annotations = atlas_choices::annotations::path_for(
        &both.join(tiny::REPO).join("annotations"),
        "ps5",
        "7.00",
        tiny::TINY,
    );
    assert!(annotations.is_file());
    let portable = |parts: &[&str]| json!({"kind": "freebsd", "commit": "0123456789ab", "at": "synthetic-destination-reading.h:1", "for": parts});
    let source_doc = json!({"schema": atlas_choices::names::SCHEMA, "library": tiny::TINY,
        "functions": [{"function": tiny::TAKE_FROM_PS5, "ready": true, "returns": "int32_t",
            "params": [{"name": "value", "type": "int32_t", "sources": [portable(&["name", "type"])]}],
            "arity": {"value": 1, "sources": [portable(&["arity"])]}, "sources": [portable(&["returns"])]}]});
    let empty =
        json!({"schema": atlas_choices::names::SCHEMA, "library": tiny::TINY, "functions": []});
    for has_annotations in [true, false] {
        if !has_annotations {
            std::fs::remove_file(&annotations).unwrap();
        }
        write_names(&both, "ps4", &source_doc);
        write_names(&both, "ps5", &empty);
        let mut app = tiny::open_both(&both, &support::settings()).unwrap();
        let sent = app.other_sides(app.revision(), &function).unwrap()[0]
            .send
            .clone()
            .unwrap();
        assert_eq!(sent.ready, has_annotations, "{sent:?}");
        let open = sent.reading.open().expect("ready here, so checked");
        assert_eq!(open.is_empty(), has_annotations, "{sent:?}");
        if has_annotations {
            run(
                &mut app,
                Edit::TakeThere {
                    function: function.clone(),
                    to: "ps5".into(),
                },
            )
            .unwrap();
            let saved = run(&mut app, Edit::Save { confirmed: vec![] }).unwrap();
            assert!(!saved.contains("not saved"), "{saved}");
            app.select(Select {
                against: app.revision(),
                selection: Selection {
                    platform: "ps5".into(),
                },
            })
            .unwrap();
            assert!(app.reading(app.revision(), &function).unwrap().complete());
        }
    }
    std::fs::remove_dir_all(dir).ok();
}
