// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What Module state lays is taken back (owner, 2026-10-15: a structure laid over a pointer could
//! not be removed), over the synthetic project of atlas_app::tiny through atlas-api, each one edit
//! and one Undo: a structure laid over 8 bytes the code writes whole and its variable named (as
//! Name…'s A field of a structure lays them), the variable retyped a pointer to a structure not
//! defined yet (`Edit::GlobalVariable`), the structure left with no instance removed
//! (`StructureChange::Delete`), the variable's name taken away, its bytes unnamed again. Every
//! check with its control: a structure an instance stands on is refused unless its instances go
//! with it, one a local is typed by is refused naming it, and each Undo is one step.

mod support;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use atlas_api::{
    Applied, Atlas, Command, Edit, FunctionId, ImageStructures, Refusal, Source, StructureChange,
};
use atlas_app::tiny;

/// The project, built once.
fn scratch() -> &'static Path {
    static SCRATCH: OnceLock<PathBuf> = OnceLock::new();
    SCRATCH.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("atlas-app-take-back-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let out = dir.join("build");
        let (flags, also) = tiny::flags();
        let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
        let apart = out.join("unmeasured");
        let sce = |r: Result<PathBuf, String>| r.unwrap_or_else(|e| panic!("{e}"));
        let modules = tiny::Modules {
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
    })
}

fn open() -> atlas_app::api::App {
    tiny::open(scratch(), &support::settings()).unwrap_or_else(|e| panic!("{e}"))
}

/// tiny_state's last field, `int64_t c`: 8 bytes sceTinyStateSet writes whole.
const AT: u64 = 0x10038;
const WRONG: &str = "TinyWrong";
const VARIABLE: &str = "tiny_handle";
/// A pointer to a structure tiny's annotations/ does not define.
const POINTER: &str = "struct TinyHandle *";

/// sceTinyStateSet, whose C writes the bytes at [`AT`].
fn state_set() -> FunctionId {
    FunctionId {
        library: tiny::TINY.into(),
        function: atlas_shared::nid("sceTinyStateSet"),
    }
}

fn reading() -> Source {
    Source::Reading {
        corpus: None,
        image: "libSceTiny.sprx".into(),
        at: format!("{AT:#x}"),
    }
}

fn send(app: &mut atlas_app::api::App, edit: Edit) -> Result<Applied, Refusal> {
    let against = app.revision();
    app.command(Command { against, edit })
}

fn undo(app: &mut atlas_app::api::App) {
    send(app, Edit::Undo).unwrap_or_else(|r| panic!("undo: {r}"));
}

fn listed(app: &atlas_app::api::App) -> ImageStructures {
    app.image_structures(app.revision(), &state_set())
        .unwrap_or_else(|r| panic!("{r}"))
}

fn delete(instances: bool) -> Edit {
    Edit::Restructure {
        function: state_set(),
        structure: WRONG.into(),
        change: StructureChange::Delete { instances },
    }
}

fn variable(name: &str, ty: Option<&str>) -> Edit {
    Edit::GlobalVariable {
        function: state_set(),
        at: AT,
        size: 8,
        name: name.into(),
        ty: ty.map(str::to_string),
        source: reading(),
    }
}

/// The owner's mistake, made as Name…'s A field of a structure makes it: a structure laid over the
/// 8 bytes, and the variable given its own name.
fn laid(app: &mut atlas_app::api::App) {
    send(
        app,
        Edit::Global {
            function: state_set(),
            at: AT,
            size: 8,
            name: WRONG.into(),
            source: reading(),
        },
    )
    .unwrap_or_else(|r| panic!("laid: {r}"));
    send(
        app,
        Edit::GlobalInstance {
            function: state_set(),
            at: AT,
            structure: WRONG.into(),
            name: VARIABLE.into(),
            count: 1,
            source: reading(),
        },
    )
    .unwrap_or_else(|r| panic!("named: {r}"));
    let l = listed(app);
    assert!(l
        .structures
        .iter()
        .any(|s| s.name == WRONG && s.instances == 1));
}

fn global(l: &ImageStructures) -> Option<&atlas_api::NamedGlobal> {
    l.globals.iter().find(|g| g.at == AT)
}

