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

/// A missing bound offers 0..6 on that side (ps4-abi decision-39): with no ceiling and none of the
/// registers' arguments on the stack, 5 is within, 7 is not.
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
    // Its stack ceiling is 0: with none measured the values go on (atl-107.57).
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

/// atl-107.82: over a floor of 4 only FreeBSD's table gives, 2 chosen declares the list, and the
/// header, the evidence and progress say the floor that holds and what the table gives. The control:
/// the same floor corroborated refuses the 2 and offers 4 and on.
#[test]
fn a_count_chosen_below_a_floor_only_freebsds_table_gives_is_declared_and_says_so() {
    let over = |by: Option<&str>| {
        let mut m = measured();
        let arity = &mut m["functions"][nid(RENAME)]["arity"];
        arity["floor"]["value"] = json!(4);
        arity["floor"]["kernel_table"] = json!({
            "own_floor": null, "method": "a test", "assumes": "a test", "task": "ABI-89",
            "syscalls": [{"nr": 544, "freebsd_name": "procctl", "kernel_arity": 4,
                          "arguments": [0, 1, 2, 3], "corroborated_by": by}]});
        arity.as_object_mut().expect("arity").remove("ceiling");
        m
    };
    let names = names_with(entry(Some(chosen(2))));
    let codes = |m: &Value| -> Vec<&'static str> {
        support::check(&names, m)
            .into_iter()
            .map(|f| f.code)
            .collect()
    };
    let table = "FreeBSD's syscall table gives 4 for the same syscall number, and nothing \
                 corroborates it";
    let offer = |m: &Value| {
        let library = progress::library(&Inputs {
            measured: m,
            corpora: &[],
            hardware: None,
            names: &names_with(entry(None)),
            known: &BTreeMap::new(),
            pages: &[],
            headers: support::pinned().headers(),
            others: &atlas_generate::flows::Nothing,
        });
        let row = library
            .entries
            .into_iter()
            .find(|e| e.row.key == nid(RENAME));
        let elements = row.expect("the row").row.progress.elements;
        // As many arguments are asked for as the floor that holds, or the list, shows.
        assert_eq!(
            if m["functions"][nid(RENAME)]["arity"]["floor"]["kernel_table"]["syscalls"][0]
                ["corroborated_by"]
                .is_null()
            {
                2
            } else {
                4
            },
            elements
                .iter()
                .filter(|e| e.what.ends_with(" name"))
                .count()
        );
        let count = elements.iter().find(|e| e.what == "exact integer arity");
        count.expect("the element").methods_text()
    };

    let bare = over(None);
    assert_eq!(Vec::<&str>::new(), codes(&bare));
    let text = header_over(&bare, &names);
    assert!(
        text.contains("int sceKernelRename(char *from, char *to);")
            && text.contains(&format!("no caller bounds it ({table})")),
        "{text}"
    );
    let evidence = evidence_over(&bare, &names);
    assert!(
        evidence.contains(&format!(
            "within the measured floor 0 .. no ceiling ({table})"
        )),
        "{evidence}"
    );
    let offered = offer(&bare);
    assert!(
        offered.contains("an arity of 0..6 (floor 0 .. no ceiling") && offered.contains(table),
        "{offered}"
    );

    // The function's own floor and its ceiling both 2: the note still says what the table gives. The
    // control: the same bounds without the table's floor fix the count, and there is no note.
    let mut agreed = over(None);
    let arity = &mut agreed["functions"][nid(RENAME)]["arity"];
    arity["ceiling"] = measured()["functions"][nid(RENAME)]["arity"]["ceiling"].clone();
    arity["ceiling"]["value"] = json!(2);
    arity["floor"]["kernel_table"]["own_floor"] = json!(2);
    let note = "arity 2: a person's choice, the measured floor and ceiling";
    let text = header_over(&agreed, &names);
    assert!(text.contains(&format!("{note} ({table})")), "{text}");
    let arity = &mut agreed["functions"][nid(RENAME)]["arity"];
    arity["floor"]["value"] = json!(2);
    if let Some(floor) = arity["floor"].as_object_mut() {
        floor.remove("kernel_table");
    }
    assert!(!header_over(&agreed, &names).contains(note), "control");

    let corroborated = over(Some("AAAAAAAAAAA"));
    assert!(codes(&corroborated).contains(&"arity-outside-the-bounds"));
    let offered = offer(&corroborated);
    assert!(
        offered.contains("an arity of 4..6 (floor 4 .. no ceiling)") && !offered.contains(table),
        "control: {offered}"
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
/// chosen or one above 0, and no chosen arity each settle nothing; an empty list with 0 chosen settles both (ATL-78). The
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
    assert_eq!(both, names::list_settles(&seven, Some(7), &sizes));
    // atl-107.57: seven chosen says how many are on the stack beside a float too, and leaves the
    // float to the measurement. The controls: six say nothing of the stack beside a float, and an
    // unsourced type says nothing.
    let with_double = |n: usize| -> Vec<Value> {
        std::iter::once(typed("double"))
            .chain((0..n).map(|_| typed("int")))
            .collect()
    };
    assert_eq!(
        names::ListSettles {
            float: false,
            stack: true
        },
        names::list_settles(&with_double(7), Some(7), &sizes)
    );
    assert_eq!(none, names::list_settles(&with_double(6), Some(6), &sizes));
    let mut unsourced = with_double(7);
    unsourced[7] = json!({"type": "int"});
    assert_eq!(none, names::list_settles(&unsourced, Some(7), &sizes));
}

