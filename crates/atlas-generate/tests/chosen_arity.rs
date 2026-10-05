// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi decision-39, ABI-157: a person chooses a function's exact integer arity within the measured
//! bounds, with a source. The fixture is sceKernelRename's shape (libkernel 0x162e0): a floor of 2
//! from syscall 128 through a corroborated thin wrapper, a ceiling of 3 from one caller that leaves
//! rdx set. Its record is written here, laid over libSceIme's measurement so the generator has an
//! image to name; ⚠ never under measured/. Each check is paired with its control.

mod support;

use std::collections::BTreeMap;
use std::path::PathBuf;

use atlas_choices::names;
use atlas_generate::progress::{self, Inputs};
use atlas_shared::nid;
use serde_json::{json, Map, Value};

const RENAME: &str = "sceKernelRename";
const COMMIT: &str = "5ed7eb0d97ba4436218e810f61bd059acba984c2";
const LINE: &str = "sys/kern/syscalls.master:270";

fn root() -> PathBuf {
    support::root().to_path_buf()
}

/// libSceIme's measurement with the rename-like record, `abi-core/tests/synthetic/rename-like.json`,
/// under sceKernelRename's NID.
fn measured() -> Value {
    let read = |p: &str| -> Value {
        serde_json::from_str(&std::fs::read_to_string(root().join(p)).expect("read")).expect("JSON")
    };
    let mut doc = read("measured/libSceIme.json");
    let record: Value = serde_json::from_str(
        &std::fs::read_to_string(atlas_testkit::synthetic("rename-like.json")).expect("read"),
    )
    .expect("JSON");
    assert_eq!(record["nid"], nid(RENAME));
    doc["functions"][nid(RENAME)] = record;
    doc
}

fn freebsd(parts: &[&str]) -> Value {
    json!({"for": parts, "kind": "freebsd", "commit": COMMIT, "at": LINE})
}

/// The entry as names/libkernel.yaml has it, `rename(from, to)` from syscalls.master:270, with
/// `arity` as given; `None` leaves the key out.
fn entry(arity: Option<Value>) -> Value {
    let mut e = json!({
        "function": RENAME,
        "returns": "int",
        "params": [
            {"name": "from", "type": "char *", "sources": [freebsd(&["name", "type"])]},
            {"name": "to", "type": "char *", "sources": [freebsd(&["name", "type"])]},
        ],
        "sources": [freebsd(&["returns"])],
    });
    if let Some(a) = arity {
        e["arity"] = a;
    }
    e
}

fn chosen(value: u64) -> Value {
    json!({"value": value, "sources": [freebsd(&["arity"])]})
}

fn names_with(entry: Value) -> Map<String, Value> {
    let mut doc = Map::new();
    doc.insert("schema".into(), json!(names::SCHEMA));
    doc.insert("library".into(), json!("libSceIme"));
    doc.insert("functions".into(), json!([entry]));
    doc
}

fn codes(names: &Map<String, Value>) -> Vec<&'static str> {
    support::check(names, &measured())
        .into_iter()
        .map(|f| f.code)
        .collect()
}

fn pending(names: &Map<String, Value>) -> Vec<&'static str> {
    support::report(names, Some(&measured()), None, &[])
        .pending
        .into_iter()
        .map(|f| f.code)
        .collect()
}

/// The function's evidence (ATL-34: what the header's comment carried), flattened.
fn evidence(names: &Map<String, Value>) -> String {
    let nid = atlas_shared::nid("sceKernelRename");
    let p = atlas_generate::generate::function_provenance_of(
        &measured(),
        names,
        &nid,
        &BTreeMap::new(),
        "names/libkernel.yaml",
        "measured/libkernel.json",
    )
    .expect("provenance");
    atlas_generate::ascii::plain(&p.sentences.join(" "))
}

fn header(names: &Map<String, Value>) -> String {
    let known = BTreeMap::new();
    atlas_generate::generate::header_text(
        "libSceIme",
        &measured(),
        names,
        "names/libkernel.yaml",
        "measured/libkernel.json",
        &known,
        support::pinned().headers(),
    )
    .expect("generates")
    .replace("\n * ", " ")
}

/// AC2: the chosen arity 2 declares `rename(from, to)`, and the comment says a person chose it
/// within the bounds, with its source, beside the bounds themselves. The control, the same entry
/// without the arity, stays `f()` and pending.
#[test]
fn a_chosen_arity_declares_the_list_and_says_who_chose_it() {
    let with = names_with(entry(Some(chosen(2))));
    assert!(
        codes(&with).is_empty(),
        "{:?}",
        support::check(&with, &measured())
    );
    assert!(pending(&with).is_empty(), "{:?}", pending(&with));
    let text = header(&with);
    assert!(
        text.contains("int sceKernelRename(char *from, char *to);"),
        "{text}"
    );
    // The header notes the claim the measurement does not prove; the evidence says who chose it.
    assert!(
        text.contains("/* arity 2: a person's choice within the measured floor 2 .. ceiling 3 */"),
        "{text}"
    );
    let text = evidence(&with);
    assert!(
        text.contains("ARITY CHOSEN BY A PERSON: names/libkernel.yaml gives 2 integer argument(s), within the measured floor 2 .. ceiling 3"),
        "{text}"
    );
    assert!(
        text.contains(&format!("source of the arity: freebsd {COMMIT} {LINE}")),
        "{text}"
    );
    // The bounds stay the measurement's, recorded beside the choice.
    assert!(text.contains("arity floor 2"), "{text}");
    assert!(text.contains("arity ceiling 3"), "{text}");

    let without = names_with(entry(None));
    assert!(codes(&without).is_empty());
    assert_eq!(vec!["arity-not-exact"], pending(&without));
    let text = header(&without);
    assert!(text.contains("int sceKernelRename();"), "{text}");
    assert!(!evidence(&without).contains("ARITY CHOSEN"), "{text}");
    assert!(!text.contains("a person's choice within"), "{text}");
}

