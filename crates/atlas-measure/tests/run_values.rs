// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Numbers a run shows beside what a person at the console did or saw (atl-107.119), read from a
//! program's own lines. The run is invented: no console ran it. Every refusal changes one thing of
//! the run that is accepted first.

use atlas_format::validate::hardware::validate;
use atlas_measure::hardware::{cut_from_raw, ingest, numbers_shown, verify_raw, without_raw};
use serde_json::{json, Value};

const RUN: &str = "2026-02-01-synth-lamps";
const KEY: &str = "libScePad:YndgXqQVV7c:arg1";

const LOG: &str = "\
stamp    commit aaaaaaa   package synth-lamps   title SYNT00002
stamp    firmware 11.008.001 (0x11008001), rc 0x00000000
synth.note  user id -1 is nobody
synth.lamps  round 1, asked for RED: state 0x00000001 wired 1
synth.lamps  round 1, asked for GREEN: state 0x00000000 wired 1
synth.lamps  round 1, asked for BROKEN: state 0x00000001 wired 1
synth.lamps  round 2, asked for RED: state 0x00000001 wired 1
synth.lamps  round 2, asked for GREEN: state 0x00000000 wired 1
synth.doors  first: way 0 speed 7; the person says: it opened to the LEFT
synth.doors  first: way 1 speed 7; the person says: it did not move
synth.doors  first: way 2 speed 7; the person says: it did not move
synth.doors  first: refused; the person says: nothing
";

fn record() -> Value {
    let of = json!({"function": "scePadReadState", "library": "libScePad", "arg": 1,
        "module": "/system/common/lib/libScePad.sprx", "task": "atl-107.119"});
    let with = |more: Value| {
        let mut group = of.clone();
        for (k, v) in more.as_object().unwrap() {
            group[k] = v.clone();
        }
        group
    };
    json!({
        "schema": "orbatlas-hw-run/1", "run": RUN, "log": format!("{RUN}.klog"),
        "firmware": "11.00", "title": "SYNT00002",
        "package": "synth-lamps-SYNT00002-0800-20260201.pkg",
        "harness": {"repository": "none", "branch": "none", "commit": "aaaaaaa",
                    "source": "none: written for the tests"},
        "custody": "Invented for the tests.",
        "raw_capture": null, "mark": "synth.",
        "control": {"repeats": ["red", "green"], "why": "each lamp was asked for twice"},
        "targets": {}, "void": {}, "context": ["note"], "corroboration": [],
        "values": {
            "lamps": with(json!({"offset": 8, "bytes": 4, "way": "returned", "word": "state",
                "lines": {"tag": "lamps", "begin": ["round 1, ", "round 2, "]},
                "person": {"after": "asked for", "until": ":"},
                "seen": {"RED": {"tag": "red", "did": "turned the red lamp on"},
                         "GREEN": {"tag": "green", "did": "turned the green lamp on"},
                         "BROKEN": {"tag": "broken", "did": "turned the broken lamp on"}},
                "left_out": {"BROKEN": "the red lamp came on instead"}})),
            "doors": with(json!({"offset": 12, "bytes": 2, "way": "given", "word": "way",
                "lines": {"tag": "doors", "begin": ["first: "]},
                "person": {"after": "the person says:"},
                "seen": {"it opened to the LEFT": {"tag": "left", "saw": "it opened to the left"},
                         "it did not move": {"tag": "still", "saw": "it did not move"},
                         "nothing": {"tag": "refused", "saw": "nothing"}}})),
        },
    })
}

fn ingested(log: &str, record: &Value) -> Result<Value, String> {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    std::fs::write(dir.join(format!("{RUN}.klog")), log).unwrap();
    std::fs::write(dir.join(format!("{RUN}.json")), record.to_string()).unwrap();
    let external = atlas_testkit::synthetic("hardware/ps4libdoc");
    let files = ingest(&dir, &external)?;
    Ok(serde_json::from_str(&files["libScePad.json"]).expect("JSON"))
}

fn observation<'d>(doc: &'d Value, tag: &str) -> &'d Value {
    let mut all = doc["values"][KEY]["observations"]
        .as_array()
        .unwrap()
        .iter();
    all.find(|o| o["tag"] == tag).expect(tag)
}