// --- atl-107.57: an arity above six, the parameters past the registers on the stack ---

/// A record with no integer ceiling, floor 2, and the float and stack bounds given: `None` where
/// nothing measured them.
fn past_the_registers(float: Option<Value>, stack: Option<Value>) -> Value {
    unbounded(|r| {
        r["arity"].as_object_mut().expect("arity").remove("ceiling");
        for (key, bounds) in [("float_arity", float), ("stack_arity", stack)] {
            if let Some(b) = bounds {
                r.insert(key.into(), b);
            }
        }
    })
}

fn a_bound(value: u64) -> Value {
    json!({"value": value, "callers": ["a test"], "source": "a test", "assumes": "a test",
           "method": "a test", "task": "ABI-31"})
}

/// `sceKernelRename(from, to, …)` of `types`, each named and sourced, the arity `n` chosen.
fn long_entry(types: &[&str], n: u64) -> Map<String, Value> {
    let mut e = entry(Some(chosen(n)));
    e["params"] = types
        .iter()
        .enumerate()
        .map(|(i, t)| {
            json!({"name": format!("p{i}"), "type": t, "sources": [freebsd(&["name", "type"])]})
        })
        .collect();
    names_with(e)
}

fn check_codes(names: &Map<String, Value>, measured: &Value) -> Vec<&'static str> {
    support::check(names, measured)
        .into_iter()
        .map(|f| f.code)
        .collect()
}

const SEVEN: [&str; 7] = [
    "void *",
    "char *",
    "int",
    "int",
    "int",
    "size_t",
    "const char *",
];
const SEVEN_DECLARED: &str = "int sceKernelRename(void *p0, char *p1, int p2, int p3, int p4, \
                              size_t p5, const char *p6);";

/// With no stack measurement, seven chosen with a source declare the seven parameters, and the
/// note and the evidence say that one is on the stack, that nothing measured it, and that it rests
/// on the source. The controls: the arity with no source is refused, without the arity the list is
/// pending and the header claims nothing, and two parameters say nothing of the stack.
#[test]
fn seven_chosen_with_a_source_are_declared_and_say_what_they_rest_on() {
    let measured = past_the_registers(None, None);
    let with = long_entry(&SEVEN, 7);
    let report = support::report(&with, Some(&measured), None, &[]);
    assert!(report.faults.is_empty(), "{:?}", report.faults);
    assert!(report.pending.is_empty(), "{:?}", report.pending);
    let text = header_over(&measured, &with);
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(flat.contains(SEVEN_DECLARED), "{text}");
    assert!(
        text.contains(
            "arity 7, 1 on the stack: a person's choice; nothing measured its stack arguments"
        ),
        "{text}"
    );
    assert!(
        text.contains("no float argument: the chosen parameter list's"),
        "{text}"
    );
    let evidence = evidence_over(&measured, &with);
    assert!(
        evidence.contains(
            "1 of them on the stack, one eightbyte each, from the seventh integer argument on: \
             nothing measured its stack arguments, and the number rests on the arity's source"
        ),
        "{evidence}"
    );

    let mut unsourced = with.clone();
    unsourced["functions"][0]["arity"] = json!({"value": 7});
    assert!(check_codes(&unsourced, &measured).contains(&"missing-source"));
    let mut without = with.clone();
    without["functions"][0]
        .as_object_mut()
        .expect("entry")
        .remove("arity");
    assert!(header_over(&measured, &without).contains("int sceKernelRename();"));
    let two = names_with(const_entry(Some(chosen(2))));
    assert!(!header_over(&measured, &two).contains("on the stack"));
    assert!(!evidence_over(&measured, &two).contains("on the stack, one"));
}

