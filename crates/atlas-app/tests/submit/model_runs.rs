//! A model gives a field its type from what a console's run is known to have returned there
//! (atl-107.94), through the submission gate. The run is written for the tests.
use super::*;
use atlas_format::hardware::known::{known, Kind, KnownValue};
use serde_json::json;

const RUN: &str = "synth-a";

/// The project where run [`RUN`] filled the tiny layout three times: 3, 5 and 0 were known at
/// +0x10 of the calls `three`, `five` and `none`.
fn opened() -> (atlas_testkit::temp::TempDir, App) {
    let dir = project();
    let calls = [("three", 3u32), ("five", 5), ("none", 0)];
    let hex = atlas_format::hardware::hex_string;
    let observations = calls.map(|(tag, value)| {
        let mut dump = vec![0; 24];
        dump[0x10..0x14].copy_from_slice(&value.to_le_bytes());
        json!({"run": RUN, "tag": tag, "rc": [0, 0], "written": {"first": 0, "end": 24},
               "one_fill_only": {"0xaa": 0, "0x55": 0}, "first_fill_dump": hex(&dump)})
    });
    let values = calls.map(|(tag, value)| {
        let value = KnownValue {
            run: RUN.into(),
            tag: tag.into(),
            kind: Kind::Integer,
            bytes: hex(&value.to_le_bytes()),
            reads_as: format!("{value:#x}"),
            source: json!({"klog_line": 7, "words": "state", "text": "a synthetic line"}),
        };
        (0x10, value)
    });
    let known = known(&observations, values.to_vec()).expect("known");
    let hardware = json!({
        "schema": "ps4-abi-hw/1", "library": tiny::TINY,
        "runs": {RUN: {"harness": {"commit": "abc"}, "firmware": "11.00"}},
        "structures": {tiny::tiny_layout(): {
            "from": {"function_nid": atlas_shared::nid(tiny::TINY_LAYOUT_FUNCTION), "arg": 0},
            "size": {"bytes": 24, "method": "console, two fills: a test", "assumes": "a test",
                     "task": "atl-107.94", "runs": [RUN]},
            "written": [[0, 24]], "known": known}},
    });
    let at = dir.join(tiny::REPO).join("measured/ps4/hardware");
    std::fs::create_dir_all(&at).unwrap();
    std::fs::write(at.join("libSceTiny.json"), hardware.to_string()).unwrap();
    let app = tiny::open(&dir, &support::settings()).unwrap();
    (dir, app)
}

fn by_run(run: &str, tag: &str) -> Source {
    Source::ModelRun {
        model: "synthetic/model".into(),
        run: run.into(),
        tag: tag.into(),
    }
}

/// The bytes at +0x10 (field 3) and at +0x14 (field 4) divided off, one of them typed by `ty`'s source and named by `name`'s.
fn laid(index: usize, spelling: &str, ty: Source, name: Source) -> Vec<Edit> {
    let layout = tiny::tiny_layout();
    let split = |at| Edit::Split {
        layout: layout.clone(),
        at,
    };
    let field = |part, text: &str, source| Edit::Field {
        layout: layout.clone(),
        index,
        part,
        text: text.into(),
        source,
    };
    vec![
        split(0x10),
        split(0x14),
        field(Part::Type, spelling, ty),
        field(Part::Name, "state", name),
    ]
}

/// What the dry run says of the layout's edits, with a reason for everything the function leaves
/// open: only then does the gate reach Save's `check`.
fn refused(app: &App, mut edits: Vec<Edit>) -> String {
    edits.extend(reasons(app, &f(tiny::TINY_LAYOUT_FUNCTION), true));
    said_of(app, edits)
}

fn said_of(app: &App, edits: Vec<Edit>) -> String {
    let function = f(tiny::TINY_LAYOUT_FUNCTION);
    let preview = app
        .preview_submit_function(SubmitFunction {
            against: app.revision(),
            batch: Edit::Batch {
                edits: of_the_resulting_c(app, &function, edits),
            },
            function,
            model: "synthetic/model".into(),
        })
        .unwrap();
    match preview.refusal {
        None => String::new(),
        Some(SubmitRefusal::Items { items }) => {
            let said = items.into_iter().map(|i| i.why);
            said.collect::<Vec<_>>().join("\n")
        }
        other => panic!("{other:?}"),
    }
}

/// A value of the run that shows the field is a source of its type. Each control takes one thing
/// away: the value, its proof, its place, the run, the width, the model, or the part it backs.
#[test]
fn a_model_cites_a_run_for_a_type_only_where_the_run_shows_the_field() {
    let (_dir, app) = opened();
    let read = || source(&app, &f(tiny::TINY_LAYOUT_FUNCTION));
    let typed = |ty| refused(&app, laid(3, "uint32_t", ty, read()));
    assert_eq!("", typed(by_run(RUN, "three")));
    assert_eq!("", typed(by_run(RUN, "five")));
    let refusals = [
        (by_run(RUN, "none"), "0 proves nothing"),
        (by_run(RUN, "four"), "no value was known of it there"),
        (by_run("synth-b", "three"), "no value was known of it there"),
        (
            Source::ConsoleRun { run: RUN.into() },
            "needs ModelReading with the submitted model's id",
        ),
        (
            Source::ModelRun {
                model: "another/model".into(),
                run: RUN.into(),
                tag: "three".into(),
            },
            "needs ModelReading with the submitted model's id",
        ),
    ];
    for (ty, why) in refusals {
        let said = typed(ty.clone());
        assert!(said.contains(why), "{ty:?}: {said}");
    }
    let elsewhere = refused(&app, laid(4, "uint32_t", by_run(RUN, "three"), read()));
    assert!(elsewhere.contains("Nothing is known there"), "{elsewhere}");
    let named = refused(&app, laid(3, "uint32_t", read(), by_run(RUN, "three")));
    assert!(
        named.contains("for the type of a structure's field"),
        "{named}"
    );

    // Nothing else takes a run, though it names one that shows a field.
    let function = f(tiny::TINY_LAYOUT_FUNCTION);
    let returned = Edit::Returns {
        function: function.clone(),
        ty: "int32_t".into(),
        source: by_run(RUN, "three"),
        also: Vec::new(),
    };
    let taken = Edit::Param {
        function,
        index: 0,
        part: Part::Type,
        text: "void *".into(),
        source: by_run(RUN, "three"),
        also: Vec::new(),
    };
    for edit in [returned, taken] {
        let said = refused(&app, vec![edit]);
        assert!(
            said.contains("for the type of a structure's field"),
            "{said}"
        );
    }

    // What else the batch leaves open does not hide a run that shows nothing. The control is a run
    // that shows the field.
    let open = |tag| said_of(&app, laid(3, "uint32_t", by_run(RUN, tag), read()));
    let (shown, not) = (open("three"), open("none"));
    assert!(
        !shown.is_empty() && !shown.contains("shows no field"),
        "{shown}"
    );
    assert!(not.contains("0 proves nothing"), "{not}");
}

/// What is saved says the model, the run and the observation, so that a review shows who chose.
#[test]
fn a_type_from_a_run_is_shown_as_the_models_choice() {
    let (_dir, mut app) = opened();
    let read = source(&app, &f(tiny::TINY_LAYOUT_FUNCTION));
    for edit in laid(3, "uint32_t", by_run(RUN, "three"), read) {
        run(&mut app, edit);
    }
    let layout = app.layout(app.revision(), &tiny::tiny_layout()).unwrap();
    let shown = format!("{layout:?}");
    assert!(
        shown.contains("model-run synthetic/model synth-a three"),
        "{shown}"
    );
}
