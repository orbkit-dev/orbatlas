// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-85: a type of its own made from a function's step, through the application as the family
//! panel makes it, over atlas_app::tiny, its own copy. sceTinyPassesSecond's return type step
//! offers it, its base the width the return is established at; one edit (`ConstantOwn`) makes the
//! set, each row a value with its own source and the person's note, and spells the return as the
//! set, the step done; Undo takes it back whole. A row with no source, a value that does not fit
//! the base, a name given twice are refused at their row and field, and nothing is written. The
//! notes reach the type's card in the C, never as a source. Each check with its control.

mod support;

use std::path::PathBuf;

use atlas_api::{
    Atlas, Command, Edit, FunctionId, OwnFor, Refusal, RowsAsk, SetKind, Source, StepAt, StepState,
    TypeAt, ValueRow,
};
use atlas_app::api::App;
use atlas_app::tiny;

/// tiny::build works in the directory it builds in, and the project reads paths relative to it: one
/// test at a time in this binary.
static BUILDING: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn build(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("atlas-app-own-{tag}-{}", std::process::id()));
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

fn apply(app: &mut App, edit: Edit) -> Result<(), Refusal> {
    let against = app.revision();
    app.command(Command { against, edit }).map(|_| ())
}

/// The project opened, the function named (every other choice hangs on its name).
fn opened(dir: &std::path::Path) -> App {
    let mut app = tiny::open(dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    apply(
        &mut app,
        Edit::FunctionName {
            function: function(),
            name: tiny::TINY_FUNCTION.into(),
        },
    )
    .expect("named");
    app
}

fn step_of(app: &App, kind: &str) -> usize {
    let steps = app.steps(app.revision(), &function()).expect("the steps");
    steps
        .steps
        .iter()
        .position(|s| s.kind == kind)
        .unwrap_or_else(|| panic!("no {kind} step"))
}

fn state_of(app: &App, kind: &str) -> StepState {
    let steps = app.steps(app.revision(), &function()).expect("the steps");
    steps.steps[step_of(app, kind)].state
}

const SET: &str = "SceTinyStatus";
const NOTE: &str = "what the last call left";
const DONE_NOTE: &str = "set once the call is finished";

/// Three distinct instruction starts for rows whose old fixtures used offsets 0, 4 and 8.
fn readings(app: &App) -> impl Fn(&str) -> Source + use<> {
    let listing = app
        .listing(app.revision(), &function())
        .expect("synthetic listing");
    let addresses: Vec<_> = listing
        .lines
        .iter()
        .filter_map(|line| line.address)
        .collect();
    let image = listing.image.expect("synthetic image");
    move |at| {
        let index = match at {
            "0x0" => Some(0),
            "0x4" => Some(1),
            "0x8" => Some(2),
            _ => None,
        };
        Source::Reading {
            corpus: None,
            image: image.clone(),
            at: index.map_or_else(|| at.to_string(), |i| format!("{:#x}", addresses[i])),
        }
    }
}

fn row(value: &str, name: &str, source: Option<Source>, note: Option<&str>) -> ValueRow {
    ValueRow {
        value: value.into(),
        name: name.into(),
        source,
        note: note.map(str::to_string),
    }
}

fn own(base: &str, rows: Vec<ValueRow>, source: Option<Source>) -> Edit {
    Edit::ConstantOwn {
        library: tiny::TINY.into(),
        set: SET.into(),
        kind: SetKind::Enum,
        base: base.into(),
        note: Some(NOTE.into()),
        rows,
        of: Some(OwnFor::Returns {
            function: function(),
        }),
        bind: None,
        source,
    }
}

#[test]
fn a_type_of_its_own_is_made_from_the_return_type_step_in_one_edit() {
    let _one = BUILDING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = build("made");
    let mut app = opened(&dir);
    let reading = readings(&app);
    // The return type step offers it, the base the width the return is established at, the type
    // offered to rest on that measurement. The control: the name step offers none.
    let fill = |app: &App, kind: &str| {
        app.fill_in(
            app.revision(),
            &StepAt {
                function: function(),
                step: step_of(app, kind),
            },
        )
        .expect("its form")
    };
    let offered = fill(&app, "returns")
        .own
        .expect("a type of its own offered");
    assert_eq!(
        offered.of,
        OwnFor::Returns {
            function: function()
        }
    );
    assert_eq!(offered.base.as_deref(), Some("int32_t"));
    let measured = offered.source.expect("the measured width offered").pick;
    assert!(
        matches!(measured, Source::Measurement { .. }),
        "{measured:?}"
    );
    assert!(fill(&app, "name").own.is_none(), "control: the name step");
    assert_ne!(state_of(&app, "returns"), StepState::Done);

    let rows = vec![
        row("0", "SCE_TINY_STATUS_NONE", Some(reading("0x0")), None),
        row("", "", None, Some("an empty row is skipped")),
        row(
            "0x1",
            "SCE_TINY_STATUS_DONE",
            Some(reading("0x4")),
            Some(DONE_NOTE),
        ),
    ];
    let before = app.revision();
    apply(&mut app, own("int32_t", rows, Some(measured.clone()))).unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(app.revision().0, before.0 + 1, "one edit");
    assert_eq!(
        state_of(&app, "returns"),
        StepState::Done,
        "the step is done"
    );
    let s = app
        .constant_set(app.revision(), tiny::TINY, SET)
        .expect("the set made");
    assert_eq!(s.base.as_deref(), Some("int32_t"));
    assert_eq!(s.note.as_deref(), Some(NOTE));
    let values: Vec<(i64, &str, Option<&str>)> = s
        .values
        .iter()
        .map(|v| (v.value, v.name.as_str(), v.note.as_deref()))
        .collect();
    assert_eq!(
        values,
        vec![
            (0, "SCE_TINY_STATUS_NONE", None),
            (1, "SCE_TINY_STATUS_DONE", Some(DONE_NOTE)),
        ]
    );
    // Each value with its own source.
    assert!(
        s.values[0].from.contains(&reading("0x0").pick()["at"]),
        "{}",
        s.values[0].from
    );
    assert!(
        s.values[1].from.contains(&reading("0x4").pick()["at"]),
        "{}",
        s.values[1].from
    );
    // The notes reach the type's card in the C, the person's, never a source.
    let card = app
        .type_card(
            app.revision(),
            &TypeAt {
                function: function(),
                name: SET.into(),
            },
        )
        .unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(card.note.as_deref(), Some(NOTE));
    let done = card
        .values
        .iter()
        .find(|v| v.value == 1)
        .unwrap_or_else(|| panic!("{card:?}"));
    assert_eq!(done.note.as_deref(), Some(DONE_NOTE));
    assert!(
        card.values.iter().any(|v| v.value == 0 && v.note.is_none()),
        "control: a value with no note says none"
    );
    // The header declares the function returning the set, a typedef of its base.
    apply(&mut app, Edit::Save { confirmed: vec![] }).unwrap_or_else(|r| panic!("{r}"));
    let header = app.header(app.revision(), tiny::TINY).expect("the header");
    assert_eq!(header.refused, None);
    let text = &header.files[0].text;
    assert!(
        text.contains(&format!("typedef int32_t {SET};\n")),
        "{text}"
    );
    assert!(
        text.contains(&format!("{SET} {}(", tiny::TINY_FUNCTION)),
        "{text}"
    );
    assert!(text.contains("#define SCE_TINY_STATUS_DONE 1 "), "{text}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn undo_takes_the_type_of_its_own_back_whole() {
    let _one = BUILDING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = build("undo");
    let mut app = opened(&dir);
    let reading = readings(&app);
    let returns = |app: &App| {
        app.fill_in(
            app.revision(),
            &StepAt {
                function: function(),
                step: step_of(app, "returns"),
            },
        )
        .expect("its form")
        .fields[0]
            .value
            .clone()
    };
    let was = returns(&app);
    let rows = vec![row("0", "SCE_TINY_STATUS_NONE", Some(reading("0x0")), None)];
    apply(&mut app, own("int32_t", rows, Some(reading("0x8")))).unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(returns(&app), vec![SET.to_string()]);
    assert!(app.constant_set(app.revision(), tiny::TINY, SET).is_ok());
    apply(&mut app, Edit::Undo).unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(returns(&app), was, "the return as it was");
    assert!(
        app.constant_set(app.revision(), tiny::TINY, SET).is_err(),
        "the set is gone with it"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_row_is_refused_at_its_field_and_nothing_is_written() {
    let _one = BUILDING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = build("refused");
    let mut app = opened(&dir);
    let reading = readings(&app);
    let refused = |r: Result<(), Refusal>| match r {
        Err(Refusal::Refused {
            field: Some(f),
            why,
        }) => (f, why),
        other => panic!("not refused at a field: {other:?}"),
    };
    let cases: [(&str, Vec<ValueRow>, &str, &str); 3] = [
        (
            "int32_t",
            vec![
                row("0", "SCE_TINY_STATUS_NONE", Some(reading("0x0")), None),
                row("1", "SCE_TINY_STATUS_DONE", None, Some(DONE_NOTE)),
            ],
            "rows[1].source",
            "no source",
        ),
        (
            "int8_t",
            vec![row(
                "128",
                "SCE_TINY_STATUS_BIG",
                Some(reading("0x0")),
                None,
            )],
            "rows[0].value",
            "does not fit int8_t",
        ),
        (
            "int32_t",
            vec![
                row("0", "SCE_TINY_STATUS_NONE", Some(reading("0x0")), None),
                row("1", "SCE_TINY_STATUS_NONE", Some(reading("0x4")), None),
            ],
            "rows[1].name",
            "given already, in row 1",
        ),
    ];
    for (base, rows, field, why) in cases {
        let before = app.revision();
        // The rows asked as they are typed say the same refusal, at the same row and field.
        let checked = app
            .value_rows(
                before,
                &RowsAsk {
                    library: tiny::TINY.into(),
                    base: base.into(),
                    rows: rows.clone(),
                    set: None,
                    was: None,
                },
            )
            .unwrap_or_else(|r| panic!("{r}"));
        let first = checked.refusals.first().expect("a refusal");
        assert_eq!(format!("rows[{}].{}", first.row, first.field), field);
        let (f, w) = refused(apply(&mut app, own(base, rows, Some(reading("0x8")))));
        assert_eq!(f, field);
        assert!(w.contains(why), "{w}");
        assert_eq!(app.revision(), before, "nothing is written");
        assert!(app.constant_set(app.revision(), tiny::TINY, SET).is_err());
    }
    // The control: the same rows each with its source are not refused, and their values read.
    let rows = vec![
        row("0", "SCE_TINY_STATUS_NONE", Some(reading("0x0")), None),
        row("0x1", "SCE_TINY_STATUS_DONE", Some(reading("0x4")), None),
    ];
    let checked = app
        .value_rows(
            app.revision(),
            &RowsAsk {
                library: tiny::TINY.into(),
                base: "int32_t".into(),
                rows: rows.clone(),
                set: None,
                was: None,
            },
        )
        .unwrap_or_else(|r| panic!("{r}"));
    assert!(checked.refusals.is_empty(), "{:?}", checked.refusals);
    assert_eq!(checked.values, vec![Some(0), Some(1)]);
    apply(&mut app, own("int32_t", rows, Some(reading("0x8")))).unwrap_or_else(|r| panic!("{r}"));
    // And the type needs a source: none given, refused at it.
    let (f, _) = refused(apply(
        &mut app,
        Edit::ConstantOwn {
            library: tiny::TINY.into(),
            set: "SceTinyOther".into(),
            kind: SetKind::Enum,
            base: "int32_t".into(),
            note: None,
            rows: vec![],
            of: Some(OwnFor::Returns {
                function: function(),
            }),
            bind: None,
            source: None,
        },
    ));
    assert_eq!(f, "source");
    std::fs::remove_dir_all(&dir).ok();
}

/// ATL-86's values at the step's width: a wider value's low bits, sign extended; a narrower one,
/// or one with no width measured, as it is. The control: a value that fits is unchanged.
#[test]
fn a_value_is_read_at_the_step_s_width() {
    use atlas_app::api::function::at_width;
    assert_eq!(at_width(0xffff_ffea, 64, Some(32)), -22);
    assert_eq!(at_width(-22, 32, Some(32)), -22, "control: it fits");
    assert_eq!(at_width(-1, 8, Some(32)), -1);
    assert_eq!(at_width(0xffff_ffea, 64, None), 0xffff_ffea);
}

/// ATL-86: fnFlagsGate's return type step proposes the values its result takes, one value once:
/// -22, which its code returns and sceTinyCallerRetries compares the result with, and 0, which it
/// returns; each place a reading of that instruction, in its image (the caller's for the compare),
/// and the rows taking them are no refusal. The controls: sceTinyPassesSecond's return, which
/// leaves a computed value, proposes none and says why; an argument's step proposes none.
#[test]
fn the_return_type_step_proposes_the_values_its_result_takes() {
    let _one = BUILDING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = build("values");
    let mut app = opened(&dir);
    let gate = FunctionId {
        library: tiny::TINY.into(),
        function: atlas_shared::nid(tiny::TINY_RESULT_VALUES),
    };
    apply(
        &mut app,
        Edit::FunctionName {
            function: gate.clone(),
            name: tiny::TINY_RESULT_VALUES.into(),
        },
    )
    .expect("named");
    let own_of = |app: &App, f: &FunctionId, kind: &str| {
        let steps = app.steps(app.revision(), f).expect("the steps");
        let step = steps
            .steps
            .iter()
            .position(|s| s.kind == kind)
            .unwrap_or_else(|| panic!("no {kind} step"));
        app.fill_in(
            app.revision(),
            &StepAt {
                function: f.clone(),
                step,
            },
        )
        .expect("its form")
        .own
    };
    let own = own_of(&app, &gate, "returns").expect("a type of its own offered");
    assert_eq!(own.base.as_deref(), Some("int32_t"));
    let values: Vec<i64> = own.values.iter().map(|v| v.value).collect();
    assert_eq!(values, vec![-22, 0], "{own:?}");
    assert!(own.unsettled.is_empty(), "{:?}", own.unsettled);
    // -22 is seen where the code sets it and where the caller compares the result with it.
    let minus = &own.values[0];
    let code = minus
        .seen
        .iter()
        .find(|(w, _)| matches!(w, atlas_api::Where::Code { .. }))
        .expect("where the code sets it");
    assert!(
        matches!(&code.1, Source::Reading { corpus: None, image, .. } if image == "libSceTiny.sprx"),
        "{code:?}"
    );
    let compare = minus
        .seen
        .iter()
        .find(|(w, _)| matches!(w, atlas_api::Where::Site { .. }))
        .expect("where a caller compares the result with it");
    let atlas_api::Where::Site {
        module, address, ..
    } = &compare.0
    else {
        unreachable!()
    };
    assert_eq!(
        compare.1,
        Source::Reading {
            corpus: None,
            image: module.clone(),
            at: format!("{address:#x}"),
        }
    );
    assert!(module.contains("Caller"), "{module}");
    assert!(
        own.values[1]
            .seen
            .iter()
            .all(|(w, _)| matches!(w, atlas_api::Where::Code { .. })),
        "control: 0 is only returned"
    );
    // The rows taking the places proposed (the last of each: for -22 a caller corpus's compare,
    // with its corpus) are no refusal.
    let rows: Vec<ValueRow> = own
        .values
        .iter()
        .zip(["SCE_TINY_EINVAL", "SCE_TINY_OK"])
        .map(|(v, name)| {
            row(
                &v.value.to_string(),
                name,
                Some(v.seen.last().expect("seen").1.clone()),
                None,
            )
        })
        .collect();
    let checked = app
        .value_rows(
            app.revision(),
            &RowsAsk {
                library: tiny::TINY.into(),
                base: "int32_t".into(),
                rows: rows.clone(),
                set: None,
                was: None,
            },
        )
        .unwrap_or_else(|r| panic!("{r}"));
    assert!(checked.refusals.is_empty(), "{:?}", checked.refusals);
    // And they make the set, each value resting on the place it is seen.
    apply(
        &mut app,
        Edit::ConstantOwn {
            library: tiny::TINY.into(),
            set: "SceTinyGate".into(),
            kind: SetKind::Enum,
            base: "int32_t".into(),
            note: None,
            rows,
            of: Some(own.of.clone()),
            bind: None,
            source: own.source.as_ref().map(|l| l.pick.clone()),
        },
    )
    .unwrap_or_else(|r| panic!("{r}"));
    let s = app
        .constant_set(app.revision(), tiny::TINY, "SceTinyGate")
        .expect("the set made");
    let made: Vec<i64> = s.values.iter().map(|v| v.value).collect();
    assert_eq!(made, vec![-22, 0]);
    let Source::Reading { at, .. } = &own.values[0].seen.last().expect("seen").1 else {
        unreachable!()
    };
    assert!(
        s.values[0].from.contains(at.as_str()),
        "{}",
        s.values[0].from
    );
    // The controls: a return the code computes proposes no value and says why; an argument none.
    let none = own_of(&app, &function(), "returns").expect("offered");
    assert!(none.values.is_empty(), "{none:?}");
    assert!(
        !none.unsettled.is_empty(),
        "the ways out not settled are said"
    );
    let arg = own_of(&app, &gate, "param");
    assert!(
        arg.as_ref()
            .is_none_or(|a| a.values.is_empty() && a.unsettled.is_empty()),
        "{arg:?}"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// The set made of two values from the return type step, saved: the file holds it.
fn made_and_saved(app: &mut App) {
    let reading = readings(app);
    let rows = vec![
        row("0", "SCE_TINY_STATUS_NONE", Some(reading("0x0")), None),
        row(
            "1",
            "SCE_TINY_STATUS_DONE",
            Some(reading("0x4")),
            Some(DONE_NOTE),
        ),
    ];
    apply(app, own("int32_t", rows, Some(reading("0x8")))).unwrap_or_else(|r| panic!("{r}"));
    apply(app, Edit::Save { confirmed: vec![] }).unwrap_or_else(|r| panic!("{r}"));
    assert!(app.unsaved(app.revision()).expect("unsaved").is_empty());
}

/// A refusal at a field.
fn refused_at(r: Result<(), Refusal>) -> (String, String) {
    match r {
        Err(Refusal::Refused {
            field: Some(f),
            why,
        }) => (f, why),
        other => panic!("not refused at a field: {other:?}"),
    }
}

/// What the return type step's type is now.
fn returns_now(app: &App) -> Vec<String> {
    app.fill_in(
        app.revision(),
        &StepAt {
            function: function(),
            step: step_of(app, "returns"),
        },
    )
    .expect("its form")
    .fields[0]
        .value
        .clone()
}

fn value_edit(was: i64, value: i64, name: &str, source: Source) -> Edit {
    Edit::ConstantValue {
        library: tiny::TINY.into(),
        set: SET.into(),
        value,
        name: name.into(),
        source,
        note: Some("changed in place".into()),
        was: Some(was),
    }
}

/// Owner, 2026-10-15 ("names cannot be edited"): a value of one's own is changed in place, in one
/// edit, its name, its note, its value; the set's view gives back the source it records, which the
/// edit takes as it is. Undo takes a change of value back whole. The controls: a name or a value
/// another value has, and a value a FreeBSD header defines, are refused at their field, the rows
/// asked as typed say the same, and the file is as it was.
#[test]
fn a_value_of_one_s_own_is_changed_in_place_in_one_edit() {
    let _one = BUILDING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = build("value-edit");
    let mut app = opened(&dir);
    let reading = readings(&app);
    made_and_saved(&mut app);
    let set = |app: &App| {
        app.constant_set(app.revision(), tiny::TINY, SET)
            .expect("the set")
    };
    let recorded = set(&app).values[0].sources.clone();
    assert_eq!(recorded, vec![reading("0x0")], "the source it records");
    let named = |app: &App| -> Vec<(i64, String)> {
        set(app)
            .values
            .iter()
            .map(|v| (v.value, v.name.clone()))
            .collect()
    };
    // Refused, nothing written: a name another value has, a value another has.
    for (edit, field, why) in [
        (
            value_edit(0, 0, "SCE_TINY_STATUS_DONE", reading("0x0")),
            "name",
            "names 1 in the set already",
        ),
        (
            value_edit(0, 1, "SCE_TINY_STATUS_NONE", reading("0x0")),
            "value",
            "named SCE_TINY_STATUS_DONE in the set already",
        ),
        (
            value_edit(0, 0, "not a name", reading("0x0")),
            "name",
            "no C identifier",
        ),
    ] {
        let before = app.revision();
        let Edit::ConstantValue {
            value, name, was, ..
        } = &edit
        else {
            unreachable!()
        };
        // The row asked as it is typed says the same, at the same field.
        let checked = app
            .value_rows(
                before,
                &RowsAsk {
                    library: tiny::TINY.into(),
                    base: "int32_t".into(),
                    rows: vec![row(&value.to_string(), name, Some(reading("0x0")), None)],
                    set: Some(SET.into()),
                    was: *was,
                },
            )
            .expect("the rows checked");
        assert!(
            checked
                .refusals
                .iter()
                .any(|r| r.field == field && r.why.contains(why)),
            "{checked:?}"
        );
        let (f, w) = refused_at(apply(&mut app, edit.clone()));
        assert_eq!((f.as_str(), w.contains(why)), (field, true), "{w}");
        assert_eq!(app.revision(), before, "nothing changes");
        assert!(app.unsaved(app.revision()).expect("unsaved").is_empty());
    }
    // Control: its own value and name are its own to keep.
    let checked = app
        .value_rows(
            app.revision(),
            &RowsAsk {
                library: tiny::TINY.into(),
                base: "int32_t".into(),
                rows: vec![row("0", "SCE_TINY_STATUS_NONE", Some(reading("0x0")), None)],
                set: Some(SET.into()),
                was: Some(0),
            },
        )
        .expect("the rows checked");
    assert!(checked.refusals.is_empty(), "{checked:?}");
    // Renamed in place: one edit, the note with it.
    let before = app.revision();
    apply(
        &mut app,
        value_edit(0, 0, "SCE_TINY_STATUS_IDLE", recorded[0].clone()),
    )
    .unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(app.revision().0, before.0 + 1, "one edit");
    assert_eq!(
        named(&app),
        vec![
            (0, "SCE_TINY_STATUS_IDLE".to_string()),
            (1, "SCE_TINY_STATUS_DONE".to_string())
        ]
    );
    assert_eq!(
        set(&app).values[0].note.as_deref(),
        Some("changed in place")
    );
    assert_eq!(set(&app).values[0].sources, recorded, "the source kept");
    // Its value changed: the value it was named no more, in the same edit; Undo takes it back.
    let before = app.revision();
    apply(
        &mut app,
        value_edit(0, 2, "SCE_TINY_STATUS_IDLE", recorded[0].clone()),
    )
    .unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(app.revision().0, before.0 + 1, "one edit");
    assert_eq!(
        named(&app),
        vec![
            (1, "SCE_TINY_STATUS_DONE".to_string()),
            (2, "SCE_TINY_STATUS_IDLE".to_string())
        ]
    );
    apply(&mut app, Edit::Undo).unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(
        named(&app),
        vec![
            (0, "SCE_TINY_STATUS_IDLE".to_string()),
            (1, "SCE_TINY_STATUS_DONE".to_string())
        ],
        "one Undo takes the change back whole"
    );
    // Control: a value FreeBSD's header defines is that header's (clockid's CLOCK_REALTIME).
    let before = app.revision();
    let (f, w) = refused_at(apply(
        &mut app,
        Edit::ConstantValue {
            library: tiny::TINY.into(),
            set: tiny::CONSTANTS.into(),
            value: 0,
            name: "SCE_CLOCK_REAL".into(),
            source: reading("0x0"),
            note: None,
            was: Some(0),
        },
    ));
    assert_eq!(f, "value");
    assert!(w.contains("FreeBSD header"), "{w}");
    assert_eq!(app.revision(), before);
    std::fs::remove_dir_all(&dir).ok();
}

/// decision-24 (a set is a type): the set is listed where its names apply wherever it is typed,
/// here what the function returns, with no binding; renamed, the return follows, and the header's
/// typedef and prototype with it, in one edit, one Undo. The controls: a name check refuses for a
/// set (a standard type, another set's) is refused at `to` and the file is as it was; before the
/// set exists, nothing is typed as it.
#[test]
fn a_set_renamed_follows_wherever_it_is_typed() {
    let _one = BUILDING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = build("rename");
    let mut app = opened(&dir);
    made_and_saved(&mut app);
    let typed = |app: &App, set: &str| -> Vec<String> {
        app.constant_set(app.revision(), tiny::TINY, set)
            .expect("the set")
            .used_by
            .iter()
            .filter(|u| u.via == "typed")
            .map(|u| u.label.clone())
            .collect()
    };
    let returns = format!("what {} returns", tiny::TINY_FUNCTION);
    assert_eq!(typed(&app, SET), vec![returns.clone()]);
    assert!(
        typed(&app, tiny::CONSTANTS).is_empty(),
        "control: nothing is typed as clockid"
    );
    let rename = |to: &str| Edit::ConstantRename {
        library: tiny::TINY.into(),
        set: SET.into(),
        to: to.into(),
    };
    for (to, why) in [
        ("int32_t", "set-name-taken"),
        (tiny::CONSTANTS, "set-twice"),
        ("not a name", "bad-set"),
    ] {
        let before = app.revision();
        let (f, w) = refused_at(apply(&mut app, rename(to)));
        assert_eq!(f, "to");
        assert!(w.contains(why), "{w}");
        assert_eq!(app.revision(), before, "nothing changes");
        assert!(
            app.unsaved(app.revision()).expect("unsaved").is_empty(),
            "the file as it was"
        );
        assert_eq!(returns_now(&app), vec![SET.to_string()]);
    }
    let before = app.revision();
    apply(&mut app, rename("SceTinyState")).unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(app.revision().0, before.0 + 1, "one edit");
    assert!(app.constant_set(app.revision(), tiny::TINY, SET).is_err());
    assert_eq!(typed(&app, "SceTinyState"), vec![returns.clone()]);
    assert_eq!(returns_now(&app), vec!["SceTinyState".to_string()]);
    assert_eq!(state_of(&app, "returns"), StepState::Done);
    apply(&mut app, Edit::Undo).unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(returns_now(&app), vec![SET.to_string()], "one Undo");
    assert!(app.constant_set(app.revision(), tiny::TINY, SET).is_ok());
    apply(&mut app, Edit::Redo).unwrap_or_else(|r| panic!("{r}"));
    apply(&mut app, Edit::Save { confirmed: vec![] }).unwrap_or_else(|r| panic!("{r}"));
    let header = app.header(app.revision(), tiny::TINY).expect("the header");
    assert_eq!(header.refused, None);
    let text = &header.files[0].text;
    assert!(text.contains("typedef int32_t SceTinyState;\n"), "{text}");
    assert!(
        text.contains(&format!("SceTinyState {}(", tiny::TINY_FUNCTION)),
        "{text}"
    );
    assert!(!text.contains(SET), "{text}");
    std::fs::remove_dir_all(&dir).ok();
}