/// What the measurement knows of the stack holds the choice: a stack ceiling of 1 takes seven and
/// refuses eight, a stack floor of 2 refuses seven and takes eight, a stack ceiling of 0 and an
/// integer ceiling below six refuse seven. The refusal carries the stack's bound, and the text of
/// an accepted one says it. Each accepted count is the control of the refused one beside it.
#[test]
fn a_measured_stack_bound_holds_an_arity_above_six() {
    let eight: Vec<&str> = SEVEN.iter().copied().chain(["int"]).collect();
    let (seven, eight) = (long_entry(&SEVEN, 7), long_entry(&eight, 8));
    let ceiling = past_the_registers(None, Some(json!({"ceiling": a_bound(1)})));
    assert!(check_codes(&seven, &ceiling).is_empty());
    assert!(header_over(&ceiling, &seven).contains("its callers pass at most 1 on the stack"));
    let faults = support::check(&eight, &ceiling);
    let fault = faults
        .iter()
        .find(|f| f.code == "arity-outside-the-bounds")
        .expect("refused");
    assert!(
        fault
            .message
            .contains("its callers pass at most 1 on the stack"),
        "{}",
        fault.message
    );
    let facts = fault.arguments.as_ref().expect("the bound");
    assert_eq!(
        ("stack", 2, 1, false),
        (facts.class, facts.entered, facts.measured, facts.minimum)
    );
    assert!(faults
        .iter()
        .any(|f| f.code == "more-stack-than-the-ceiling"));

    let mut floor = a_bound(2);
    floor.as_object_mut().expect("a floor").remove("callers");
    let floor = past_the_registers(None, Some(json!({"floor": floor})));
    assert_eq!(
        vec!["fewer-stack-than-the-floor"],
        check_codes(&seven, &floor)
    );
    assert!(check_codes(&eight, &floor).is_empty());

    let none = past_the_registers(None, Some(json!({"ceiling": a_bound(0)})));
    assert!(check_codes(&seven, &none).contains(&"arity-outside-the-bounds"));
    // The rename-like record as it is: an integer ceiling of 3.
    assert!(check_codes(&seven, &measured_without_stack()).contains(&"arity-outside-the-bounds"));
}

fn measured_without_stack() -> Value {
    unbounded(|_| {})
}

/// The values offered go on over the stack only where the registers may be full: to the measured
/// stack ceiling, or to the eightbytes the measurement watches where none is. An integer ceiling
/// below six ends them there, whatever the stack holds.
#[test]
fn the_arities_offered_go_on_over_the_stack() {
    let last = |doc: &Value| *names::arity_choices(&doc["functions"][nid(RENAME)]).end();
    assert_eq!(22, last(&past_the_registers(None, None)));
    assert_eq!(
        7,
        last(&past_the_registers(
            None,
            Some(json!({"ceiling": a_bound(1)}))
        ))
    );
    assert_eq!(
        6,
        last(&past_the_registers(
            None,
            Some(json!({"ceiling": a_bound(0)}))
        ))
    );
    assert_eq!(3, last(&measured_without_stack()));
    let nothing = past_the_registers(None, None);
    let at = |n: usize| check_codes(&long_entry(&vec!["void *"; n], n as u64), &nothing);
    assert!(at(22).is_empty());
    assert_eq!(vec!["arity-outside-the-bounds"], at(23));
}

/// The limit where nothing bounds the stack is the measurement's own: the eightbytes atlas-probe
/// watches above the return address. No crate depends on both, so it is read from its source.
#[test]
fn the_stack_limit_is_what_the_probe_watches() {
    let trace =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../atlas-probe/src/trace.rs");
    let source = std::fs::read_to_string(trace).expect("the probe's trace");
    let slots = |s: &str| {
        s.split_once("pub const STACK_SLOTS: usize = ")
            .and_then(|(_, rest)| rest.split_once(';')?.0.parse::<u64>().ok())
    };
    assert_eq!(Some(names::MAX_STACK_ARITY), slots(&source));
    // Control: another number is read as another.
    let other = source.replace("STACK_SLOTS: usize = 16", "STACK_SLOTS: usize = 8");
    assert_eq!(Some(8), slots(&other));
}