#[test]
fn a_run_gives_the_numbers_beside_what_the_person_did_or_saw() {
    let doc = ingested(LOG, &record()).expect("ingests");
    assert_eq!(validate(&doc), vec![]);
    assert_eq!(doc["runs"][RUN]["control"]["passed"], true);
    let red = observation(&doc, "red");
    assert_eq!(
        red,
        &json!({"run": RUN, "tag": "red", "group": "lamps", "offset": 8, "bytes": 4,
            "way": "returned", "word": "state", "person": {"did": "turned the red lamp on"},
            "heard": "RED", "values": ["0x1"], "log_lines": [4, 7]})
    );
    assert_eq!(observation(&doc, "green")["values"], json!(["0x0"]));
    assert_eq!(
        observation(&doc, "broken")["left_out"],
        "the red lamp came on instead"
    );
    let left = observation(&doc, "left");
    assert_eq!(left["person"], json!({"saw": "it opened to the left"}));
    assert!(left.get("why_not").is_none());
    let why = |tag: &str| {
        observation(&doc, tag)["why_not"]
            .as_str()
            .unwrap()
            .to_string()
    };
    assert!(
        why("still").contains("2 different numbers"),
        "{}",
        why("still")
    );
    assert!(why("refused").contains("no line of the run gives a number"));

    // The record that does not leave the third lamp out shows neither of the two.
    let mut all = record();
    all["values"]["lamps"]
        .as_object_mut()
        .unwrap()
        .remove("left_out");
    let doc = ingested(LOG, &all).expect("ingests");
    let why = observation(&doc, "red")["why_not"].as_str().unwrap();
    assert_eq!(why, "0x1 goes with broken too");

    // A control that does not hold takes every number away.
    let other = LOG.replace(
        "round 2, asked for RED: state 0x00000001",
        "round 2, asked for RED: state 0x00000004",
    );
    let doc = ingested(&other, &record()).expect("ingests");
    assert_eq!(doc["runs"][RUN]["control"]["passed"], false);
    assert!(doc.get("values").is_none(), "{doc}");
    let mut once = record();
    once["control"]["repeats"] = json!(["left"]);
    let doc = ingested(LOG, &once).expect("ingests");
    assert_eq!(doc["runs"][RUN]["control"]["passed"], false);

    // The time and the level of the console's log may stand before each line.
    let logged: String = LOG
        .lines()
        .map(|l| format!("08:00:01.000 <118>{l}\n"))
        .collect();
    let doc = ingested(&logged, &record()).expect("ingests");
    assert_eq!(observation(&doc, "red")["values"], json!(["0x1"]));
}

