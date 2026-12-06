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
fn project(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("atlas-app-take-{tag}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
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
}

fn f(name: &str) -> FunctionId {
    FunctionId {
        library: tiny::TINY.into(),
        function: atlas_shared::nid(name),
    }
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
        assert_eq!(offered.reading.len(), 7, "{offered:?}");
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
            message.contains(&atlas_api::words::take_reading(&offered.reading)),
            "{message}"
        );
        let reading = app.reading(app.revision(), &function).unwrap();
        let taken = reading
            .items
            .iter()
            .filter(|i| i.key.starts_with("taken:"))
            .cloned()
            .collect::<Vec<_>>();
        let mut expected = offered.reading.clone();
        expected.sort_by(|a, b| a.key.cmp(&b.key));
        assert_eq!(taken, expected);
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
        assert!(message.contains(&atlas_api::words::take_reading(&sent.reading)));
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