/// AC1: check refuses a value outside floor..ceiling, an unsourced one, one sourced by a
/// measurement or by the entry's own sources, a list of another length, and an arity on no list.
/// The control is the accepted entry of the test above.
#[test]
fn check_refuses_an_arity_the_measurement_or_the_list_contradicts() {
    assert!(codes(&names_with(entry(Some(chosen(2))))).is_empty());
    assert!(codes(&names_with(entry(Some(chosen(3))))).contains(&"not-the-chosen-arity"));
    for outside in [1, 4] {
        assert!(
            codes(&names_with(entry(Some(chosen(outside))))).contains(&"arity-outside-the-bounds"),
            "{outside}"
        );
    }
    assert!(codes(&names_with(entry(Some(json!({"value": 2}))))).contains(&"missing-source"));
    let measured_source = json!({"value": 2, "sources": [
        {"for": ["arity"], "kind": "measurement", "fact": "floor 2"}]});
    assert!(codes(&names_with(entry(Some(measured_source)))).contains(&"bad-source"));
    let mut outer = entry(Some(json!({"value": 2})));
    outer["sources"]
        .as_array_mut()
        .expect("sources")
        .push(freebsd(&["arity"]));
    let outer_codes = codes(&names_with(outer));
    assert!(outer_codes.contains(&"bad-source"), "{outer_codes:?}");
    assert!(outer_codes.contains(&"missing-source"), "{outer_codes:?}");
    let mut no_list = entry(Some(chosen(2)));
    no_list.as_object_mut().expect("entry").remove("params");
    assert!(codes(&names_with(no_list)).contains(&"arity-without-params"));
    assert!(codes(&names_with(entry(Some(json!(2))))).contains(&"bad-arity"));
    let extra = json!({"value": 2, "sources": [freebsd(&["arity"])], "why": "x"});
    assert!(codes(&names_with(entry(Some(extra)))).contains(&"unknown-key"));
}

/// A missing bound offers 0..6 on that side (ps4-abi decision-39): with no ceiling, 5 is within, 7 is not.
#[test]
fn a_missing_bound_leaves_the_registers_as_the_limit() {
    let mut record = measured()["functions"][nid(RENAME)].clone();
    assert_eq!(
        vec![2, 3],
        names::arity_choices(&record).collect::<Vec<_>>()
    );
    record["arity"]
        .as_object_mut()
        .expect("arity")
        .remove("ceiling");
    assert_eq!(
        vec![2, 3, 4, 5, 6],
        names::arity_choices(&record).collect::<Vec<_>>()
    );
    record["arity"]
        .as_object_mut()
        .expect("arity")
        .remove("floor");
    assert_eq!(0, *names::arity_choices(&record).start());
}

/// The writer keeps the arity on one line and the reader gives it back: a save changes nothing.
#[test]
fn a_chosen_arity_is_written_and_read_back() {
    let doc = names_with(entry(Some(chosen(2))));
    let text = names::write(&doc, "");
    assert!(
        text.contains(&format!(
            "  arity: {{\"value\": 2, \"sources\": [{{\"for\": [\"arity\"], \"kind\": \"freebsd\", \"commit\": \"{COMMIT}\", \"at\": \"{LINE}\"}}]}}"
        )),
        "{text}"
    );
    assert_eq!(
        doc["functions"],
        names::read(&text).expect("reads")["functions"]
    );
}

/// AC4: progress counts a sourced arity as settled by a person. The controls: the same arity
/// without its source is still open, and a function without one keeps the measured method too.
#[test]
fn progress_counts_a_sourced_arity_as_a_persons() {
    let measured = measured();
    let element = |names: &Map<String, Value>| {
        let library = progress::library(&Inputs {
            measured: &measured,
            corpora: &[],
            hardware: None,
            names,
            known: &BTreeMap::new(),
            pages: &[],
            headers: support::pinned().headers(),
            others: &atlas_generate::flows::Nothing,
        });
        library
            .entries
            .into_iter()
            .find(|e| e.row.key == nid(RENAME))
            .expect("the row")
            .row
            .progress
            .elements
            .into_iter()
            .find(|e| e.what == "exact integer arity")
            .expect("the element")
    };
    let settled = element(&names_with(entry(Some(chosen(2)))));
    assert!(settled.person && settled.established, "{settled:?}");
    let unsourced = element(&names_with(entry(Some(json!({"value": 2})))));
    assert!(unsourced.person && !unsourced.established, "{unsourced:?}");
    let open = element(&names_with(entry(None)));
    assert!(!open.established);
    assert!(
        open.methods_text()
            .contains("a person: an arity of 2..3 (floor 2 .. ceiling 3)"),
        "{}",
        open.methods_text()
    );
}