fn c_text(app: &atlas_app::api::App) -> String {
    let c = app
        .function_c(app.revision(), &state_set())
        .unwrap_or_else(|r| panic!("{r}"));
    c.lines
        .iter()
        .map(|l| l.tokens.iter().map(|t| t.text.as_str()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The variable retyped a pointer in one edit, the structure it was laid as then removed in one,
/// the variable's name taken away in one; each taken back by one Undo. The controls: the
/// structure is refused while its instance stands, naming it, nothing changed; and each Undo
/// gives back exactly the state before its edit.
#[test]
fn a_structure_laid_over_a_pointer_is_taken_back() {
    let mut app = open();
    laid(&mut app);
    // The control: an instance stands on it, so it is not removed alone.
    let before = app.revision();
    let refused = send(&mut app, delete(false)).expect_err("an instance stands on it");
    assert!(
        refused.to_string().contains(VARIABLE),
        "the refusal names the instance: {refused}"
    );
    assert_eq!(before, app.revision(), "nothing changed");

    // Retyped a pointer to a structure not defined yet: one edit.
    let at = app.revision();
    send(&mut app, variable(VARIABLE, Some(POINTER))).unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(at.0 + 1, app.revision().0, "one edit");
    let l = listed(&app);
    let g = global(&l).expect("the variable");
    assert_eq!(
        (None, Some(POINTER), 8),
        (g.structure.as_deref(), g.ty.as_deref(), g.size)
    );
    assert!(
        l.structures
            .iter()
            .any(|s| s.name == WRONG && s.instances == 0),
        "the structure stays, no instance of it"
    );
    assert!(
        c_text(&app).contains(VARIABLE),
        "the C names the variable:\n{}",
        c_text(&app)
    );
    // One Undo gives the instance back.
    undo(&mut app);
    let l = listed(&app);
    assert_eq!(Some(WRONG), global(&l).and_then(|g| g.structure.as_deref()));
    send(&mut app, Edit::Redo).expect("redone");

    // The structure, with no instance now, removed: one edit, one Undo.
    send(&mut app, delete(false)).unwrap_or_else(|r| panic!("{r}"));
    let l = listed(&app);
    assert!(!l.structures.iter().any(|s| s.name == WRONG));
    assert!(global(&l).is_some(), "the variable stays");
    undo(&mut app);
    assert!(listed(&app).structures.iter().any(|s| s.name == WRONG));
    send(&mut app, Edit::Redo).expect("redone");

    // The variable's name taken away, its bytes unnamed again: one edit, one Undo.
    send(&mut app, variable("", None)).unwrap_or_else(|r| panic!("{r}"));
    assert!(global(&listed(&app)).is_none());
    assert!(!c_text(&app).contains(VARIABLE), "the C names it no more");
    undo(&mut app);
    assert_eq!(
        Some(POINTER),
        global(&listed(&app)).and_then(|g| g.ty.as_deref())
    );
}

/// A structure removed with its instances: both gone in one edit, both back with one Undo. The
/// controls: a structure a local is typed by (tiny's TinyPair) is refused, naming the local; a
/// name taken away where none is is refused.
#[test]
fn a_structure_goes_with_its_instances_and_a_used_type_is_refused() {
    let mut app = open();
    laid(&mut app);
    let at = app.revision();
    let m = send(&mut app, delete(true)).unwrap_or_else(|r| panic!("{r}"));
    assert!(m.message.contains(VARIABLE), "{}", m.message);
    assert_eq!(at.0 + 1, app.revision().0, "one edit");
    let l = listed(&app);
    assert!(!l.structures.iter().any(|s| s.name == WRONG) && global(&l).is_none());
    undo(&mut app);
    let l = listed(&app);
    assert!(l.structures.iter().any(|s| s.name == WRONG) && global(&l).is_some());

    // The controls.
    let pair = Edit::Restructure {
        function: state_set(),
        structure: tiny::TINY_PAIR.into(),
        change: StructureChange::Delete { instances: true },
    };
    let before = app.revision();
    let refused = send(&mut app, pair).expect_err("a local is typed by it");
    assert!(refused.to_string().contains("local"), "{refused}");
    assert_eq!(before, app.revision());
    let mut fresh = open();
    assert!(
        send(&mut fresh, variable("", None)).is_err(),
        "nothing is named there"
    );
}
