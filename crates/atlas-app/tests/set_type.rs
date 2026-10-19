// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! decision-24 (ATL-80): a constant set is a type, made and spelled through the application as a
//! person does, over atlas_app::tiny, its own copy. A set of one's own, SceCommonDialogStatus (0
//! none, 1 running, 2 finished, its base int32_t), made in one edit; the return type step offers
//! it as a type; a function's return spelled as it is saved, and the header declares
//! `typedef int32_t SceCommonDialogStatus;` before the prototype that returns it, its values
//! `#define`s after. The control: before the set is made, the header is refused for the type.

mod support;

use std::path::PathBuf;

use atlas_api::{
    Atlas, Command, Edit, FormFor, FunctionId, NamedValue, Refusal, SetKind, Source, StepAt,
};
use atlas_app::api::App;
use atlas_app::tiny;

fn build() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("atlas-app-set-type-{}", std::process::id()));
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

fn function() -> FunctionId {
    FunctionId {
        library: tiny::TINY.into(),
        function: atlas_shared::nid(tiny::TINY_FUNCTION),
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

const SET: &str = "SceCommonDialogStatus";

#[test]
fn a_set_of_ones_own_is_a_type_a_function_returns() {
    let dir = build();
    let mut app = tiny::open(&dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    apply(
        &mut app,
        Edit::FunctionName {
            function: function(),
            name: tiny::TINY_FUNCTION.into(),
        },
    )
    .expect("named");
    let source = reading(&app);
    // The return spelled as the set's name, the set not made yet: the control, a type this tool
    // cannot size, and the header refused for it.
    apply(
        &mut app,
        Edit::Returns {
            function: function(),
            ty: SET.into(),
            source: source.clone(),
            also: vec![],
        },
    )
    .unwrap_or_else(|r| panic!("{r}"));
    let refused = app
        .header(app.revision(), tiny::TINY)
        .expect("the header")
        .refused;
    assert!(
        refused.as_ref().is_some_and(|r| r.contains("unknown-type")),
        "{refused:?}"
    );
    let values = [
        (0, "SCE_COMMON_DIALOG_STATUS_NONE"),
        (1, "SCE_COMMON_DIALOG_STATUS_RUNNING"),
        (2, "SCE_COMMON_DIALOG_STATUS_FINISHED"),
    ];
    apply(
        &mut app,
        Edit::ConstantMake {
            library: tiny::TINY.into(),
            set: SET.into(),
            kind: SetKind::Enum,
            base: Some("int32_t".into()),
            from: None,
            values: values
                .iter()
                .map(|(value, name)| NamedValue {
                    value: *value,
                    name: (*name).into(),
                })
                .collect(),
            bind: None,
            source: Some(source.clone()),
        },
    )
    .unwrap_or_else(|r| panic!("{r}"));
    // The return type step offers it as a type.
    let at = app.revision();
    let steps = app.steps(at, &function()).expect("the steps");
    let step = steps
        .steps
        .iter()
        .position(|s| s.kind == "returns")
        .expect("a return type step");
    let fill = app
        .fill_in(
            at,
            &StepAt {
                function: function(),
                step,
            },
        )
        .expect("its form");
    let offered = fill
        .types
        .iter()
        .find(|t| t.name == SET)
        .expect("the set offered as a type");
    assert_eq!(offered.base.as_deref(), Some("int32_t"));
    apply(&mut app, Edit::Save { confirmed: vec![] }).unwrap_or_else(|r| panic!("{r}"));
    let header = app.header(app.revision(), tiny::TINY).expect("the header");
    assert_eq!(header.refused, None);
    let text = &header.files[0].text;
    let typedef = text
        .find(&format!("typedef int32_t {SET};\n"))
        .unwrap_or_else(|| panic!("{text}"));
    let returns = text
        .find(&format!("{SET} {}(", tiny::TINY_FUNCTION))
        .unwrap_or_else(|| panic!("{text}"));
    let defined = text
        .find("#define SCE_COMMON_DIALOG_STATUS_FINISHED 2 ")
        .unwrap_or_else(|| panic!("{text}"));
    assert!(typedef < returns && returns < defined, "{text}");
    std::fs::remove_dir_all(&dir).ok();
}
