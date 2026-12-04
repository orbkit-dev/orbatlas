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
    let measured = support::ime::read_doc(
        &scratch()
            .join(tiny::REPO)
            .join(format!("measured/ps4/{}", tiny::TINY)),
    );
    Source::Reading {
        corpus: None,
        image: "libSceTiny.sprx".into(),
        at: measured["functions"][state_set().function]["address"]
            .as_str()
            .expect("synthetic function start")
            .into(),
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
        structure: None,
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

/// A variable typed by a name the decompiler is told nothing of (owner, 2026-10-16: a structure
/// removed, its global's type left naming it) keeps its name in the C: decomp is told a word of its
/// size, and the edit says the type is not known and what it can be instead. The controls: a type
/// the decompiler knows (`int64_t`) and a pointer to a structure not defined yet are told as such,
/// nothing said; and type_card, which the Edit panel warns by, holds the unknown name untold and
/// the known one not.
#[test]
fn a_variable_of_a_type_the_decompiler_is_not_told_keeps_its_name() {
    const UNTOLD: &str = "TinyHandle";
    let mut app = open();
    let m = send(&mut app, variable(VARIABLE, Some(UNTOLD))).unwrap_or_else(|r| panic!("{r}"));
    let c = c_text(&app);
    assert!(c.contains(VARIABLE), "the C names the variable:\n{c}");
    assert!(
        !c.contains("Ram0000000000010038"),
        "no address for it:\n{c}"
    );
    assert!(
        m.message.contains(&format!("told no type {UNTOLD}"))
            && m.message.contains(&format!("struct {UNTOLD} *")),
        "{}",
        m.message
    );
    let card = |app: &atlas_app::api::App, name: &str| {
        app.type_card(
            app.revision(),
            &atlas_api::TypeAt {
                function: state_set(),
                name: name.into(),
            },
        )
        .unwrap_or_else(|r| panic!("{r}"))
    };
    assert!(card(&app, UNTOLD).untold());
    // The controls.
    assert!(!card(&app, "int64_t").untold());
    for ty in ["int64_t", POINTER] {
        let m = send(&mut app, variable(VARIABLE, Some(ty))).unwrap_or_else(|r| panic!("{r}"));
        assert!(!m.message.contains("told no type"), "{ty}: {}", m.message);
        let c = c_text(&app);
        assert!(c.contains(VARIABLE), "{ty}: the C names the variable:\n{c}");
    }
    assert_eq!(None, atlas_api::held_type(POINTER));
    assert_eq!(Some(UNTOLD.to_string()), atlas_api::held_type(UNTOLD));
}

/// The structure a global points to, made with it in one edit (owner, 2026-10-16): a structure of
/// the image with no instance and no size, listed as pointed to by the variable; a field named in
/// it in one edit grows it as far as the field reaches, and decomp is told it, the variable a
/// pointer to it; each taken back by one Undo. The controls: a structure of that name already is
/// refused, nothing changed; an instance of a structure with no size is refused; and the C's
/// pointer itself, read with no offset, offers no field to name.
#[test]
fn the_structure_a_global_points_to_is_made_with_it_and_given_fields() {
    const MADE: &str = "TinyHandleState";
    let mut app = open();
    let mut make = variable(VARIABLE, None);
    if let Edit::GlobalVariable { structure, .. } = &mut make {
        *structure = Some(atlas_api::NewStructure {
            observed: false,
            name: MADE.into(),
            size: None,
        });
    }
    let at = app.revision();
    let m = send(&mut app, make.clone()).unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(at.0 + 1, app.revision().0, "one edit");
    assert!(m.message.contains(&format!("{MADE} made")), "{}", m.message);
    let l = listed(&app);
    let row = l
        .structures
        .iter()
        .find(|s| s.name == MADE)
        .expect("listed");
    assert!(row.size_unknown && row.instances == 0, "{row:?}");
    assert_eq!(vec![VARIABLE.to_string()], row.pointed_by);
    assert_eq!(
        Some(format!("struct {MADE} *").as_str()),
        global(&l).and_then(|g| g.ty.as_deref())
    );
    // The controls: made again is refused; an instance of it is refused while it has no size.
    let before = app.revision();
    assert!(send(&mut app, make.clone()).is_err(), "it exists");
    let instance = Edit::GlobalInstance {
        function: state_set(),
        at: 0x10030,
        structure: MADE.into(),
        name: "tiny_other".into(),
        count: 1,
        source: reading(),
    };
    let refused = send(&mut app, instance).expect_err("no size");
    assert!(refused.to_string().contains("no size yet"), "{refused}");
    assert_eq!(before, app.revision(), "nothing changed");
    // A field named in it: it reaches as far as the field, decomp told it.
    let field = Edit::Restructure {
        function: state_set(),
        structure: MADE.into(),
        change: atlas_api::StructureChange::Field {
            offset: 8,
            size: 8,
            name: "tiny_count".into(),
            ty: Some("int64_t".into()),
            source: reading(),
        },
    };
    send(&mut app, field).unwrap_or_else(|r| panic!("{r}"));
    let row = listed(&app)
        .structures
        .into_iter()
        .find(|s| s.name == MADE)
        .expect("listed");
    assert_eq!((16, 1, true), (row.size, row.fields, row.size_unknown));
    let card = app
        .type_card(
            app.revision(),
            &atlas_api::TypeAt {
                function: state_set(),
                name: MADE.into(),
            },
        )
        .unwrap_or_else(|r| panic!("{r}"));
    assert!(
        card.fields
            .iter()
            .any(|f| f.name == "tiny_count" && f.offset == 8),
        "decomp is told it: {card:?}"
    );
    let c = c_text(&app);
    assert!(c.contains(VARIABLE), "the C names the variable:\n{c}");
    // The control: the C writes the pointer itself, at no offset through it.
    let fc = app
        .function_c(app.revision(), &state_set())
        .unwrap_or_else(|r| panic!("{r}"));
    for (line, l) in fc.lines.iter().enumerate() {
        for (token, t) in l.tokens.iter().enumerate() {
            if t.text != VARIABLE {
                continue;
            }
            let menu = app
                .token_menu(
                    app.revision(),
                    &atlas_api::TokenAt {
                        function: state_set(),
                        line,
                        token,
                    },
                )
                .unwrap_or_else(|r| panic!("{r}"));
            assert!(
                !menu
                    .items
                    .iter()
                    .any(|i| i.action == atlas_api::Action::FieldOf),
                "no offset through it: {menu:?}"
            );
        }
    }
    undo(&mut app);
    let row = listed(&app)
        .structures
        .into_iter()
        .find(|s| s.name == MADE)
        .expect("still listed");
    assert_eq!(
        (0, 0),
        (row.size, row.fields),
        "one Undo takes the field back"
    );
    undo(&mut app);
    assert!(
        !listed(&app).structures.iter().any(|s| s.name == MADE),
        "one Undo takes the structure and the variable back"
    );
    assert!(global(&listed(&app)).is_none());
}

/// The rule the front end reads a pointer's structure by is annotations/'s (owner, 2026-10-16):
/// atlas-api's and atlas-choices' agree on every spelling. The control: each spelling that is no
/// pointer to a named structure is none for both.
#[test]
fn the_front_end_reads_a_pointer_s_structure_as_annotations_does() {
    for ty in [
        "struct X *",
        "X *",
        " struct  X * ",
        "X",
        "struct X",
        "X **",
        "char [4]",
        "int *",
        "1X *",
        "",
    ] {
        assert_eq!(
            atlas_choices::annotations::pointed(ty),
            atlas_api::pointed_structure(ty),
            "{ty:?}"
        );
    }
    assert_eq!(Some("X"), atlas_api::pointed_structure("struct X *"));
    assert_eq!(None, atlas_api::pointed_structure("X **"));
}