/// A line of a tag that is read, and that no group reads, is a fault of the record until `unread`
/// says why, and then the file says it beside the numbers.
#[test]
fn a_line_that_no_group_reads_is_not_passed_over() {
    let refused = |record: &Value, want: &str| {
        let got = ingested(LOG, record);
        assert!(got.as_ref().is_err_and(|e| e.contains(want)), "{got:?}");
    };
    let mut first = record();
    first["values"]["lamps"]["lines"]["begin"] = json!(["round 1, "]);
    first["control"]["repeats"] = json!(["left"]);
    refused(
        &first,
        "line 7: no group of values reads this line of lamps, and unread.lamps does not say why",
    );
    let with = |unread: Value| {
        let mut r = record();
        r["unread"] = unread;
        r
    };
    refused(
        &with(json!({"lamps": {"round 2, ": "why"}})),
        "unread.lamps: no line that is left begins with \"round 2, \"",
    );
    refused(
        &with(json!({"cats": {"a": "why"}})),
        "unread.cats: no group of values reads that tag",
    );
    let mut none = record();
    none.as_object_mut().unwrap().remove("values");
    none["unread"] = json!({});
    none["context"] = json!(["note", "lamps", "doors"]);
    refused(&none, "unread is of a record with values");

    // A third round that the record names and does not read.
    let log = format!(
        "{LOG}synth.lamps  round 3, asked for RED: state 0x00000004 wired 1\n\
         synth.lamps  round 3, asked for GREEN: state 0x00000000 wired 1\n\
         synth.lamps  round 3 is over\n"
    );
    let unread = json!({"lamps": {"round 3, ": "the lamps were moved", "round 3 is": "no lamp"}});
    assert!(ingested(&log, &record()).is_err_and(|e| e.contains("line 13: no group")));
    let doc = ingested(&log, &with(unread)).expect("ingests");
    assert_eq!(validate(&doc), vec![]);
    assert_eq!(
        doc["values"][KEY]["unread"],
        json!([{"run": RUN, "group": "lamps", "offset": 8, "log_lines": [13],
                "values": ["0x4"], "why": "the lamps were moved"},
               {"run": RUN, "group": "lamps", "offset": 8, "log_lines": [14],
                "values": ["0x0"], "why": "the lamps were moved"}])
    );
    let said = atlas_format::hardware::values::not_counted(&doc);
    assert_eq!(said.len(), 3, "{said:?}");
    assert!(said[0].1.contains("leaves out broken (\"BROKEN\")"));
    assert!(said[0].1.contains("which gave 0x1: the red lamp"));
    assert!(said[1]
        .1
        .contains("does not read line 13, which gave 0x4: the lamps"));
    for (key, v) in [
        ("why", json!(" ")),
        ("log_lines", json!([])),
        ("values", json!(["4"])),
        ("run", json!("nobody")),
        ("extra", json!(1)),
    ] {
        let mut doc = doc.clone();
        doc["values"][KEY]["unread"][0][key] = v;
        let codes: Vec<_> = validate(&doc).into_iter().map(|f| f.code).collect();
        assert_eq!(codes, ["bad-unread"], "{key}");
    }

    // A line that another group reads for another field is named with the number it had.
    let mut wired = record();
    let mut group = wired["values"]["lamps"].clone();
    group["lines"]["begin"] = json!(["round 2, "]);
    group["offset"] = json!(16);
    group["word"] = json!("wired");
    group["seen"] = json!({"RED": {"tag": "wire-red", "did": "turned the red lamp on"},
                           "GREEN": {"tag": "wire-green", "did": "turned the green lamp on"}});
    group.as_object_mut().unwrap().remove("left_out");
    wired["values"]["wires"] = group;
    let doc = ingested(LOG, &wired).expect("ingests");
    assert_eq!(
        doc["values"][KEY]["unread"],
        json!([{"run": RUN, "group": "wires", "offset": 16, "log_lines": [4, 5, 6],
                "values": ["0x1"], "why": "read for lamps"}])
    );
}

/// A line of the field is kept with its number, whatever the record says that it begins with, and
/// whichever group of another field reads it. The control is the record that leaves it out.
#[test]
fn no_key_of_the_record_hides_a_line_of_the_field() {
    let lamps = "/values/lamps";
    let unread = |begin: &str| {
        let mut r = record();
        let log = LOG.replace("round 1, asked for BROKEN", "third, asked for BROKEN");
        let group = r.pointer_mut(lamps).unwrap();
        group["seen"].as_object_mut().unwrap().remove("BROKEN");
        group.as_object_mut().unwrap().remove("left_out");
        r["unread"] = json!({"lamps": {begin: "the red lamp came on instead"}});
        let doc = ingested(&log, &r).expect("ingests");
        assert_eq!(validate(&doc), vec![]);
        doc["values"][KEY]["unread"].clone()
    };
    let broken = json!([{"run": RUN, "group": "lamps", "offset": 8, "log_lines": [6],
        "values": ["0x1"], "why": "the red lamp came on instead"}]);
    for begin in [
        "third, ",
        "third, asked for BROKEN: state 0x0000",
        "third, asked for BROKEN: state 0x00000001 wired 1",
    ] {
        assert_eq!(unread(begin), broken, "{begin}");
    }
    assert!(ingested(LOG, &record()).unwrap()["values"][KEY]
        .get("unread")
        .is_none());

    // The word twice: each number of the line is kept.
    let log = format!("{LOG}synth.lamps  both: state 0x00000001, state 0x00000008, state lit\n");
    let mut r = record();
    r["unread"] = json!({"lamps": {"both: ": "two lamps"}});
    let doc = ingested(&log, &r).expect("ingests");
    assert_eq!(
        doc["values"][KEY]["unread"][0]["values"],
        json!(["0x1", "0x8"])
    );

    // A group of another place that reads the line.
    let mut r = record();
    let log = LOG.replace("round 1, asked for BROKEN", "third, asked for BROKEN");
    let mut decoy = r["values"]["lamps"].clone();
    for part in ["RED", "GREEN"] {
        decoy["seen"].as_object_mut().unwrap().remove(part);
    }
    decoy.as_object_mut().unwrap().remove("left_out");
    decoy["offset"] = json!(64);
    decoy["lines"]["begin"] = json!(["third, asked for BROKEN: state 0x00000001"]);
    decoy["person"] = json!({"after": "wired"});
    decoy["seen"] = json!({"1": {"tag": "third", "did": "nothing"}});
    let group = r.pointer_mut(lamps).unwrap();
    group["seen"].as_object_mut().unwrap().remove("BROKEN");
    group.as_object_mut().unwrap().remove("left_out");
    r["values"]["decoy"] = decoy;
    let doc = ingested(&log, &r).expect("ingests");
    let all = doc["values"][KEY]["unread"].as_array().unwrap();
    let of_lamps: Vec<&Value> = all.iter().filter(|u| u["group"] == "lamps").collect();
    assert_eq!(
        of_lamps,
        [
            &json!({"run": RUN, "group": "lamps", "offset": 8, "log_lines": [6],
            "values": ["0x1"], "why": "read for decoy"})
        ]
    );
}