/// A float takes an xmm register and none of the six: a `double` among six integers leaves the
/// stack empty, and among seven puts one there; a ninth `double` is on the stack too. A stack
/// ceiling of 0 takes the first and refuses the others, and a list with floats waits for the
/// measured float count as one of six or fewer does.
#[test]
fn a_float_takes_no_integer_register_in_a_mixed_list() {
    assert_eq!(0, names::stack_arguments(6, 8));
    assert_eq!(1, names::stack_arguments(7, 8));
    assert_eq!(2, names::stack_arguments(7, 9));
    let mixed = |ints: usize, doubles: usize| {
        let types: Vec<&str> = (0..doubles)
            .map(|_| "double")
            .chain((0..ints).map(|_| "void *"))
            .collect();
        long_entry(&types, ints as u64)
    };
    let floats = |n: u64| Some(json!({"ceiling": a_bound(n), "floor": a_bound(n)}));
    let over = |doubles: u64, stack: Option<u64>| {
        past_the_registers(
            floats(doubles),
            stack.map(|s| json!({"ceiling": a_bound(s)})),
        )
    };
    let report = |names: &Map<String, Value>, m: &Value| {
        let r = support::report(names, Some(m), None, &[]);
        let codes = |f: &[names::Fault]| f.iter().map(|f| f.code).collect::<Vec<_>>();
        (codes(&r.faults), codes(&r.pending))
    };
    assert_eq!((vec![], vec![]), report(&mixed(6, 1), &over(1, Some(0))));
    let (faults, _) = report(&mixed(7, 1), &over(1, Some(0)));
    assert!(
        faults.contains(&"more-stack-than-the-ceiling"),
        "{faults:?}"
    );
    assert_eq!((vec![], vec![]), report(&mixed(7, 1), &over(1, None)));
    // Nine doubles fill xmm0 to xmm7, which the measured 8 counts, and put one on the stack.
    assert_eq!((vec![], vec![]), report(&mixed(7, 9), &over(8, Some(2))));
    let (faults, _) = report(&mixed(7, 9), &over(8, Some(1)));
    assert!(
        faults.contains(&"more-stack-than-the-ceiling"),
        "{faults:?}"
    );
    // No float measured: the list does not say how many floats there are not.
    let (faults, pending) = report(&mixed(7, 1), &past_the_registers(None, None));
    assert_eq!((vec![], vec!["no-float-ceiling"]), (faults, pending));
}

/// A variadic list named past the registers is held to the stack's ceiling, never to a register
/// ceiling of six. The control is a stack ceiling that holds it.
#[test]
fn a_variadic_list_past_the_registers_is_held_to_the_stack() {
    let variadic = |stack: u64| {
        let mut m = past_the_registers(None, Some(json!({"ceiling": a_bound(stack)})));
        let record = &mut m["functions"][nid(RENAME)];
        record["variadic"]["value"] = json!(true);
        record["arity"]["ceiling"] = a_bound(6);
        let mut names = long_entry(&SEVEN, 7);
        let e = names["functions"][0].as_object_mut().expect("entry");
        e.remove("arity");
        e.insert("variadic".into(), json!(true));
        check_codes(&names, &m)
    };
    assert_eq!(vec!["more-stack-than-the-ceiling"], variadic(0));
    assert!(variadic(1).is_empty(), "{:?}", variadic(1));
}

