// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! decision-24, settled by the owner 2026-10-14: a set of a person's own always records its base,
//! and the base is changed after the set is made by an edit of its own, held to the places its
//! bindings reach as check holds them. Through the application as a person does, over
//! atlas_app::tiny, its own copy (a binary of its own: the application works in its project's
//! directory).

mod support;

use std::path::PathBuf;

use atlas_api::{
    Atlas, BindTarget, Command, Edit, FormFor, FunctionId, NamedValue, Refusal, SetKind, Source,
};
use atlas_app::api::App;
use atlas_app::tiny;

fn build() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("atlas-app-set-base-{}", std::process::id()));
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

/// sceTinyPassesSecond, whose return type's form offers the reading the edits cite.
fn function() -> FunctionId {
    FunctionId {
        library: tiny::TINY.into(),
        function: atlas_shared::nid(tiny::TINY_FUNCTION),
    }
}

/// sceTinyErrnoWrapper, whose return, `0x80020000 | errno`, is established at 32 bits: what the
/// set is bound to.
fn errno_wrapper() -> FunctionId {
    FunctionId {
        library: tiny::TINY.into(),
        function: atlas_shared::nid(tiny::TINY_ERRNO),
    }
}

/// The reading the return type's form offers first, as a source.
fn reading(app: &App) -> Source {
    let form = app
        .source_form(
            app.revision(),
            &FormFor::Part {
                function: function(),
                part: "returns".into(),
            },
        )
        .unwrap_or_else(|r| panic!("{r}"));
    let pick = form
        .kinds
        .iter()
        .find(|k| k.kind == "reading")
        .map(atlas_app::api::function::default_pick)
        .expect("a reading offered");
    Source::from_pick(&pick).unwrap_or_else(|e| panic!("{e:?}"))
}

fn apply(app: &mut App, edit: Edit) -> Result<(), Refusal> {
    let against = app.revision();
    app.command(Command { against, edit }).map(|_| ())
}

const SET: &str = "SceTinyStatus";

/// The edit that changes a set's base (decision-24, owner 2026-10-14), held to its bindings as
/// check holds them. A set of one's own made without a base is refused at `base` (the control: with
/// one it is made); bound to what sceTinyErrnoWrapper returns, a base narrower than the 32 bits it
/// is established at is refused at `base` and nothing changes (the control: one of its width is
/// taken); and the header's typedef is the base changed (the control: before the edit it is the
/// base made with).
#[test]
fn a_set_s_base_is_changed_and_held_to_its_bindings() {
    let dir = build();
    let mut app = tiny::open(&dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    let source = reading(&app);
    let make = |base: Option<&str>| Edit::ConstantMake {
        library: tiny::TINY.into(),
        set: SET.into(),
        kind: SetKind::Enum,
        base: base.map(str::to_string),
        from: None,
        values: vec![NamedValue {
            value: 0,
            name: "SCE_TINY_STATUS_NONE".into(),
        }],
        bind: Some(BindTarget::Returns {
            function: errno_wrapper(),
        }),
        source: Some(source.clone()),
    };
    let before = app.revision();
    match apply(&mut app, make(None)) {
        Err(Refusal::Refused { field, why }) => {
            assert_eq!(field.as_deref(), Some("base"), "{why}");
            assert!(why.contains("set-without-base"), "{why}");
        }
        other => panic!("a set without a base made: {other:?}"),
    }
    assert_eq!(before, app.revision(), "nothing changes");
    apply(&mut app, make(Some("int32_t"))).unwrap_or_else(|r| panic!("{r}"));
    let typedef = |app: &App| {
        let header = app.header(app.revision(), tiny::TINY).expect("the header");
        assert_eq!(header.refused, None);
        let text = &header.files[0].text;
        ["int8_t", "int32_t", "uint32_t"]
            .into_iter()
            .find(|b| text.contains(&format!("typedef {b} {SET};\n")))
            .map(str::to_string)
    };
    apply(&mut app, Edit::Save { confirmed: vec![] }).unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(typedef(&app).as_deref(), Some("int32_t"));
    let base = |b: &str| Edit::ConstantBase {
        library: tiny::TINY.into(),
        set: SET.into(),
        base: b.into(),
        source: source.clone(),
    };
    let before = app.revision();
    match apply(&mut app, base("int8_t")) {
        Err(Refusal::Refused { field, why }) => {
            assert_eq!(field.as_deref(), Some("base"), "{why}");
            assert!(why.contains("binding-not-the-base"), "{why}");
        }
        other => panic!("a base narrower than its binding taken: {other:?}"),
    }
    assert_eq!(before, app.revision(), "nothing changes");
    apply(&mut app, base("uint32_t")).unwrap_or_else(|r| panic!("{r}"));
    apply(&mut app, Edit::Save { confirmed: vec![] }).unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(typedef(&app).as_deref(), Some("uint32_t"));
    std::fs::remove_dir_all(&dir).ok();
}