/// Who reviews a run sees every line that a number rests on and every other that may speak of it,
/// with the log's words: a record can give two things one name, or one thing two, and no rule knows
/// what the words mean.
#[test]
fn the_lines_behind_each_number_are_shown() {
    let shown = |log: &str, record: &Value| {
        ingested(log, record).expect("ingests");
        numbers_shown(record, log).expect("reads")
    };
    let all = shown(LOG, &record());
    let line = |n: usize| format!("  line {n}: {:?}", &LOG.lines().nth(n - 1).unwrap()[13..]);
    let at = |all: &[String], head: &str| {
        let at = all.iter().position(|l| l == head);
        at.unwrap_or_else(|| panic!("{head}: {all:#?}"))
    };
    let red = at(
        &all,
        "red of lamps +0x8: 0x1, did: turned the red lamp on. It rests on:",
    );
    assert_eq!(all[red + 1..red + 3], [line(4), line(7)]);
    let broken = at(
        &all,
        "broken of lamps +0x8, left out: 0x1, did: turned the broken lamp on. It rests on:",
    );
    assert_eq!(all[broken + 1], line(6));
    at(
        &all,
        "refused of doors +0xc: no number, saw: nothing. It rests on:",
    );
    // Nothing else of the log has a group's word.
    assert!(!all.iter().any(|l| l.contains("no group")), "{all:#?}");

    // Two things under one name: what the lines begin with takes the name of the lamp away.
    let mut one = record();
    one["values"]["lamps"] = json!({"function": "scePadReadState", "library": "libScePad",
        "arg": 1, "module": "/system/common/lib/libScePad.sprx", "task": "atl-107.119",
        "offset": 8, "bytes": 4, "way": "returned", "word": "state",
        "lines": {"tag": "lamps", "begin": ["round 1, asked for RED", "round 2, asked for RED",
            "round 1, asked for BROKEN", "round 1, asked for GREEN", "round 2, asked for GREEN"]},
        "person": {"after": "state", "until": " wired"},
        "seen": {"0x00000001": {"tag": "red", "did": "turned the red lamp on"},
                 "0x00000000": {"tag": "green", "did": "turned the green lamp on"}}});
    let all = shown(LOG, &one);
    let red = at(
        &all,
        "red of lamps +0x8: 0x1, did: turned the red lamp on. It rests on:",
    );
    assert_eq!(all[red + 1..red + 4], [line(4), line(6), line(7)]);
    let without = LOG.replace("asked for BROKEN", "asked for RED");
    let all = shown(&without, &{
        let mut r = one.clone();
        let begin = r["values"]["lamps"]["lines"]["begin"]
            .as_array_mut()
            .unwrap();
        begin.retain(|b| b != "round 1, asked for BROKEN");
        r
    });
    assert!(!all.iter().any(|l| l.contains("BROKEN")), "{all:#?}");

    // A line outside the tags that are read, and one that the record does not read.
    let log = format!(
        "{LOG}synth.note  RED again: state 0x00000004\n\
         synth.note  the state is not known\n\
         synth.lamps  over\n"
    );
    let mut r = record();
    r["unread"] = json!({"lamps": {"over": "no lamp"}});
    let all = shown(&log, &r);
    for want in [
        "line 13 of note is read by no group and has state 0x4: \"RED again: state 0x00000004\"",
        "line 14 of note is read by no group and has state no number: \"the state is not known\"",
        "line 15 of lamps is read by no group: \"over\"",
    ] {
        at(&all, want);
    }
    assert!(!all.iter().any(|l| l.contains("nobody")), "{all:#?}");

    let mut none = record();
    none.as_object_mut().unwrap().remove("values");
    assert_eq!(numbers_shown(&none, LOG), Ok(vec![]));
}

