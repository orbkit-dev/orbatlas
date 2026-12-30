// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What a console's run shows of a structure (atl-107.94), where a person works with it: a layout
//! named and divided from it in a session, its header, `check`, and the words each view says it
//! with. Every measurement is written for the tests; each check's control is the same run with
//! what it rests on taken away.

mod support;

use std::path::Path;

use atlas_app::workbench::Workbench;
use atlas_app::{layouts, NamesPath, Part, Session, Sourced};
use atlas_shared::nid;
use serde_json::{json, Value};

/// sceImeClose's argument, which no image run measured.
fn closed() -> String {
    format!("libSceIme:{}:arg0", nid("sceImeClose"))
}

/// The project of [`support::ime`] with no structure named, and a console's run of sceImeClose
/// that wrote `[8, 0x18)`, after `input` where there is one.
fn session(dir: &Path, input: Option<Value>) -> Session {
    knowing(dir, input, json!([]))
}

/// [`session`] where `known` was known of the bytes without the dumps.
fn knowing(dir: &Path, input: Option<Value>, known: Value) -> Session {
    support::ime::project(dir);
    let mut size = json!({"bytes": 0x18, "method": "console, two fills: a test",
                          "assumes": "a test", "task": "atl-107.94", "runs": ["run-a"]});
    if let Some(input) = input {
        size["input"] = input;
    }
    if !known.as_array().is_some_and(Vec::is_empty) {
        // Another run gave the size too, and knew no value.
        size["runs"] = json!(["run-a", "run-b"]);
    }
    let hardware = json!({
        "schema": "ps4-abi-hw/1", "library": "libSceIme",
        "runs": {"run-a": {"harness": {"commit": "abc"}, "firmware": "11.00"},
                 "run-b": {"harness": {"commit": "def"}, "firmware": "11.00"}},
        "structures": {closed(): {"from": {"function_nid": nid("sceImeClose"), "arg": 0},
                                  "size": size, "written": [[8, 0x18]], "known": known}},
    });
    let measured = dir.join("measured/ps4");
    std::fs::create_dir_all(measured.join("hardware")).expect("a directory");
    std::fs::write(
        measured.join("hardware/libSceIme.json"),
        hardware.to_string(),
    )
    .expect("written");
    let names = dir.join("names/libSceIme.yaml");
    let text = std::fs::read_to_string(&names).expect("the names file");
    let mut doc = atlas_choices::names::read(&text).expect("reads");
    doc["structures"] = json!([]);
    std::fs::write(&names, atlas_choices::names::write(&doc, "")).expect("written");
    let names = NamesPath::new(names).expect("a names path");
    let mut s = Session::open(names, &measured.join("libSceIme"))
        .expect("opens")
        .with_tools(support::tools().clone());
    s.name_structure(&closed(), "SceImeClosed").expect("named");
    s
}

/// Field `i` named and typed, with its source.
fn field(wb: &mut Workbench, i: usize, name: &str, ty: &str) {
    let s = &mut wb.session;
    s.set_field(&closed(), i, Part::Name, name).expect("named");
    s.set_field(&closed(), i, Part::Type, ty).expect("typed");
    let source = "reading libSceIme.sprx 0x920";
    s.type_source(&closed(), Sourced::Field(i), &["name", "type"], source)
        .expect("sourced");
}

/// The codes of what is refused of the fields.
fn codes(s: &Session) -> Vec<&'static str> {
    let faults = s.faults().into_iter();
    let of = faults.filter(|f| f.at.contains("fields"));
    of.map(|f| f.code).collect()
}

