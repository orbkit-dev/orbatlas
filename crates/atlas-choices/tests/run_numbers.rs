// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A constant's number by a console's run (atl-107.119), over an invented run. Each refusal takes
//! one thing away from the choice that passes.

use atlas_choices::names::{HeaderMember, HeaderMembers};
use atlas_choices::run_numbers::{describe, describe_published, faults, left_out, SHOWS_NO_NUMBER};
use atlas_format::hardware::values::{judge, Observation, Person, Unread, Way};
use serde_json::{json, Map, Value};

struct NoHeaders;

impl HeaderMembers for NoHeaders {
    fn member(&self, _: &str, _: &str) -> Result<HeaderMember, String> {
        Err("no header in this synthetic fixture".into())
    }
}

const FUNCTION: &str = "sceSynthReadLamps";

fn key() -> String {
    format!("libSceSynth:{}:arg1", atlas_shared::nid(FUNCTION))
}

fn seen(tag: &str, values: &[&str], left_out: bool) -> Observation {
    Observation {
        run: "synth-a".into(),
        tag: tag.into(),
        group: "lamps".into(),
        offset: 8,
        bytes: 4,
        way: Way::Returned,
        word: "state".into(),
        person: Person::Did(format!("turned the {tag} lamp on")),
        heard: tag.to_uppercase(),
        values: values.iter().map(|v| v.to_string()).collect(),
        log_lines: vec![1],
        left_out: left_out.then(|| "the lamp is broken".into()),
        why_not: None,
    }
}

fn hardware() -> Value {
    let mut all = vec![
        seen("red", &["0x0"], false),
        seen("green", &["0xffffffff"], false),
        seen("blue", &["0x2", "0x3"], false),
        seen("dark", &[], false),
        seen("broken", &["0x7"], true),
    ];
    judge(&mut all);
    json!({"runs": {"synth-a": {"control": {"passed": true}}},
           "values": {key(): {"observations": all}}})
}

/// A set with one value by observation `tag`, the type of the field at `offset`.
fn names(value: i64, (run, tag): (&str, &str), offset: u64, ty: &str) -> Map<String, Value> {
    let names = json!({
        "constants": [
            {"set": "SceSynthLamp", "kind": "enum", "base": "int32_t", "values": [
                {"value": value, "name": "SCE_SYNTH_LAMP", "sources": [{"for": ["value"],
                 "kind": "model-run", "model": "synthetic/model", "run": run, "tag": tag}]}]},
            {"set": "SceSynthDoor", "kind": "enum", "base": "int32_t", "values": []}],
        "structures": [{"structure": "SceSynthLamps", "measured": key(), "fields": [
            {"offset": 0, "name": "unmeasured0", "type": "uint8_t[8]"},
            {"offset": offset, "name": "state", "type": ty}]}],
    });
    names.as_object().unwrap().clone()
}

#[test]
fn a_number_is_held_to_the_observation_it_cites() {
    let hardware = hardware();
    let said = |names: &Map<String, Value>, hardware: Option<&Value>| {
        let found = faults(names, hardware);
        assert!(found.iter().all(|(at, code, _)| {
            at == "constants[0].values[0].sources" && *code == SHOWS_NO_NUMBER
        }));
        found.into_iter().map(|(_, _, why)| why).collect::<String>()
    };
    let by = |value, run, tag| {
        said(
            &names(value, (run, tag), 8, "SceSynthLamp"),
            Some(&hardware),
        )
    };
    assert_eq!(by(0, "synth-a", "red"), "");
    assert_eq!(by(-1, "synth-a", "green"), "");
    for (value, run, tag, why) in [
        (1, "synth-a", "red", "shows 0x0, and the value is"),
        (0, "synth-a", "green", "shows 0xffffffff"),
        (0, "synth-b", "red", "synth-b is no run of this library"),
        (
            0,
            "synth-a",
            "white",
            "it has blue, broken, dark, green, red",
        ),
        (2, "synth-a", "blue", "2 different numbers"),
        (0, "synth-a", "dark", "no line of the run gives a number"),
        (7, "synth-a", "broken", "the lamp is broken"),
    ] {
        let got = by(value, run, tag);
        assert!(got.contains(why), "{tag}: {got}");
    }
    let good = names(0, ("synth-a", "red"), 8, "SceSynthLamp");
    let none = said(&good, None);
    assert!(none.contains("which has none"), "{none}");

    // The number is one of the field the set is of.
    for (offset, ty) in [(12, "SceSynthLamp"), (8, "SceSynthDoor"), (8, "int32_t")] {
        let got = said(&names(0, ("synth-a", "red"), offset, ty), Some(&hardware));
        assert!(
            got.contains("no field there has SceSynthLamp as its type"),
            "{got}"
        );
    }
    let with = |edit: &dyn Fn(&mut Map<String, Value>)| {
        let mut names = good.clone();
        edit(&mut names);
        said(&names, Some(&hardware))
    };
    let elsewhere = |names: &mut Map<String, Value>| {
        names["structures"][0]["measured"] = json!("libSceSynth:AAAAAAAAAAA:arg1");
    };
    assert!(with(&elsewhere).contains("no field there has"));
    // A structure measured elsewhere that the parameter points to is the run's too.
    let pointed = |ty: &str| {
        with(&|names| {
            elsewhere(names);
            names.insert(
                "functions".into(),
                json!([{"function": FUNCTION, "params": [
                    {"name": "handle", "type": "int32_t"}, {"name": "lamps", "type": ty}]}]),
            );
        })
    };
    assert_eq!(pointed("SceSynthLamps *"), "");
    assert_eq!(pointed("const SceSynthLamps *"), "");
    assert!(pointed("SceSynthDoors *").contains("no field there has"));
}