/// The record that makes a group of each round over the one field.
fn by_round() -> Value {
    let mut r = record();
    let lamps = r["values"]["lamps"].take();
    let round = |n: u32, seen: Value| {
        let mut g = lamps.clone();
        g["lines"]["begin"] = json!([format!("round {n}, ")]);
        g["seen"] = seen;
        g
    };
    let mut second = round(
        2,
        json!({"RED": {"tag": "red2", "did": "turned the red lamp on"},
               "GREEN": {"tag": "green2", "did": "turned the green lamp on"}}),
    );
    second.as_object_mut().unwrap().remove("left_out");
    let first = round(1, lamps["seen"].clone());
    let values = r["values"].as_object_mut().unwrap();
    values.remove("lamps");
    values.insert("first".into(), first);
    values.insert("second".into(), second);
    r["control"]["repeats"] = json!(["left"]);
    r
}

/// Two groups over one field, and two runs over it, hide no contradiction.
#[test]
fn the_numbers_are_compared_over_the_field() {
    let twice = |log: &str| {
        // The control is a door that opened twice the same way.
        let log = log.replace(
            "synth.doors  first: way 1",
            "synth.doors  first: way 0 speed 7; the person says: it opened to the LEFT\n\
             synth.doors  first: way 1",
        );
        ingested(&log, &by_round()).expect("ingests")
    };
    let why = |doc: &Value, tag: &str| {
        observation(doc, tag)["why_not"]
            .as_str()
            .map(str::to_string)
    };
    let doc = twice(LOG);
    assert_eq!(validate(&doc), vec![]);
    assert!(doc["values"][KEY].get("unread").is_none(), "{doc}");
    for tag in ["red", "red2", "green", "green2"] {
        assert_eq!(why(&doc, tag), None);
    }
    // The second round gives the red lamp another number.
    let red = "round 2, asked for RED: state 0x0000000";
    let doc = twice(&LOG.replace(&format!("{red}1"), &format!("{red}4")));
    assert_eq!(validate(&doc), vec![]);
    assert_eq!(why(&doc, "red").unwrap(), "the same thing gave 0x4 in red2");
    assert_eq!(why(&doc, "red2").unwrap(), "the same thing gave 0x1 in red");
    assert_eq!(why(&doc, "green"), None);
    // And the green lamp's number to the red one.
    let doc = twice(&LOG.replace(&format!("{red}1"), &format!("{red}0")));
    assert!(why(&doc, "green").unwrap().contains("red2"));

    // Another run of the field.
    let other = "2026-02-02-synth-lamps";
    let both = |second: &str| {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let mut again = record();
        again["run"] = json!(other);
        again["log"] = json!(format!("{other}.klog"));
        for (run, log, record) in [(RUN, LOG, record()), (other, second, again)] {
            std::fs::write(dir.join(format!("{run}.klog")), log).unwrap();
            std::fs::write(dir.join(format!("{run}.json")), record.to_string()).unwrap();
        }
        let files = ingest(&dir, &atlas_testkit::synthetic("hardware/ps4libdoc")).unwrap();
        serde_json::from_str::<Value>(&files["libScePad.json"]).unwrap()
    };
    let doc = both(LOG);
    assert_eq!(validate(&doc), vec![]);
    assert_eq!(why(&doc, "red"), None);
    let red = "asked for RED: state 0x0000000";
    let doc = both(&LOG.replace(&format!("{red}1"), &format!("{red}4")));
    assert_eq!(validate(&doc), vec![]);
    assert_eq!(
        why(&doc, "red").unwrap(),
        format!("the same thing gave 0x4 in red of run {other}")
    );
}