/// An input the caller sets at the start is a field of the structure, whose bytes the size counts.
#[test]
fn an_input_the_caller_sets_is_a_field_at_the_start() {
    let input = || json!({"bytes": 8, "after": "cleared"});
    let said = "the console wrote 0x8 to 0x18, and the caller sets the 8 byte(s) before. The call \
                set them to 0";
    let laid = |input| {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let mut wb = Workbench::new(session(&dir, input));
        wb.split(&closed(), 8).expect("splits");
        field(&mut wb, 0, "size", "uint64_t");
        (dir, wb)
    };
    let (_dir, wb) = laid(Some(input()));
    assert_eq!(Vec::<&str>::new(), codes(&wb.session));
    let block = wb.structure_block(&closed()).join("\n");
    assert!(block.contains("sizeof(SceImeClosed) == 24"), "{block}");
    let words = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
    let evidence = atlas_generate::generate::structure_evidence(
        &wb.session.names()["structures"][0],
        wb.session.measured(),
        "names/libSceIme.yaml",
        &atlas_shared::types::Sizes::default(),
    );
    let evidence = words(&evidence.expect("evidence").join("\n"));
    assert!(evidence.contains(said), "{evidence}");
    let begins = "offset 0, where an input the program set before the call begins";
    assert!(
        words(&block.replace("\"\n", " ").replace('"', " ")).contains(begins),
        "{block}"
    );
    let findings = wb.layout_findings(&closed()).into_iter().map(|i| i.text);
    let findings = findings.collect::<Vec<_>>().join("\n");
    assert!(findings.contains(said), "{findings}");
    let shown = wb.session.structure_evidence(&closed()).join("\n");
    assert!(shown.contains(said), "{shown}");

    // The control: the same writes with no input leave the start with nothing.
    let (_dir, without) = laid(None);
    assert_eq!(
        codes(&without.session),
        [
            "field-not-at-an-access-start",
            "field-at-an-unmeasured-offset"
        ]
    );
    // A field over the input and what the call wrote is two.
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let mut wide = Workbench::new(session(&dir, Some(input())));
    wide.split(&closed(), 8).expect("splits");
    let m = wide.layout_model(&closed()).expect("a layout");
    let mut fields = m.fields.clone();
    fields.truncate(1);
    fields[0]["type"] = json!("uint32_t[6]");
    fields[0]["name"] = json!("wide");
    wide.session
        .replace_fields(&closed(), fields)
        .expect("replaced");
    assert!(codes(&wide.session).contains(&"field-across-the-input"));
    assert_eq!(
        layouts::split_points(&m).into_iter().collect::<Vec<_>>(),
        [8]
    );
}

/// What a run knows of [`closed`]: `values` at 0xc, each an integer of 4 bytes in an observation of
/// its own, as the ingest computes it.
fn known(values: &[u32]) -> Value {
    use atlas_format::hardware::known::{known, Kind, KnownValue};
    let hex = atlas_format::hardware::hex_string;
    let tags: Vec<String> = (0..values.len()).map(|i| format!("call{i}")).collect();
    let observations = values.iter().zip(&tags).map(|(value, tag)| {
        let mut dump = vec![0xaa; 0x18];
        dump[8..].fill(0);
        dump[0xc..0x10].copy_from_slice(&value.to_le_bytes());
        dump[0x14] = 0x7f;
        json!({"run": "run-a", "tag": tag, "rc": [0, 0], "written": {"first": 8, "end": 0x18},
                   "one_fill_only": {"0xaa": 0, "0x55": 0}, "first_fill_dump": hex(&dump)})
    });
    let observations: Vec<Value> = observations.collect();
    let of = values.iter().zip(&tags).map(|(value, tag)| {
        let value = KnownValue {
            run: "run-a".into(),
            tag: tag.clone(),
            kind: Kind::Integer,
            bytes: hex(&value.to_le_bytes()),
            reads_as: format!("{value:#x}"),
            source: json!({"klog_line": 7, "words": "state", "text": "a synthetic line"}),
        };
        (0xc, value)
    });
    json!(known(&observations, of.collect()).expect("known"))
}

