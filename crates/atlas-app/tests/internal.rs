// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-39: internal functions named, typed and listed, over a project of atlas_app::tiny of this
//! test's own: tiny.c's sceTinyPassesFunction calls tiny_runs (fn_<addr>, hidden) with a function
//! and a number, and sceTinyDeviceSize passes tiny_device_init (fn_<addr>) to pthread_once, which
//! opens the paths snprintf writes from "/dev/tiny%d". A name from the function's own C, a
//! prototype its caller's C and call card show, the list of them, the names proposed with their
//! facts; nothing of it in a header; an annotations file for another image's sha256 refused.
//! Every check with its control.

mod support;

use std::path::PathBuf;

use atlas_api::{
    Action, Atlas, Command, Edit, FunctionC, FunctionId, InternalPrototype, ListQuery, ListView,
    Param, Refusal, Source, Subject, TokenAt, TokenKind,
};
use atlas_app::tiny;

/// The project, built in a directory of this test's own.
fn project() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("atlas-app-internal-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let out = dir.join("build");
    let (flags, also) = tiny::flags();
    let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
    let apart = out.join("unmeasured");
    let sce = |r: Result<PathBuf, String>| r.unwrap_or_else(|e| panic!("{e}"));
    let modules = tiny::Modules {
        copy: None,
        shells: Vec::new(),
        ps5: None,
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

fn export(name: &str) -> FunctionId {
    FunctionId {
        library: tiny::TINY.into(),
        function: atlas_shared::nid(name),
    }
}

fn c(app: &atlas_app::api::App, f: &FunctionId) -> FunctionC {
    app.function_c(app.revision(), f)
        .unwrap_or_else(|r| panic!("{r}"))
}

fn text(c: &FunctionC) -> String {
    c.lines
        .iter()
        .map(|l| l.tokens.iter().map(|t| t.text.as_str()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

fn run(app: &mut atlas_app::api::App, edit: Edit) -> Result<String, Refusal> {
    let against = app.revision();
    app.command(Command { against, edit }).map(|a| a.message)
}

/// The unexported function sceTinyPassesFunction calls (not passes): tiny_runs.
fn runs_of(app: &atlas_app::api::App) -> FunctionId {
    c(app, &export(tiny::TINY_PASSES))
        .lines
        .iter()
        .flat_map(|l| &l.calls)
        .filter(|k| !k.passed)
        .find_map(|k| k.target.clone().filter(|t| t.function.starts_with("fn_")))
        .expect("sceTinyPassesFunction calls tiny_runs")
}

fn address(f: &FunctionId) -> u64 {
    u64::from_str_radix(f.function.trim_start_matches("fn_"), 16).expect("fn_<hex>")
}

/// The token of `c` naming the function itself: a function's name no call of its line is.
fn own_name(c: &FunctionC) -> TokenAt {
    c.lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| {
            l.tokens
                .iter()
                .position(|t| {
                    t.kind == TokenKind::Function && t.text == c.name && t.subject.is_none()
                })
                .map(|j| TokenAt {
                    function: c.function.clone(),
                    line: i,
                    token: j,
                })
        })
        .unwrap_or_else(|| panic!("no own name in {}", text(c)))
}

fn reading(f: &FunctionId) -> Source {
    Source::Reading {
        corpus: None,
        image: format!("{}.sprx", tiny::TINY),
        at: format!("{:#x}", address(f)),
    }
}

fn prototype() -> InternalPrototype {
    let p = |ty: &str, name: &str| Param {
        ty: ty.into(),
        name: name.into(),
    };
    InternalPrototype {
        returns: "int32_t".into(),
        params: vec![p("void *", "routine"), p("int32_t", "count")],
    }
}

/// One project for both: tiny's build works in the process's directory, so its projects are made
/// one at a time. The names first, which leave nothing saved, then the name and prototype, saved
/// and then planted with another image's sha256.
#[test]
fn internal_functions_are_named_typed_listed_and_proposed() {
    let dir = project();
    names_are_proposed_from_its_facts_and_taken(&dir);
    descriptions_are_one_edit_and_reach_no_generated_output(&dir);
    named_from_its_own_c_and_its_prototype_seen_at_its_caller(&dir);
}

fn named_from_its_own_c_and_its_prototype_seen_at_its_caller(dir: &std::path::Path) {
    let mut app = tiny::open(dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    let runs = runs_of(&app);
    let passes = export(tiny::TINY_PASSES);

    // Its own C: the function's own name offers Name it; the control, a token of no function,
    // offers none.
    let own = c(&app, &runs);
    let at = own_name(&own);
    let menu = app
        .token_menu(app.revision(), &at)
        .unwrap_or_else(|r| panic!("{r}"));
    assert!(
        menu.items.iter().any(|i| i.action == Action::Name),
        "{menu:?}"
    );
    let other = TokenAt {
        token: own.lines[at.line]
            .tokens
            .iter()
            .position(|t| t.kind == TokenKind::Syntax && !t.text.trim().is_empty())
            .expect("a syntax token"),
        ..at.clone()
    };
    let none = app
        .token_menu(app.revision(), &other)
        .unwrap_or_else(|r| panic!("{r}"));
    assert!(
        !none.items.iter().any(|i| i.action == Action::Name),
        "{none:?}"
    );

    // The control before: its caller's card has no prototype of it, Ghidra's guess.
    let card_of = |app: &atlas_app::api::App| {
        let pc = c(app, &passes);
        let (line, call) = pc
            .lines
            .iter()
            .enumerate()
            .find_map(|(i, l)| {
                l.calls
                    .iter()
                    .position(|k| k.target.as_ref() == Some(&runs) && !k.passed)
                    .map(|k| (i, k))
            })
            .expect("the call of tiny_runs");
        app.call_card(
            app.revision(),
            &atlas_api::CallAt {
                function: passes.clone(),
                line,
                call,
            },
        )
        .unwrap_or_else(|r| panic!("{r}"))
    };
    let before = card_of(&app);
    assert!(before.signature.is_none(), "{before:?}");
    assert_eq!("not exported", before.state);

    // Named, typed and documented from its own C, in one edit.
    let old_description = app
        .internal(app.revision(), &runs)
        .expect("internal")
        .description;
    let message = run(
        &mut app,
        Edit::Label {
            description: Some("Calls the synthetic routine with its count".into()),
            function: runs.clone(),
            address: address(&runs),
            name: "tiny_runs".into(),
            source: reading(&runs),
            prototype: Some(prototype()),
        },
    )
    .unwrap_or_else(|r| panic!("{r}"));
    assert!(
        message.contains("int32_t tiny_runs(void *routine, int32_t count)"),
        "{message}"
    );
    assert_eq!(1, app.history(app.revision()).expect("one edit").undo.len());
    assert_eq!(
        "Calls the synthetic routine with its count",
        app.internal(app.revision(), &runs)
            .expect("internal")
            .description
            .expect("description")
            .text
    );
    run(&mut app, Edit::Undo).expect("undo all three parts");
    let undone = app.internal(app.revision(), &runs).expect("internal");
    assert!(undone.name.is_none() && undone.prototype.is_none());
    assert_eq!(old_description, undone.description);
    run(&mut app, Edit::Redo).expect("redo all three parts");
    let own = c(&app, &runs);
    assert_eq!("tiny_runs", own.name);
    assert_eq!(
        Some("annotations"),
        own.said.as_ref().map(|s| s.kind.as_str()),
        "{:?}",
        own.said
    );
    let t = text(&own);
    assert!(t.contains("tiny_runs(") && t.contains("count"), "{t}");

    // Its caller's C and call card show it.
    let pc = c(&app, &passes);
    assert!(text(&pc).contains("tiny_runs("), "{}", text(&pc));
    let card = card_of(&app);
    assert_eq!("tiny_runs", card.name);
    assert_eq!("not exported, typed by a person", card.state);
    let s = card.signature.expect("the prototype told");
    assert_eq!("int32_t", s.returns);
    let names: Vec<&str> = s.params.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(vec!["routine", "count"], names);

    // The list's internal view: named, with its callers; the control, an unnamed one.
    let list = app
        .function_list(
            app.revision(),
            &ListQuery {
                view: ListView::Internal,
                ..ListQuery::of(tiny::TINY)
            },
        )
        .unwrap_or_else(|r| panic!("{r}"));
    let rows = |group: &str| {
        list.groups
            .iter()
            .filter(|g| g.group == group)
            .flat_map(|g| g.rows.clone())
            .collect::<Vec<_>>()
    };
    let named = rows("named");
    let row = named
        .iter()
        .find(|r| r.function == runs)
        .unwrap_or_else(|| panic!("{named:?}"));
    assert_eq!("tiny_runs", row.name);
    assert_eq!(Some(1), row.callers);
    assert!(!rows("unnamed").is_empty());
    assert!(rows("unnamed")
        .iter()
        .all(|r| !r.named && r.callers.is_some()));

    // Nothing of it reaches a header; the control, the C names it.
    let header = app
        .header(app.revision(), tiny::TINY)
        .unwrap_or_else(|r| panic!("{r}"));
    let all = serde_json::to_string(&header).expect("serialises");
    assert!(!all.contains("tiny_runs"), "a header names tiny_runs");
    assert!(!all.contains("routine"), "a header names its parameter");

    // A prototype with a parameter of no name is refused at the prototype, nothing changed.
    let rev = app.revision();
    let mut bad = prototype();
    bad.params[1].name.clear();
    let refused = run(
        &mut app,
        Edit::Label {
            description: None,
            function: runs.clone(),
            address: address(&runs),
            name: "tiny_runs".into(),
            source: reading(&runs),
            prototype: Some(bad),
        },
    )
    .expect_err("a parameter with no name");
    assert!(
        matches!(&refused, Refusal::Refused { field: Some(f), .. } if f == "prototype"),
        "{refused:?}"
    );
    let _ = rev;
    let card = card_of(&app);
    assert_eq!(2, card.signature.map_or(0, |s| s.params.len()));

    // Saved, then the file planted with another image's sha256: nothing of it applies, and an
    // edit is refused.
    run(&mut app, Edit::Save { confirmed: vec![] }).unwrap_or_else(|r| panic!("{r}"));
    let file = dir
        .join(tiny::REPO)
        .join(format!("annotations/ps4/11.00/{}.yaml", tiny::TINY));
    let written = std::fs::read_to_string(&file).expect("saved");
    assert!(written.contains("\"returns\":\"int32_t\""), "{written}");
    let sha = written
        .split("\"sha256\":\"")
        .nth(1)
        .and_then(|r| r.get(..64))
        .expect("a sha256")
        .to_string();
    std::fs::write(&file, written.replace(&sha, &"f".repeat(64))).expect("planted");
    let mut planted = tiny::open(dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    let runs = runs_of(&planted);
    let pc = c(&planted, &passes);
    assert!(!text(&pc).contains("tiny_runs"), "{}", text(&pc));
    assert!(card_of(&planted).signature.is_none());
    let refused = run(
        &mut planted,
        Edit::Label {
            description: None,
            function: runs.clone(),
            address: address(&runs),
            name: "tiny_runs".into(),
            source: reading(&runs),
            prototype: Some(prototype()),
        },
    )
    .expect_err("another image's file");
    assert!(
        refused.to_string().contains("is not this image's"),
        "{refused}"
    );
}

fn names_are_proposed_from_its_facts_and_taken(dir: &std::path::Path) {
    let mut app = tiny::open(dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    let size = export(tiny::TINY_DEVICE);
    let init = c(&app, &size)
        .lines
        .iter()
        .flat_map(|l| &l.calls)
        .find(|k| k.passed)
        .and_then(|k| k.target.clone())
        .expect("sceTinyDeviceSize passes tiny_device_init");
    let i = app
        .internal(app.revision(), &init)
        .unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(None, i.name);
    assert_eq!(None, i.ceiling);
    assert!(i.measured.contains("no ceiling"), "{}", i.measured);
    let names: Vec<(&str, &str)> = i
        .names
        .iter()
        .map(|n| (n.name.as_str(), n.fact.as_str()))
        .collect();
    let fact = |name: &str| {
        names
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, f)| f.to_string())
            .unwrap_or_else(|| panic!("no {name} in {names:?}"))
    };
    assert!(
        fact("device_size_init").contains("sceTinyDeviceSize passes it to pthread_once"),
        "{names:?}"
    );
    assert!(fact("open_tiny").contains("\"/dev/tiny%d\""), "{names:?}");
    // No global of it is named yet: nothing proposes set_<global>.
    assert!(
        !names.iter().any(|(n, _)| n.starts_with("set_")),
        "{names:?}"
    );

    // The control: tiny_runs, which no export runs once and which opens nothing, has none.
    let runs = runs_of(&app);
    let none = app
        .internal(app.revision(), &runs)
        .unwrap_or_else(|r| panic!("{r}"));
    assert!(none.names.is_empty(), "{:?}", none.names);
    assert!(none.measured.contains("no ceiling"), "{}", none.measured);

    // A call's menu in the caller's C offers the same Takes, each its edit.
    let menu_takes = {
        let sc = c(&app, &size);
        let (line, token) = sc
            .lines
            .iter()
            .enumerate()
            .find_map(|(li, l)| {
                l.tokens
                    .iter()
                    .position(|t| matches!(t.subject, Some(Subject::Call { call }) if l.calls[call].passed))
                    .map(|j| (li, j))
            })
            .expect("the token passing the init");
        let m = app
            .token_menu(
                app.revision(),
                &TokenAt {
                    function: size.clone(),
                    line,
                    token,
                },
            )
            .unwrap_or_else(|r| panic!("{r}"));
        m.items
            .into_iter()
            .filter(|x| x.action == Action::Take)
            .map(|x| (x.label, x.edit))
            .collect::<Vec<_>>()
    };
    assert_eq!(i.names.len(), menu_takes.len(), "{menu_takes:?}");
    assert!(menu_takes.iter().any(|(l, _)| l == "Take device_size_init"));

    // Taken from the dialog: one edit, the name everywhere at once.
    let take = i
        .names
        .iter()
        .find(|n| n.name == "device_size_init")
        .expect("proposed")
        .edit
        .clone();
    run(&mut app, take).unwrap_or_else(|r| panic!("{r}"));
    // Its own C, its caller's C, its caller's listing.
    assert_eq!("device_size_init", c(&app, &init).name);
    assert!(text(&c(&app, &size)).contains("device_size_init"));
    let listing = app
        .listing(app.revision(), &size)
        .unwrap_or_else(|r| panic!("{r}"));
    let listed = serde_json::to_string(&listing).expect("serialises");
    assert!(listed.contains("device_size_init"), "{listed}");
    assert!(!listed.contains("fn_ba0"), "{listed}");
    // The summary card of open, which it calls: reached by it, by its name.
    let open = export("open");
    let summary = app
        .summary(app.revision(), &open)
        .unwrap_or_else(|r| panic!("{r}"));
    let reached: Vec<&str> = summary
        .sections
        .iter()
        .filter(|s| s.kind == atlas_api::SummaryKind::Reached)
        .flat_map(|s| s.entries.iter().map(|e| e.text.as_str()))
        .collect();
    assert!(
        reached.contains(&"device_size_init calls it"),
        "{reached:?}"
    );
    let again = app
        .internal(app.revision(), &init)
        .unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(Some("device_size_init".to_string()), again.name);
    // A name taken is proposed no more.
    assert!(!again.names.iter().any(|n| n.name == "device_size_init"));

    // A global it writes, named: set_<global> is proposed, saying its fact.
    let returned = c(&app, &size);
    let (at, _) = returned
        .lines
        .iter()
        .enumerate()
        // ATL-48: the once word pthread_once is given is a global too; this is the returned one.
        .filter(|(_, l)| l.tokens.iter().any(|t| t.text == "return"))
        .find_map(|(li, l)| {
            l.tokens
                .iter()
                .position(|t| matches!(t.subject, Some(Subject::Global { .. })))
                .map(|j| (li, j))
        })
        .expect("the global sceTinyDeviceSize returns");
    let at = TokenAt {
        function: size.clone(),
        line: at,
        token: global_token(&returned, at),
    };
    let proposal = app
        .global_proposal(app.revision(), &at)
        .unwrap_or_else(|r| panic!("{r}"));
    let named = proposal
        .names
        .iter()
        .find(|n| n.name == "device_size")
        .expect("device_size proposed")
        .edit
        .clone();
    run(&mut app, named).unwrap_or_else(|r| panic!("{r}"));
    let set = app
        .internal(app.revision(), &init)
        .unwrap_or_else(|r| panic!("{r}"));
    let n = set
        .names
        .iter()
        .find(|n| n.name == "set_device_size")
        .unwrap_or_else(|| panic!("{:?}", set.names));
    assert!(n.fact.contains("it writes device_size"), "{}", n.fact);
}

/// The first global token of line `line` of `c`.
fn global_token(c: &FunctionC, line: usize) -> usize {
    c.lines[line]
        .tokens
        .iter()
        .position(|t| matches!(t.subject, Some(Subject::Global { .. })))
        .expect("a global token")
}

/// A description stays in annotations/, while the generator remains responsive to names/.
fn descriptions_are_one_edit_and_reach_no_generated_output(dir: &std::path::Path) {
    use atlas_generate::{outputs, reader::Paths};
    let root = dir.join(tiny::REPO);
    let paths = Paths {
        measured: root.join("measured"),
        names: root.join("names"),
        external: root.join("external/ps4libdoc"),
        freebsd_man: root.join(atlas_external::freebsd_doc::DIR),
        include: dir.join("description-include"),
    };
    let pinned = support::settings().pinned();
    let generated = || {
        let headers =
            outputs::trees(&paths, &pinned, atlas_format::firmware::ROWS).expect("headers");
        for (name, text) in &headers {
            let file = paths.include.join(name);
            std::fs::create_dir_all(file.parent().expect("parent")).expect("mkdir");
            std::fs::write(file, text).expect("header written");
        }
        let manuals = outputs::manual_trees(&paths, &pinned).expect("manuals").0;
        let site = outputs::site(&paths, &pinned, &[]).expect("site");
        (headers, manuals, site)
    };
    let before = generated();
    let mut app = tiny::open(dir, &support::settings()).expect("open");
    let runs = runs_of(&app);
    let describe = |text: &str, source| Edit::Label {
        function: runs.clone(),
        address: address(&runs),
        name: String::new(),
        prototype: None,
        description: Some(text.into()),
        source,
    };
    let internal =
        |app: &atlas_app::api::App| app.internal(app.revision(), &runs).expect("internal");
    assert!(internal(&app).description.is_none());
    let count = app.history(app.revision()).expect("history").undo.len();
    let description = "Runs the synthetic routine with its count";
    run(&mut app, describe(description, reading(&runs))).expect("documented without a chosen name");
    assert_eq!(
        count + 1,
        app.history(app.revision()).expect("history").undo.len()
    );
    let saved = internal(&app).description.expect("description");
    assert_eq!(description, saved.text);
    assert_eq!(1, saved.sources.len());
    assert_eq!("reading", saved.sources[0].kind);
    assert!(saved.sources[0]
        .text
        .contains(&format!("{:#x}", address(&runs))));
    assert!(internal(&app).name.is_none());
    let list = app
        .function_list(
            app.revision(),
            &ListQuery {
                view: ListView::Internal,
                ..ListQuery::of(tiny::TINY)
            },
        )
        .expect("list");
    assert_eq!(
        Some(description),
        list.groups
            .iter()
            .flat_map(|g| &g.rows)
            .find(|r| r.function == runs)
            .expect("row")
            .description
            .as_deref()
    );
    assert!(list
        .groups
        .iter()
        .flat_map(|g| &g.rows)
        .filter(|r| r.function != runs)
        .all(|r| r.description.is_none()));
    let caller = export(tiny::TINY_PASSES);
    let pc = c(&app, &caller);
    let (line, call) = pc
        .lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| {
            l.calls
                .iter()
                .position(|c| c.target.as_ref() == Some(&runs))
                .map(|k| (i, k))
        })
        .expect("call");
    let card = app
        .call_card(
            app.revision(),
            &atlas_api::CallAt {
                function: caller,
                line,
                call,
            },
        )
        .expect("card");
    assert_eq!(Some(description), card.doc.as_deref());
    assert!(card.from.contains("reading"));
    run(&mut app, Edit::Undo).expect("undo");
    assert!(internal(&app).description.is_none());
    run(&mut app, Edit::Redo).expect("redo");
    assert_eq!(Some(saved.clone()), internal(&app).description);
    run(&mut app, describe("Changed description", reading(&runs))).expect("changed");
    assert_eq!(
        "Changed description",
        internal(&app).description.expect("changed").text
    );
    run(&mut app, Edit::Undo).expect("undo change");
    for text in ["bad\nline", "ends */"] {
        let revision = app.revision();
        let mut bad = describe(text, reading(&runs));
        if let Edit::Label { name, .. } = &mut bad {
            *name = "must_not_stick".into();
        }
        assert!(run(&mut app, bad).is_err());
        assert_eq!(revision, app.revision());
        assert_eq!(Some(saved.clone()), internal(&app).description);
        assert!(internal(&app).name.is_none());
    }
    let revision = app.revision();
    let refused = run(
        &mut app,
        describe(
            "Unsupported",
            Source::CallSite {
                corpus: None,
                image: "libSceTiny.sprx".into(),
                at: format!("{:#x}", address(&runs)),
            },
        ),
    )
    .expect_err("a call site backs no prose");
    assert!(refused.to_string().contains("doc"), "{refused}");
    assert_eq!(revision, app.revision());
    assert_eq!(Some(saved.clone()), internal(&app).description);
    let name = |name: &str| Edit::Label {
        function: runs.clone(),
        address: address(&runs),
        name: name.into(),
        source: reading(&runs),
        prototype: None,
        description: None,
    };
    run(&mut app, name("synthetic_helper")).expect("name without changing prose");
    assert_eq!(Some(saved.clone()), internal(&app).description);
    run(&mut app, name("")).expect("remove only the name");
    assert!(internal(&app).name.is_none());
    assert_eq!(Some(saved.clone()), internal(&app).description);
    run(&mut app, Edit::Save { confirmed: vec![] }).expect("save");
    let mut reopened = tiny::open(dir, &support::settings()).expect("reopen");
    assert_eq!(Some(saved), internal(&reopened).description);
    assert_eq!(before, generated(), "annotations change no generated bytes");
    // Control: exported prose changes these same outputs.
    let control_before = generated();
    run(
        &mut reopened,
        Edit::Doc {
            function: export(tiny::TINY_PAGE),
            param: None,
            text: "An exported description that the generator must notice".into(),
            source: reading(&runs),
            also: vec![],
        },
    )
    .expect("exported doc");
    run(&mut reopened, Edit::Save { confirmed: vec![] }).expect("save exported doc");
    let changed = generated();
    assert!(control_before.0 != changed.0, "header control");
    assert!(control_before.1 != changed.1, "manual control");
    assert!(control_before.2 != changed.2, "site control");
    run(&mut app, describe("", reading(&runs))).expect("remove description");
    assert!(internal(&app).description.is_none());
}