/// Nothing holds the klog to what the console printed, and `ingest-klog` says which runs those are.
#[test]
fn a_run_with_a_mark_may_name_no_raw_capture() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let write = |record: &Value| {
        std::fs::write(dir.join(format!("{RUN}.klog")), LOG).unwrap();
        std::fs::write(dir.join(format!("{RUN}.json")), record.to_string()).unwrap();
    };
    write(&record());
    assert_eq!(without_raw(&dir), Ok(vec![RUN.to_string()]));
    assert!(verify_raw(&dir, &dir).is_ok());
    let mut unmarked = record();
    unmarked.as_object_mut().unwrap().remove("mark");
    write(&unmarked);
    assert_eq!(without_raw(&dir), Ok(vec![]));
    assert!(verify_raw(&dir, &dir).is_err());
}

/// Such a klog is held to its capture: the lines with the mark and the stamp, without what the
/// recorder and the console put before each (atl-107.119).
#[test]
fn a_run_with_a_mark_is_held_to_its_raw_capture() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let store = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    // Line 1 of the capture is another run's. Every second line is of something else.
    let taken = |log: &str| {
        let mut raw = "07:59:59 <118>synth.lamps  an earlier run\n".to_string();
        for l in log.lines() {
            raw += &format!("08:00:01 <118>{l}\n08:00:02 <6>other: synth.lamps  not its own\n");
        }
        raw + "08:00:03 <118>synth.lamps  a later run\n"
    };
    let held = |raw: &str, log: &str| {
        let mut r = record();
        r["raw_capture"] = json!({"file": "raw.log", "lines": [2, raw.lines().count() - 1],
            "sha256": atlas_shared::sha256(raw.as_bytes())});
        std::fs::write(store.join("raw.log"), raw).unwrap();
        std::fs::write(dir.join(format!("{RUN}.klog")), log).unwrap();
        std::fs::write(dir.join(format!("{RUN}.json")), r.to_string()).unwrap();
        verify_raw(&dir, &store)
    };
    let klog = || std::fs::read_to_string(dir.join(format!("{RUN}.klog"))).unwrap();
    let refused = |raw: &str, log: &str| {
        let got = held(raw, log);
        let want = "filtered to \"synth.\", without the recorder's time and the klog's tag,";
        assert!(
            got.as_ref().is_err_and(|e| e.contains(want)),
            "{got:?}\n{log}"
        );
    };
    let raw = taken(LOG);
    assert_eq!(held(&raw, LOG), Ok(1));
    assert_eq!(without_raw(&dir), Ok(vec![]));
    // The time to the millisecond is the recorder's too.
    assert_eq!(held(&raw.replace("08:00:01 ", "08:00:01.000 "), LOG), Ok(1));
    // And the cut writes what it is held to.
    std::fs::write(dir.join(format!("{RUN}.klog")), "").unwrap();
    assert_eq!(cut_from_raw(&dir, &store), Ok(1));
    assert_eq!(klog(), LOG);

    // A changed character, a line left out, and one the program did not print.
    refused(&raw, &LOG.replacen("wired 1", "wired 2", 1));
    let first = "synth.lamps  round 1, asked for RED: state 0x00000001 wired 1\n";
    refused(&raw, &LOG.replace(first, ""));
    refused(&raw, &format!("{LOG}synth.note  more\n"));
    // A line with the mark, or a stamp, that the klog lacks.
    let note = "synth.note  user id -1 is nobody\n";
    for lost in ["synth.note  lost\n", "stamp    lost\n"] {
        let more = LOG.replace(note, &format!("{note}{lost}"));
        refused(&taken(&more), LOG);
        assert_eq!(held(&taken(&more), &more), Ok(1));
    }
    // Nothing behind the klog's tag is dropped, whatever it looks like.
    let twice = LOG.replace(note, "synth.note  08:00:01 <118>synth.note  two\n");
    assert_eq!(held(&taken(&twice), &twice), Ok(1));
    refused(&taken(&twice), &twice.replace("08:00:01 <118>", ""));
    // A line with the mark behind something else is no line of the klog, and not passed over.
    for before in ["", "08:00:01  ", "8:00:01 ", "08:00:01 <118>other ", "x "] {
        let odd = raw.replacen(
            "08:00:01 <118>synth.note",
            &format!("{before}<118>synth.note"),
            1,
        );
        assert_ne!(odd, raw);
        refused(&odd, LOG);
        refused(&odd, &LOG.replace(note, ""));
    }

    // A user id is masked in the cut, so a klog that has it is refused, by the capture and by
    // the ingest. The id is invented.
    let with_id = LOG.replace("user id -1", "user id 1234567");
    refused(&taken(&with_id), &with_id);
    assert!(ingested(&with_id, &record()).is_err_and(|e| e.contains("user id")));
    let masked = LOG.replace("user id -1", "user id <user>");
    assert_eq!(held(&taken(&with_id), &masked), Ok(1));
    assert!(ingested(&masked, &record()).is_ok());
}