/// A value known without the dumps shows a field: it is offered as a split, typed by the widths that
/// fit, held to by `check`, owed a name, and the header and every view say what shows it. The
/// control is the same run where the one value known is 0.
#[test]
fn a_known_value_shows_a_field_everywhere_a_person_works() {
    let laid = |known| {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let wb = Workbench::new(knowing(&dir, None, known));
        (dir, wb)
    };
    let said =
        "+0xc: in console runs the call returned a known value here (0x3 and 0x5). The width \
                is not measured: 1, 2, 4 or 8 bytes fit.";
    let (_dir, mut wb) = laid(known(&[3, 5]));
    let m = wb.layout_model(&closed()).expect("a layout");
    let points: Vec<u64> = layouts::split_points(&m).into_iter().collect();
    assert_eq!(points, [8, 0xc]);
    let findings = |wb: &Workbench| {
        let lines = wb.layout_findings(&closed()).into_iter().map(|i| i.text);
        lines.collect::<Vec<_>>().join("\n")
    };
    assert!(findings(&wb).contains(said), "{}", findings(&wb));
    let shown = wb.session.structure_evidence(&closed()).join("\n");
    assert!(
        shown.contains(said) && shown.contains("call1 of run-a"),
        "{shown}"
    );
    // What the steps owe of the filler: a name at the value, and why it is divided there.
    let owed = |wb: &Workbench| {
        let steps = wb.layout_steps(&closed()).expect("steps").steps;
        let fields = steps.into_iter().filter(|s| s.offset.is_some());
        let said = fields.map(|s| format!("{} {}", s.elements.join(", "), s.why));
        said.collect::<Vec<_>>().join("\n")
    };
    let steps = owed(&wb);
    assert!(
        steps.contains("field name at +0xc") && steps.contains(said),
        "{steps}"
    );
    wb.split(&closed(), 0xc).expect("splits");
    let m = wb.layout_model(&closed()).expect("a layout");
    let types = layouts::type_suggestions(&m, 1);
    let types: Vec<&str> = types.iter().map(|t| t.ty.as_str()).collect();
    assert_eq!(types[..2], ["uint8_t", "int8_t"]);
    assert!(types.contains(&"uint32_t"), "{types:?}");
    let split = m.fields[1]["sources"][0]["fact"].as_str().unwrap_or("");
    assert!(split.contains("a field at a known value"), "{split}");
    // The value's end, which no write shows, is a split because the width fits.
    wb.split(&closed(), 0x10)
        .expect("splits at a width that fits");
    field(&mut wb, 1, "state", "uint32_t");
    assert_eq!(Vec::<&str>::new(), codes(&wb.session));
    let block = wb.structure_block(&closed()).join("\n");
    let words = |t: &str| {
        let t = t.replace("\"\n", " ").replace('"', " ");
        t.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    assert!(words(&block).contains(said), "{block}");
    // The line names the run that returned the values, not every run that gave the size.
    let runs = |of: &str| format!("console run(s) {of}");
    let (a, b) = (
        "run-a (orbsdk abc, firmware 11.00)",
        "run-b (orbsdk def, firmware 11.00)",
    );
    let block = words(&block);
    let (_, after) = block.split_once(said).expect("the value's line");
    let line = after.split("(decision-9)").next().unwrap_or("");
    assert!(line.ends_with(&runs(&format!("{a} "))), "{line}");
    let both = runs(&format!("{a}, {b}"));
    assert!(findings(&wb).contains(&both), "{}", findings(&wb));

    // Bytes named there say the same, though they need no access.
    let ty = |wb: &mut Workbench, ty| {
        let s = &mut wb.session;
        s.set_field(&closed(), 1, Part::Type, ty).expect("typed");
        words(&wb.structure_block(&closed()).join("\n"))
    };
    let named = ty(&mut wb, "uint8_t[4]");
    assert!(named.contains(said), "{named}");

    let (_dir, mut without) = laid(known(&[0]));
    let why = "the only value known here is 0, and 0 proves nothing";
    let refused = without.split(&closed(), 0xc).expect_err("no split");
    assert!(format!("{refused:?}").contains(why), "{refused:?}");
    without.split(&closed(), 8).expect("splits");
    let m = without.layout_model(&closed()).expect("a layout");
    let mut fields = m.fields.clone();
    fields[1] = json!({"offset": 8, "name": "unmeasured8", "type": "uint8_t[4]"});
    fields.push(json!({"offset": 0xc, "name": "state", "type": "uint32_t"}));
    fields.push(json!({"offset": 0x10, "name": "unmeasured16", "type": "uint8_t[8]"}));
    without
        .session
        .replace_fields(&closed(), fields)
        .expect("replaced");
    let faults = without.session.faults();
    let fault = faults
        .iter()
        .find(|f| f.code == "field-not-at-an-access-start");
    assert!(fault.is_some_and(|f| f.message.contains(why)), "{faults:?}");
    assert!(!findings(&without).contains("in console runs"));
    assert!(!owed(&without).contains("field name at +0xc"));
}