/// The header is written from the measurement with the runs laid over it, and no hardware file
/// beside it: the same number is held there. The control is a measurement without them.
#[test]
fn a_number_is_held_to_the_runs_laid_over_a_measurement() {
    let good = names(0, ("synth-a", "red"), 8, "SceSynthLamp");
    let measured = json!({"library": "libSceSynth", "functions": {}, "structures": {}});
    let held = |measured: &Value, names: &Map<String, Value>| {
        let found = atlas_choices::names::check_all(names, Some(measured), None, &[], &NoHeaders);
        found.iter().any(|f| f.code == SHOWS_NO_NUMBER)
    };
    let laid = atlas_choices::measured::hardware_overlay(Some(&measured), Some(&hardware()));
    assert!(!held(&laid, &good));
    assert!(held(
        &laid,
        &names(1, ("synth-a", "red"), 8, "SceSynthLamp")
    ));
    assert!(held(&measured, &good));
}

/// The number is one of the field: at its width, and where the run saw more bytes, those are 0.
#[test]
fn a_number_is_held_at_the_width_of_the_field() {
    let over = |bytes: u64, values: [&str; 2], base: Option<&str>, value: i64| {
        let mut all = vec![
            seen("red", &values[..1], false),
            seen("green", &values[1..], false),
        ];
        all.iter_mut().for_each(|o| o.bytes = bytes);
        judge(&mut all);
        let hardware = json!({"runs": {"synth-a": {"control": {"passed": true}}},
                              "values": {key(): {"observations": all}}});
        let mut names = names(value, ("synth-a", "red"), 8, "SceSynthLamp");
        let set = names["constants"][0].as_object_mut().unwrap();
        match base {
            Some(base) => set.insert("base".into(), json!(base)),
            None => set.remove("base"),
        };
        let found = faults(&names, Some(&hardware));
        found.into_iter().map(|(_, _, why)| why).collect::<String>()
    };
    let eight = Some("uint8_t");
    assert_eq!(over(4, ["0x2", "0x1"], eight, 2), "");
    assert_eq!(over(1, ["0x2", "0x1"], eight, 2), "");
    assert!(over(4, ["0x2", "0x1"], eight, 0x102).contains("shows 0x2, and the value is 258"));
    let got = over(4, ["0x102", "0x1"], eight, 2);
    assert!(got.contains("does not fit in the field's 1"), "{got}");
    let got = over(1, ["0x2", "0x1"], Some("uint32_t"), 2);
    assert!(got.contains("a part of the field's 4"), "{got}");
    let got = over(4, ["0x2", "0x1"], None, 2);
    assert!(got.contains("is not known here"), "{got}");
}

/// What the record leaves out of the field is in every text about a number of it, and no words of
/// the log in the published one. The control is a run that leaves nothing out.
#[test]
fn what_a_run_leaves_out_is_said() {
    let mut all = vec![
        seen("red", &["0x0"], false),
        seen("green", &["0xffffffff"], false),
        seen("broken", &["0x0"], true),
    ];
    let over = |all: &mut Vec<Observation>| {
        judge(all);
        json!({"runs": {"synth-a": {"control": {"passed": true}}},
               "values": {key(): {"observations": all}}})
    };
    let names = names(0, ("synth-a", "red"), 8, "SceSynthLamp");
    let source = &names["constants"][0]["values"][0]["sources"][0];
    let hardware = over(&mut all);
    assert_eq!(faults(&names, Some(&hardware)), vec![]);
    let broken = "the record of run synth-a leaves out broken (\"BROKEN\" in the log), \
                  which gave 0x0, the same number: the lamp is broken";
    let said = describe(source, Some(&hardware));
    assert!(
        said.contains("the person turned the red lamp on (\"RED\" in the log)"),
        "{said}"
    );
    assert!(said.ends_with(broken), "{said}");
    let published = describe_published(source, Some(&hardware));
    assert!(
        published.ends_with("; the run also gave 0x0 for broken, which its record does not count"),
        "{published}"
    );
    assert!(!published.contains("BROKEN"));
    assert_eq!(
        left_out(&names, Some(&hardware)),
        [(
            "SceSynthLamp".to_string(),
            "SceSynthLamp: the record of run synth-a leaves out broken (\"BROKEN\" in the log), \
             which gave 0x0, the number of SCE_SYNTH_LAMP: the lamp is broken"
                .to_string()
        )]
    );
    // At the value of another number the header does not say it, and the evidence does.
    let mut other = source.clone();
    other["tag"] = json!("green");
    let said = describe_published(&other, Some(&hardware));
    assert!(!said.contains("broken") && !said.contains("also"), "{said}");
    let said = describe(&other, Some(&hardware));
    assert!(
        said.ends_with("which gave 0x0: the lamp is broken"),
        "{said}"
    );
    // Of another field it is nothing to this number, and neither is a run that leaves nothing out.
    let mut elsewhere = all.clone();
    elsewhere[2].offset = 12;
    let mut none = all[..2].to_vec();
    for hardware in [over(&mut elsewhere), over(&mut none)] {
        assert!(!describe(source, Some(&hardware)).contains("leaves out"));
        assert!(!describe_published(source, Some(&hardware)).contains("also"));
        assert!(left_out(&names, Some(&hardware)).is_empty());
    }
    assert_eq!(
        describe(source, None),
        atlas_choices::names::describe_source(source)
    );
}