#[test]
fn a_record_that_does_not_say_what_its_log_holds_is_refused() {
    assert!(ingested(LOG, &record()).is_ok());
    let refused = |log: &str, record: &Value, want: &str| {
        let got = ingested(log, record);
        assert!(
            got.as_ref().is_err_and(|e| e.contains(want)),
            "{want}: {got:?}"
        );
    };
    let with = |at: &str, v: Value| {
        let mut r = record();
        *r.pointer_mut(at).unwrap_or_else(|| panic!("{at}")) = v;
        r
    };
    let lamps = "/values/lamps";
    let set = |key: &str, v: Value| {
        let mut r = record();
        r["values"]["lamps"][key] = v;
        r
    };
    // The log says what the record does not, and the other way about.
    let more = format!("{LOG}synth.lamps  round 2, asked for BLUE: state 0x00000008 wired 1\n");
    refused(&more, &record(), "\"BLUE\" as the person's part");
    let mut blue = record();
    blue["values"]["lamps"]["seen"]["BLUE"] = json!({"tag": "blue", "did": "turned blue on"});
    refused(LOG, &blue, "no line has \"BLUE\"");
    assert!(ingested(&more, &blue).is_ok());
    refused(
        LOG,
        &set("left_out", json!({"BLUE": "why"})),
        "no line has \"BLUE\"",
    );
    refused(
        LOG,
        &set(
            "lines",
            json!({"tag": "lamps", "begin": ["round 1, ", "round 2, ", "round 3, "]}),
        ),
        "no line of lamps begins with \"round 3, \"",
    );
    refused(
        &LOG.replace(
            "state 0x00000001 wired 1\nsynth.lamps  round 1, asked for GREEN",
            "state lit wired 1\nsynth.lamps  round 1, asked for GREEN",
        ),
        &record(),
        "no number of 4 byte(s) after \"state\"",
    );
    refused(
        &LOG.replace("state 0x00000000", "state 0x100000000"),
        &record(),
        "no number of 4 byte(s)",
    );
    refused(
        &LOG.replace("the person says: nothing", "no answer"),
        &record(),
        "nothing of the person's stands after",
    );
    // What an entry of the record has to be.
    refused(LOG, &set("bytes", json!(3)), ".bytes is 1, 2, 4 or 8");
    refused(LOG, &set("way", json!("guessed")), ".way is");
    refused(LOG, &set("colour", json!("red")), "colour");
    refused(
        LOG,
        &set("function", json!("scePadNoSuch")),
        "is not an export of libScePad",
    );
    let red = format!("{lamps}/seen/RED");
    refused(
        LOG,
        &with(&red, json!({"tag": "red"})),
        "says what the person did, or what they saw",
    );
    refused(
        LOG,
        &with(&red, json!({"tag": "left", "did": "it"})),
        "is another's too",
    );
    refused(
        LOG,
        &with("/control/repeats", json!(["blue"])),
        "no observation is tagged blue",
    );
    refused(
        LOG,
        &with("/control/repeats", json!(["broken"])),
        "control.repeats: the record leaves broken out",
    );
    refused(
        LOG,
        &with("/control/repeats", json!([])),
        "control.repeats lists",
    );
    // The mark, and the lines it allows.
    refused(LOG, &with("/mark", json!("other.")), "not a other. line");
    refused(
        LOG,
        &with("/mark", json!("sce.")),
        "mark is a word and a full stop",
    );
    refused(
        LOG,
        &with("/targets", json!({"lamps": {}})),
        "it has no targets",
    );
    refused(
        &format!("{LOG}synth.note  0000: 01 00 00 00\n"),
        &record(),
        "holds text, and no dump or extent",
    );
    refused(
        &format!("{LOG}synth.note  user id 1234567\n"),
        &record(),
        "user id",
    );
    refused(&format!("{LOG}synth.cats  7\n"), &record(), "cats");
}

