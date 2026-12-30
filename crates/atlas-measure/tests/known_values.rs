// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What a run's record says was known of a dump without reading it (atl-107.94,
//! docs/hardware-schema.md "Known values"): where each form of a source is held to what it names,
//! and what the values show of the fields. The runs are written here, every value of them invented;
//! each rule's control is the same run with what the rule rests on taken away.

use std::path::{Path, PathBuf};

use atlas_format::validate::hardware::validate;
use atlas_measure::hardware::{ingest, verify_images};
use serde_json::{json, Map, Value};

const RUN: &str = "2026-01-20-synth-k";
const INFO: &str = "libkernel:G-MYv5erXaU:arg1";
/// The bytes the dumps of every structure here hold.
const SIZE: usize = 0x40;

/// A run of sceKernelGetAppInfo (tags `a`, `b`) and scePadReadState (`state`), as it is written.
struct Run {
    /// Tag → what the call left in its buffer.
    dumps: Vec<(&'static str, Vec<u8>)>,
    /// Lines printed before every call, and after the last one.
    before: Vec<String>,
    after: Vec<String>,
    corroboration: Vec<Value>,
    expected: Vec<Value>,
    void: Map<String, Value>,
    control: bool,
    /// A tag of whose calls one alone was seen to write a byte.
    seen_once: Option<&'static str>,
}

/// `values` at their offsets, the rest 0.
fn bytes(values: &[(usize, &[u8])]) -> Vec<u8> {
    let mut out = vec![0; SIZE];
    for (at, value) in values {
        out[*at..at + value.len()].copy_from_slice(value);
    }
    out
}

fn hex(bytes: &[u8]) -> String {
    atlas_format::hardware::hex_string(bytes)
}

impl Run {
    fn new(dumps: Vec<(&'static str, Vec<u8>)>) -> Run {
        Run {
            dumps,
            before: Vec::new(),
            after: Vec::new(),
            corroboration: Vec::new(),
            expected: Vec::new(),
            void: Map::new(),
            control: true,
            seen_once: None,
        }
    }

    /// With `source` for the value `bytes` at `offset` of `tag`.
    fn from(mut self, tag: &str, offset: usize, bytes: &[u8], source: Value) -> Run {
        self.corroboration.push(json!({
            "tag": tag, "offset": offset, "bytes": hex(bytes), "reads_as": "a test",
            "matches": "a test", "source": source,
        }));
        self
    }

    /// With each value quoted from the capture.
    fn quoted(self, tag: &str, offset: usize, bytes: &[u8], text: &str) -> Run {
        self.from(tag, offset, bytes, json!({"raw_line": 1, "text": text}))
    }

    fn klog(&self) -> String {
        let line = |tag: &str, text: &str| format!("08:00:01.000 <118>sce.{tag}  {text}\n");
        let wrote = |tag: &str, n: usize| {
            let text = format!(
                "rc 0/0, wrote [0, {n}) = {n} bytes; 0 hole(s) totalling 0 bytes; {} byte(s) in \
                 the 0xAA run only, 0 in the 0x55 run only ",
                u8::from(self.seen_once == Some(tag))
            );
            line(tag, &text)
        };
        let mut out = wrote("users", if self.control { 16 } else { 12 });
        let mut users = vec![0xff; if self.control { 16 } else { 12 }];
        users.resize(32, 0xaa);
        out += &line("users", &format!("0000: {}", hex(&users)));
        for text in &self.before {
            out += &line("note", text);
        }
        for (tag, dump) in &self.dumps {
            out += &wrote(tag, dump.len());
            if self.seen_once == Some(*tag) {
                out += &line(tag, "unstable at: 0x20");
            }
            let mut whole = dump.clone();
            whole.resize(SIZE + 0x20, 0xaa);
            for (i, row) in whole.chunks(32).enumerate() {
                out += &line(tag, &format!("{:04x}: {}", i * 32, hex(row)));
            }
        }
        for text in &self.after {
            out += &line("note", text);
        }
        out
    }

    fn record(&self) -> Value {
        let target = |function: &str, library: &str, arg: u64| {
            json!({"function": function, "library": library, "arg": arg, "method": "two-fills",
                   "module": format!("/system/common/lib/{library}.sprx"), "call": "a test",
                   "task": "atl-107.94"})
        };
        let mut targets = json!({
            "users": target("sceUserServiceGetLoginUserIdList", "libSceUserService", 0),
        });
        for (tag, _) in &self.dumps {
            targets[tag] = match *tag {
                "state" => target("scePadReadState", "libScePad", 1),
                _ => target("sceKernelGetAppInfo", "libkernel", 1),
            };
        }
        let mut record = json!({
            "schema": "orbatlas-hw-run/1", "run": RUN, "log": format!("{RUN}.klog"),
            "firmware": "11.00", "title": "SYNT00001", "package": "synth.pkg",
            "harness": {"repository": "none", "branch": "none", "commit": "aaaaaaa",
                        "source": "none: written for the tests"},
            "custody": "written by a test: no console ran it",
            "raw_capture": {"file": "none.log", "sha256": "0".repeat(64), "lines": [1, 1]},
            "control": {"tag": "users", "bytes": 16, "why": "four logins of 4 bytes"},
            "targets": targets, "void": self.void, "context": ["note"],
            "corroboration": self.corroboration,
        });
        if !self.expected.is_empty() {
            record["expected"] = json!(self.expected);
        }
        record
    }

    fn write(&self, dir: &Path) {
        std::fs::write(dir.join(format!("{RUN}.klog")), self.klog()).expect("written");
        std::fs::write(dir.join(format!("{RUN}.json")), self.record().to_string())
            .expect("written");
    }

    /// The measured record of sceKernelGetAppInfo's structure, which the validator takes.
    fn measured(&self) -> Result<Value, String> {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        self.write(&dir);
        let external = atlas_testkit::synthetic("hardware/ps4libdoc");
        let files = ingest(&dir, &external)?;
        let doc: Value = serde_json::from_str(&files["libkernel.json"]).expect("JSON");
        let faults = validate(&doc);
        assert!(faults.is_empty(), "{faults:?}");
        Ok(doc["structures"][INFO].clone())
    }

    /// What is known at `offset`: `None` where nothing is.
    fn at(&self, offset: usize) -> Option<Value> {
        let rec = self.measured().expect("ingests");
        let list = rec["known"].as_array().cloned().unwrap_or_default();
        list.into_iter().find(|k| k["offset"] == offset)
    }

    /// Whether a field is shown to begin at `offset`.
    fn begins(&self, offset: usize) -> bool {
        self.at(offset).is_some_and(|k| k["proved"].is_object())
    }

    fn why_not(&self, offset: usize) -> String {
        let known = self.at(offset).expect("a value is known there");
        known["why_not"].as_str().unwrap_or("proved").to_string()
    }

    fn refused(&self, want: &str) {
        match self.measured() {
            Ok(_) => panic!("accepted; wanted a refusal saying {want:?}"),
            Err(e) => assert!(e.contains(want), "refused, but for {e:?}, not {want:?}"),
        }
    }
}

/// Two calls that found `a` and `b` at +8, each quoted.
fn pair(a: &[u8], b: &[u8]) -> Run {
    let say = |v: &[u8]| {
        let n = atlas_format::hardware::known::integer(v).expect("an integer");
        format!("08:00:00.000 <118>[Shell] it is {n:#x} now")
    };
    Run::new(vec![("a", bytes(&[(8, a)])), ("b", bytes(&[(8, b)]))])
        .quoted("a", 8, a, &say(a))
        .quoted("b", 8, b, &say(b))
}

#[test]
fn two_different_values_begin_a_field() {
    let two = pair(&[3, 0, 0, 0], &[1, 0, 0, 0]);
    let known = two.at(8).expect("known");
    assert_eq!(known["proved"], json!({"values": 2}));
    assert_eq!(known["widths"], json!({"integer": [1, 2, 4, 8]}));
    assert_eq!(known["values"][0]["tag"], "a");

    // One value twice is one, a 0 is none, and one of another place shows nothing of this one.
    assert!(!pair(&[3, 0, 0, 0], &[3, 0, 0, 0]).begins(8));
    assert!(!pair(&[3, 0, 0, 0], &[0, 0, 0, 0]).begins(8));
    let zeros = pair(&[0; 4], &[0; 4]).why_not(8);
    assert!(zeros.contains("0 proves nothing"), "{zeros}");
    let apart = Run::new(vec![("a", bytes(&[(8, &[3])])), ("b", bytes(&[(9, &[1])]))])
        .quoted("a", 8, &[3], "it is 3")
        .quoted("b", 9, &[1], "it is 1");
    assert!(!apart.begins(8) && !apart.begins(9));
    assert!(apart.why_not(8).contains("by accident"));
}

#[test]
fn touching_values_of_three_bytes_begin_a_field_each() {
    let of = |gap: usize, first: &[u8], second: &[u8]| {
        let at = 4 + first.len() + gap;
        let say = |v: &[u8]| {
            let n = atlas_format::hardware::known::integer(v).expect("an integer");
            format!("it is {n:#x}")
        };
        let run = Run::new(vec![("a", bytes(&[(4, first), (at, second)]))])
            .quoted("a", 4, first, &say(first))
            .quoted("a", at, second, &say(second));
        (run.begins(4), run.begins(at))
    };
    assert_eq!(of(0, &[1, 2, 0, 0], &[3, 0, 0, 0]), (true, true));
    // Two bytes that are not 0, and one byte between them.
    assert_eq!(of(0, &[1, 0, 0, 0], &[3, 0, 0, 0]), (false, false));
    assert_eq!(of(1, &[1, 2, 0, 0], &[3, 0, 0, 0]), (false, false));

    // A 0 ends the stretch, and what is known on its other side is of another.
    let zero = Run::new(vec![("a", bytes(&[(4, &[1, 2]), (12, &[3])]))])
        .quoted("a", 4, &[1, 2, 0, 0], "it is 0x201")
        .quoted("a", 8, &[0; 4], "it is 0")
        .quoted("a", 12, &[3, 0, 0, 0], "it is 3");
    assert!(!zero.begins(4) && !zero.begins(8) && !zero.begins(12));
    // One value touches nothing, whatever it holds.
    assert_eq!(of(4, &[1, 2, 3, 4], &[3, 0, 0, 0]), (false, false));
}

/// One value is one however it is written: at two widths in one call, or in two calls that found the
/// same bytes. The control differs in a byte that both hold.
#[test]
fn a_value_written_at_two_widths_is_one() {
    let two = |second: &[u8]| {
        let dump = |v: &[u8]| bytes(&[(8, v)]);
        Run::new(vec![("a", dump(&[1, 2])), ("b", dump(second))])
            .quoted("a", 8, &[1, 2], "it is 0x201")
            .quoted("b", 8, &second[..1], &format!("it is {}", second[0]))
    };
    assert!(two(&[1, 2]).why_not(8).contains("by accident"));
    assert!(two(&[1, 0]).why_not(8).contains("by accident"));
    let one_call = Run::new(vec![("a", bytes(&[(8, &[1, 2])]))])
        .quoted("a", 8, &[1, 2], "it is 0x201")
        .quoted("a", 8, &[1], "it is 1");
    assert!(!one_call.begins(8));
    let known = two(&[5, 0]).at(8).expect("known");
    assert_eq!(known["proved"], json!({"values": 2}));
    // The byte after the shorter one is not of it, so no width reads as both.
    let why = two(&[5, 7]).why_not(8);
    assert!(why.contains("no width of an integer reads"), "{why}");
}

/// A value refused because another contradicts it is of no stretch. The control is the same
/// without the one that contradicts it.
#[test]
fn a_refused_value_lends_nothing_to_a_stretch() {
    let dump = || vec![("a", bytes(&[(8, &[1, 2, 3, 4, 5, 6, 7])]))];
    let run = Run::new(dump())
        .quoted("a", 10, &[3, 4, 5, 6], "it is 0x6050403")
        .quoted("a", 14, &[7], "it is 7");
    assert!(run.begins(10) && run.begins(14));
    let refused = run.quoted("a", 8, &[1, 2, 3, 4], "it is 0x4030201");
    assert!(!refused.begins(8) && !refused.begins(10) && !refused.begins(14));
}

/// A number that ends in zeros reads the same with fewer bytes, so it touches the next value only
/// by the width the record gives it: the proof says so where it needs it, and not where another
/// value there needs the whole width.
#[test]
fn a_touch_that_rests_on_a_given_width_says_so() {
    let run = |more: &[u8]| {
        let first = |v: &[u8]| bytes(&[(8, v), (12, &[2, 3])]);
        let mut whole = [0; 4];
        whole[..more.len()].copy_from_slice(more);
        Run::new(vec![("a", first(&[1])), ("b", bytes(&[(8, &whole)]))])
            .quoted("a", 8, &[1, 0, 0, 0], "it is 1")
            .quoted("a", 12, &[2, 3], "it is 0x302")
            .quoted(
                "b",
                8,
                &whole,
                &format!("it is {}", u32::from_le_bytes(whole)),
            )
    };
    let stretch = |run: Run| run.at(12).expect("known")["proved"]["stretch"].clone();
    let given = json!([{"offset": 8, "bytes": 4}]);
    assert_eq!(stretch(run(&[1]))["given_widths"], given);
    let sure = stretch(run(&[1, 2, 3, 4]));
    assert_eq!(sure["not_zero"], 3);
    assert!(sure.get("given_widths").is_none(), "{sure}");
    // With one byte it does not touch.
    let mut narrow = run(&[1]);
    narrow.corroboration[0]["bytes"] = json!("01");
    assert!(!narrow.begins(12));
}

#[test]
fn what_a_run_does_not_show_proves_nothing() {
    let run = || pair(&[3, 0, 0, 0], &[1, 0, 0, 0]);
    assert!(run().begins(8));
    // The author's word is shown and is no proof.
    let word = json!({"harness": "written for the tests"});
    let said = Run::new(run().dumps)
        .from("a", 8, &[3, 0, 0, 0], word.clone())
        .from("b", 8, &[1, 0, 0, 0], word);
    let rec = said.measured().expect("ingests");
    assert!(rec.get("known").is_none(), "{rec}");
    assert_eq!(rec["corroboration"].as_array().map(Vec::len), Some(2));
    // A void result has no value to know, and a failed control leaves nothing of the run.
    let mut void = run();
    void.void.insert("b".into(), json!("a test"));
    void.refused("no two-fill observation tagged b");
    let mut failed = run();
    failed.control = false;
    assert_eq!(failed.measured().expect("ingests"), Value::Null);
    // What the two calls did not both write shows nothing, and the match is kept for a reader.
    let mut once = run();
    once.seen_once = Some("b");
    assert!(!once.begins(8));
    let rec = once.measured().expect("ingests");
    assert_eq!(rec["known"][0]["values"].as_array().map(Vec::len), Some(1));
    assert_eq!(rec["corroboration"].as_array().map(Vec::len), Some(2));
    // A value the dump does not hold is refused, as before.
    run()
        .quoted("a", 12, &[9], "it is 9")
        .refused("the dump of a does not hold 09 at 12");
}

#[test]
fn a_value_inside_another_and_one_of_another_kind_show_nothing() {
    let inside = pair(&[1, 2, 3, 4], &[5, 6, 7, 8]).quoted("a", 10, &[3, 4], "it is 0x403");
    assert!(inside.why_not(8).contains("+0xa begins inside this one"));
    assert!(inside
        .why_not(10)
        .contains("begins inside the one known at +0x8"));
    let text = b"\x41\x42\x43\x00";
    let kinds = pair(text, &[5, 6, 7, 8]).quoted("a", 8, text, "named ABC today");
    assert!(kinds.why_not(8).contains("of two kinds"));
}

#[test]
fn a_quote_holds_the_value_as_a_whole_word() {
    let value = [0x2a, 0x01, 0, 0];
    let run =
        |text: &str| Run::new(vec![("a", bytes(&[(8, &value)]))]).quoted("a", 8, &value, text);
    for text in ["id=0x12a, made", "the id 298", "(0x0000012a)"] {
        assert!(run(text).at(8).is_some(), "{text}");
    }
    for text in ["id=0x12ab", "the id 2980", "x298", "id"] {
        run(text).refused("does not hold the value 2a 01 00 00");
    }
    // The time and the level a line begins with are not what it says.
    let small = |text: &str| Run::new(vec![("a", bytes(&[(8, &[8])]))]).quoted("a", 8, &[8], text);
    assert!(small("08:00:01.000 <118>it is 8").at(8).is_some());
    small("08:00:01.000 <118>it is 9").refused("does not hold");
    small("08:00:01.000 [Shell] it is 9").refused("does not hold");

    let name = b"SYNT00001\0";
    let named = |text: &str| Run::new(vec![("a", bytes(&[(8, name)]))]).quoted("a", 8, name, text);
    let known = named("launch(SYNT00001)").at(8).expect("known");
    assert_eq!(known["values"][0]["kind"], "text");
    named("launch(SYNT000012)").refused("does not hold");
}

#[test]
fn a_line_of_the_runs_own_log_gives_the_value_after_its_words() {
    let run = |source: Value, value: &[u8], after: bool| {
        let mut run = Run::new(vec![("a", bytes(&[(8, value)]))]).from("a", 8, value, source);
        let line = "it lies from 0x1000 to 0x31000, named synth.bin, and ends";
        match after {
            true => run.after.push(line.into()),
            false => run.before.push(line.into()),
        }
        run
    };
    let long = [0, 0, 3, 0];
    let source = |words: &str| json!({"klog_line": 3, "words": words});
    let size = json!({"klog_line": 3, "words": "to", "minus": "lies from"});
    let known = run(size.clone(), &long, false).at(8).expect("known");
    let said = &known["values"][0]["source"];
    assert!(said["text"]
        .as_str()
        .is_some_and(|t| t.contains("it lies from")));
    assert!(said.get("after_the_call").is_none(), "{said}");
    let begin = run(source("lies from"), &[0, 0x10, 0, 0], false);
    assert!(begin.at(8).is_some());
    let named = run(source("named"), b"synth.bin\0", false);
    assert_eq!(named.at(8).expect("known")["values"][0]["kind"], "text");

    // Printed after the call, it may repeat the dump, and a reader is told.
    let mut after = run(size, &long, true);
    after.corroboration[0]["source"]["klog_line"] = json!(7);
    let known = after.at(8).expect("known");
    assert_eq!(known["values"][0]["source"]["after_the_call"], true);

    // Words said twice name no one value.
    let mut twice = run(source("to"), &long, false);
    twice.before[0] = "it lies from 0x1000 to 0x30000, and next to 0x30000".into();
    twice.refused("more than once");
    // A row of a dump and an extent are the result, of whatever call, and vouch for nothing.
    for (line, words, value) in [
        (1, "wrote [0,", &[16][..]),
        (4, "0000:", &[0]),
        (4, "0000", &[0]),
    ] {
        let from = json!({"klog_line": line, "words": words});
        run(from, value, false).refused("cannot vouch for itself");
    }
    for text in [
        "0000: 00 00 03 00",
        "08:00:01.000 <118>sce.a  0000: 00 00 03 00",
    ] {
        let quote = Run::new(vec![("a", bytes(&[(0, &long)]))]).quoted("a", 0, &long, text);
        quote.refused("cannot vouch for itself");
    }
    // A difference is not the number it is taken from.
    let whole = run(
        json!({"klog_line": 3, "words": "to", "minus": "lies from"}),
        &[0, 0x10, 3, 0],
        false,
    );
    whole.refused("after \"to\"");
    // Another line, other words, and a value it does not say.
    run(json!({"klog_line": 99, "words": "to"}), &long, false).refused("the klog has no line 99");
    run(source("until"), &long, false).refused("does not say \"until\"");
    run(source("ies from"), &long, false).refused("does not say \"ies from\"");
    run(source("to"), &long, false).refused("says \"0x31000\" after \"to\"");
}

#[test]
fn another_calls_dump_gives_the_value() {
    let dumps = || {
        vec![
            ("a", bytes(&[(8, &[0, 0, 3, 0])])),
            ("b", bytes(&[(0, &[0, 0x10]), (4, &[0, 0x10, 3])])),
            ("state", bytes(&[(0, &[0, 0x10]), (4, &[0, 0x10, 3])])),
        ]
    };
    let run = |source: Value| Run::new(dumps()).from("a", 8, &[0, 0, 3, 0], source);
    let good = json!({"dump": "state", "offset": 4, "minus": 0});
    assert!(run(good).at(8).is_some());
    run(json!({"dump": "state", "offset": 4}))
        .refused("the dump of state does not give 00 00 03 00");
    run(json!({"dump": "none", "offset": 4})).refused("no two-fill observation tagged none");
    run(json!({"dump": "b", "offset": 4, "minus": 0})).refused("of the same function");
    let mut once = run(json!({"dump": "state", "offset": 4, "minus": 0}));
    once.seen_once = Some("state");
    once.refused("did not both write the same bytes");
}

/// `expected` over a run whose three calls found `found` at +0x10, by lines that say 0x1000 for
/// `a`, 0x2000 for `b` and nothing of it for `c`.
fn expected(found: [u8; 2], expected: Value) -> Run {
    let dump = |v: u8| bytes(&[(0x10, &[0, v])]);
    let mut run = Run::new(vec![
        ("a", dump(found[0])),
        ("b", dump(found[1])),
        ("c", dump(0x77)),
    ]);
    run.before = vec![
        "a: expected: rc 0x00000000, start 0x1000, length 0x200, name first".into(),
        "b: expected: rc 0x00000000, start 0x2000, length 0x200, name second".into(),
        "c: expected: a range that holds 0x7700".into(),
    ];
    let mut e = json!({"function": "sceKernelGetAppInfo", "arg": 1, "word": "start",
                       "offset": 0x10, "bytes": 8});
    for (key, value) in expected.as_object().expect("an object") {
        e[key] = value.clone();
    }
    run.expected = vec![e];
    run
}

#[test]
fn a_word_of_the_expected_lines_is_read_for_every_call() {
    let good = expected([0x10, 0x20], json!({}));
    let known = good.at(0x10).expect("known");
    assert_eq!(known["proved"], json!({"values": 2}));
    let tags: Vec<&Value> = known["values"]
        .as_array()
        .expect("values")
        .iter()
        .map(|v| &v["tag"])
        .collect();
    assert_eq!(tags, ["a", "b"], "the line of c does not say the word");
    let rec = good.measured().expect("ingests");
    assert_eq!(
        rec["observations"][2]["expected_not_said"],
        json!(["start"])
    );
    assert!(rec["observations"][0].get("expected_not_said").is_none());
    // The word may stand before `=` and `:` too, and its value is held to the dump.
    for spelled in ["start=0x2000", "start: 0x2000", "start 0x2000"] {
        let mut other = expected([0x10, 0x20], json!({}));
        other.before[1] = format!("b: expected: {spelled}");
        assert!(other.begins(0x10), "{spelled}");
        other.before[1] = other.before[1].replace("0x2000", "0x9999");
        other.refused("the dump does not hold it at 16");
    }
    // Another argument is another structure, and a number is of the width that is said.
    expected([0x10, 0x20], json!({"arg": 0})).refused("no line expects \"start\"");
    let mut wide = expected([0x10, 0x20], json!({"bytes": 1}));
    wide.before[0] = "a: expected: start 0x100".into();
    wide.refused("is no number of 1 byte(s)");
    let source = &known["values"][0]["source"];
    assert_eq!(source["expected"], "start");
    assert!(source["text"]
        .as_str()
        .is_some_and(|t| t.contains("a: expected: rc")));

    // One call that found another value refuses the record, unless it is left out with its reason.
    let other = expected([0x10, 0x30], json!({}));
    other.refused("b: line 4 says \"start\", and the dump does not hold it at 16");
    let out = expected([0x10, 0x30], json!({"except": {"b": "a test"}}));
    let rec = out.measured().expect("ingests");
    let left = &rec["observations"][1]["expected_left_out"][0];
    assert_eq!(
        (&left["word"], &left["why"]),
        (&json!("start"), &json!("a test"))
    );
    assert!(!out.begins(0x10));
    expected([0x10, 0x30], json!({"except": {"b": " "}})).refused("except");
    expected([0x10, 0x20], json!({"except": {"b": "a test"}}))
        .refused("leaves out b, whose line agrees with its dump");
    expected([0x10, 0x20], json!({"except": {"c": "a test"}})).refused("leaves out c");
    expected([0x10, 0x20], json!({"word": "nothing"})).refused("no line expects \"nothing\"");
}

#[test]
fn an_expected_line_is_printed_before_its_call_and_may_give_a_sum_or_a_text() {
    let mut late = expected([0x10, 0x20], json!({}));
    late.after.push(late.before.remove(1));
    late.refused("says what is expected after the call's own lines");
    let mut twice = expected([0x10, 0x20], json!({}));
    twice.before.push(twice.before[0].clone());
    twice.refused("both say what is expected");

    // The end is the start and the length, and the name is text.
    let sum = expected([0x12, 0x22], json!({"plus": "length"}));
    assert!(sum.begins(0x10));
    expected([0x10, 0x20], json!({"plus": "length"})).refused("does not hold it");
    let mut name = expected([0, 0], json!({"word": "name", "text": true, "bytes": null}));
    name.expected[0]
        .as_object_mut()
        .expect("an object")
        .remove("bytes");
    for (i, text) in [(0, &b"first\0"[..]), (1, b"second\0"), (2, b"third\0")] {
        name.dumps[i].1 = bytes(&[(0x10, text)]);
    }
    let known = name.at(0x10).expect("known");
    assert_eq!(known["values"][1]["reads_as"], "\"second\"");
    assert_eq!(known["widths"], json!({"between": [7, 0x30]}));
    expected([0x10, 0x20], json!({"text": true})).refused("has bytes (1, 2, 4 or 8), or text");
}

#[test]
fn a_width_holds_what_is_known_and_no_other_field() {
    let widths = |dump: Vec<u8>, more: &[(usize, &[u8], &str)]| {
        // Another call found another value there, so that a field is shown.
        let other = bytes(&[(8, &[7])]);
        let mut run = Run::new(vec![("a", dump), ("b", other)])
            .quoted("a", 8, &[1, 2, 3], "it is 0x30201")
            .quoted("b", 8, &[7], "it is 7");
        run.corroboration[0]["bytes"] = json!("01 02 03 00");
        for (at, value, text) in more {
            run = run.quoted("a", *at, value, text);
        }
        run.at(8).expect("known")["widths"].clone()
    };
    let alone = bytes(&[(8, &[1, 2, 3])]);
    assert_eq!(widths(alone, &[]), json!({"integer": [4, 8]}));
    // A byte that is not 0 is of no wider integer, and neither is a field known to begin.
    let byte = bytes(&[(8, &[1, 2, 3]), (13, &[9])]);
    assert_eq!(widths(byte, &[]), json!({"integer": [4]}));
    let next = bytes(&[(8, &[1, 2, 3]), (12, &[9])]);
    // It touches the first by the width of 4.
    let known: (usize, &[u8], &str) = (12, &[9, 0, 0, 0], "it is 9");
    assert_eq!(widths(next, &[known]), json!({"integer": [4]}));

    // A text goes to the next byte that is not 0, in any run, or the end of what was written.
    let text = |other: Vec<u8>| {
        let calls = vec![("a", b"synth"), ("c", b"thing")];
        let mut calls: Vec<_> = calls
            .into_iter()
            .map(|(t, n)| (t, bytes(&[(8, n)])))
            .collect();
        calls.push(("b", other));
        let run = Run::new(calls)
            .quoted("a", 8, b"synth\0", "named synth")
            .quoted("c", 8, b"thing\0", "named thing");
        run.at(8).expect("known")["widths"].clone()
    };
    let empty = bytes(&[]);
    assert_eq!(text(empty), json!({"between": [6, 0x38]}));
    let longer = bytes(&[(8, b"longer name"), (0x20, &[1])]);
    assert_eq!(text(longer), json!({"between": [12, 0x18]}));
}

#[test]
fn the_validator_computes_what_is_known_again() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    pair(&[3, 0, 0, 0], &[1, 0, 0, 0]).write(&dir);
    let files = ingest(&dir, &atlas_testkit::synthetic("hardware/ps4libdoc")).expect("ingests");
    let codes = |plant: &dyn Fn(&mut Value)| {
        let mut doc: Value = serde_json::from_str(&files["libkernel.json"]).expect("JSON");
        plant(&mut doc["structures"][INFO]["known"][0]);
        let faults = validate(&doc).into_iter();
        faults.map(|f| f.code.to_string()).collect::<Vec<_>>()
    };
    assert_eq!(codes(&|_| ()), Vec::<String>::new());
    let differs = ["known-disagrees-with-observation"];
    assert_eq!(codes(&|k| k["widths"] = json!({"integer": [4]})), differs);
    assert_eq!(codes(&|k| k["proved"] = json!({"values": 3})), differs);
    let absent = ["known-not-in-the-dump"];
    assert_eq!(codes(&|k| k["values"][0]["bytes"] = json!("04")), absent);
    assert_eq!(codes(&|k| k["values"][0]["run"] = json!("none")), absent);
    assert_eq!(codes(&|k| k["values"] = json!(3)), ["bad-known"]);
}

/// A module's file of two plain segments and one read only after the relocations, with 20 bytes of
/// dynamic data: every byte invented.
fn module() -> Vec<u8> {
    let headers: [(u32, u64, u64); 4] = [
        (1, 0, 0x4001),
        (0x6100_0010, 0, 0x10),
        (1, 0, 0x4000),
        (0x6100_0000, 0x140, 0x14),
    ];
    let mut elf = vec![0; 0x140];
    elf[..4].copy_from_slice(b"\x7fELF");
    elf[0x20] = 0x40;
    elf[0x36] = 0x38;
    elf[0x38] = headers.len() as u8;
    for (i, (kind, offset, memory)) in headers.into_iter().enumerate() {
        let at = 0x40 + i * 0x38;
        elf[at..at + 4].copy_from_slice(&kind.to_le_bytes());
        elf[at + 8..at + 16].copy_from_slice(&offset.to_le_bytes());
        elf[at + 0x28..at + 0x30].copy_from_slice(&memory.to_le_bytes());
    }
    elf.extend(1..=20);
    elf
}

#[test]
fn a_modules_file_gives_the_value() {
    const PATH: &str = "/system/common/lib/libSynth.sprx";
    let store = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let file: PathBuf = store.join("ps4/firmware/11.00").join(&PATH[1..]);
    std::fs::create_dir_all(file.parent().expect("a directory")).expect("made");
    std::fs::write(&file, module()).expect("written");
    let sha = atlas_shared::sha256(&module());
    let source = |reads: &str| json!({"image": PATH, "sha256": sha, "reads": reads});
    let run = |value: &[u8], source: Value| {
        Run::new(vec![("a", bytes(&[(8, value)]))]).from("a", 8, value, source)
    };
    let verified = |run: &Run| {
        run.measured()?;
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        run.write(&dir);
        verify_images(&dir, &store)
    };
    let data: Vec<u8> = (1..=20).collect();
    for (value, reads) in [
        (&b"libSynth.sprx\0"[..], "file_name"),
        (&[0, 0x80, 0, 0], "segment_size[0]"),
        (&[0, 0x40, 0, 0], "segment_size[1]"),
        (&[0, 0x40, 0, 0], "segment_size[2]"),
        (&[3, 0, 0, 0], "segment_count"),
        (&data, "dynamic_data"),
    ] {
        assert_eq!(verified(&run(value, source(reads))), Ok(1), "{reads}");
    }
    // What the file does not hold, and another file under the name.
    for (value, reads) in [
        (&[0, 0x40, 0, 0][..], "segment_size[0]"),
        (&[0, 0x40, 0, 0], "segment_size[3]"),
        (&[4, 0, 0, 0], "segment_count"),
        (&data[1..], "dynamic_data"),
    ] {
        let err = verified(&run(value, source(reads))).expect_err("refused");
        assert!(err.contains("does not give"), "{err}");
    }
    let mut other = source("segment_count");
    other["sha256"] = json!("0".repeat(64));
    let err = verified(&run(&[3], other)).expect_err("refused");
    assert!(err.contains("another sha256"), "{err}");
    std::fs::remove_file(&file).expect("removed");
    let err = verified(&run(&[3], source("segment_count"))).expect_err("refused");
    assert!(err.contains("is not in the store"), "{err}");

    // The form is held without the store.
    run(b"other.sprx\0", source("file_name")).refused("the file's name is \"libSynth.sprx\"");
    run(&[3], source("the first word")).refused("is none of file_name");
    let mut away = source("segment_count");
    away["image"] = json!("/system/../secret");
    run(&[3], away).refused("no path of a file on the console");
    run(
        &[3],
        json!({"image": PATH, "sha256": "x", "reads": "segment_count"}),
    )
    .refused("is not a sha256");
    run(&[3], json!({"seen": "somewhere"})).refused("source is one of raw_line");
}
