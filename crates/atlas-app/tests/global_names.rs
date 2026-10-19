// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-29: names proposed for a global from what the code does with it, over a project of
//! atlas_app::tiny of this test's own: tiny.c's sceTinyDeviceSize returns tiny_device_size and runs
//! tiny_device_init (fn_<addr>) by pthread_once, which keeps open's descriptors of the paths
//! snprintf writes from "/dev/tiny%d" in three cells and in tiny_device_fd. Each proposal says its
//! fact; the global's dialog and its token menu offer the same, each taken as one edit and one
//! undo step. Every check with its control.

mod support;

use std::path::PathBuf;

use atlas_api::{
    Action, Atlas, Command, Edit, FunctionC, FunctionId, GlobalProposal, Refusal, Subject, TokenAt,
};
use atlas_app::tiny;

/// The project, built in a directory of this test's own.
fn project() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("atlas-app-global-names-{}", std::process::id()));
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

fn c(app: &atlas_app::api::App, f: &FunctionId) -> FunctionC {
    app.function_c(app.revision(), f)
        .unwrap_or_else(|r| panic!("{r}"))
}

/// Every global token of `c` and what it proposes, once per address.
fn globals(app: &atlas_app::api::App, c: &FunctionC) -> Vec<(TokenAt, String, GlobalProposal)> {
    let mut out: Vec<(TokenAt, String, GlobalProposal)> = Vec::new();
    for (i, l) in c.lines.iter().enumerate() {
        for (j, t) in l.tokens.iter().enumerate() {
            let Some(Subject::Global { address }) = t.subject else {
                continue;
            };
            if out.iter().any(|(_, _, p)| p.address == address) {
                continue;
            }
            let at = TokenAt {
                function: c.function.clone(),
                line: i,
                token: j,
            };
            let p = app
                .global_proposal(app.revision(), &at)
                .unwrap_or_else(|r| panic!("{r}"));
            out.push((at, l.tokens.iter().map(|t| t.text.as_str()).collect(), p));
        }
    }
    out
}

fn run(app: &mut atlas_app::api::App, edit: Edit) -> Result<String, Refusal> {
    let against = app.revision();
    app.command(Command { against, edit }).map(|a| a.message)
}

#[test]
fn a_global_s_names_are_proposed_from_what_the_code_does_with_it() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    let size = FunctionId {
        library: tiny::TINY.into(),
        function: atlas_shared::nid(tiny::TINY_DEVICE),
    };
    let sc = c(&app, &size);
    let init = sc
        .lines
        .iter()
        .flat_map(|l| &l.calls)
        .find(|k| k.passed)
        .and_then(|k| k.target.clone())
        .expect("sceTinyDeviceSize passes tiny_device_init");
    assert!(init.function.starts_with("fn_"), "{init:?}");

    // Returned by an exported function: the export's words.
    let returned: Vec<_> = globals(&app, &sc)
        .into_iter()
        .filter(|(_, line, _)| line.contains("return"))
        .collect();
    let [(at, line, p)] = returned.as_slice() else {
        panic!("one global returned in {returned:?}")
    };
    assert!(line.contains("return"), "{line}");
    let [n] = p.names.as_slice() else {
        panic!("{:?}", p.names)
    };
    assert_eq!("device_size", n.name);
    assert!(
        n.fact.contains("sceTinyDeviceSize returns it"),
        "{}",
        n.fact
    );
    let Edit::GlobalScalar { at: a, size: 8, .. } = &n.edit else {
        panic!("{:?}", n.edit)
    };
    assert_eq!(p.address, *a);
    // The token's menu offers the same, its edit the proposal's.
    let menu = app
        .token_menu(app.revision(), at)
        .unwrap_or_else(|r| panic!("{r}"));
    let takes: Vec<_> = menu
        .items
        .iter()
        .filter(|i| i.action == Action::Take)
        .collect();
    assert_eq!(1, takes.len(), "{menu:?}");
    assert_eq!(Some(&n.edit), takes[0].edit.as_ref());
    assert_eq!("Take device_size", takes[0].label);

    // Written with open's result, its path written by snprintf from "/dev/tiny%d"; and three
    // cells in one pattern, an array of 3.
    let ic = c(&app, &init);
    let found = globals(&app, &ic);
    let named = |name: &str| {
        found
            .iter()
            .filter(|(_, _, p)| p.names.iter().any(|n| n.name == name))
            .collect::<Vec<_>>()
    };
    let fds = named("tiny_fd");
    // tiny_device_fd and each of the three cells.
    assert_eq!(4, fds.len(), "{found:#?}");
    for (_, _, p) in &fds {
        let n = p
            .names
            .iter()
            .find(|n| n.name == "tiny_fd")
            .expect("tiny_fd");
        assert!(
            n.fact.contains("open's result") && n.fact.contains("\"/dev/tiny%d\""),
            "{}",
            n.fact
        );
    }
    // tiny_device_fd's writes are not all open's: -1 first, and no array of it.
    let fd = fds
        .iter()
        .find(|(_, _, p)| {
            p.names
                .iter()
                .any(|n| n.fact.starts_with("3 of its 4 writes"))
        })
        .expect("tiny_device_fd");
    assert!(
        fd.2.names.iter().all(|n| n.name != "tiny_fds"),
        "{:?}",
        fd.2.names
    );
    let cells = named("tiny_fds");
    assert_eq!(3, cells.len(), "{found:#?}");
    let array = cells[0]
        .2
        .names
        .iter()
        .find(|n| n.name == "tiny_fds")
        .expect("the array");
    assert!(array.fact.contains("an array of 3"), "{}", array.fact);
    let Edit::Global {
        at: first,
        size: 12,
        ..
    } = &array.edit
    else {
        panic!("{:?}", array.edit)
    };
    assert_eq!(Some(*first), cells.iter().map(|(_, _, p)| p.address).min());
    // The control: tiny_device_mode, written with the constant 7, has no name proposed, and its
    // menu no Take.
    let none: Vec<_> = found
        .iter()
        .filter(|(_, _, p)| p.names.is_empty())
        .collect();
    assert_eq!(1, none.len(), "{found:#?}");
    assert!(none[0].1.contains("= 7"), "{}", none[0].1);
    assert!(app
        .token_menu(app.revision(), &none[0].0)
        .unwrap_or_else(|r| panic!("{r}"))
        .items
        .iter()
        .all(|i| i.action != Action::Take));

    // Taken: one edit, one undo step; the C names it, and the name is proposed no more.
    let before = app.history(app.revision()).expect("history").undo.len();
    run(&mut app, n.edit.clone()).unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(
        before + 1,
        app.history(app.revision()).expect("history").undo.len()
    );
    let named_c = c(&app, &size);
    assert!(
        named_c
            .lines
            .iter()
            .any(|l| l.tokens.iter().any(|t| t.text == "device_size")),
        "{named_c:?}"
    );
    let again = globals(&app, &named_c);
    let kept = &again
        .iter()
        .find(|g| g.2.address == p.address)
        .expect("kept")
        .2;
    assert!(kept.names.is_empty(), "{:?}", kept.names);
    run(&mut app, Edit::Undo).unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(
        vec!["device_size"],
        globals(&app, &c(&app, &size))
            .iter()
            .find(|g| g.2.address == p.address)
            .expect("kept")
            .2
            .names
            .iter()
            .map(|n| n.name.as_str())
            .collect::<Vec<_>>()
    );
    // The array taken: a structure over the three cells.
    run(&mut app, array.edit.clone()).unwrap_or_else(|r| panic!("{r}"));
    std::fs::remove_dir_all(&dir).ok();
}