/// A line that the record does not read is told where one that it leaves out is, whichever key of
/// the record it stands under. The controls are another field's lines, and none.
#[test]
fn what_a_run_does_not_read_is_said() {
    let unread = |run: &str, offset: u64, lines: &[u64], values: &[&str], why: &str| Unread {
        run: run.into(),
        group: "lamps".into(),
        offset,
        log_lines: lines.to_vec(),
        values: values.iter().map(|v| v.to_string()).collect(),
        why: why.into(),
    };
    let over = |unread: &[Unread]| {
        let mut hardware = hardware();
        hardware["values"][key()]["unread"] = json!(unread);
        hardware
    };
    let names = names(0, ("synth-a", "red"), 8, "SceSynthLamp");
    let source = &names["constants"][0]["values"][0]["sources"][0];
    let hardware = over(&[
        unread("synth-a", 8, &[6], &["0x0"], "the lamp is broken"),
        unread("synth-a", 8, &[6, 7], &["0x0"], "read for doors"),
        unread("synth-a", 8, &[9], &["0x4"], "the lamps were moved"),
        unread("synth-a", 8, &[10, 11], &[], "two lamps at once"),
        unread("synth-b", 8, &[6], &["0x0"], "another day"),
        unread("synth-a", 12, &[12], &["0x0"], "another field"),
    ]);
    assert_eq!(faults(&names, Some(&hardware)), vec![]);
    let record = "the record of run synth-a does not compare";
    let lines: Vec<String> = left_out(&names, Some(&hardware))
        .into_iter()
        .map(|(_, line)| line)
        .collect();
    let red = "which gave 0x0, the number of SCE_SYNTH_LAMP";
    assert_eq!(
        lines[1..],
        [
            format!("SceSynthLamp: {record} line 6 of its log, {red}: the lamp is broken"),
            format!("SceSynthLamp: {record} lines 6, 7 of its log, {red}: read for doors"),
            format!(
                "SceSynthLamp: {record} line 9 of its log, which gave 0x4: the lamps were moved"
            ),
            format!(
                "SceSynthLamp: {record} lines 10, 11 of its log, which gave no number: two lamps \
                 at once"
            ),
            format!(
                "SceSynthLamp: the record of run synth-b does not compare line 6 of its log, \
                 {red}: another day"
            ),
        ]
    );
    let said = describe(source, Some(&hardware));
    for want in [
        format!("{record} line 6 of its log, which gave 0x0, the same number: the lamp is broken"),
        format!("{record} lines 10, 11 of its log, which gave no number: two lamps at once"),
        "; 1 line that the record does not compare gave 0x4".into(),
    ] {
        assert!(said.contains(&want), "{said}");
    }
    assert!(!said.contains("another field"), "{said}");
    let published = describe_published(source, Some(&hardware));
    assert!(
        published.ends_with(
            "; the run also gave 0x0 in 2 lines, which its record does not count; the run names \
             the field in 2 lines without a number that can be read, which its record does not \
             count; run synth-b also gave 0x0 in 1 line, which its record does not count"
        ),
        "{published}"
    );
    // Beside what is left out, in one sentence.
    let mut both = over(&[unread("synth-a", 8, &[6], &["0x0"], "moved")]);
    let mut all = vec![
        seen("red", &["0x0"], false),
        seen("green", &["0x1"], false),
        seen("broken", &["0x0"], true),
    ];
    judge(&mut all);
    both["values"][key()]["observations"] = json!(all);
    assert!(describe_published(source, Some(&both)).ends_with(
        "; the run also gave 0x0 for broken and in 1 line, which its record does not count"
    ));
    for hardware in [
        over(&[]),
        over(&[unread("synth-a", 12, &[12], &["0x0"], "another field")]),
    ] {
        assert!(!describe(source, Some(&hardware)).contains("does not compare"));
        assert!(!describe_published(source, Some(&hardware)).contains("also"));
        assert_eq!(left_out(&names, Some(&hardware)).len(), 1);
    }
}