/// Progress lists the seventh argument with its name and type a person's, and its class and width
/// as nothing measures them, never as waiting on a caller. The control is the first argument,
/// whose class is measured, and the list of two, which has no seventh.
#[test]
fn progress_counts_a_stack_argument_a_persons() {
    let measured = past_the_registers(None, None);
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
    let all = elements(&long_entry(&SEVEN, 7));
    let find = |what: &str| all.iter().find(|e| e.what == what).expect(what);
    for what in [
        "arg 6 name",
        "arg 6 type",
        "stack ceiling",
        "exact declaration",
    ] {
        assert!(find(what).established, "{:?}", find(what));
    }
    for what in ["arg 6 class", "arg 6 width"] {
        let e = find(what);
        assert!(!e.established);
        assert!(
            !e.methods.contains(&progress::Method::CorpusOrConsole),
            "{e:?}"
        );
    }
    assert!(find("arg 0 class").established);
    let two = elements(&names_with(const_entry(Some(chosen(2)))));
    assert!(!two.iter().any(|e| e.what.starts_with("arg 6")));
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

// --- the registers measured full: an integer floor and ceiling of six ---

/// [`past_the_registers`] with the integer arity measured exactly six and the stack ceiling given.
fn registers_full(stack: u64) -> Value {
    let mut measured = past_the_registers(None, Some(json!({"ceiling": a_bound(stack)})));
    let mut floor = a_bound(6);
    floor.as_object_mut().expect("a floor").remove("callers");
    measured["functions"][nid(RENAME)]["arity"] = json!({"floor": floor, "ceiling": a_bound(6)});
    measured
}

/// Six measured exactly are the registers, not the whole count: seven chosen beside a stack ceiling
/// of 1 give the seventh argument its elements in progress. The control: six chosen, or none, give
/// no seventh.
#[test]
fn seven_chosen_over_six_measured_registers_count_the_seventh() {
    let measured = registers_full(1);
    let counted = |names: &Map<String, Value>| {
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
        let entry = library
            .entries
            .into_iter()
            .find(|e| e.row.key == nid(RENAME))
            .expect("the row");
        (0..9)
            .filter(|i| {
                let type_of = format!("arg {i} type");
                entry
                    .row
                    .progress
                    .elements
                    .iter()
                    .any(|e| e.what == type_of)
            })
            .count()
    };
    let bare = |arity: Option<Value>| {
        let mut e = entry(arity);
        e["params"] = json!([{"type": "void *"}]);
        names_with(e)
    };
    assert_eq!(7, counted(&bare(Some(chosen(7)))));
    assert_eq!(6, counted(&bare(Some(chosen(6)))));
    assert_eq!(6, counted(&bare(None)));
}

/// The evidence of seven chosen over six measured says that the measured bounds count registers,
/// never that seven lies within them. The control: a count of three within its bounds is said as
/// before.
#[test]
fn the_evidence_says_the_measured_bounds_count_registers() {
    let measured = registers_full(1);
    let evidence = evidence_over(&measured, &long_entry(&SEVEN, 7));
    assert!(
        evidence.contains(
            "gives 7 integer argument(s), 6 of them in registers, which the measured floor 6 .. \
             ceiling 6 counts alone"
        ),
        "{evidence}"
    );
    assert!(!evidence.contains("within the measured"), "{evidence}");
    let measured = past_the_registers(None, None);
    let evidence = evidence_over(&measured, &long_entry(&SEVEN[..3], 3));
    assert!(
        evidence.contains(
            "gives 3 integer argument(s), within the measured floor 2 .. no ceiling, which do not \
             fix the number alone"
        ),
        "{evidence}"
    );
}

/// Eight chosen over six measured registers and a stack ceiling of 1 break the stack's bound, not
/// the integer ceiling, which seven passes too. The control: a ceiling of three, below the
/// registers, is itself what four breaks.
#[test]
fn a_count_past_full_registers_breaks_the_stack_bound() {
    let measured = registers_full(1);
    let conflict = |types: &[&str], measured: &Value| {
        support::check(&long_entry(types, types.len() as u64), measured)
            .into_iter()
            .find(|f| f.code == "arity-outside-the-bounds")
            .map(|f| {
                let a = f.arguments.expect("the bound");
                (a.class, a.entered, a.measured, a.minimum)
            })
    };
    let eight: Vec<&str> = SEVEN.iter().copied().chain(["int"]).collect();
    assert_eq!(None, conflict(&SEVEN, &measured));
    assert_eq!(Some(("stack", 2, 1, false)), conflict(&eight, &measured));
    let mut three = registers_full(1);
    three["functions"][nid(RENAME)]["arity"] = json!({"ceiling": a_bound(3)});
    assert_eq!(
        Some(("integer", 4, 3, false)),
        conflict(&SEVEN[..4], &three)
    );
}

/// The parameter a register reaches is found by its number, not by its place in the list: a float
/// before it takes no register. The control: with no float the two are the same.
#[test]
fn an_argument_is_found_past_a_float() {
    let sizes = BTreeMap::<String, u64>::new();
    let list =
        |types: &[&str]| -> Vec<Value> { types.iter().map(|t| json!({"type": t})).collect() };
    let none = Map::new();
    let of = |params: &[Value], argument| {
        names::param_of_argument(params, argument, &none, &json!({}))
            .and_then(|p| p["type"].as_str().map(str::to_string))
    };
    let mixed = list(&["double", "int", "void *"]);
    assert_eq!(Some("int"), of(&mixed, 0).as_deref());
    assert_eq!(Some("void *"), of(&mixed, 1).as_deref());
    assert_eq!(None, of(&mixed, 2));
    assert_eq!(3, names::place_of_argument(&mixed, 2, &sizes));
    assert_eq!(None, names::argument_at_place(&mixed, 0, &sizes));
    assert_eq!(Some(2), names::argument_at_place(&mixed, 3, &sizes));
    let plain = list(&["long", "int", "void *"]);
    assert_eq!(Some("long"), of(&plain, 0).as_deref());
    assert_eq!(2, names::place_of_argument(&plain, 2, &sizes));
    assert_eq!(Some(0), names::argument_at_place(&plain, 0, &sizes));
}

/// A type whose place is not known hides nothing before it: the numbers up to it are those the
/// steps count, and only from it on is each parameter that is no float taken for one integer. The
/// control: the same list without it, whose numbers are all the steps'.
#[test]
fn a_type_with_no_place_leaves_the_numbers_before_it() {
    let list =
        |types: &[&str]| -> Vec<Value> { types.iter().map(|t| json!({"type": t})).collect() };
    let mut names = Map::new();
    names.insert("structures".into(), json!([]));
    let sizes = names::structure_sizes(&names, &json!({}));
    let numbers = |types: &[&str]| {
        let params = list(types);
        let known = names::integer_positions(&params, &sizes);
        let all = names::argument_numbers(&params, &sizes);
        for (k, a) in known.iter().zip(&all) {
            assert!(k.is_none() || *k == a.map(|a| a as u64), "{types:?}");
        }
        (known.iter().flatten().count(), all)
    };
    for unplaced in ["SceUnknownThing", "int[4]"] {
        assert_eq!(
            (1, vec![None, Some(0), Some(1), None, Some(2)]),
            numbers(&["double", "void *", unplaced, "float", "int"]),
            "{unplaced}"
        );
    }
    assert_eq!(
        (3, vec![None, Some(0), Some(1), None, Some(2)]),
        numbers(&["double", "void *", "long", "float", "int"])
    );
}

/// atl-107.83: an entry that declares variadic a function measured so settles the count with the
/// source of `variadic`, and its arguments are the parameters listed, whatever the measured floor.
/// The controls: the same entry with no source for it, and the same entry over a function measured
/// fixed, whose bounds count as before.
#[test]
fn a_sourced_variadic_settles_the_count_of_a_function_measured_so() {
    let progress = |variadic: bool, sourced: bool| {
        let mut entry = entry(None);
        entry["variadic"] = json!(true);
        if sourced {
            entry["sources"] = json!([freebsd(&["returns"]), freebsd(&["variadic"])]);
        }
        let mut doc = measured();
        let record = &mut doc["functions"][nid(RENAME)];
        // The register save area stores rsi..r9, so the floor counts past the fixed parameters.
        record["arity"] = json!({"floor": {"value": 6, "source": "a test", "assumes": "a test",
            "method": "a test", "task": "ABI-1"}});
        for bounds in ["float_arity", "stack_arity"] {
            record.as_object_mut().expect("a record").remove(bounds);
        }
        record["variadic"]["value"] = json!(variadic);
        let names = names_with(entry);
        let library = progress::library(&Inputs {
            names: &names,
            measured: &doc,
            hardware: None,
            corpora: &[],
            pages: &[],
            known: &BTreeMap::new(),
            headers: support::pinned().headers(),
            others: &atlas_generate::flows::Nothing,
        });
        let row = library
            .entries
            .into_iter()
            .find(|e| e.row.key == nid(RENAME))
            .expect("the row")
            .row;
        let of = |what: &str| {
            let e = row.progress.elements.iter().find(|e| e.what == what);
            e.expect("the element").established
        };
        let counts = [
            "integer ceiling",
            "exact integer arity",
            "float ceiling",
            "stack ceiling",
        ]
        .map(of);
        let names = row.progress.elements.iter();
        (counts, names.filter(|e| e.what.ends_with(" name")).count())
    };
    assert_eq!(progress(true, true), ([true; 4], 2));
    assert_eq!(progress(true, false), ([false; 4], 2));
    assert_eq!(progress(false, true), ([false; 4], 6));
}
