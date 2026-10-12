// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi decision-39, ABI-157: a person chooses a function's exact integer arity within the measured
//! bounds, with a source. The fixture is sceKernelRename's shape (libkernel 0x162e0): a floor of 2
//! from syscall 128 through a corroborated thin wrapper, a ceiling of 3 from one caller that leaves
//! rdx set. Its record is written here, laid over the libSceIme measurement written for the tests
//! (atlas-testkit's synthetic libSceIme.measured.json, decision-22) so the generator has an image
//! to name; ⚠ never under measured/. Each check is paired with its control.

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

/// The libSceIme measurement written for the tests (atlas-testkit's synthetic
/// libSceIme.measured.json) with the rename-like record, `abi-core/tests/synthetic/rename-like.json`,
/// under sceKernelRename's NID.
fn measured() -> Value {
    let read = |p: PathBuf| -> Value {
        serde_json::from_str(&std::fs::read_to_string(p).expect("read")).expect("JSON")
    };
    let mut doc = read(atlas_testkit::synthetic("libSceIme.measured.json"));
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

// --- decision-15: the parameter list chosen with the arity settles the float and stack bounds ---

/// The rename-like measurement with no float and no stack ceiling, as orbdata's libkernel has
/// sceKernelRename's (ATL-54), and `change` made to its record.
fn unbounded(change: impl FnOnce(&mut Map<String, Value>)) -> Value {
    let mut doc = measured();
    let record = doc["functions"][nid(RENAME)]
        .as_object_mut()
        .expect("record");
    record.remove("float_arity");
    record.remove("stack_arity");
    change(record);
    doc
}

/// `rename(const char *from, const char *to)` from FreeBSD's rename.2 as names/libkernel.yaml
/// spells it, with `arity` as given.
fn const_entry(arity: Option<Value>) -> Value {
    let mut e = entry(arity);
    for p in e["params"].as_array_mut().expect("params") {
        p["type"] = json!("const char *");
    }
    e
}

fn header_over(measured: &Value, names: &Map<String, Value>) -> String {
    atlas_generate::generate::header_text(
        "libSceIme",
        measured,
        names,
        "names/libkernel.yaml",
        "measured/libkernel.json",
        &BTreeMap::new(),
        support::pinned().headers(),
    )
    .expect("generates")
    .replace("\n * ", " ")
}

fn evidence_over(measured: &Value, names: &Map<String, Value>) -> String {
    let p = atlas_generate::generate::function_provenance_of(
        measured,
        names,
        &nid(RENAME),
        &BTreeMap::new(),
        "names/libkernel.yaml",
        "measured/libkernel.json",
    )
    .expect("provenance");
    atlas_generate::ascii::plain(&p.sentences.join(" "))
}

/// ATL-54 AC1, AC3, AC4: with no float and no stack ceiling measured, the chosen arity 2 and two
/// sourced `const char *` parameters settle both as a person's part: check is clean with nothing
/// pending, the header declares `int sceKernelRename(const char *from, const char *to);`, its note
/// and the evidence say the bounds follow the chosen list, not a measurement. The control is the
/// same entry without the arity: pending on both ceilings, and `sceKernelRename()`.
#[test]
fn a_chosen_typed_list_settles_the_float_and_stack_ceilings() {
    let measured = unbounded(|_| {});
    let with = names_with(const_entry(Some(chosen(2))));
    assert!(support::check(&with, &measured).is_empty());
    let report = support::report(&with, Some(&measured), None, &[]);
    assert!(report.pending.is_empty(), "{:?}", report.pending);
    let text = header_over(&measured, &with);
    assert!(
        text.contains("int sceKernelRename(const char *from, const char *to);"),
        "{text}"
    );
    assert!(
        text.contains("no float or stack argument: the chosen parameter list's, not measured"),
        "{text}"
    );
    let evidence = evidence_over(&measured, &with);
    assert!(
        evidence.contains(
            "No float or stack argument: this follows from the parameter list chosen with the \
             arity, every parameter an integer or a pointer with a sourced type, not from a \
             measurement (orbatlas decision-15)."
        ),
        "{evidence}"
    );
    // The generator's own verdict, which the Workbench shows: the header's is the entry's.
    let carried =
        atlas_generate::generate::carried_declaration(&measured, &with, &nid(RENAME), None)
            .expect("declared");
    assert!(!carried.differs());
    assert_eq!(None, carried.unspecified);

    let without = names_with(const_entry(None));
    let pending: Vec<&str> = support::report(&without, Some(&measured), None, &[])
        .pending
        .into_iter()
        .map(|f| f.code)
        .collect();
    for code in ["arity-not-exact", "no-float-ceiling", "no-stack-ceiling"] {
        assert!(pending.contains(&code), "{code} in {pending:?}");
    }
    let text = header_over(&measured, &without);
    assert!(text.contains("int sceKernelRename();"), "{text}");
    assert!(!evidence_over(&measured, &without).contains("No float"));
    let carried =
        atlas_generate::generate::carried_declaration(&measured, &without, &nid(RENAME), None)
            .expect("declared");
    assert!(carried.differs());
    assert_eq!("int sceKernelRename();", carried.header.text());
    assert_eq!(
        Some("int sceKernelRename(...);".into()),
        carried.header.cxx()
    );
    assert_eq!(
        "int sceKernelRename(const char *from, const char *to);",
        carried.written.text()
    );
    let why = carried.unspecified.expect("why");
    assert!(why.contains("no float ceiling"), "{why}");
}

/// ATL-78 (decision-15 amended): the integer count chosen, 0, within the bounds and sourced, with
/// `params: []`, settles the float and stack ceilings too, as a person's reading that the function
/// takes no argument: check is clean with nothing pending, the header declares
/// `int sceKernelRename(void);`, and its note and the evidence say the bounds follow the count
/// chosen, not a measurement. The controls: the same list with no arity chosen pends on both
/// ceilings and claims nothing, `()`; a measured float or stack floor above 0 contradicts it.
#[test]
fn zero_chosen_settles_the_float_and_stack_ceilings() {
    let measured = unbounded(|r| {
        r.remove("arity");
    });
    let void = |arity: Option<Value>| {
        let mut e = entry(arity);
        e["params"] = json!([]);
        names_with(e)
    };
    let with = void(Some(chosen(0)));
    assert!(
        support::check(&with, &measured).is_empty(),
        "{:?}",
        support::check(&with, &measured)
    );
    let report = support::report(&with, Some(&measured), None, &[]);
    assert!(report.pending.is_empty(), "{:?}", report.pending);
    let text = header_over(&measured, &with);
    assert!(text.contains("int sceKernelRename(void);"), "{text}");
    assert!(
        text.contains("no float or stack argument: the chosen count 0's, not measured"),
        "{text}"
    );
    let evidence = evidence_over(&measured, &with);
    assert!(
        evidence.contains(
            "No float or stack argument: this follows from the argument count chosen, 0, a \
             person's reading that the function takes no argument, not from a measurement \
             (orbatlas decision-15)."
        ),
        "{evidence}"
    );
    let carried =
        atlas_generate::generate::carried_declaration(&measured, &with, &nid(RENAME), None)
            .expect("declared");
    assert_eq!(None, carried.writes_less());

    let without = void(None);
    let pending: Vec<&str> = support::report(&without, Some(&measured), None, &[])
        .pending
        .into_iter()
        .map(|f| f.code)
        .collect();
    for code in ["no-float-ceiling", "no-stack-ceiling"] {
        assert!(pending.contains(&code), "{code} in {pending:?}");
    }
    assert!(header_over(&measured, &without).contains("int sceKernelRename();"));
    let carried =
        atlas_generate::generate::carried_declaration(&measured, &without, &nid(RENAME), None)
            .expect("declared");
    assert!(carried.writes_less().is_some());

    let floor = json!({"floor": {"value": 1, "source": "a test", "assumes": "a test",
                                  "method": "a test", "task": "ABI-38"}});
    for (key, code) in [
        ("float_arity", "fewer-floats-than-the-floor"),
        ("stack_arity", "fewer-stack-than-the-floor"),
    ] {
        let seen = unbounded(|r| {
            r.remove("arity");
            r.insert(key.into(), floor.clone());
        });
        let codes: Vec<&str> = support::check(&with, &seen)
            .into_iter()
            .map(|f| f.code)
            .collect();
        assert!(codes.contains(&code), "{key}: {codes:?}");
        assert!(names::arguments_seen(&seen["functions"][nid(RENAME)]).is_some());
    }
    assert_eq!(
        None,
        names::arguments_seen(&measured["functions"][nid(RENAME)])
    );
}

/// ATL-54 AC1: only a sourced list of integer-class types settles anything. A `double`, a
/// `long double`, a structure by value, a type no source backs, an empty list with no arity
/// chosen or one above 0, and no chosen arity each settle nothing, and more than six integer
/// arguments settle the float bound alone; an empty list with 0 chosen settles both (ATL-78). The
/// control is the sourced `const char *` list, which settles both.
#[test]
fn only_a_sourced_list_of_integers_and_pointers_settles_the_bounds() {
    let sizes = BTreeMap::from([("SceImeParam".to_string(), 16u64)]);
    let typed = |t: &str| json!({"type": t, "sources": [freebsd(&["type"])]});
    let both = names::ListSettles {
        float: true,
        stack: true,
    };
    let none = names::ListSettles::default();
    let list = [typed("const char *"), typed("int")];
    assert_eq!(both, names::list_settles(&list, Some(2), &sizes));
    assert_eq!(none, names::list_settles(&list, None, &sizes));
    // ATL-78: an empty list settles both with 0 chosen, and nothing with no arity chosen or
    // another.
    assert_eq!(both, names::list_settles(&[], Some(0), &sizes));
    assert_eq!(none, names::list_settles(&[], None, &sizes));
    assert_eq!(none, names::list_settles(&[], Some(1), &sizes));
    assert_eq!(none, names::list_settles(&list, Some(0), &sizes));
    for spelling in [
        "double",
        "float",
        "long double",
        "SceImeParam",
        "SceUnknown",
    ] {
        let list = [typed("const char *"), typed(spelling)];
        assert_eq!(
            none,
            names::list_settles(&list, Some(2), &sizes),
            "{spelling}"
        );
    }
    let unsourced = [typed("const char *"), json!({"type": "int"})];
    assert_eq!(none, names::list_settles(&unsourced, Some(2), &sizes));
    let seven: Vec<Value> = (0..7).map(|_| typed("int")).collect();
    assert_eq!(
        names::ListSettles {
            float: true,
            stack: false
        },
        names::list_settles(&seven, Some(7), &sizes)
    );
}

/// ATL-54 AC2: a measured float floor or stack floor above 0 still contradicts the chosen list,
/// which declares none, and check refuses it. The control is the same entry over no floor, clean.
#[test]
fn a_measured_float_or_stack_floor_contradicts_a_chosen_typed_list() {
    let with = names_with(const_entry(Some(chosen(2))));
    assert!(support::check(&with, &unbounded(|_| {})).is_empty());
    let floor = |value: u64| {
        json!({"floor": {"value": value, "source": "a test", "assumes": "a test",
                          "method": "a test", "task": "ABI-38"}})
    };
    for (key, code) in [
        ("float_arity", "fewer-floats-than-the-floor"),
        ("stack_arity", "fewer-stack-than-the-floor"),
    ] {
        let measured = unbounded(|r| {
            r.insert(key.into(), floor(1));
        });
        let codes: Vec<&str> = support::check(&with, &measured)
            .into_iter()
            .map(|f| f.code)
            .collect();
        assert!(codes.contains(&code), "{key}: {codes:?}");
    }
}

/// ATL-54 AC3: progress counts the float and stack ceilings the chosen list settles as a person's,
/// and the exact declaration follows. The control, the same entry without the arity: both open, a
/// person's, with what to choose.
#[test]
fn progress_counts_the_ceilings_a_chosen_list_settles_as_a_persons() {
    let measured = unbounded(|_| {});
    let elements = |names: &Map<String, Value>| {
        progress::library(&Inputs {
            measured: &measured,
            corpora: &[],
            hardware: None,
            names,
            known: &BTreeMap::new(),
            pages: &[],
            headers: support::pinned().headers(),
            others: &atlas_generate::flows::Nothing,
        })
        .entries
        .into_iter()
        .find(|e| e.row.key == nid(RENAME))
        .expect("the row")
        .row
        .progress
        .elements
    };
    let find = |all: &[progress::Element], what: &str| {
        all.iter()
            .find(|e| e.what == what)
            .cloned()
            .expect("the element")
    };
    let settled = elements(&names_with(const_entry(Some(chosen(2)))));
    for what in ["float ceiling", "stack ceiling"] {
        let e = find(&settled, what);
        assert!(e.person && e.established, "{e:?}");
    }
    assert!(find(&settled, "exact declaration").established);
    let open = elements(&names_with(const_entry(None)));
    for what in ["float ceiling", "stack ceiling"] {
        let e = find(&open, what);
        assert!(e.person && !e.established, "{e:?}");
        assert!(
            e.methods_text().contains("decision-15"),
            "{}",
            e.methods_text()
        );
    }
    assert!(!find(&open, "exact declaration").established);
}

/// ATL-54 AC7: an entry marked ready that the header declares unspecified is check's fault
/// `ready-but-unspecified`; the same entry with its list settled is not, and what it still misses
/// stays listed, not failed.
#[test]
fn ready_on_an_unspecified_declaration_is_a_fault() {
    let measured = unbounded(|_| {});
    let ready = |arity: Option<Value>| {
        let mut e = const_entry(arity);
        e["ready"] = json!(true);
        support::report(&names_with(e), Some(&measured), None, &[])
    };
    let report = ready(None);
    let fault = report
        .faults
        .iter()
        .find(|f| f.code == "ready-but-unspecified")
        .expect("a fault");
    assert_eq!("functions.sceKernelRename.ready", fault.at);
    assert!(
        fault.message.contains("waiting for exact arity"),
        "{}",
        fault.message
    );
    let report = ready(Some(chosen(2)));
    assert!(report.faults.is_empty(), "{:?}", report.faults);
    assert!(report.missing.iter().all(|m| m.code == "ready-but-missing"));
}

/// ATL-61: what the header would write less of than the entry says, by the generator's own
/// verdict. Without the arity the header writes `sceKernelRename()` and leaves out both
/// parameters, each as the entry writes it, with why; an entry that lists no parameter leaves out
/// the list and names none. The control is the chosen arity: the header writes the entry's list,
/// and nothing is left out.
#[test]
fn the_header_names_each_parameter_it_would_leave_out() {
    let measured = unbounded(|_| {});
    let carried = |names: &Map<String, Value>| {
        atlas_generate::generate::carried_declaration(&measured, names, &nid(RENAME), None)
            .expect("declared")
    };
    let less = carried(&names_with(const_entry(None)))
        .writes_less()
        .expect("the header writes less");
    assert_eq!(
        vec![
            (0, "const char *from".to_string()),
            (1, "const char *to".to_string())
        ],
        less.params
    );
    assert!(less.why.contains("no float ceiling"), "{}", less.why);
    let mut bare = const_entry(None);
    bare.as_object_mut().expect("entry").remove("params");
    let less = carried(&names_with(bare))
        .writes_less()
        .expect("an unspecified list writes less");
    assert!(less.params.is_empty(), "{:?}", less.params);
    assert_eq!("the names entry lists no parameter", less.why);
    // Control: the chosen arity settles the list, and the header writes it whole.
    let whole = carried(&names_with(const_entry(Some(chosen(2)))));
    assert_eq!(None, whole.writes_less());
    assert_eq!(
        Some(vec![
            "const char *from".to_string(),
            "const char *to".to_string()
        ]),
        whole.header.params()
    );
}

/// ATL-78 follow-up: a stack ceiling measured above 0 that no floor meets leaves the stack count
/// open, as check holds a fixed list to it (`stack-arity-not-exact`): progress counts it a
/// person's part, open until the chosen list settles it, never established by the ceiling alone.
/// The controls: a stack ceiling of 0, and a floor that meets the ceiling, are measured and
/// established, nobody's to choose.
#[test]
fn a_stack_ceiling_above_zero_alone_leaves_the_count_to_a_person() {
    let bounds = |b: Value| unbounded(move |r| drop(r.insert("stack_arity".into(), b)));
    let bound = |value: u64| {
        json!({"value": value, "callers": ["a test"], "source": "a test", "assumes": "a test",
               "method": "a test", "task": "ABI-31"})
    };
    let stack = |measured: &Value, names: &Map<String, Value>| {
        progress::library(&Inputs {
            measured,
            corpora: &[],
            hardware: None,
            names,
            known: &BTreeMap::new(),
            pages: &[],
            headers: support::pinned().headers(),
            others: &atlas_generate::flows::Nothing,
        })
        .entries
        .into_iter()
        .find(|e| e.row.key == nid(RENAME))
        .expect("the row")
        .row
        .progress
        .elements
        .into_iter()
        .find(|e| e.what == "stack ceiling")
        .expect("the element")
    };
    let open = bounds(json!({"ceiling": bound(3)}));
    let e = stack(&open, &names_with(const_entry(None)));
    assert!(e.person && !e.established, "{e:?}");
    assert!(
        e.methods_text().contains("chosen 0"),
        "{}",
        e.methods_text()
    );
    let e = stack(&open, &names_with(const_entry(Some(chosen(2)))));
    assert!(e.person && e.established, "{e:?}");
    for exact in [
        json!({"ceiling": bound(0)}),
        json!({"ceiling": bound(3), "floor": {"value": 3, "source": "a test",
               "assumes": "a test", "method": "a test", "task": "ABI-38"}}),
    ] {
        let e = stack(&bounds(exact), &names_with(const_entry(None)));
        assert!(!e.person && e.established, "{e:?}");
    }
}

/// The rename-like record with no integer ceiling measured (a library no caller corpus reaches, as
/// a PS5 one is today), its floor of 2 kept, and float and stack ceilings 0.
fn no_integer_ceiling() -> Value {
    let mut doc = measured();
    let record = &mut doc["functions"][nid(RENAME)];
    record["arity"]
        .as_object_mut()
        .expect("arity")
        .remove("ceiling");
    doc
}

fn integer_ceiling(measured: &Value, names: &Map<String, Value>) -> progress::Element {
    progress::library(&Inputs {
        measured,
        corpora: &[],
        hardware: None,
        names,
        known: &BTreeMap::new(),
        pages: &[],
        headers: support::pinned().headers(),
        others: &atlas_generate::flows::Nothing,
    })
    .entries
    .into_iter()
    .find(|e| e.row.key == nid(RENAME))
    .expect("the row")
    .row
    .progress
    .elements
    .into_iter()
    .find(|e| e.what == "integer ceiling")
    .expect("the element")
}

/// decision-39: the chosen number settles what the integer floor and ceiling leave open. With no
/// integer ceiling measured, a count chosen within the floor .. MAX with its source settles the
/// ceiling as the person's part: nothing waits on a caller any more (sceKernelGetDirectMemorySize
/// on PS5 7.00, chosen 0 from a reading, stayed open on the ceiling no corpus there measures). The
/// controls: no count chosen, and one below the measured floor, leave the ceiling a measurement's,
/// open; a measured ceiling is a measurement's whatever is chosen.
#[test]
fn a_chosen_count_settles_an_unmeasured_integer_ceiling() {
    let open = no_integer_ceiling();
    let e = integer_ceiling(&open, &names_with(const_entry(Some(chosen(2)))));
    assert!(e.person && e.established, "{e:?}");
    for control in [None, Some(chosen(1))] {
        let e = integer_ceiling(&open, &names_with(const_entry(control.clone())));
        assert!(!e.person && !e.established, "{control:?}: {e:?}");
    }
    let e = integer_ceiling(&measured(), &names_with(const_entry(Some(chosen(2)))));
    assert!(!e.person && e.established, "{e:?}");
}

/// The header's note beside a count chosen where no caller bounds it says the count is the
/// person's, never "arity >=N" as though nothing were chosen. The controls: with no count chosen
/// nothing fixes the list, so no note claims a choice; with a ceiling measured the note names the
/// bounds the choice was made within.
#[test]
fn the_note_beside_a_count_chosen_with_no_ceiling_says_the_choice() {
    let open = no_integer_ceiling();
    let header = header_over(&open, &names_with(const_entry(Some(chosen(2)))));
    assert!(
        header.contains("/* arity 2: a person's choice; no caller bounds it */"),
        "{header}"
    );
    assert!(!header.contains("arity >="), "{header}");
    let control = header_over(&open, &names_with(const_entry(None)));
    assert!(!control.contains("/* arity"), "{control}");
    let bounded = header_over(&measured(), &names_with(const_entry(Some(chosen(2)))));
    assert!(
        bounded.contains("arity 2: a person's choice within the measured floor 2 .. ceiling 3"),
        "{bounded}"
    );
}