/// The validator computes what each observation shows again, and refuses what an ingest never writes.
#[test]
fn the_validator_holds_each_observation() {
    let doc = ingested(LOG, &record()).expect("ingests");
    assert_eq!(validate(&doc), vec![]);
    let codes = |edit: &dyn Fn(&mut Value)| -> Vec<String> {
        let mut doc = doc.clone();
        edit(&mut doc);
        validate(&doc).iter().map(|f| f.code.to_string()).collect()
    };
    let of = |doc: &mut Value, tag: &str, key: &str, v: Value| {
        let all = doc["values"][KEY]["observations"].as_array_mut().unwrap();
        all.iter_mut().find(|o| o["tag"] == tag).expect("there")[key] = v;
    };
    let has = |edit: &dyn Fn(&mut Value), code: &str| {
        let got = codes(edit);
        assert!(got.iter().any(|c| c == code), "{code}: {got:?}");
    };
    has(
        &|d| of(d, "green", "values", json!(["0x1"])),
        "value-disagrees-with-observations",
    );
    has(
        &|d| of(d, "broken", "left_out", Value::Null),
        "bad-value-observation",
    );
    has(
        &|d| of(d, "still", "why_not", json!("")),
        "value-disagrees-with-observations",
    );
    has(
        &|d| of(d, "red", "values", json!(["1"])),
        "bad-value-observation",
    );
    has(
        &|d| of(d, "red", "values", json!(["0x100000000"])),
        "bad-value-observation",
    );
    has(
        &|d| of(d, "red", "values", json!(["0x1", "0x1"])),
        "bad-value-observation",
    );
    has(
        &|d| of(d, "red", "bytes", json!(3)),
        "bad-value-observation",
    );
    has(
        &|d| of(d, "red", "person", json!({"did": " "})),
        "bad-value-observation",
    );
    has(
        &|d| of(d, "red", "log_lines", json!([])),
        "bad-value-observation",
    );
    has(
        &|d| of(d, "red", "extra", json!(1)),
        "bad-value-observation",
    );
    has(&|d| of(d, "red", "tag", json!("green")), "tag-twice");
    has(
        &|d| of(d, "red", "run", json!("nobody")),
        "from-a-failed-control",
    );
    has(
        &|d| d["runs"][RUN]["control"]["passed"] = json!(false),
        "from-a-failed-control",
    );
    has(&|d| d["values"][KEY]["extra"] = json!(1), "unknown-key");
    has(
        &|d| d["values"][KEY]["observations"] = json!([]),
        "no-observations",
    );
}

/// A group of the same field that reads a line by another word compares another number, so the
/// line's own number is told beside the field's. The control reads the line by the field's word.
#[test]
fn a_line_read_by_another_word_is_told() {
    let log = LOG.replace(
        "round 1, asked for BROKEN: state 0x00000001 wired 1",
        "third, asked for BROKEN: state 0x00000001 wired 7",
    );
    let unread = |word: &str| {
        let mut r = record();
        let mut other = r["values"]["lamps"].clone();
        other["word"] = json!(word);
        other["lines"]["begin"] = json!(["third, "]);
        other["person"] = json!({"after": "wired"});
        other["seen"] = json!({"7": {"tag": "third", "did": "turned the third lamp on"}});
        other.as_object_mut().unwrap().remove("left_out");
        let lamps = &mut r["values"]["lamps"];
        lamps["seen"].as_object_mut().unwrap().remove("BROKEN");
        lamps.as_object_mut().unwrap().remove("left_out");
        r["values"]["other"] = other;
        let doc = ingested(&log, &r).expect("ingests");
        assert_eq!(validate(&doc), vec![]);
        let all = doc["values"][KEY]["unread"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let mut of_lamps = all
            .into_iter()
            .filter(|u| u["group"] == "lamps" && u["log_lines"] == json!([6]));
        of_lamps.next()
    };
    let told = unread("wired").expect("told");
    assert_eq!(told["values"], json!(["0x1"]));
    assert_eq!(told["why"], "read for other");
    assert_eq!(unread("state"), None);
}
