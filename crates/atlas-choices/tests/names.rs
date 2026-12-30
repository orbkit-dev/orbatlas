// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Plant one contradiction at a time between names/ and measured/ and require the check to refuse
//! it. ps4-abi ABI-3 AC5, ported in ps4-abi ABI-14; the names are the Python's.
//!
//! ⚠ Paired both ways. The test names document (atlas-testkit's synthetic libSceIme.names.yaml)
//! against the measurement written for it (synthetic/libSceIme.measured.json) must PASS, and so must
//! the shapes the schema deliberately allows. Without those the refusals would also be satisfied by
//! a checker that rejects everything. No file of the reference data is read here (decision-22):
//! that every names file of orbdata's HEAD passes is parity.rs's rule.

use std::collections::BTreeSet;

mod support;

use atlas_choices::names::{self, is_filler, read, Fault, SCHEMA};
use atlas_shared::nid;
use atlas_shared::types::type_size;
use serde_json::{json, Map, Value};
use support::check;

const PARAM_INIT: &str = "WmYDzdC4EHI"; // sceImeParamInit: floor 1, one pointer, 96 bytes written
const STRUCT: &str = "libSceIme:WmYDzdC4EHI:arg0";

/// The measurement of libSceIme written by hand for these tests (atlas-testkit's
/// synthetic/libSceIme.measured.json): the facts the test names document's notes state, every
/// address and sha256 invented, no ceiling.
fn real_measured() -> Value {
    let path = atlas_testkit::synthetic("libSceIme.measured.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).expect("JSON")
}

/// That measurement with the bounds the test names document's fixed lists need laid over it: it
/// has no ceiling for sceImeParamInit, sceImeOpen or sceImeGetPanelSize, so their
/// parameter lists are not exact (ps4-abi ABI-97). ⚠ Written here, never under measured/.
fn measured() -> Value {
    exact(real_measured())
}

/// `doc` with each of the three functions' integer ceiling set to its floor, and its float and stack
/// ceilings to 0: a measurement a test writes so a fixed list is exact.
fn exact(mut doc: Value) -> Value {
    for nid in [PARAM_INIT, "RPydv-Jr1bc", "ziPDcIjO0Vk"] {
        let record = &mut doc["functions"][nid];
        let floor = record["arity"]["floor"]["value"].clone();
        let bound = |value: Value| {
            json!({"value": value, "callers": ["some.sprx:fn_10:0x20"],
                   "source": "a ceiling written for a test",
                   "assumes": "nothing: a test wrote it", "method": "written by hand",
                   "task": "ABI-97"})
        };
        record["arity"]["ceiling"] = bound(floor);
        record["float_arity"] = json!({"ceiling": bound(json!(0))});
        record["stack_arity"] = json!({"ceiling": bound(json!(0))});
    }
    doc
}

fn names_text() -> String {
    std::fs::read_to_string(atlas_testkit::synthetic("libSceIme.names.yaml"))
        .expect("the test names document")
}

fn real_names() -> Map<String, Value> {
    read(&names_text()).expect("the test names document reads")
}

/// A measured document written here rather than measured: the written libSceIme measurement has no ceiling
/// and no int-class argument, because ps4-abi ABI-1 measures the callee side only, and two rules can only
/// be planted against a measurement that has them. `test_the_synthetic_measurements_are_valid`
/// checks it against the schema.
fn synthetic() -> Value {
    json!({
        "schema": "ps4-abi/4",
        "library": "libSceIme",
        "module": "libSceIme",
        "image": {"name": "libSceIme.sprx", "source_path": "/system/common/lib/libSceIme.sprx",
                  "sha256": "0".repeat(64), "firmware": "11.00"},
        "tools": [{"name": "abi-core/tests/names.rs", "revision": format!("sha256:{}", "0".repeat(64)),
                   "note": "a measurement written by hand for a test, never under measured/"}],
        "pins": [],
        "functions": {
            PARAM_INIT: {
                "nid": PARAM_INIT, "library": "libSceIme", "address": "0x590",
                "arity": {
                    "floor": {"value": 1, "source": "the callee", "assumes": "one path",
                              "method": "sigprobe"},
                    "ceiling": {"value": 2, "callers": ["some.sprx:fn_10:0x20"],
                                "source": "one caller",
                                "assumes": "the caller was compiled against Sony's prototype",
                                "method": "sigprobe calls[]"},
                },
                "widths": [{"position": 0, "bits": 64, "method": "sigprobe"},
                           {"position": 1, "bits": 32, "method": "sigprobe"}],
                "classes": [{"position": 0, "class": "pointer", "method": "sigprobe"},
                            {"position": 1, "class": "int", "method": "sigprobe"}],
                "callers": [{"id": "some.sprx:fn_10:0x20",
                             "image_sha256": "1".repeat(64),
                             "first_call": true}],
                "not_established": {"variadic": "not read"},
                "assumptions": {"import_call_returns": "placeholder",
                                "ceiling_from_first_call": true},
            },
        },
        "structures": {
            STRUCT: {
                "from": {"function_nid": PARAM_INIT, "arg": 0},
                "write_extent": {"bytes": 16, "method": "write extent",
                         "assumes": "the object begins there"},
                "access_extent": {"bytes": 4, "method": "access extent",
                                  "assumes": "the object begins there"},
                "accesses": [{"offset": 0, "width": 4, "access": "write", "zero": false,
                              "evidence": "observed", "at": "0x599", "method": "sigprobe"}],
                "holes": [{"offset": 4, "bytes": 12,
                           "note": "nothing reached it; it may be padding or a field this call \
                                    had no value for"}],
                "not_established": {"fields_complete": "an offset absent was not accessed"},
            },
        },
    })
}

fn synthetic_names(functions: Value, structures: Value) -> Map<String, Value> {
    let mut doc = json!({"schema": SCHEMA, "library": "libSceIme",
                         "functions": functions, "structures": structures});
    sourced(&mut doc);
    doc.as_object().expect("an object").clone()
}

/// A source of the right shape and no truth, for a document written for a test (ps4-abi decision-18).
fn test_source(parts: &[&str]) -> Value {
    json!({"for": parts, "kind": "reading", "image": "libSceIme.sprx", "at": "0x0",
           "note": "a source written for a test"})
}

/// Every entry of `doc` without sources given one backing each of its names and types, so that a
/// test about something else is not refused for want of a source.
fn sourced(doc: &mut Value) {
    let stamp = |entry: &mut Value, parts: &[&str]| {
        if let Some(e) = entry.as_object_mut() {
            let parts: Vec<&str> = parts.iter().copied().filter(|p| *p != "-").collect();
            if !e.contains_key("sources") && !parts.is_empty() {
                e.insert("sources".into(), json!([test_source(&parts)]));
            }
        }
    };
    for f in doc["functions"].as_array_mut().into_iter().flatten() {
        let unmeasured = if f["unmeasured"] == true {
            "function"
        } else {
            "-"
        };
        let returns = if f.get("returns").is_some() {
            "returns"
        } else {
            "-"
        };
        for p in f
            .get_mut("params")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            let name = if p.get("name").is_some() { "name" } else { "-" };
            stamp(p, &[name, "type"]);
        }
        stamp(f, &[returns, unmeasured]);
    }
    for s in doc["structures"].as_array_mut().into_iter().flatten() {
        for field in s
            .get_mut("fields")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            stamp(field, &["name", "type"]);
        }
        stamp(s, &["structure"]);
    }
}

fn function<'d>(doc: &'d mut Map<String, Value>, name: &str) -> &'d mut Value {
    doc["functions"]
        .as_array_mut()
        .expect("functions")
        .iter_mut()
        .find(|f| f["function"] == name)
        .expect("the function is named")
}

fn structure<'d>(doc: &'d mut Map<String, Value>, name: &str) -> &'d mut Value {
    doc["structures"]
        .as_array_mut()
        .expect("structures")
        .iter_mut()
        .find(|s| s["structure"] == name)
        .expect("the structure is named")
}

fn obj(v: &mut Value) -> &mut Map<String, Value> {
    v.as_object_mut().expect("an object")
}

#[track_caller]
fn reject(names: &Map<String, Value>, code: &str, measurements: &Value, at: Option<&str>) {
    let faults = check(names, measurements);
    let matching: Vec<&Fault> = faults.iter().filter(|f| f.code == code).collect();
    assert!(!matching.is_empty(), "expected {code}, got {faults:#?}");
    if let Some(at) = at {
        assert!(
            matching.iter().any(|f| f.at.contains(at)),
            "{code} reported at {:?}",
            matching.iter().map(|f| &f.at).collect::<Vec<_>>()
        );
    }
}

#[track_caller]
fn accept(names: &Map<String, Value>, measurements: &Value) {
    assert_eq!(Vec::<Fault>::new(), check(names, measurements));
}

fn codes(names: &Map<String, Value>, measurements: &Value) -> Vec<&'static str> {
    check(names, measurements).iter().map(|f| f.code).collect()
}

/// What is pending, waiting for exact arity (ps4-abi ABI-97, option D): not a contradiction.
fn waits(names: &Map<String, Value>, measurements: &Value) -> Vec<&'static str> {
    support::report(names, Some(measurements), None, &[])
        .pending
        .iter()
        .map(|f| f.code)
        .collect()
}

/// Neither a contradiction nor anything pending: every fixed list exact.
#[track_caller]
fn settled(names: &Map<String, Value>, measurements: &Value) {
    let r = support::report(names, Some(measurements), None, &[]);
    assert_eq!(
        (Vec::<Fault>::new(), Vec::<Fault>::new()),
        (r.faults, r.pending)
    );
}

// --- the controls ---------------------------------------------------------------------------------

/// The control for every refusal below. If this fails, none of them mean anything.
#[test]
fn test_the_test_names_file_is_consistent_with_its_measurements() {
    accept(&real_names(), &measured());
    settled(&real_names(), &measured());
    accept(&real_names(), &real_measured());
    // Option D: over the measurement without the ceilings laid over it, every fixed list rests on
    // floors alone and is pending; sceImeClose names no parameter and waits for nothing.
    let pending: BTreeSet<String> =
        support::report(&real_names(), Some(&real_measured()), None, &[])
            .pending
            .iter()
            .map(|p| p.at.clone())
            .collect();
    assert_eq!(
        BTreeSet::from([
            "functions.sceImeGetPanelSize.params".to_string(),
            "functions.sceImeOpen.params".to_string(),
            "functions.sceImeParamInit.params".to_string()
        ]),
        pending
    );
}

/// The control for [`exact`]: over the real measurement, the test document's fixed lists rest on
/// floors alone, which is what ps4-abi ABI-97 refuses.
#[test]
fn the_test_document_is_exact_only_over_the_bounds_the_test_writes() {
    let found = waits(&real_names(), &real_measured());
    for code in ["no-arity-ceiling", "no-float-ceiling", "no-stack-ceiling"] {
        assert!(found.contains(&code), "{code} in {found:?}");
    }
}

/// A names file is not required to be complete. A NID with no entry gets no declaration.
#[test]
fn test_naming_four_of_fifty_four_exports_is_allowed() {
    let doc = real_names();
    let named = doc["functions"].as_array().expect("functions").len();
    assert!(
        named
            < measured()["functions"]
                .as_object()
                .expect("functions")
                .len()
    );
    accept(&doc, &measured());
}

#[test]
fn test_a_function_nothing_measured_is_allowed_when_it_says_so() {
    let doc = synthetic_names(
        json!([{"function": "sceImeThisNameIsInNoMeasurement", "returns": "int32_t",
                "unmeasured": true}]),
        json!([]),
    );
    accept(&doc, &measured());
}

/// The honest declaration for a layout nobody measured: a forward declaration.
#[test]
fn test_an_opaque_structure_needs_no_measurement_at_all() {
    let doc = synthetic_names(
        json!([]),
        json!([{"id":"str_ecbd5d412d227d5ed7c8402fed899a11cab4b183e542a78d6f3639b6601900bf", "structure": "SceImeKeyboardResourceIdArray", "opaque": true}]),
    );
    accept(&doc, &measured());
}

/// The control for the rule that a NAMED field needs measured bytes under it.
#[test]
fn test_filler_over_bytes_nothing_touched_is_allowed() {
    let doc = synthetic_names(
        json!([]),
        json!([{"id":"str_894b5c1765d50ecb623e9eb45605d921d18d9edbc3f98a8734eb5baf3c90986f", "structure": "SceImeParam", "measured": STRUCT, "fields": [
            {"offset": 0, "name": "size", "type": "uint32_t"},
            {"offset": 4, "name": "unmeasured4", "type": "uint8_t[12]"}]}]),
    );
    accept(&doc, &synthetic());
}

// --- parameters against the floor and the ceiling -------------------------------------------------

#[test]
fn test_more_parameters_than_the_measured_ceiling() {
    let doc = param_init(json!([{ "name": "param", "type": "SceImeParam *"},
            {"name": "second", "type": "uint32_t"},
            {"name": "third", "type": "uint32_t"}]));
    reject(&doc, "more-than-the-ceiling", &synthetic(), None);
}

/// The control: where the floor equals the ceiling of 2 and nothing else is passed, two parameters
/// pass. ps4-abi ABI-97: a floor of 1 below the same ceiling leaves the number open, and the list is pending
/// — not a contradiction.
#[test]
fn test_as_many_parameters_as_the_ceiling_allows_is_not_a_refusal() {
    let doc = two_ints();
    settled(&doc, &exact_synthetic());
    accept(&doc, &synthetic());
    assert!(waits(&doc, &synthetic()).contains(&"arity-not-exact"));
}

// --- a fixed list only where the measurement fixes it (ps4-abi ABI-97, decision-14) ------------------------

/// A measured bound written for a test.
fn measured_bound(value: u64) -> Value {
    json!({"value": value, "callers": ["some.sprx:fn_10:0x20"], "source": "a bound written for a test",
           "assumes": "nothing: a test wrote it", "method": "written by hand", "task": "ABI-97"})
}

/// [`synthetic`] with sceImeParamInit's shape fixed: two integer arguments, floor and ceiling, no
/// float and no stack argument, measured not variadic.
fn exact_synthetic() -> Value {
    let mut doc = synthetic();
    let r = &mut doc["functions"][PARAM_INIT];
    r["arity"]["floor"]["value"] = json!(2);
    r["float_arity"] = json!({"ceiling": measured_bound(0)});
    r["stack_arity"] = json!({"ceiling": measured_bound(0)});
    r["variadic"] = json!({"value": false, "method": "the prologue", "task": "ABI-6"});
    r["not_established"] = json!({"end": "a test wrote this record"});
    doc
}

fn param_init(params: Value) -> Map<String, Value> {
    synthetic_names(
        json!([{"function": "sceImeParamInit", "returns": "int32_t", "params": params}]),
        opaque_param(),
    )
}

/// A pointer needs a declaration of its pointee, even when this test measures no layout.
fn opaque_param() -> Value {
    json!([{"id":"str_894b5c1765d50ecb623e9eb45605d921d18d9edbc3f98a8734eb5baf3c90986f",
            "structure": "SceImeParam", "opaque": true}])
}

fn two_ints() -> Map<String, Value> {
    param_init(json!([{"name": "param", "type": "SceImeParam *"},
                      {"name": "second", "type": "uint32_t"}]))
}

/// AC1: each bound a fixed list rests on, taken away, refuses it. The control is the exact record.
#[test]
fn a_fixed_list_needs_every_bound_the_measurement_can_give() {
    settled(&two_ints(), &exact_synthetic());
    let without = |path: &[&str]| {
        let mut doc = exact_synthetic();
        let mut at = &mut doc["functions"][PARAM_INIT];
        for key in &path[..path.len() - 1] {
            at = &mut at[*key];
        }
        obj(at).remove(path[path.len() - 1]);
        doc
    };
    for (path, code) in [
        (&["arity", "ceiling"][..], "no-arity-ceiling"),
        (&["float_arity", "ceiling"][..], "no-float-ceiling"),
        (&["stack_arity", "ceiling"][..], "no-stack-ceiling"),
        (&["variadic"][..], "variadic-not-measured"),
    ] {
        assert_eq!(vec![code], waits(&two_ints(), &without(path)), "{path:?}");
    }
    // A floor below the ceiling, for each kind of argument.
    let mut open = exact_synthetic();
    open["functions"][PARAM_INIT]["float_arity"]["ceiling"]["value"] = json!(1);
    assert_eq!(vec!["float-arity-not-exact"], waits(&two_ints(), &open));
    let mut open = exact_synthetic();
    open["functions"][PARAM_INIT]["stack_arity"]["ceiling"]["value"] = json!(1);
    assert_eq!(vec!["stack-arity-not-exact"], waits(&two_ints(), &open));
}

/// ⚠ A floor FreeBSD's syscall table raised and no export corroborates is not exact (ps4-abi decision-28):
/// the same record with the table's syscall corroborated is the control.
#[test]
fn a_floor_only_freebsds_table_gives_does_not_fix_a_list() {
    let with_table = |by: Option<&str>| {
        let mut doc = exact_synthetic();
        doc["functions"][PARAM_INIT]["arity"]["floor"]["kernel_table"] = json!({
            "own_floor": 1, "commit": "5ed7eb0d97ba", "method": "a table", "assumes": "one",
            "syscalls": [{"nr": 1, "freebsd_name": "exit", "kernel_arity": 2,
                          "arguments": [0, 1], "corroborated_by": by}]});
        doc
    };
    settled(&two_ints(), &with_table(Some("AAAAAAAAAAA")));
    assert_eq!(
        vec!["arity-not-exact"],
        waits(&two_ints(), &with_table(None))
    );
}

/// atl-107.82: a floor only FreeBSD's syscall table gives, for a number nothing corroborates, holds
/// no count: the counts from the function's own floor on are offered and accepted, and the bounds
/// say what the table gives. The controls: the same floor corroborated holds, a count below the
/// function's own floor is refused either way, and with no count chosen the list waits, also where
/// the table's floor is above the ceiling.
#[test]
fn a_floor_only_freebsds_table_gives_holds_no_choice() {
    let over = |by: Option<&str>, own: Option<u64>, ceiling: Option<u64>| {
        let mut doc = exact_synthetic();
        let arity = &mut doc["functions"][PARAM_INIT]["arity"];
        arity["floor"]["value"] = json!(4);
        arity["floor"]["kernel_table"] = json!({
            "own_floor": own, "commit": "5ed7eb0d97ba", "method": "a table", "assumes": "one",
            "syscalls": [{"nr": 544, "freebsd_name": "procctl", "kernel_arity": 4,
                          "arguments": [0, 1, 2, 3], "corroborated_by": by}]});
        match ceiling {
            Some(c) => arity["ceiling"]["value"] = json!(c),
            None => {
                obj(arity).remove("ceiling");
            }
        }
        doc
    };
    let with_count = |params: Map<String, Value>, n: u64| {
        let mut doc = params;
        doc["functions"][0]["arity"] = json!({"value": n, "sources": [test_source(&["arity"])]});
        doc
    };
    let offered = |m: &Value| names::arity_choices(&m["functions"][PARAM_INIT]);
    let two = with_count(two_ints(), 2);
    let by = Some("AAAAAAAAAAA");

    let bare = over(None, None, None);
    settled(&two, &bare);
    assert_eq!((0, 6), offered(&bare).into_inner());
    let words = names::bounds_phrase(&bare["functions"][PARAM_INIT]);
    assert!(
        words.starts_with("floor 0 .. no ceiling")
            && words.contains("FreeBSD's syscall table gives 4")
            && words.contains("nothing corroborates it"),
        "{words}"
    );
    let corroborated = over(by, None, None);
    assert_eq!((4, 6), offered(&corroborated).into_inner());
    assert_eq!(
        "floor 4 .. no ceiling",
        names::bounds_phrase(&corroborated["functions"][PARAM_INIT])
    );
    for code in ["arity-outside-the-bounds", "fewer-than-the-floor"] {
        assert!(codes(&two, &corroborated).contains(&code), "{code}");
        // The function's own floor, 3, holds beside the table's 4.
        assert!(
            codes(&two, &over(None, Some(3), None)).contains(&code),
            "{code}"
        );
    }
    settled(&two, &over(None, Some(2), None));

    assert_eq!(vec!["no-arity-ceiling"], waits(&two_ints(), &bare));
    let below = over(None, None, Some(2));
    settled(&two, &below);
    assert_eq!(vec!["arity-not-exact"], waits(&two_ints(), &below));
    let why = support::report(&two_ints(), Some(&below), None, &[]).pending;
    assert!(
        why[0]
            .message
            .contains("nothing says which of the two is wrong")
            && !why[0].message.contains("lies between"),
        "{}",
        why[0].message
    );
    let none = over(None, None, Some(0));
    assert_eq!(
        vec!["arity-not-exact"],
        waits(&param_init(json!([])), &none)
    );
    assert!(!names::measured_none(&none["functions"][PARAM_INIT]));
    settled(&with_count(param_init(json!([])), 0), &none);
}

/// AC1, finding 2: a `double` takes a vector register and no integer one, so the pointer after it
/// is integer argument 0 — the position classes[] and widths[] name. The control is the same list
/// where the float ceiling does not allow the double.
#[test]
fn a_float_parameter_takes_no_integer_position() {
    let mut record = exact_synthetic();
    let r = &mut record["functions"][PARAM_INIT];
    r["arity"]["floor"]["value"] = json!(1);
    r["arity"]["ceiling"]["value"] = json!(1);
    r["float_arity"] = json!({"floor": measured_bound(1), "ceiling": measured_bound(1)});
    let doc = param_init(json!([{"name": "scale", "type": "double"},
                                {"name": "param", "type": "SceImeParam *"}]));
    accept(&doc, &record);
    record["functions"][PARAM_INIT]["float_arity"] = json!({"ceiling": measured_bound(0)});
    assert_eq!(vec!["more-floats-than-the-ceiling"], codes(&doc, &record));
    // Counted by position in the list, the double would stand where a use showed a pointer.
    let ints = param_init(json!([{"name": "scale", "type": "uint64_t"},
                                 {"name": "param", "type": "SceImeParam *"}]));
    assert!(codes(&ints, &exact_synthetic()).contains(&"type-not-a-pointer"));
}

/// AC1, finding 2: a structure passed by value takes registers nothing here can name. The control
/// is the same structure passed by pointer.
#[test]
fn a_structure_by_value_is_not_a_fixed_list() {
    let structures = json!([{"id":"str_894b5c1765d50ecb623e9eb45605d921d18d9edbc3f98a8734eb5baf3c90986f", "structure": "SceImeParam", "measured": STRUCT, "fields": [
        {"offset": 0, "name": "size", "type": "uint32_t"},
        {"offset": 4, "name": "unmeasured4", "type": "uint8_t[12]"}]}]);
    let doc = |first: &str| {
        synthetic_names(
            json!([{"function": "sceImeParamInit", "returns": "int32_t", "params": [
                {"name": "param", "type": first}, {"name": "second", "type": "uint32_t"}]}]),
            structures.clone(),
        )
    };
    accept(&doc("SceImeParam *"), &exact_synthetic());
    assert!(codes(&doc("SceImeParam"), &exact_synthetic()).contains(&"by-value-aggregate"));
}

/// AC2: `(void)` is a fixed list of none, held to every bound as any other. The control has them all.
#[test]
fn void_needs_every_ceiling_at_zero() {
    let none = param_init(json!([]));
    let mut record = exact_synthetic();
    let r = &mut record["functions"][PARAM_INIT];
    r["arity"] = json!({"ceiling": measured_bound(0)});
    r["widths"] = json!([]);
    r["classes"] = json!([]);
    settled(&none, &record);
    for key in ["float_arity", "stack_arity"] {
        let mut open = record.clone();
        obj(&mut open["functions"][PARAM_INIT]).remove(key);
        assert_eq!(1, waits(&none, &open).len(), "{key}");
    }
    let mut open = record.clone();
    open["functions"][PARAM_INIT]["arity"]["ceiling"]["value"] = json!(1);
    assert_eq!(vec!["arity-not-exact"], waits(&none, &open));
}

/// AC2: a return type is held to the width the measurement establishes: the run's 32-bit write to
/// eax. The controls: `int32_t` and `int` agree; nothing measured leaves the choice free. `void`
/// and a wider type, which a reading may say over the write (atl-107.55, atl-107.81), have tests of
/// their own below; the source here is no reading.
#[test]
fn a_return_type_is_held_to_the_measured_width() {
    let mut doc = close_returns("int32_t", CALL_SITE());
    for (returns, fault) in [
        ("int32_t", false),
        ("int", false),
        ("uint32_t", false),
        ("int64_t", true),
        ("void *", true),
    ] {
        function(&mut doc, "sceImeClose")["returns"] = json!(returns);
        assert_eq!(
            fault,
            codes(&doc, &measured()).contains(&"returns-not-the-measured-width"),
            "{returns}"
        );
    }
    let mut unmeasured = measured();
    obj(&mut unmeasured["functions"]["TmVP8LzcFcY"]).remove("returns");
    assert!(!codes(&doc, &unmeasured).contains(&"returns-not-the-measured-width"));
}

/// The test names document with sceImeClose returning `void`, backed by `source` alone.
fn close_is_void(source: Value) -> Map<String, Value> {
    let mut doc = real_names();
    let entry = function(&mut doc, "sceImeClose");
    entry["returns"] = json!("void");
    entry["sources"] = json!([source]);
    doc
}

/// What the check says of the return type of `doc`'s sceImeClose, where it refuses it.
fn return_refusal(doc: &Map<String, Value>, measured: &Value, corpora: &[Value]) -> Option<String> {
    support::report(doc, Some(measured), None, corpora)
        .faults
        .into_iter()
        .find(|f| f.code == "returns-not-the-measured-width")
        .inspect(|f| assert_eq!("functions.sceImeClose.returns", f.at))
        .map(|f| f.message)
}

/// [`measured`] with `uses`, each a call site of sceImeClose and its first use of the result.
fn used_by(uses: &[(&str, Value)]) -> Value {
    let mut m = measured();
    let record = &mut m["functions"][nid("sceImeClose")];
    let used = callers_with(uses);
    record["callers"] = used["callers"].clone();
    record["return_use"] = used["return_use"].clone();
    m
}

/// The call sites `uses` and the summary counted from them, as a record of measured/ holds both.
fn callers_with(uses: &[(&str, Value)]) -> Value {
    let mut reads: std::collections::BTreeMap<String, u64> = Default::default();
    let (mut address, mut other) = (0, 0);
    for (_, u) in uses {
        match (u["by"] == "read", u["address"] == true) {
            (true, true) => address += 1,
            (true, false) => *reads.entry(u["bits"].to_string()).or_default() += 1,
            _ => other += 1,
        }
    }
    json!({
        "callers": uses.iter().map(|(id, u)| json!({
            "id": id, "image_sha256": "4b".repeat(32), "first_call": false, "result_use": u,
        })).collect::<Vec<_>>(),
        "return_use": {"sites": uses.len(), "reads": reads, "address": address,
            "sign_extended": 0, "zero_extended": 0, "overwritten": other, "returned": 0,
            "call_before": 0, "source": "call sites written for a test"},
    })
}

fn read_at(bits: u64, address: bool) -> Value {
    json!({"by": "read", "at": "0x29", "bits": bits, "extend": null, "address": address})
}

const MODEL_READING: fn() -> Value = || {
    json!({"for": ["returns"], "kind": "model-reading", "model": "synthetic/model",
           "image": "libSceIme.sprx", "at": "0x1338", "insn": "mov eax, dword ptr [rcx]"})
};

/// atl-107.55: `void` over a measured write of rax stands on a reading of the assembly, a person's
/// or a model's. The controls: any other kind of source, a reading that backs another part, a
/// reading that names no address and no source at all each leave it refused, the refusal saying
/// what would settle it.
#[test]
fn void_over_a_written_rax_needs_a_reading_of_the_code() {
    let m = measured();
    let reading = test_source(&["returns"]);
    for source in [reading.clone(), MODEL_READING()] {
        accept(&close_is_void(source), &m);
    }
    let refused = |doc: &Map<String, Value>| {
        let why = return_refusal(doc, &m, &[]).expect("refused");
        assert!(
            why.contains("32 bits") && why.contains("reading or model-reading"),
            "{why}"
        );
    };
    refused(&close_is_void(
        json!({"for": ["returns"], "kind": "measurement", "fact": "a fact written for a test"}),
    ));
    refused(&close_is_void(
        json!({"for": ["returns"], "kind": "call-site", "image": "some.sprx", "at": "0x20"}),
    ));
    refused(&close_is_void(test_source(&["doc"])));
    let mut nowhere = reading.clone();
    obj(&mut nowhere).remove("at");
    refused(&close_is_void(nowhere));
    let mut unsourced = close_is_void(reading.clone());
    obj(function(&mut unsourced, "sceImeClose")).remove("sources");
    refused(&unsourced);
}

/// A source of a return type that is no reading of the function's own code.
#[allow(non_snake_case)]
fn CALL_SITE() -> Value {
    json!({"for": ["returns"], "kind": "call-site", "image": "some.sprx", "at": "0x20"})
}

/// The test names document with sceImeClose returning `ty`, backed by `source` alone.
fn close_returns(ty: &str, source: Value) -> Map<String, Value> {
    let mut doc = close_is_void(source);
    function(&mut doc, "sceImeClose")["returns"] = json!(ty);
    doc
}

/// atl-107.81: a type wider than the measured write of rax stands on a reading of the assembly
/// where no measured caller reads the result, as where the path run returned NULL. The controls: the
/// same type with any other source, a reading of another part or none is refused, the refusal
/// saying what would settle it; and a type narrower than the write, or wider than rax, is refused
/// whatever read the code.
#[test]
fn a_type_wider_than_the_written_rax_needs_a_reading_of_the_code() {
    let m = measured();
    let reading = test_source(&["returns"]);
    for ty in ["int64_t", "void *", "const char *"] {
        for source in [reading.clone(), MODEL_READING()] {
            accept(&close_returns(ty, source), &m);
        }
        for source in [
            json!({"for": ["returns"], "kind": "measurement", "fact": "a fact written for a test"}),
            CALL_SITE(),
            test_source(&["doc"]),
        ] {
            let why = return_refusal(&close_returns(ty, source), &m, &[]).expect("refused");
            assert!(
                why.contains("32 bits") && why.contains("reading or model-reading"),
                "{ty}: {why}"
            );
        }
        let mut unsourced = close_returns(ty, reading.clone());
        obj(function(&mut unsourced, "sceImeClose")).remove("sources");
        assert!(return_refusal(&unsourced, &m, &[]).is_some(), "{ty}");
    }
    // A double comes back in xmm0, and the refusal calls it no wider value of rax.
    let why = return_refusal(&close_returns("double", CALL_SITE()), &m, &[]).expect("refused");
    assert!(
        why.contains("the value is in xmm0") && !why.contains("wider"),
        "{why}"
    );
    for ty in ["int16_t", "uint8_t", "int64_t[2]"] {
        let why = return_refusal(&close_returns(ty, reading.clone()), &m, &[]).expect("refused");
        assert!(!why.contains("model-reading"), "{ty}: {why}");
    }
}

/// atl-107.81: no reading makes a wider type stand over a width that a caller's read, of the system
/// modules or of any corpus, or SCE's error conversion gives. The controls: the same callers that
/// leave rax unread, and the same record without the conversion.
#[test]
fn a_wider_type_is_held_to_a_callers_read_and_to_the_error_conversion() {
    let doc = close_returns("void *", test_source(&["returns"]));
    let site = "some.sprx:fn_10:0x20";
    let unread = || json!({"by": "returned", "at": "0x29"});
    accept(&doc, &used_by(&[(site, unread())]));
    let read = used_by(&[(site, read_at(32, false))]);
    let why = return_refusal(&doc, &read, &[]).expect("refused");
    assert!(
        why.contains("most callers read rax at 32 bits") && !why.contains("model-reading"),
        "{why}"
    );
    let m = measured();
    let corpus = |used: Value| {
        json!({"library": "libSceIme", "corpus": {"id": "cusa-00001"},
               "callee": {"image_sha256": m["image"]["sha256"]},
               "functions": {nid("sceImeClose"): callers_with(&[("eboot.bin:fn_1000:0x1024", used)])}})
    };
    assert_eq!(None, return_refusal(&doc, &m, &[corpus(unread())]));
    assert!(return_refusal(&doc, &m, &[corpus(read_at(32, false))]).is_some());
    // Where the summary is of callers that leave rax unread and only another corpus's caller reads
    // it, the write still gives the width, and the sentence does not say that no caller read rax.
    // The control says it where that caller does not read it either.
    let summed = used_by(&[(site, unread())]);
    let unsourced = close_returns("void *", CALL_SITE());
    let why = |used: Value| return_refusal(&unsourced, &summed, &[corpus(used)]).expect("refused");
    let read = why(read_at(64, false));
    assert!(
        !read.contains("no caller read rax")
            && read.contains("1 call site(s) of another corpus did"),
        "{read}"
    );
    let unread = why(unread());
    assert!(unread.contains("no caller read rax"), "control: {unread}");
    let mut converted = measured();
    converted["functions"][nid("sceImeClose")]["errno_conversion"] =
        json!({"call": "0x1310", "read": "0x1314", "convert": "0x1318", "task": "ABI-130"});
    let why = return_refusal(&doc, &converted, &[]).expect("refused");
    assert!(!why.contains("model-reading"), "{why}");
    let mut wrapper = measured();
    wrapper["functions"][nid("sceImeClose")]["errno_wrapper"] = json!({"success": "the callee's result", "errno_function_nid": nid("__error"),
               "callee": "0x1500", "method": "written for a test", "assumes": "nothing",
               "task": "ABI-43"});
    let why = return_refusal(&doc, &wrapper, &[]).expect("refused");
    assert!(
        why.contains("errno-wrapper") && !why.contains("model-reading"),
        "{why}"
    );
}

/// atl-107.55: a measured caller that reads rax after the call keeps `void` refused whatever read
/// the code, and the refusal names it; also where the callers' widths tie, and the measurement
/// gives the return no width. The controls: the same sites that overwrite rax, return with it
/// unread or call again first leave the reading standing.
#[test]
fn void_is_refused_while_a_measured_caller_reads_rax_and_names_it() {
    let doc = close_is_void(test_source(&["returns"]));
    let site = "some.sprx:fn_10:0x20";
    let other = "other.sprx:fn_40:0x50";
    for by in ["overwritten", "returned", "call_before"] {
        let unread = json!({"by": by, "at": "0x29", "call_at": "0x29"});
        accept(&doc, &used_by(&[(site, unread)]));
    }
    let over = json!({"by": "overwritten", "at": "0x59"});
    for used in [read_at(32, false), read_at(64, true)] {
        let why = return_refusal(&doc, &used_by(&[(site, used), (other, over.clone())]), &[])
            .expect("refused");
        assert!(why.contains(site) && why.contains("read rax"), "{why}");
        assert!(!why.contains(other), "it reads nothing: {why}");
    }
    let tie = used_by(&[(site, read_at(32, false)), (other, read_at(64, false))]);
    let record = &tie["functions"][nid("sceImeClose")];
    assert_eq!(None, atlas_choices::measured::measured_return(record));
    let why = return_refusal(&doc, &tie, &[]).expect("refused");
    assert!(why.contains(site) && why.contains(other), "{why}");
    // Many callers are counted after the first ones named.
    let ids: Vec<String> = (1..=5)
        .map(|i| format!("some.sprx:fn_{i}0:0x{i}4"))
        .collect();
    let many: Vec<(&str, Value)> = ids
        .iter()
        .map(|id| (id.as_str(), read_at(32, false)))
        .collect();
    let why = return_refusal(&doc, &used_by(&many), &[]).expect("refused");
    assert!(
        why.contains("5 measured call site(s)") && why.contains("and 2 more"),
        "{why}"
    );
    // A summary that counts a read and lists no site is still a read.
    let mut summary = used_by(&[(site, read_at(32, false))]);
    obj(&mut summary["functions"][nid("sceImeClose")]).remove("callers");
    let why = return_refusal(&doc, &summary, &[]).expect("refused");
    assert!(why.contains("call sites written for a test"), "{why}");
}

/// atl-107.55: a caller of any corpus that reads rax keeps `void` refused, also where the system
/// modules' summary, which hides every corpus's, or a stronger corpus's shows no read. The control:
/// the same corpora with every site overwriting rax.
#[test]
fn void_is_held_to_the_callers_of_every_corpus() {
    let doc = close_is_void(test_source(&["returns"]));
    let over = || json!({"by": "overwritten", "at": "0x59"});
    let m = used_by(&[("some.sprx:fn_10:0x20", over())]);
    let corpus = |id: &str, used: Value| {
        json!({"library": "libSceIme", "corpus": {"id": id},
               "callee": {"image_sha256": m["image"]["sha256"]},
               "functions": {nid("sceImeClose"): callers_with(&[("eboot.bin:fn_1000:0x1024", used)])}})
    };
    let quiet = [corpus("cusa-00001", over()), corpus("cusa-00002", over())];
    for measured in [&m, &measured()] {
        assert_eq!(None, return_refusal(&doc, measured, &quiet));
        let read = [
            corpus("cusa-00001", over()),
            corpus("cusa-00002", read_at(32, false)),
        ];
        let why = return_refusal(&doc, measured, &read).expect("refused");
        assert!(
            why.contains("eboot.bin:fn_1000:0x1024 (corpus cusa-00002)")
                && !why.contains("cusa-00001"),
            "{why}"
        );
    }
}

/// atl-107.55: a value of SCE's error conversion is measured to be the function's result, not only
/// written, so no reading makes it `void`: for the wrapper template, a forwarder that returns
/// errno and the conversion found elsewhere. The controls: the same record without any of them, and
/// with a forwarder of another shape.
#[test]
fn void_is_refused_for_the_errno_wrapper_template() {
    let doc = close_is_void(test_source(&["returns"]));
    let with = |key: &str, fact: Value| {
        let mut m = measured();
        m["functions"][nid("sceImeClose")][key] = fact;
        m
    };
    let forwarder = |shape: &str| json!({"shape": shape, "callee": "0x1500", "task": "ABI-71"});
    accept(&doc, &measured());
    accept(&doc, &with("forwarder", forwarder("tail-jump")));
    for (key, fact) in [
        (
            "errno_wrapper",
            json!({"success": "the callee's result", "errno_function_nid": nid("__error"),
                   "callee": "0x1500", "method": "written for a test", "assumes": "nothing",
                   "task": "ABI-43"}),
        ),
        ("forwarder", forwarder("errno-return")),
        (
            "errno_conversion",
            json!({"call": "0x1310", "read": "0x1314", "convert": "0x1318", "task": "ABI-130"}),
        ),
    ] {
        let why =
            return_refusal(&doc, &with(key, fact.clone()), &[]).unwrap_or_else(|| panic!("{key}"));
        assert!(
            why.contains("0x80020000 | errno") && why.contains("no reading makes it void"),
            "{key}: {why}"
        );
        assert!(!why.contains("model-reading"), "{key}: {why}");
        // Also where no width is established; without the conversion such a void passes.
        let mut unmeasured = with(key, fact);
        let record = &mut unmeasured["functions"][nid("sceImeClose")];
        record["returns"] = Value::Null;
        record["return_use"] = Value::Null;
        assert!(return_refusal(&doc, &unmeasured, &[]).is_some(), "{key}");
        unmeasured["functions"][nid("sceImeClose")][key] = Value::Null;
        accept(&doc, &unmeasured);
    }
}

#[test]
fn posix_returns_use_target_widths_with_wrong_width_and_unknown_controls() {
    for (ty, bits) in [("pid_t", 32), ("off_t", 64), ("mode_t", 16)] {
        let mut doc = close_returns(ty, CALL_SITE());
        let mut m = measured();
        let record = &mut m["functions"][nid("sceImeClose")];
        record["return_use"] = Value::Null;
        record["returns"][0]["bits"] = json!(bits);
        accept(&doc, &m);
        m["functions"][nid("sceImeClose")]["returns"][0]["bits"] =
            json!(if bits == 64 { 32 } else { 64 });
        reject(&doc, "returns-not-the-measured-width", &m, Some("returns"));
        function(&mut doc, "sceImeClose")["returns"] = json!("synthetic_unknown_t");
        reject(&doc, "unknown-type", &m, Some("returns"));
    }
}

#[test]
fn undeclarable_types_are_refused_with_catalog_and_own_type_controls() {
    let mut doc = real_names();
    let mut m = measured();
    let record = &mut m["functions"][nid("sceImeClose")];
    record["return_use"] = Value::Null;
    record["returns"] = Value::Null;
    for ty in ["SyntheticNoDeclaration *", "stat *", "int32_t[4]"] {
        function(&mut doc, "sceImeClose")["returns"] = json!(ty);
        reject(&doc, "undeclared-type", &m, Some("returns"));
    }
    // The pinned tag is declarable; the bare alias would collide with libc's stat function.
    for ty in [
        "struct stat *",
        "sigset_t *",
        "const timespec *",
        "SceImeParam *",
        "int32_t",
    ] {
        function(&mut doc, "sceImeClose")["returns"] = json!(ty);
        accept(&doc, &m);
    }
    let mut local = two_ints();
    accept(&local, &exact_synthetic());
    local.remove("structures");
    reject(
        &local,
        "undeclared-type",
        &exact_synthetic(),
        Some("params"),
    );
}

#[test]
fn decompiler_scalars_are_sized_and_passed_with_unknown_and_aggregate_controls() {
    use atlas_choices::described::{core, Shape, SCALARS};
    use names::{passing, Passing};
    let none = std::collections::BTreeMap::<String, u64>::new();
    for (spelling, target) in SCALARS {
        let Shape::Core { size } = core(target).unwrap().shape else {
            panic!("{target} is a scalar core type");
        };
        assert_eq!(names::type_size(spelling, &none), size, "{spelling}");
        if let Some(size) = size {
            assert_eq!(
                names::type_size(&format!("const {spelling}[3]"), &none),
                Some(size * 3)
            );
            assert_eq!(
                passing(spelling, &none),
                Some(if names::is_vector(spelling) {
                    Passing::Vector
                } else {
                    Passing::Integer
                }),
                "{spelling}"
            );
            assert_eq!(
                passing(&format!("{spelling}[3]"), &none),
                Some(Passing::Aggregate)
            );
        }
    }
    assert_eq!(names::type_size("synthetic_unknown_t", &none), None);
    assert_eq!(passing("synthetic_unknown_t", &none), None);
    assert_eq!(passing("void", &none), None);
    assert_eq!(
        names::type_size(&format!("pid_t[{}]", u64::MAX), &none),
        None
    );
    let mut structures = none;
    structures.insert("SyntheticAggregate".into(), 12);
    assert_eq!(
        names::type_size("SyntheticAggregate[2]", &structures),
        Some(24)
    );
    assert_eq!(
        passing("SyntheticAggregate", &structures),
        Some(Passing::Aggregate)
    );
}

#[test]
fn test_fewer_parameters_than_the_measured_floor() {
    let mut doc = real_names();
    function(&mut doc, "sceImeGetPanelSize")["params"]
        .as_array_mut()
        .expect("params")
        .pop();
    reject(
        &doc,
        "fewer-than-the-floor",
        &measured(),
        Some("sceImeGetPanelSize"),
    );
}

/// ⚠ sceImeClose's record establishes nothing in either direction; any parameter list for it is a
/// claim nothing measured, so it waits for every bound (option D). Declared variadic, where no
/// bound would ever make it exact, it is refused.
#[test]
fn test_parameters_where_no_arity_was_measured_at_all() {
    let mut doc = real_names();
    function(&mut doc, "sceImeClose")["params"] =
        json!([{"name": "handle", "type": "int32_t", "sources": [test_source(&["name", "type"])]}]);
    assert_eq!(Vec::<&str>::new(), codes(&doc, &measured()));
    let found = waits(&doc, &measured());
    for code in ["no-arity-ceiling", "no-float-ceiling", "no-stack-ceiling"] {
        assert!(found.contains(&code), "{code} in {found:?}");
    }
    function(&mut doc, "sceImeClose")["variadic"] = json!(true);
    reject(
        &doc,
        "params-without-arity",
        &measured(),
        Some("sceImeClose"),
    );
}

// --- types against the widths and the classes -----------------------------------------------------

#[test]
fn test_a_type_narrower_than_the_width_the_measurement_saw_used() {
    let mut doc = real_names();
    function(&mut doc, "sceImeParamInit")["params"][0]["type"] = json!("uint16_t");
    reject(
        &doc,
        "type-narrower-than-the-measured-width",
        &measured(),
        None,
    );
}

#[test]
fn test_a_non_pointer_where_the_measurement_saw_an_address() {
    let mut doc = real_names();
    function(&mut doc, "sceImeParamInit")["params"][0]["type"] = json!("uint64_t");
    reject(&doc, "type-not-a-pointer", &measured(), None);
}

#[test]
fn test_a_pointer_where_the_measurement_saw_a_narrow_integer() {
    let doc = param_init(json!([{ "name": "param", "type": "SceImeParam *"},
            {"name": "second", "type": "void *"}]));
    reject(&doc, "type-is-a-pointer", &synthetic(), None);
}

/// An unsizeable type cannot be checked against a measured width.
#[test]
fn test_a_type_this_tool_cannot_size_is_refused_rather_than_waved_through() {
    let mut doc = real_names();
    function(&mut doc, "sceImeParamInit")["params"][0]["type"] =
        json!("SceImeParamNothingDeclares");
    reject(&doc, "unknown-type", &measured(), None);
}

/// A type spelled with C99's `restrict` (FreeBSD 11's pages spell `struct stat * restrict`) is
/// refused as the check cannot size it, with how names/ spells it instead.
#[test]
fn test_a_type_spelled_with_restrict_is_refused_with_its_spelling_without() {
    let mut doc = real_names();
    function(&mut doc, "sceImeParamInit")["params"][0]["type"] = json!("SceImeParam * restrict");
    let faults = check(&doc, &measured());
    let fault = faults
        .iter()
        .find(|f| f.code == "unknown-type")
        .unwrap_or_else(|| panic!("{faults:#?}"));
    assert!(
        fault.message.contains("spell it \"SceImeParam *\""),
        "{}",
        fault.message
    );
    // Control: a type the check cannot size for another reason says nothing of `restrict`.
    function(&mut doc, "sceImeParamInit")["params"][0]["type"] =
        json!("SceImeParamNothingDeclares");
    let faults = check(&doc, &measured());
    assert!(faults
        .iter()
        .filter(|f| f.code == "unknown-type")
        .all(|f| !f.message.contains("restrict")));
}

/// The control for the rule above: a type is not unknown merely because it is not standard.
#[test]
fn test_a_structure_declared_in_this_file_can_size_a_by_value_parameter() {
    let doc = synthetic_names(
        json!([{"function": "sceImeGetPanelSize", "returns": "int32_t", "params": [
            {"name": "param", "type": "SceImeParam *"},
            {"name": "width", "type": "uint32_t *"},
            {"name": "height", "type": "uint32_t *"}]}]),
        json!([{"id":"str_894b5c1765d50ecb623e9eb45605d921d18d9edbc3f98a8734eb5baf3c90986f", "structure": "SceImeParam", "measured": STRUCT, "fields": [
            {"offset": 0, "name": "size", "type": "uint32_t"},
            {"offset": 4, "name": "unmeasured4", "type": "uint8_t[92]"}]}]),
    );
    assert!(!codes(&doc, &measured()).contains(&"unknown-type"));
    // And the by-value spelling itself sizes to the measured extent.
    let sizes: std::collections::BTreeMap<String, u64> =
        [("SceImeParam".to_string(), 96)].into_iter().collect();
    assert_eq!(Some(96), type_size("SceImeParam", &sizes));
}

/// A return type is a choice the person has to make, whatever bounds it.
#[test]
fn test_a_missing_return_type_is_refused() {
    let mut doc = real_names();
    obj(function(&mut doc, "sceImeClose")).remove("returns");
    reject(&doc, "missing-returns", &measured(), None);
}

/// The missing return type's words say what the measurement establishes of it: sceImeClose's
/// every ret follows a 32-bit write, so the type is a choice held to 32 bits, never "nothing
/// measures it". The control: with its returns measured away, the words say nothing establishes
/// the width.
#[test]
fn test_a_missing_return_type_says_the_width_measured() {
    let mut doc = real_names();
    obj(function(&mut doc, "sceImeClose")).remove("returns");
    let said = |m: &Value| {
        check(&doc, m)
            .into_iter()
            .find(|f| f.code == "missing-returns")
            .map(|f| f.message)
            .expect("missing-returns")
    };
    let measured_width = said(&measured());
    assert!(
        measured_width.contains("the measured return is 32 bits wide")
            && measured_width.contains("is a choice")
            && !measured_width.contains("establishes its width"),
        "{measured_width}"
    );
    // atl-107.81: a mere write says what a wider type needs; a caller's read holds the type.
    assert!(
        measured_width.contains("needs a source of kind reading or model-reading"),
        "{measured_width}"
    );
    let read = said(&used_by(&[("some.sprx:fn_10:0x20", read_at(32, false))]));
    assert!(
        read.contains("the type is held to that width") && !read.contains("model-reading"),
        "control: {read}"
    );
    let mut none = measured();
    none["functions"][nid("sceImeClose")]["returns"] = Value::Null;
    let unmeasured = said(&none);
    assert!(
        unmeasured.contains("no measurement here establishes its width")
            && !unmeasured.contains("bits wide"),
        "control: {unmeasured}"
    );
}

/// A fault that says a part is not given yet is told from one that contradicts the measurement:
/// a missing return type is not given yet; the control, a return type of the wrong width, is a
/// contradiction.
#[test]
fn test_a_part_not_given_yet_is_no_contradiction() {
    use names::not_given_yet;
    assert!(not_given_yet("missing-returns") && not_given_yet("missing-type"));
    let mut doc = real_names();
    function(&mut doc, "sceImeClose")["returns"] = json!("int16_t");
    let codes = codes(&doc, &measured());
    assert!(
        codes.contains(&"returns-not-the-measured-width"),
        "{codes:?}"
    );
    assert!(
        codes.iter().all(|c| !not_given_yet(c)),
        "control: {codes:?}"
    );
}

// --- the ellipsis agrees with the measurement -----------------------------------------------------

fn synthetic_variadic(value: bool) -> Value {
    let mut doc = synthetic();
    doc["functions"][PARAM_INIT]["variadic"] = json!({
        "value": value, "method": "all eight of xmm0..xmm7 behind a test of %al", "task": "ABI-6"});
    doc
}

fn param_init_variadic(variadic: bool) -> Map<String, Value> {
    let mut entry = json!({"function": "sceImeParamInit", "returns": "int32_t",
                           "params": [{"name": "param", "type": "SceImeParam *"}]});
    if variadic {
        entry["variadic"] = json!(true);
    }
    synthetic_names(json!([entry]), opaque_param())
}

#[test]
fn test_a_function_measured_variadic_may_not_be_declared_with_a_fixed_list() {
    reject(
        &param_init_variadic(false),
        "measured-variadic-declared-fixed",
        &synthetic_variadic(true),
        None,
    );
    // It names the edit that declares the ellipsis.
    let faults = check(&param_init_variadic(false), &synthetic_variadic(true));
    assert!(faults
        .iter()
        .any(|f| f.message.contains("the edit `variadic`")));
}

/// The control: the refusal above is about the disagreement, not about variadic functions.
#[test]
fn test_the_same_function_declared_with_the_ellipsis_is_accepted() {
    accept(&param_init_variadic(true), &synthetic_variadic(true));
}

/// How many parameters are fixed is a reading, so a function measured variadic lists them with no
/// bound measured (owner, 2026-12-29). The controls: measured fixed, and with no verdict.
#[test]
fn test_a_function_measured_variadic_lists_its_fixed_parameters_with_no_bound() {
    let unbounded = |verdict: Option<bool>| {
        let mut doc = synthetic_variadic(verdict.unwrap_or(true));
        let record = obj(&mut doc["functions"][PARAM_INIT]);
        for bounds in ["arity", "float_arity", "stack_arity"] {
            record.remove(bounds);
        }
        if verdict.is_none() {
            record.remove("variadic");
        }
        doc
    };
    accept(&param_init_variadic(true), &unbounded(Some(true)));
    for verdict in [Some(false), None] {
        reject(
            &param_init_variadic(true),
            "params-without-arity",
            &unbounded(verdict),
            None,
        );
    }
    // A ceiling that was measured holds the list (docs/names-schema.md): the one parameter named is
    // more than none, and no more than one.
    let ceiling = |ceiling: u64| {
        let mut doc = unbounded(Some(true));
        doc["functions"][PARAM_INIT]["arity"] = json!({"ceiling": {"value": ceiling}});
        doc
    };
    let entry = param_init_variadic(true);
    reject(&entry, "more-than-the-ceiling", &ceiling(0), None);
    accept(&entry, &ceiling(1));
}

#[test]
fn test_an_ellipsis_where_the_prologue_says_fixed_is_refused() {
    reject(
        &param_init_variadic(true),
        "declared-variadic-measured-fixed",
        &synthetic_variadic(false),
        None,
    );
}

#[test]
fn test_an_ellipsis_where_nothing_was_measured_is_refused() {
    let mut doc = real_names();
    function(&mut doc, "sceImeParamInit")["variadic"] = json!(true);
    let mut measurements = measured();
    obj(&mut measurements["functions"][PARAM_INIT]).remove("variadic");
    reject(&doc, "declared-variadic-unmeasured", &measurements, None);
}

#[test]
fn test_an_ellipsis_with_no_fixed_parameters_before_it_is_refused() {
    let doc = synthetic_names(
        json!([{"function": "sceImeClose", "returns": "int32_t", "variadic": true}]),
        json!([]),
    );
    reject(&doc, "variadic-without-params", &measured(), None);
    // An empty list is `(void)`, where the generator has no parameter to write the ellipsis after.
    // The control is the same entry with one parameter, accepted above.
    let mut empty = param_init_variadic(true);
    function(&mut empty, "sceImeParamInit")["params"] = json!([]);
    reject(
        &empty,
        "variadic-without-params",
        &synthetic_variadic(true),
        None,
    );
}

/// ⚠ The save area stores rsi..r9 whether they carry an argument or not, so a variadic function's
/// floor bounds nothing about its fixed parameters, and is not applied once the ellipsis is declared.
#[test]
fn test_a_variadic_functions_floor_does_not_bound_its_fixed_list() {
    let mut measurements = synthetic_variadic(true);
    measurements["functions"][PARAM_INIT]["arity"]["floor"]["value"] = json!(4);
    assert!(!codes(&param_init_variadic(true), &measurements).contains(&"fewer-than-the-floor"));
}

// --- a name is bound to a measurement by a hash ---------------------------------------------------

/// ⚠ The strongest check here: the NID in Sony's image is SHA-1 of the name, so a name is verified
/// against the binary rather than against somebody's list.
#[test]
fn test_a_misspelled_name_hashes_to_no_measured_nid() {
    let mut doc = real_names();
    function(&mut doc, "sceImeParamInit")["function"] = json!("sceImeParaminit");
    reject(&doc, "not-measured", &measured(), None);
}

#[test]
fn test_a_measured_function_marked_unmeasured_is_refused() {
    let mut doc = real_names();
    function(&mut doc, "sceImeParamInit")["unmeasured"] = json!(true);
    reject(&doc, "unmeasured-but-measured", &measured(), None);
}

#[test]
fn test_an_unmeasured_function_may_not_carry_parameters() {
    let doc = synthetic_names(
        json!([{"function": "sceImeThisNameIsInNoMeasurement", "returns": "int32_t",
                "unmeasured": true, "params": [{"name": "a", "type": "uint32_t"}]}]),
        json!([]),
    );
    reject(&doc, "params-without-arity", &measured(), None);
}

#[test]
fn test_a_function_named_twice_is_refused() {
    let mut doc = real_names();
    let again = function(&mut doc, "sceImeClose").clone();
    doc["functions"]
        .as_array_mut()
        .expect("functions")
        .push(again);
    reject(&doc, "duplicate", &measured(), None);
}

/// The hash itself, against NIDs this repository did not compute: those Sony's image exports for
/// the names the test names document spells.
#[test]
fn the_nid_of_a_name_is_the_one_the_image_exports() {
    assert_eq!(PARAM_INIT, nid("sceImeParamInit"));
    assert_eq!("ziPDcIjO0Vk", nid("sceImeGetPanelSize"));
    assert_eq!("TmVP8LzcFcY", nid("sceImeClose"));
    // And tiny.c's, which orbsdk's tools/nids/nid.py computed for ps4-abi ABI-1.
    assert_eq!("Rq1xxsMuDjE", nid("fnTwoArgs"));
    assert_eq!("-rgrC7sMLYM", nid("fnBumps"));
}

// --- fields against the accesses and the extent ---------------------------------------------------

/// ⚠ The one that matters most: a wrong type compiles. The measurement covers bytes 0..4 of this
/// layout, so a named field at 4 is an invention.
#[test]
fn test_a_named_field_at_an_offset_no_access_touched() {
    let doc = synthetic_names(
        json!([]),
        json!([{"id":"str_894b5c1765d50ecb623e9eb45605d921d18d9edbc3f98a8734eb5baf3c90986f", "structure": "SceImeParam", "measured": STRUCT, "fields": [
            {"offset": 0, "name": "size", "type": "uint32_t"},
            {"offset": 4, "name": "userId", "type": "int32_t"},
            {"offset": 8, "name": "unmeasured8", "type": "uint8_t[8]"}]}]),
    );
    reject(&doc, "field-at-an-unmeasured-offset", &synthetic(), None);
}

// --- ps4-abi decision-21: a named field begins where an access began --------------------------------------

/// SceImeParam's `field0` at 0, and, when `at` is past it, a second named `uint32_t` at `at`, with
/// filler around it.
fn ime_param_named_at(at: u64) -> Map<String, Value> {
    let mut fields = vec![json!({"offset": 0, "name": "field0", "type": "uint32_t"})];
    if at > 4 {
        fields.push(
            json!({"offset": 4, "name": "unmeasured4", "type": format!("uint8_t[{}]", at - 4)}),
        );
        fields.push(json!({"offset": at, "name": "named", "type": "uint32_t"}));
    }
    let end = if at > 4 { at + 4 } else { 4 };
    fields.push(json!({"offset": end, "name": format!("unmeasured{end}"),
                       "type": format!("uint8_t[{}]", 96 - end)}));
    synthetic_names(
        json!([]),
        json!([{"id":"str_894b5c1765d50ecb623e9eb45605d921d18d9edbc3f98a8734eb5baf3c90986f", "structure": "SceImeParam", "measured": STRUCT, "fields": fields}]),
    )
}

/// libSceIme's 32-byte store of zero at 32 is a clear: it touches every byte of a field there and
/// says nothing about where one begins. The control is the same shape at 0, where a 4-byte
/// non-zero store began.
#[test]
fn test_a_named_field_at_a_wide_clear_alone_is_refused() {
    let doc = ime_param_named_at(32);
    assert_eq!(
        vec!["field-not-at-an-access-start"],
        codes(&doc, &measured()),
        "every byte is touched, so only the new rule refuses it"
    );
    reject(
        &doc,
        "field-not-at-an-access-start",
        &measured(),
        Some("fields[2] (named)"),
    );
    accept(&ime_param_named_at(0), &measured());
}

/// The synthetic layout with its one access replaced by `accesses`, and a 16-byte extent.
fn synthetic_with(accesses: Value) -> Value {
    let mut m = synthetic();
    // ps4-abi ABI-151: the access extent is the furthest byte the accesses reach.
    let reach = accesses
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| Some(a["offset"].as_u64()? + a["width"].as_u64()?))
        .max();
    m["structures"][STRUCT]["access_extent"]["bytes"] = json!(reach);
    m["structures"][STRUCT]["accesses"] = accesses;
    m["structures"][STRUCT]["holes"] = json!([]);
    m
}

fn store(offset: u64, width: u64, zero: bool) -> Value {
    json!({"offset": offset, "width": width, "access": "write", "zero": zero,
           "evidence": "observed", "at": "0x599", "method": "sigprobe"})
}

fn two_fields(second: u64) -> Map<String, Value> {
    synthetic_names(
        json!([]),
        json!([{"id":"str_894b5c1765d50ecb623e9eb45605d921d18d9edbc3f98a8734eb5baf3c90986f", "structure": "SceImeParam", "measured": STRUCT, "fields": [
            {"offset": 0, "name": "a", "type": format!("uint8_t[{second}]")},
            {"offset": second, "name": "b", "type": "uint32_t"},
            {"offset": second + 4, "name": "c", "type": format!("uint8_t[{}]", 12 - second)}]}]),
    )
}

/// A field that begins inside an 8-byte non-zero store is refused; one that begins where that
/// store began is the control.
#[test]
fn test_a_named_field_inside_an_access_is_refused() {
    let at_four = synthetic_with(json!([store(0, 8, false), store(8, 8, false)]));
    assert_eq!(
        vec!["field-not-at-an-access-start"],
        codes(&two_fields(4), &at_four)
    );
    accept(&two_fields(8), &at_four);
}

/// What a console's run lays over a layout where a value was known at `offset`
/// (docs/hardware-schema.md, "Known values"), one that shows a field of one of `widths`.
fn known_at(offset: u64, widths: &[u64]) -> Value {
    json!({"offset": offset, "proved": {"values": 2}, "widths": {"integer": widths},
           "values": [
        {"run": "synth-a", "tag": "one", "kind": "integer", "bytes": "03 00 00 00",
         "reads_as": "0x3", "source": {"raw_line": 1, "text": "a synthetic line: 0x3"}},
        {"run": "synth-b", "tag": "one", "kind": "integer", "bytes": "05 00 00 00",
         "reads_as": "0x5", "source": {"raw_line": 1, "text": "a synthetic line: 0x5"}}]})
}

/// [`synthetic_with`] `accesses`, and `known` laid over it.
fn known_beside(accesses: Value, known: Value) -> Value {
    let mut m = synthetic_with(accesses);
    m["structures"][STRUCT]["console_known"] = json!([known]);
    m
}

/// A field begins where a value known without a console's dump shows one (atl-107.94), a clear
/// alone having reached it. The controls: no value, one elsewhere, and one that shows nothing,
/// whose reason the refusal gives.
#[test]
fn a_named_field_begins_where_a_known_value_shows_one() {
    let cleared = || json!([store(0, 4, false), store(4, 12, true)]);
    accept(
        &two_fields(4),
        &known_beside(cleared(), known_at(4, &[1, 2, 4])),
    );
    let refused = vec!["field-not-at-an-access-start"];
    assert_eq!(refused, codes(&two_fields(4), &synthetic_with(cleared())));
    let elsewhere = known_beside(cleared(), known_at(12, &[1, 2, 4]));
    assert_eq!(refused, codes(&two_fields(4), &elsewhere));
    let mut zero = known_at(4, &[]);
    let known = zero.as_object_mut().expect("an object");
    known.remove("proved");
    known.remove("widths");
    known.insert("why_not".into(), json!("0 proves nothing"));
    let zero = known_beside(cleared(), zero);
    assert_eq!(refused, codes(&two_fields(4), &zero));
    let said = check(&two_fields(4), &zero)
        .into_iter()
        .any(|f| f.message.contains("0 proves nothing"));
    assert!(said, "the refusal says why the value shows nothing");
}

/// A field holds what is known of its bytes: its width reads as the value there, and no other field
/// is shown inside it. The control of both is the same field over values that fit.
#[test]
fn a_named_field_is_held_to_the_known_values_it_lies_over() {
    let begun = || json!([store(0, 4, false), store(4, 4, false), store(8, 8, true)]);
    for (known, refused) in [
        (known_at(4, &[1, 2, 4]), vec![]),
        (known_at(4, &[1, 2]), vec!["width-against-a-known-value"]),
        (known_at(6, &[1, 2]), vec!["known-value-inside-a-field"]),
        (known_at(8, &[1, 2]), vec![]),
    ] {
        let m = known_beside(begun(), known.clone());
        assert_eq!(refused, codes(&two_fields(4), &m), "{known}");
    }
}

/// A field a model typed from a console's run ([`names::MODEL_RUN`]) rests on a value of that
/// observation that shows it, whatever else shows the field: here an access begins there too. The
/// controls take away the value, its proof, its place, its width, and the part it may back.
#[test]
fn a_type_from_a_run_rests_on_a_value_that_shows_the_field() {
    let by = |tag: &str, spelling: &str, parts: Value| {
        let mut doc = two_fields(4);
        let field = &mut doc["structures"][0]["fields"][1];
        field["type"] = json!(spelling);
        let sources = field["sources"].as_array_mut().expect("sources");
        sources.push(
            json!({"for": parts, "kind": "model-run", "model": "synthetic/model",
                            "run": "synth-a", "tag": tag}),
        );
        doc
    };
    let typed = |tag| by(tag, "uint32_t", json!(["type"]));
    let begun = || json!([store(0, 4, false), store(4, 12, true), store(4, 4, false)]);
    let shown = || known_beside(begun(), known_at(4, &[1, 2, 4]));
    accept(&typed("one"), &shown());
    let refused = vec!["run-shows-no-field"];
    assert_eq!(refused, codes(&typed("two"), &shown()));
    let mut another = typed("one");
    another["structures"][0]["fields"][1]["sources"][1]["run"] = json!("synth-c");
    assert_eq!(refused, codes(&another, &shown()));
    assert_eq!(refused, codes(&typed("one"), &synthetic_with(begun())));
    let elsewhere = known_beside(begun(), known_at(8, &[1, 2, 4]));
    assert_eq!(refused, codes(&typed("one"), &elsewhere));
    let mut unproved = known_at(4, &[1, 2, 4]);
    unproved
        .as_object_mut()
        .expect("an object")
        .remove("proved");
    unproved["why_not"] = json!("one value of one byte");
    assert_eq!(
        refused,
        codes(&typed("one"), &known_beside(begun(), unproved))
    );
    // The run's own value is 0, where two others prove the field.
    let mut zero = known_at(4, &[1, 2, 4]);
    zero["values"][0]["bytes"] = json!("00 00 00 00");
    assert_eq!(refused, codes(&typed("one"), &known_beside(begun(), zero)));
    // Bytes are held to it too, though nothing else holds them to a width.
    let bytes = by("one", "uint8_t[4]", json!(["type"]));
    accept(&bytes, &shown());
    let narrow = || known_beside(begun(), known_at(4, &[1, 2]));
    assert_eq!(refused, codes(&bytes, &narrow()));
    let named = by("one", "uint32_t", json!(["name"]));
    assert_eq!(vec!["bad-source"], codes(&named, &shown()));
    // Nor does it back what a function takes or returns.
    for (what, part) in [
        ("param", "type"),
        ("function", "returns"),
        ("global", "type"),
    ] {
        let entry = json!({"name": "state", "type": "uint32_t", "returns": "int32_t",
            "sources": [
                {"for": ["name", "function"], "kind": "reading", "image": "i", "at": "0x10"},
                {"for": [part], "kind": "model-run", "model": "synthetic/model",
                 "run": "synth-a", "tag": "one"}]});
        let entry = entry.as_object().expect("an object");
        let faults = names::source_faults("entry", what, entry);
        let refused = |f: &names::Fault| f.message.contains("alone, not the");
        assert!(faults.iter().any(refused), "{what} {part}: {faults:?}");
    }
}

/// An array of `char` needs no access, but it says that text lies there: it is held to the known
/// values too. Bytes nobody described are not, however they are named.
#[test]
fn an_array_of_char_is_held_to_the_known_values() {
    let begun = || json!([store(0, 4, false), store(4, 4, false), store(8, 8, true)]);
    let spelled = |ty: &str| {
        let mut doc = two_fields(4);
        doc["structures"][0]["fields"][1]["type"] = json!(ty);
        doc
    };
    let mut text = known_at(4, &[]);
    text["widths"] = json!({"between": [5, 8]});
    for (known, refused) in [
        (known_at(6, &[1, 2]), vec!["known-value-inside-a-field"]),
        (text, vec!["width-against-a-known-value"]),
        (known_at(4, &[4]), vec![]),
    ] {
        let m = known_beside(begun(), known.clone());
        assert_eq!(refused, codes(&spelled("char[4]"), &m), "{known}");
        assert_eq!(Vec::<&str>::new(), codes(&spelled("uint8_t[4]"), &m));
    }
}

/// The code and a run disagree where an access crosses a begin that a known value alone shows. A
/// clear and a piece of a copy cross no field, and where an access begins too, the code says so.
#[test]
fn an_access_across_a_known_value_refuses_the_field() {
    let known = || known_at(4, &[1, 2, 4]);
    let across = known_beside(json!([store(0, 8, false), store(8, 8, true)]), known());
    assert!(codes(&two_fields(4), &across).contains(&"access-across-a-known-value"));
    let mut piece = store(0, 8, false);
    piece["piece"] = json!(true);
    for accesses in [
        json!([store(0, 16, true)]),
        json!([piece, store(8, 8, true)]),
        json!([store(0, 8, false), store(4, 4, false), store(8, 8, true)]),
    ] {
        let m = known_beside(accesses.clone(), known());
        assert_eq!(Vec::<&str>::new(), codes(&two_fields(4), &m), "{accesses}");
    }
}

/// Where a store may begin a field: a store of zero no wider than 8 bytes, a wide store of
/// something else, and a read of any width. The control is the same wide store with zero in it.
#[test]
fn test_only_a_wide_store_of_zero_is_not_a_boundary() {
    let read = json!({"offset": 4, "width": 12, "access": "read", "zero": null,
                      "evidence": "observed", "at": "0x5a0", "method": "sigprobe"});
    for (why, at_four) in [
        ("a narrow clear", store(4, 8, true)),
        ("a wide non-zero store", store(4, 12, false)),
        ("a wide read", read),
    ] {
        let m = synthetic_with(json!([store(0, 4, false), at_four]));
        assert_eq!(Vec::<&str>::new(), codes(&two_fields(4), &m), "{why}");
    }
    let clear = synthetic_with(json!([store(0, 4, false), store(4, 12, true)]));
    assert_eq!(
        vec!["field-not-at-an-access-start"],
        codes(&two_fields(4), &clear)
    );
}

/// Filler may begin anywhere, inside an access or at a clear.
#[test]
fn test_filler_may_begin_inside_an_access() {
    let with_second = |second: &str| {
        synthetic_names(
            json!([]),
            json!([{"id":"str_894b5c1765d50ecb623e9eb45605d921d18d9edbc3f98a8734eb5baf3c90986f", "structure": "SceImeParam", "measured": STRUCT, "fields": [
                {"offset": 0, "name": "a", "type": "uint16_t"},
                {"offset": 2, "name": "b", "type": second},
                {"offset": 4, "name": "unmeasured4", "type": "uint8_t[12]"}]}]),
        )
    };
    for m in [
        synthetic_with(json!([store(0, 16, false)])),
        synthetic_with(json!([store(0, 2, false), store(0, 16, true)])),
    ] {
        accept(&with_second("uint8_t[2]"), &m);
        // The control: the same two bytes named rather than filler.
        assert_eq!(
            vec!["field-not-at-an-access-start"],
            codes(&with_second("uint16_t"), &m)
        );
    }
}

// --- ps4-abi decision-21's amendment: a field named from a pinned FreeBSD header ---------------------------

/// A timespec-shaped layout: `tv_sec` and `tv_nsec`, each backed by `source(line)`.
fn timespec_fields(source: impl Fn(u64) -> Value) -> Map<String, Value> {
    synthetic_names(
        json!([]),
        json!([{"id":"str_894b5c1765d50ecb623e9eb45605d921d18d9edbc3f98a8734eb5baf3c90986f", "structure": "SceImeParam", "measured": STRUCT, "fields": [
            {"offset": 0, "name": "tv_sec", "type": "int64_t", "sources": [source(45)]},
            {"offset": 8, "name": "tv_nsec", "type": "int64_t", "sources": [source(46)]}]}]),
    )
}

fn freebsd_at(at: String) -> Value {
    json!({"for": ["name", "type"], "kind": "freebsd", "commit": "5ed7eb0d97ba4436218e810f61bd059acba984c2",
           "at": at})
}

fn header(line: u64) -> Value {
    freebsd_at(format!("sys/sys/_timespec.h:{line}"))
}

/// AC1: a field named from a pinned header begins at the header's member boundary, where only a
/// 16-byte clear was measured. The controls: the same fields named by a `reading`, by
/// `syscalls.master` or by a manual page begin where no access began; and a non-clear access across
/// the boundary is refused even from the header.
#[test]
fn test_a_field_from_a_freebsd_header_may_begin_where_no_access_began() {
    let clear = synthetic_with(json!([store(0, 16, true)]));
    accept(&timespec_fields(header), &clear);
    assert!(atlas_choices::names::is_freebsd_header_source(&header(45)));

    let reading = |_| test_source(&["name", "type"]);
    assert_eq!(
        vec!["field-not-at-an-access-start"; 2],
        codes(&timespec_fields(reading), &clear)
    );
    for not_a_header in [
        "sys/kern/syscalls.master:240",
        "lib/libc/sys/nanosleep.2:57",
        "sys/sys/_timespec.h",
    ] {
        let doc = timespec_fields(|_| freebsd_at(not_a_header.to_string()));
        assert_eq!(
            vec!["field-not-at-an-access-start"; 2],
            codes(&doc, &clear),
            "{not_a_header}"
        );
    }

    // A clear and a non-zero 8-byte store across the boundary at 8.
    let across = synthetic_with(json!([store(0, 16, true), store(4, 8, false)]));
    assert_eq!(
        vec!["access-across-a-header-field"; 2],
        codes(&timespec_fields(header), &across)
    );
    reject(
        &timespec_fields(header),
        "access-across-a-header-field",
        &across,
        Some("fields[1] (tv_nsec)"),
    );
    // And a 16-byte store of something else is no clear.
    let wide = synthetic_with(json!([store(0, 16, false)]));
    assert_eq!(
        vec!["access-across-a-header-field"; 2],
        codes(&timespec_fields(header), &wide)
    );
    // The extent rules still hold a header field: a byte nothing touched is not typed.
    let half = synthetic_with(json!([store(0, 8, false)]));
    assert_eq!(
        vec!["field-at-an-unmeasured-offset"],
        codes(&timespec_fields(header), &half)
    );
}

/// AC3: sizes and offsets that overflow a u64 are refused, not a panic. The controls are the same
/// spellings at a size that fits, and a field that does.
#[test]
fn an_overflowing_size_or_offset_is_refused_not_a_panic() {
    let none = std::collections::BTreeMap::<String, u64>::new();
    assert_eq!(Some(32), type_size("uint64_t[4]", &none));
    assert_eq!(None, type_size("uint64_t[2305843009213693952]", &none));
    let doc = |offset: u64| {
        synthetic_names(
            json!([]),
            json!([{"id":"str_894b5c1765d50ecb623e9eb45605d921d18d9edbc3f98a8734eb5baf3c90986f", "structure": "SceImeParam", "measured": STRUCT, "fields": [
                {"offset": 0, "name": "size", "type": "uint32_t"},
                {"offset": offset, "name": "unmeasured4", "type": "uint8_t[12]"}]}]),
        )
    };
    accept(&doc(4), &synthetic());
    assert!(codes(&doc(u64::MAX), &synthetic()).contains(&"past-the-measured-extent"));
}

/// A lookup that answers every header source with one member, or one refusal.
struct Headers(Result<atlas_choices::names::HeaderMember, String>);

impl atlas_choices::names::HeaderMembers for Headers {
    fn member(&self, _: &str, _: &str) -> Result<atlas_choices::names::HeaderMember, String> {
        self.0.clone()
    }
}

/// AC3: a header source is looked up in the pinned tree. A commit nobody pinned, a line no member is
/// on, and a member elsewhere than the field each refuse the field; the control is the pinned tree's
/// own `struct timespec`, which [`test_a_field_from_a_freebsd_header_may_begin_where_no_access_began`]
/// accepts.
#[test]
fn a_header_source_is_held_to_the_pinned_tree_and_its_member_boundary() {
    let clear = synthetic_with(json!([store(0, 16, true)]));
    let unpinned = |line: u64| {
        json!({"for": ["name", "type"], "kind": "freebsd",
               "commit": "0123456789abcdef0123456789abcdef01234567",
               "at": format!("sys/sys/_timespec.h:{line}")})
    };
    assert_eq!(
        vec!["field-not-at-a-header-member"; 2],
        codes(&timespec_fields(unpinned), &clear)
    );
    // One line early: 44 is `struct timespec {`, no member, and 45 declares tv_sec, not tv_nsec.
    let off_by = |d: i64| move |line: u64| header((line as i64 - d) as u64);
    assert_eq!(
        vec!["field-not-at-a-header-member"; 2],
        codes(&timespec_fields(off_by(1)), &clear)
    );
    // The same source, and the tree placing the member elsewhere than the field.
    let check_with = |member: Result<atlas_choices::names::HeaderMember, String>| {
        atlas_choices::names::check_all(
            &timespec_fields(header),
            Some(&clear),
            None,
            &[],
            &Headers(member),
        )
        .iter()
        .map(|f| f.code)
        .collect::<Vec<_>>()
    };
    let member = |name: &str, offset: u64, size: u64| {
        Ok(atlas_choices::names::HeaderMember {
            name: name.into(),
            offset,
            size,
        })
    };
    assert_eq!(
        vec!["field-not-at-a-header-member"; 2],
        check_with(member("tv_sec", 4, 8))
    );
    assert_eq!(
        vec!["field-not-at-a-header-member"; 2],
        check_with(member("tv_usec", 0, 8))
    );
    assert_eq!(
        vec!["field-not-at-a-header-member"; 2],
        check_with(Err("not pinned".into()))
    );
    // The control: the pinned tree's own answer.
    assert!(codes(&timespec_fields(header), &clear).is_empty());
}

/// ps4-abi ABI-111: a header source is looked up where an access also began at the field. Accesses at 0 and
/// 8 let both fields be named, and still a source citing a commit nobody pinned, or the wrong line,
/// is refused as a claim the pinned header does not make. The control: the pinned tree's own lines.
#[test]
fn a_header_source_at_an_access_is_held_to_the_pinned_tree_too() {
    let at_both = synthetic_with(json!([store(0, 8, false), store(8, 8, false)]));
    let unpinned = |line: u64| {
        json!({"for": ["name", "type"], "kind": "freebsd",
               "commit": "0123456789abcdef0123456789abcdef01234567",
               "at": format!("sys/sys/_timespec.h:{line}")})
    };
    assert_eq!(
        vec!["header-source-not-in-the-header"; 2],
        codes(&timespec_fields(unpinned), &at_both)
    );
    let off_by_one = |line: u64| header(line - 1);
    assert_eq!(
        vec!["header-source-not-in-the-header"; 2],
        codes(&timespec_fields(off_by_one), &at_both)
    );
    assert!(codes(&timespec_fields(header), &at_both).is_empty());
}

#[test]
fn test_a_field_whose_type_runs_past_the_measured_extent() {
    let doc = synthetic_names(
        json!([]),
        json!([{"id":"str_894b5c1765d50ecb623e9eb45605d921d18d9edbc3f98a8734eb5baf3c90986f", "structure": "SceImeParam", "measured": STRUCT, "fields": [
            {"offset": 0, "name": "size", "type": "uint32_t"},
            {"offset": 4, "name": "unmeasured4", "type": "uint8_t[16]"}]}]),
    );
    reject(&doc, "past-the-measured-extent", &synthetic(), None);
}

#[test]
fn test_fields_that_cover_less_than_the_measured_extent() {
    let mut doc = real_names();
    structure(&mut doc, "SceImeParam")["fields"]
        .as_array_mut()
        .expect("fields")
        .pop();
    reject(
        &doc,
        "size-differs-from-the-measured-extent",
        &measured(),
        None,
    );
}

/// ⚠ A gap is not expressible in C — the compiler puts the next member straight after the one
/// before.
#[test]
fn test_fields_that_leave_a_gap_between_them() {
    let mut doc = real_names();
    structure(&mut doc, "SceImeParam")["fields"] = json!([
        {"offset": 0, "name": "size", "type": "uint32_t"},
        {"offset": 8, "name": "unmeasured8", "type": "uint8_t[88]"}]);
    reject(&doc, "fields-leave-a-gap", &measured(), None);
}

#[test]
fn test_fields_that_overlap() {
    let mut doc = real_names();
    structure(&mut doc, "SceImeParam")["fields"][1]["offset"] = json!(2);
    reject(&doc, "fields-overlap", &measured(), None);
}

#[test]
fn test_a_structure_bound_to_a_measurement_that_does_not_exist() {
    let mut doc = real_names();
    structure(&mut doc, "SceImeParam")["measured"] = json!("libSceIme:SceImeParam:arg0");
    reject(&doc, "unknown-measured-key", &measured(), None);
}

/// 37 of libSceIme's layouts were accessed and only 5 have a write extent; a complete structure
/// over one of the other 32 is refused.
#[test]
fn test_a_structure_bound_to_a_layout_with_no_measured_extent() {
    let mut doc = real_names();
    structure(&mut doc, "SceImeParam")["measured"] = json!("libSceIme:evjOsE18yuI:arg4");
    let found = codes(&doc, &measured());
    assert!(
        found.contains(&"no-measured-size") || found.contains(&"unknown-measured-key"),
        "{found:?}"
    );
}

#[test]
fn test_an_opaque_structure_with_fields_is_refused() {
    let mut doc = real_names();
    structure(&mut doc, "SceImeParam")["opaque"] = json!(true);
    reject(&doc, "opaque-with-fields", &measured(), None);
}

/// A structure has no `unmeasured` form: an invented layout is emitted as complete and corrupts
/// memory, so the answer is an opaque declaration.
#[test]
fn test_a_structure_may_not_be_marked_unmeasured() {
    let doc = synthetic_names(
        json!([]),
        json!([{"structure": "SceImeParam", "unmeasured": true}]),
    );
    reject(&doc, "unmeasured-structure", &measured(), None);
}

/// Three fields named inside one 16-byte clear pass the coverage rule, and ps4-abi decision-21 refuses
/// every one: an unrolled clear says where an extent is, not where a field begins.
#[test]
fn fields_inside_one_wide_clear_are_refused() {
    let mut measurements = synthetic();
    measurements["structures"][STRUCT]["accesses"] = json!([
        {"offset": 0, "width": 16, "access": "write", "zero": true, "evidence": "observed",
         "at": "0x599", "method": "sigprobe"}]);
    let doc = synthetic_names(
        json!([]),
        json!([{"id":"str_894b5c1765d50ecb623e9eb45605d921d18d9edbc3f98a8734eb5baf3c90986f", "structure": "SceImeParam", "measured": STRUCT, "fields": [
            {"offset": 0, "name": "a", "type": "uint32_t"},
            {"offset": 4, "name": "b", "type": "uint32_t"},
            {"offset": 8, "name": "c", "type": "uint64_t"}]}]),
    );
    assert_eq!(
        vec!["field-not-at-an-access-start"; 3],
        codes(&doc, &measurements)
    );
    // The control: the same stores not zero, each beginning where a field does.
    measurements["structures"][STRUCT]["accesses"] =
        json!([store(0, 4, false), store(4, 4, false), store(8, 8, false)]);
    accept(&doc, &measurements);
}

// --- the file's own shape -------------------------------------------------------------------------

#[test]
fn test_an_unknown_schema_version_is_refused() {
    let mut doc = real_names();
    doc["schema"] = json!("ps4-abi-names/2");
    reject(&doc, "bad-schema-version", &measured(), None);
}

#[test]
fn test_a_names_file_for_another_library_is_refused() {
    let mut doc = real_names();
    doc["library"] = json!("libScePad");
    reject(&doc, "wrong-library", &measured(), None);
}

#[test]
fn test_an_unknown_top_level_key_is_refused() {
    let mut doc = real_names();
    doc.insert("arity".into(), json!(2));
    reject(&doc, "unknown-key", &measured(), None);
}

/// ⚠ ps4-abi decision-1 enforced from the names side: a key the schema does not know is refused, so a
/// measurement cannot be written here at all; and a bare `arity: 2` is not a person's choice either,
/// which is `{value, sources}` within the measured bounds (ps4-abi decision-39, abi-core/tests/chosen_arity.rs).
#[test]
fn test_a_measurement_smuggled_into_a_function_entry_is_refused() {
    let mut doc = real_names();
    function(&mut doc, "sceImeClose")["floor"] = json!(2);
    reject(&doc, "unknown-key", &measured(), Some("floor"));
    let mut doc = real_names();
    function(&mut doc, "sceImeClose")["arity"] = json!(2);
    reject(&doc, "bad-arity", &measured(), Some("arity"));
}

#[test]
fn test_a_measurement_smuggled_into_a_field_is_refused() {
    let mut doc = real_names();
    structure(&mut doc, "SceImeParam")["fields"][0]["width"] = json!(32);
    reject(&doc, "unknown-key", &measured(), None);
}

// --- the format the file is written in ------------------------------------------------------------

#[test]
fn test_the_real_file_reads_back_with_its_functions_and_structures() {
    let mut doc = real_names();
    // Written by ps4-abi: its schema name, which is read as orbatlas's (decision-11).
    assert_eq!("ps4-abi-names/1", doc["schema"]);
    assert!(atlas_format::schema::accepts("ps4-abi-names/1", SCHEMA));
    assert_eq!("libSceIme", doc["library"]);
    assert_eq!(4, doc["functions"].as_array().expect("functions").len());
    assert_eq!(1, doc["structures"].as_array().expect("structures").len());
    assert_eq!(
        3,
        function(&mut doc, "sceImeGetPanelSize")["params"]
            .as_array()
            .expect("params")
            .len()
    );
    assert_eq!(
        true,
        structure(&mut doc, "SceImeParam")["fields"][0]["unsure"]
    );
}

#[test]
fn test_a_comment_and_a_blank_line_are_skipped() {
    let doc = read("# a comment\n\nschema: \"x\"\n").expect("reads");
    assert_eq!("x", doc["schema"]);
}

/// ⚠ Never a line quietly skipped.
#[test]
fn test_a_line_this_format_does_not_define_is_an_error_naming_the_line() {
    let e = read("schema: \"x\"\nfunctions:\n- function: \"f\"\n  returns int32_t\n")
        .expect_err("refused");
    assert_eq!(4, e.line);
    assert!(e.to_string().contains(":4:"));
}

#[test]
fn test_three_levels_of_indentation_are_an_error() {
    assert!(read("functions:\n- function: \"f\"\n  params:\n    deeper: 1\n").is_err());
}

#[test]
fn test_a_nested_list_item_that_is_not_an_object_is_an_error() {
    assert!(read("functions:\n- function: \"f\"\n  params:\n  - \"param\"\n").is_err());
}

#[test]
fn test_a_list_item_outside_a_section_is_an_error() {
    assert!(read("schema: \"x\"\n- function: \"f\"\n").is_err());
}

// --- the type table -------------------------------------------------------------------------------

#[test]
fn test_a_pointer_is_eight_bytes_whatever_it_points_at() {
    let none = std::collections::BTreeMap::<String, u64>::new();
    for spelling in ["void *", "const SceImeParam *", "char **"] {
        assert_eq!(Some(8), type_size(spelling, &none), "{spelling}");
    }
}

/// `wchar_t` is the console build's target's width, 4, by the owner's choice on 2026-09-26 (orbsdk
/// compiles for `x86_64-unknown-freebsd11`). The control: `x86_64-scei-ps4` would have made it 2,
/// so the row is the target's and not a constant that happens to agree.
#[test]
fn test_wchar_t_is_the_console_build_targets_four_bytes() {
    assert_eq!(
        Some(4),
        type_size("wchar_t", &std::collections::BTreeMap::<String, u64>::new())
    );
    assert_eq!(
        type_size("wchar_t", &std::collections::BTreeMap::<String, u64>::new()),
        Some(wchar_size("x86_64-unknown-freebsd"))
    );
    assert_eq!(4, wchar_size("x86_64-unknown-freebsd"));
    assert_eq!(2, wchar_size("x86_64-scei-ps4"));
}

fn pinned_clang() -> std::path::PathBuf {
    let bin = support::bin();
    assert!(
        bin.join("clang").is_file(),
        "no clang in {}: run `cargo xtask bootstrap`",
        bin.display()
    );
    bin.join("clang")
}

/// `__SIZEOF_WCHAR_T__` as the pinned clang defines it for `target`.
fn wchar_size(target: &str) -> u64 {
    let out = std::process::Command::new(pinned_clang())
        .arg(format!("--target={target}"))
        .args(["-dM", "-E", "-x", "c", "/dev/null"])
        .output()
        .expect("the pinned clang runs");
    assert!(out.status.success(), "{target}");
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .find_map(|l| l.strip_prefix("#define __SIZEOF_WCHAR_T__ "))
        .and_then(|n| n.trim().parse().ok())
        .unwrap_or_else(|| panic!("{target} defines no __SIZEOF_WCHAR_T__"))
}

/// `_Static_assert`s holding each spelling to a size, compiled by the pinned clang for FreeBSD 11 on
/// amd64 with the pinned tree's headers; one row moved by `shift` bytes.
fn sizes_compile(shift: u64) -> Result<(), String> {
    let tree = support::tree("5ed7eb0d97ba");
    let bin = pinned_clang()
        .parent()
        .map(std::path::Path::to_path_buf)
        .expect("clang's directory");
    let mut source = String::from(
        "#include <stdint.h>\n#include <stddef.h>\n#include <stdbool.h>\n#include <uchar.h>\n",
    );
    for (i, (spelling, size)) in atlas_shared::types::sized_spellings().enumerate() {
        let size = size + if i == 0 { shift } else { 0 };
        source.push_str(&format!(
            "_Static_assert(sizeof({spelling}) == {size}, \"{spelling}\");\n"
        ));
    }
    atlas_external::freebsd_layout::compiles(&tree, &bin, &source)
}

/// Every size the table gives is the pinned clang's for the console build's target. The control:
/// the same asserts with one size moved by a byte do not compile.
#[test]
fn every_size_in_the_type_table_is_the_pinned_compilers() {
    assert!(atlas_shared::types::sized_spellings().count() > 20);
    sizes_compile(0).expect("every size holds");
    assert!(sizes_compile(1).is_err(), "a moved size must not compile");
}

#[test]
fn test_an_array_is_its_element_size_times_its_count() {
    let none = std::collections::BTreeMap::<String, u64>::new();
    assert_eq!(Some(92), type_size("uint8_t[92]", &none));
    assert_eq!(Some(16), type_size("uint32_t[4]", &none));
    assert_eq!(Some(16), type_size("const uint32_t [ 4 ]", &none));
}

#[test]
fn test_filler_is_only_a_byte_array() {
    assert!(is_filler("uint8_t[92]"));
    assert!(is_filler("char[4]"));
    assert!(!is_filler("uint32_t[4]"));
    assert!(!is_filler("uint8_t"));
}

#[test]
fn test_an_unknown_spelling_sizes_to_none_rather_than_to_a_guess() {
    assert_eq!(
        None,
        type_size(
            "SceImeSomethingNobodyDeclared",
            &std::collections::BTreeMap::<String, u64>::new()
        )
    );
    // A qualifier is removed only as a whole word: `constant` is not `const` plus `ant`.
    assert_eq!(
        None,
        type_size(
            "constant",
            &std::collections::BTreeMap::<String, u64>::new()
        )
    );
}

// --- writing the file back ------------------------------------------------------------------------

/// The TUI rewrites names/ through this. Rewriting the committed file must change no byte of it, or
/// every save would be a diff nobody asked for.
#[test]
fn rewriting_the_committed_file_changes_no_byte() {
    let text = names_text();
    let doc = read(&text).expect("reads");
    assert_eq!(
        text,
        atlas_choices::names::write(&doc, &atlas_choices::names::preamble(&text))
    );
}

/// And what is written reads back as what was written, including the keys the committed file does
/// not happen to use.
#[test]
fn a_written_document_reads_back_unchanged() {
    let doc = synthetic_names(
        json!([{"function": "sceFoo", "returns": "int32_t", "variadic": true, "unsure": true,
                "params": [{"name": "a", "type": "const char *", "note": "say \"hi\" — ⚠"}]},
               {"function": "sceBar", "returns": "void", "unmeasured": true}]),
        json!([{"id":"str_da273bfa36fbe5a0dd756a66f887719cefeda9c1b454c81034940e8da8cd863a", "structure": "Opaque", "opaque": true},
               {"id":"str_ad2b36e95721a44bc0f6af73cec83d292f57faf05daf64c9d6b639d2655a3974", "structure": "S", "measured": STRUCT, "fields": [
                   {"offset": 0, "name": "x", "type": "uint8_t[4]", "unsure": true}]}]),
    );
    let written = atlas_choices::names::write(&doc, "# a preamble\n\n");
    assert!(written.starts_with("# a preamble\n\n"));
    assert_eq!(doc, read(&written).expect("reads back"));
}

/// ATL-54: an empty parameter list, `(void)`, is written `params: []`, as a person writes it and as
/// any YAML reader reads a list, and reads back empty. The control, a list of one, is written one
/// parameter a line.
#[test]
fn an_empty_parameter_list_is_written_as_an_empty_list() {
    let doc = synthetic_names(
        json!([{"function": "sceFoo", "returns": "int32_t", "params": []},
               {"function": "sceBar", "returns": "int32_t",
                "params": [{"name": "a", "type": "int"}]}]),
        json!([]),
    );
    let written = atlas_choices::names::write(&doc, "");
    assert!(written.contains("\n  params: []\n"), "{written}");
    assert!(
        written.contains("\n  params:\n  - {\"name\": \"a\", \"type\": \"int\", "),
        "{written}"
    );
    assert_eq!(doc, read(&written).expect("reads back"));
}

/// The paths of `files` (path, text) that a rewrite does not give back byte for byte.
fn not_rewritten_to_themselves(files: &[(String, String)]) -> Vec<String> {
    files
        .iter()
        .filter(|(_, text)| {
            let doc = read(text).expect("reads");
            *text != atlas_choices::names::write(&doc, &atlas_choices::names::preamble(text))
        })
        .map(|(p, _)| p.clone())
        .collect()
}

/// A rule over every names file of orbdata's HEAD (decision-22), not only libSceIme's: each survives
/// a rewrite unchanged. The control, a planted broken file beside them: the test names document
/// with its blank line before `functions:` taken away is not what the writer writes, and is named.
#[test]
fn every_committed_names_file_rewrites_to_itself() {
    let paths: Vec<String> = atlas_testkit::reference::listed("names")
        .into_iter()
        .filter(|p| p.ends_with(".yaml"))
        .collect();
    assert!(!paths.is_empty(), "names/ holds no file");
    let files: Vec<(String, String)> = atlas_testkit::reference::texts(&paths)
        .into_iter()
        .collect();
    assert_eq!(not_rewritten_to_themselves(&files), Vec::<String>::new());
    let mut planted = files.clone();
    let (path, text) = planted[0].clone();
    let broken = text.replacen(
        "

functions:",
        "
functions:",
        1,
    );
    assert_ne!(broken, text, "the plant took");
    planted[0] = (path.clone(), broken);
    assert_eq!(not_rewritten_to_themselves(&planted), vec![path]);
}

/// ps4-abi ABI-17: a structure declared over a pointer accessed below itself is refused. The control is the
/// same declaration over the same record without the kind, which the extent check then judges.
#[test]
fn test_a_structure_over_a_below_pointer_record_is_refused() {
    let names = synthetic_names(
        json!([]),
        json!([{"id":"str_894b5c1765d50ecb623e9eb45605d921d18d9edbc3f98a8734eb5baf3c90986f", "structure": "SceImeParam", "measured": STRUCT,
                "fields": [{"offset": 0, "name": "size", "type": "uint32_t"},
                           {"offset": 4, "name": "rest", "type": "uint8_t[12]"}]}]),
    );
    accept(&names, &synthetic());
    let mut below = synthetic();
    let record = &mut below["structures"][STRUCT];
    record["kind"] = json!("below_pointer");
    record["accesses"][0]["offset"] = json!(-8);
    record
        .as_object_mut()
        .expect("record")
        .remove("write_extent");
    record["holes"] = json!([]);
    reject(&names, "below-pointer-record", &below, Some("SceImeParam"));
}

// --- ps4-abi decision-17: only Sony's own API is named here -----------------------------------------------

/// A name without the sce prefix is libc's to declare, and refused with that reason. The control is
/// the same entry under an sce name, accepted.
#[test]
fn a_function_without_the_sce_prefix_is_refused() {
    let entry = |name: &str| {
        synthetic_names(
            json!([{"function": name, "returns": "int32_t", "unmeasured": true}]),
            json!([]),
        )
    };
    let refused = entry("pthread_self");
    reject(
        &refused,
        "not-sce",
        &measured(),
        Some("functions.pthread_self"),
    );
    let why = check(&refused, &measured())
        .into_iter()
        .find(|f| f.code == "not-sce")
        .expect("refused")
        .message;
    assert!(why.contains("decision-17"), "{why}");
    assert!(why.contains("decision-19"), "{why}");
    accept(&entry("sceImeThisNameIsInNoMeasurement"), &measured());
}

/// ps4-abi decision-19: Sony's own export without the sce prefix may be named once a console-run source
/// backs the function. The controls: the same entry whose console run backs only the return type,
/// and one whose function is backed by a reading instead of a run, are both refused as not-sce.
#[test]
fn a_function_without_the_sce_prefix_is_named_only_with_a_console_run_for_it() {
    let entry = |sources: Value| {
        synthetic_names(
            json!([{"function": "getargc", "returns": "int32_t", "unmeasured": true,
                    "sources": sources}]),
            json!([]),
        )
    };
    let run =
        |parts: &[&str]| json!({"for": parts, "kind": "console-run", "run": "2026-09-27-nonsce1"});
    let reading = |parts: &[&str]| json!({"for": parts, "kind": "reading", "image": "libkernel.sprx", "at": "0x2a620"});
    accept(&entry(json!([run(&["function", "returns"])])), &measured());
    accept(
        &entry(json!([run(&["function"]), reading(&["returns"])])),
        &measured(),
    );
    reject(
        &entry(json!([run(&["returns"]), reading(&["function"])])),
        "not-sce",
        &measured(),
        Some("functions.getargc"),
    );
    reject(
        &entry(json!([reading(&["function", "returns"])])),
        "not-sce",
        &measured(),
        Some("functions.getargc"),
    );
}

// --- ps4-abi decision-18: every name and type carries a clean source --------------------------------------

/// One unmeasured function entry, its sources as given.
fn with_sources(function: Value) -> Map<String, Value> {
    let doc = json!({"schema": SCHEMA, "library": "libSceIme", "functions": [
        {"function": "sceImeThisNameIsInNoMeasurement", "returns": "int32_t", "unmeasured": true,
         "sources": function}],
        "structures": []});
    doc.as_object().expect("an object").clone()
}

/// A function with no source for its return type, or for its name when the hash cannot back it, is
/// refused. The control: the same entry with a source for each is accepted.
#[test]
fn a_name_or_type_without_a_source_is_refused() {
    let both = json!([test_source(&["returns", "function"])]);
    accept(&with_sources(both), &measured());
    let only_returns = json!([test_source(&["returns"])]);
    reject(
        &with_sources(only_returns),
        "missing-source",
        &measured(),
        Some("functions.sceImeThisNameIsInNoMeasurement"),
    );
    reject(
        &with_sources(json!([])),
        "missing-source",
        &measured(),
        None,
    );
}

/// The kinds are closed, each needs its keys, and a measurement backs no name. The control for each
/// is the accepted source above.
#[test]
fn a_source_outside_decision_18_or_missing_its_keys_is_refused() {
    let cases = [
        json!({"for": ["returns", "function"], "kind": "another sdk's header"}),
        json!({"for": ["returns", "function"], "kind": "reading", "image": "libSceIme.sprx"}),
        json!({"for": ["returns", "function"], "kind": "reading", "image": "x", "at": "here"}),
        json!({"for": ["returns", "function"], "kind": "freebsd", "commit": "5ed7", "at": "x.2:1"}),
        json!({"for": ["returns", "function"], "kind": "measurement", "fact": "a width"}),
        json!({"kind": "console-run", "run": "hw-1"}),
    ];
    for source in cases {
        let doc = with_sources(json!([source.clone()]));
        let codes = codes(&doc, &measured());
        assert!(codes.contains(&"bad-source"), "{source}: {codes:?}");
    }
}

/// A field named by its offset is backed by the measurement; any other name is not. The control is
/// the test names document with SceImeParam's fields named by their offsets (field0, unmeasured4),
/// each backed by a measurement.
#[test]
fn a_measurement_backs_only_a_mechanical_field_name() {
    let mut doc = real_names();
    structure(&mut doc, "SceImeParam")["fields"] = json!([
        {"offset": 0, "name": "field0", "type": "uint32_t", "sources": [{"for": ["name", "type"],
         "kind": "measurement", "fact": "the 4-byte non-zero store at offset 0"}]},
        {"offset": 4, "name": "unmeasured4", "type": "uint8_t[92]", "sources": [{"for": ["name", "type"],
         "kind": "measurement", "fact": "bytes 4 to 96 reached only by the clear"}]}]);
    accept(&doc, &measured());
    structure(&mut doc, "SceImeParam")["fields"][0]["name"] = json!("size");
    reject(
        &doc,
        "bad-source",
        &measured(),
        Some("structures.SceImeParam.fields[0]"),
    );
    // decision-18: padding's `pad_<offset in hex>` is mechanical too; the control, a `pad_` of
    // another offset, is a person's name, which the measurement does not back.
    structure(&mut doc, "SceImeParam")["fields"][0]["name"] = json!("pad_0");
    accept(&doc, &measured());
    structure(&mut doc, "SceImeParam")["fields"][0]["name"] = json!("pad_1");
    reject(
        &doc,
        "bad-source",
        &measured(),
        Some("structures.SceImeParam.fields[0]"),
    );
}

/// decision-18: `pad_` and the offset in hex is a mechanical name, `pad_34` at 52; the controls:
/// the offset in decimal, another offset, and another prefix are not.
#[test]
fn padding_is_named_by_its_offset_in_hex() {
    use atlas_choices::names::is_mechanical_name;
    assert!(is_mechanical_name("pad_34", 52));
    assert!(is_mechanical_name("unmeasured52", 52));
    assert!(!is_mechanical_name("pad_52", 52));
    assert!(!is_mechanical_name("pad_34", 53));
    assert!(!is_mechanical_name("padding_34", 52));
}

/// A source typed in the TUI reads into its keys, the last taking the rest of the line.
#[test]
fn a_typed_source_reads_into_its_keys() {
    let s = atlas_choices::names::parse_source(
        &["name"],
        "sony-string libc.sprx 0x1f20 open %s: failed",
    )
    .expect("parses");
    assert_eq!(
        json!({"for": ["name"], "kind": "sony-string", "image": "libc.sprx", "at": "0x1f20",
               "text": "open %s: failed"}),
        s
    );
    // The controls: an unknown kind, and a kind short of its keys.
    assert!(atlas_choices::names::parse_source(&["name"], "memory sceFoo").is_err());
    assert!(atlas_choices::names::parse_source(&["name"], "call-site libc.sprx").is_err());
}

/// ATL-84: a reading typed in a caller corpus's image (`corpus:<id>/<image>`) reads as the corpus
/// and the image, and is described with its corpus. The control: a library's image reads as it
/// is, with no corpus.
#[test]
fn a_reading_in_a_corpus_names_the_corpus() {
    let s =
        names::parse_source(&["doc"], "reading corpus:cusa-99999/eboot.bin 0x40").expect("parses");
    assert_eq!(
        json!({"for": ["doc"], "kind": "reading", "corpus": "cusa-99999", "image": "eboot.bin",
               "at": "0x40"}),
        s
    );
    assert_eq!(
        "doc: reading eboot.bin 0x40 in corpus cusa-99999",
        names::describe_source(&s)
    );
    let own = names::parse_source(&["doc"], "reading libSceIme.sprx 0x40").expect("parses");
    assert_eq!(None, own.get("corpus"));
    assert_eq!(
        "doc: reading libSceIme.sprx 0x40",
        names::describe_source(&own)
    );
}

/// ATL-84: a corpus is named by a reading or a call site, by the store's id, its image a path
/// below the corpus's root; each other is `bad-source`. The control: a good one is accepted by the
/// file's own check (whether the store holds it is `check`'s, over the store), and is listed for
/// that check where the check places it.
#[test]
fn a_corpus_is_named_by_a_reading_or_a_call_site() {
    let with = |source: Value| {
        let mut doc = real_names();
        let p = doc["functions"][0]["params"][0]
            .as_object_mut()
            .expect("a parameter");
        p["sources"]
            .as_array_mut()
            .expect("its sources")
            .push(source);
        doc
    };
    let good = with(
        json!({"for": ["name"], "kind": "call-site", "corpus": "cusa-99999",
                           "image": "eboot.bin", "at": "0x44"}),
    );
    accept(&good, &measured());
    let listed = names::corpus_sources(&good);
    assert_eq!(1, listed.len(), "{listed:?}");
    let name = good["functions"][0]["function"].as_str().expect("named");
    let n = good["functions"][0]["params"][0]["sources"]
        .as_array()
        .map_or(0, Vec::len)
        - 1;
    assert_eq!(
        format!("functions.{name}.params[0].sources[{n}]"),
        listed[0].at
    );
    assert_eq!(
        ("cusa-99999", "eboot.bin", Some(0x44)),
        (
            listed[0].corpus.as_str(),
            listed[0].image.as_str(),
            listed[0].address
        )
    );
    // A Sony string names no corpus; nor is a corpus a path; nor its image above its root.
    for bad in [
        json!({"for": ["name"], "kind": "sony-string", "corpus": "cusa-99999",
               "image": "eboot.bin", "at": "0x44", "text": "t"}),
        json!({"for": ["name"], "kind": "reading", "corpus": "../cusa-99999",
               "image": "eboot.bin", "at": "0x44"}),
        json!({"for": ["name"], "kind": "reading", "corpus": "cusa-99999",
               "image": "../eboot.bin", "at": "0x44"}),
    ] {
        reject(&with(bad), "bad-source", &measured(), Some("sources"));
    }
    // The control: a library's own reading names no corpus and is listed for nothing.
    assert!(names::corpus_sources(&real_names()).is_empty());
}

// --- labels: moved to annotations/ (ps4-abi ABI-76, decision-38) -------------------------------------------

/// An unexported function's name lives in annotations/, keyed to its image (ps4-abi decision-38): names/
/// holds none, and a label left in it is refused, pointing there. The control: the same file
/// without it is accepted. The label rules themselves are abi-core/tests/annotations.rs's.
#[test]
fn a_label_in_names_is_refused_and_points_to_annotations() {
    let mut doc = real_names();
    accept(&doc, &measured());
    doc.insert(
        "labels".into(),
        json!([{"address": "0x7ab0", "name": "ime_helper", "sources": [test_source(&["name"])]}]),
    );
    reject(&doc, "label-in-names", &measured(), Some("labels[0]"));
    let refusal = check(&doc, &measured());
    assert!(
        refusal.iter().any(|f| f.message.contains("annotations/")),
        "{refusal:#?}"
    );
}

// --- ps4-abi decision-22: one structure bound to several layouts (ps4-abi ABI-48) ---------------------------------

const OPEN: &str = "mJ9TWcl-fMk"; // an argument of another function, measured for these tests
const STRUCT2: &str = "libSceIme:mJ9TWcl-fMk:arg1";

/// The synthetic measurement with a second layout: `extent` bytes if any, and a 4-byte non-zero
/// store at each of `stores`.
fn with_second(extent: Option<u64>, stores: &[u64]) -> Value {
    let mut doc = synthetic();
    let mut record = json!({
        "from": {"function_nid": OPEN, "arg": 1},
        "accesses": stores.iter().map(|o| json!({"offset": o, "width": 4, "access": "write",
            "zero": false, "evidence": "observed", "at": "0x700", "method": "sigprobe"}))
            .collect::<Vec<_>>(),
        "holes": [],
        "not_established": {"fields_complete": "an offset absent was not accessed"},
    });
    if let Some(bytes) = extent {
        record["write_extent"] = json!({"bytes": bytes, "method": "write extent",
                                "assumes": "the object begins there"});
    }
    if let Some(reach) = stores.iter().max() {
        record["access_extent"] = json!({"bytes": reach + 4, "method": "access extent",
                                         "assumes": "the object begins there"});
    }
    doc["structures"][STRUCT2] = record;
    doc
}

/// The source that binds STRUCT2: a caller passing one object to both (ps4-abi decision-18's call site).
fn binding() -> Value {
    json!({"for": ["binding"], "key": STRUCT2, "kind": "call-site", "image": "eboot.bin",
           "at": "0x1234", "note": "passes the object it passes to sceImeParamInit (a test)"})
}

/// SceImeParam over both layouts, with `fields` (sourced) and the binding source.
fn bound(fields: Value) -> Map<String, Value> {
    let mut doc = synthetic_names(
        json!([]),
        json!([{"id":"str_894b5c1765d50ecb623e9eb45605d921d18d9edbc3f98a8734eb5baf3c90986f", "structure": "SceImeParam", "measured": [STRUCT, STRUCT2], "fields": fields}]),
    );
    structure(&mut doc, "SceImeParam")["sources"] = json!([test_source(&["structure"]), binding()]);
    doc
}

fn size_and_rest(size: u64) -> Value {
    json!([{"offset": 0, "name": "size", "type": "uint32_t"},
           {"offset": 4, "name": "rest", "type": format!("uint8_t[{}]", size - 4)}])
}

/// AC2: a structure bound to two layouts, held to both. The size is the largest extent (16, with
/// the second layout's 8 inside it); a field may begin where either layout's access began.
#[test]
fn a_structure_bound_to_two_layouts_is_held_to_each() {
    accept(&bound(size_and_rest(16)), &with_second(Some(8), &[0]));
    // A field at 8 begins where only the second layout's access began: accepted bound to both...
    let fields = json!([{"offset": 0, "name": "size", "type": "uint32_t"},
                        {"offset": 4, "name": "gap", "type": "uint8_t[4]"},
                        {"offset": 8, "name": "mode", "type": "uint32_t"},
                        {"offset": 12, "name": "rest", "type": "uint8_t[4]"}]);
    let measured = with_second(Some(12), &[0, 8]);
    accept(&bound(fields.clone()), &measured);
    // ...and refused bound to the first alone, which never reached byte 8.
    let mut alone = bound(fields);
    let s = structure(&mut alone, "SceImeParam");
    s["measured"] = json!(STRUCT);
    s["sources"] = json!([test_source(&["structure"])]);
    reject(
        &alone,
        "field-not-at-an-access-start",
        &measured,
        Some("mode"),
    );
    // The size is the largest extent: a second layout of 24 bytes makes it 24.
    let measured = with_second(Some(24), &[0]);
    reject(
        &bound(size_and_rest(16)),
        "size-differs-from-the-measured-extent",
        &measured,
        Some("SceImeParam"),
    );
    accept(&bound(size_and_rest(24)), &measured);
}

/// The control AC2 asks for: a layout that contradicts the structure is refused when bound. Its
/// access lies past the size, it is bound twice, or a console's exact size is below its extent.
#[test]
fn binding_a_contradicting_layout_is_refused() {
    // A layout with no extent and a store past the 16 bytes.
    reject(
        &bound(size_and_rest(16)),
        "access-past-the-size",
        &with_second(None, &[0, 16]),
        Some("SceImeParam.measured"),
    );
    // Its control: the same layout's store inside the 16 bytes.
    accept(&bound(size_and_rest(16)), &with_second(None, &[0, 8]));
    // A console's exact size wins, and every extent must be within it.
    let mut measured = with_second(Some(24), &[0]);
    measured["structures"][STRUCT]["write_extent"]["console"] =
        json!("measured/hardware, run hw-1");
    reject(
        &bound(size_and_rest(16)),
        "bound-extents-disagree",
        &measured,
        Some("SceImeParam.measured"),
    );
    // Its controls: an extent within the console's size; and the console's exact 24 bytes as the
    // size, with the other layout's 16 within it.
    let mut measured = with_second(Some(8), &[0]);
    measured["structures"][STRUCT]["write_extent"]["console"] =
        json!("measured/hardware, run hw-1");
    accept(&bound(size_and_rest(16)), &measured);
    let mut measured = with_second(Some(24), &[0]);
    measured["structures"][STRUCT2]["write_extent"]["console"] =
        json!("measured/hardware, run hw-1");
    accept(&bound(size_and_rest(24)), &measured);
    // A layout is one structure: the second key bound by another entry too.
    let mut twice = bound(size_and_rest(16));
    twice["structures"]
        .as_array_mut()
        .expect("structures")
        .push(
            json!({"id":"str_8b031e6883b9c55dca1d75ca78f7d35267df9065429f23e642a3731f12ee075a", "structure": "SceImeOther", "measured": STRUCT2, "opaque": true,
                     "sources": [test_source(&["structure"])]}),
        );
    reject(
        &twice,
        "layout-bound-twice",
        &with_second(Some(8), &[0]),
        None,
    );
    // A list is of distinct keys.
    let mut repeated = bound(size_and_rest(16));
    structure(&mut repeated, "SceImeParam")["measured"] = json!([STRUCT, STRUCT]);
    reject(
        &repeated,
        "bad-measured",
        &with_second(Some(8), &[0]),
        Some("SceImeParam.measured"),
    );
}

/// ps4-abi decision-22, decision-18: binding a second layout needs a source of its own, and a measurement
/// is not one. The control is the bound entry above, with its call-site source, accepted.
#[test]
fn binding_a_second_layout_needs_a_source() {
    let measured = with_second(Some(8), &[0]);
    let mut none = bound(size_and_rest(16));
    structure(&mut none, "SceImeParam")["sources"] = json!([test_source(&["structure"])]);
    reject(
        &none,
        "missing-source",
        &measured,
        Some("SceImeParam.sources"),
    );
    for wrong in [
        json!({"for": ["binding"], "key": STRUCT2, "kind": "measurement",
               "fact": "the layouts do not contradict each other"}),
        json!({"for": ["binding"], "key": "libSceIme:nowhere:arg0", "kind": "call-site",
               "image": "eboot.bin", "at": "0x1234"}),
        json!({"for": ["structure"], "key": STRUCT2, "kind": "call-site",
               "image": "eboot.bin", "at": "0x1234"}),
    ] {
        let mut doc = bound(size_and_rest(16));
        structure(&mut doc, "SceImeParam")["sources"] =
            json!([test_source(&["structure"]), wrong.clone()]);
        let codes = codes(&doc, &measured);
        assert!(codes.contains(&"bad-source"), "{wrong}: {codes:?}");
    }
    // A FreeBSD page giving both one type name is a source too.
    let mut doc = bound(size_and_rest(16));
    structure(&mut doc, "SceImeParam")["sources"] = json!([test_source(&["structure"]),
        {"for": ["binding"], "key": STRUCT2, "kind": "freebsd", "commit": "5ed7eb0d97ba0000",
         "at": "lib/libc/sys/stat.2:40", "note": "one type, struct stat"}]);
    accept(&doc, &measured);
}

/// `measured` as a list is written on one line and reads back as itself.
#[test]
fn a_list_of_measured_keys_is_written_and_read_back() {
    let doc = bound(size_and_rest(16));
    let written = atlas_choices::names::write(&doc, "");
    assert!(
        written.contains(&format!("  measured: [\"{STRUCT}\", \"{STRUCT2}\"]\n")),
        "{written}"
    );
    assert_eq!(doc, read(&written).expect("reads back"));
}

// --- ps4-abi decision-24: a doc on a function and on a parameter, with a source (ps4-abi ABI-45) -------------------

type Doc = Option<(Value, Option<Value>)>;

/// sceImeGetPanelSize in the test names document, with `doc` on it and `param_doc` on its first
/// parameter, each with the source given.
fn documented(doc: Doc, param_doc: Doc) -> Map<String, Value> {
    let mut names = real_names();
    let entry = names["functions"]
        .as_array_mut()
        .expect("functions")
        .iter_mut()
        .find(|f| f["function"] == "sceImeGetPanelSize")
        .expect("sceImeGetPanelSize");
    if let Some((text, source)) = doc {
        entry["doc"] = text;
        if let Some(s) = source {
            entry["sources"].as_array_mut().expect("sources").push(s);
        }
    }
    if let Some((text, source)) = param_doc {
        let param = &mut entry["params"][0];
        param["doc"] = text;
        if let Some(s) = source {
            param["sources"].as_array_mut().expect("sources").push(s);
        }
    }
    names
}

fn run_source() -> Value {
    json!({"for": ["doc"], "kind": "console-run", "run": "2026-09-24-orb93b"})
}

/// The control for every doc refusal below: a doc with a console run, and a parameter's with a
/// reading, are accepted, and survive a rewrite of the file; so are the other two kinds.
#[test]
fn a_doc_with_its_source_is_accepted_and_rewrites_to_itself() {
    let reading =
        json!({"for": ["doc"], "kind": "reading", "image": "libSceIme.sprx", "at": "0x2a40"});
    let doc = documented(
        Some((
            json!("Writes the panel's width and height."),
            Some(run_source()),
        )),
        Some((json!("the panel"), Some(reading))),
    );
    accept(&doc, &measured());
    for source in [
        json!({"for": ["doc"], "kind": "sony-string", "image": "libSceIme.sprx", "at": "0x10",
               "text": "panel"}),
        json!({"for": ["doc"], "kind": "freebsd", "commit": "5ed7eb0d97ba", "at": "x.2:1"}),
    ] {
        accept(
            &documented(Some((json!("a doc"), Some(source))), None),
            &measured(),
        );
    }
    let written = atlas_choices::names::write(&doc, "");
    assert_eq!(doc, read(&written).expect("reads back"));
}

#[test]
fn a_doc_without_a_source_is_refused() {
    let doc = documented(Some((json!("Writes the panel's size."), None)), None);
    reject(
        &doc,
        "missing-source",
        &measured(),
        Some("functions.sceImeGetPanelSize.sources"),
    );
    let doc = documented(None, Some((json!("the panel"), None)));
    reject(
        &doc,
        "missing-source",
        &measured(),
        Some("sceImeGetPanelSize.params[0].sources"),
    );
}

/// A measurement shows no behaviour, and a call site is a source for a name, not for what a
/// function does: ps4-abi decision-24 lists the four kinds a doc cites.
#[test]
fn a_doc_backed_by_a_measurement_or_a_call_site_is_refused() {
    for source in [
        json!({"for": ["doc"], "kind": "measurement", "fact": "a pointer"}),
        json!({"for": ["doc"], "kind": "call-site", "image": "libSceIme.sprx", "at": "0x10"}),
    ] {
        let doc = documented(
            Some((json!("Writes the panel's size."), Some(source))),
            None,
        );
        reject(
            &doc,
            "bad-source",
            &measured(),
            Some("sceImeGetPanelSize.sources"),
        );
        reject(
            &doc,
            "missing-source",
            &measured(),
            Some("sceImeGetPanelSize.sources"),
        );
    }
}

#[test]
fn a_doc_is_one_line_of_text_that_ends_no_comment() {
    for bad in [
        json!(3),
        json!(""),
        json!("  "),
        json!("two\nlines"),
        json!("ends */ here"),
    ] {
        let doc = documented(Some((bad, Some(run_source()))), None);
        reject(
            &doc,
            "bad-doc",
            &measured(),
            Some("functions.sceImeGetPanelSize.doc"),
        );
    }
}

#[test]
fn a_parameters_doc_needs_the_parameters_name() {
    let mut doc = documented(None, Some((json!("the panel"), Some(run_source()))));
    let param = doc["functions"]
        .as_array_mut()
        .expect("functions")
        .iter_mut()
        .find(|f| f["function"] == "sceImeGetPanelSize")
        .map(|f| &mut f["params"][0])
        .expect("the parameter");
    param.as_object_mut().expect("a param").remove("name");
    for s in param["sources"].as_array_mut().expect("sources") {
        if let Some(parts) = s["for"].as_array_mut() {
            parts.retain(|p| p != "name");
        }
    }
    reject(&doc, "bad-doc", &measured(), Some("params[0].doc"));
}

// --- ps4-abi ABI-111: one integer-position rule for names and FreeBSD pages --------------------------------

/// A double takes no integer position, and an aggregate passed by value leaves every parameter from
/// it on without one, on both sides alike: a names entry's `SceFoo` sized as a structure, a page's
/// `struct timeval`. The control: the same lists with the aggregate passed by pointer, where the
/// last parameter is integer argument 1.
#[test]
fn a_by_value_aggregate_has_no_integer_position_on_either_side() {
    use atlas_choices::names::{integer_index, integer_positions};
    use atlas_external::freebsd_compare;
    let sizes: std::collections::BTreeMap<String, u64> = [("SceFoo".to_string(), 16u64)].into();
    let names = ["double", "int", "SceFoo", "char *"];
    let page = ["double", "int", "struct timeval", "char *"];
    assert_eq!(Some(1), integer_index(names, 0, &sizes));
    assert_eq!(Some(1), freebsd_compare::integer_index(page, 0));
    assert_eq!(None, integer_index(names, 1, &sizes));
    assert_eq!(None, freebsd_compare::integer_index(page, 1));
    let params: Vec<Value> = names.iter().map(|t| json!({"type": t})).collect();
    assert_eq!(
        vec![None, Some(0), None, None],
        integer_positions(&params, &sizes)
    );

    let names = ["double", "int", "SceFoo *", "char *"];
    let page = ["double", "int", "struct timeval *", "char *"];
    assert_eq!(Some(3), integer_index(names, 2, &sizes));
    assert_eq!(Some(3), freebsd_compare::integer_index(page, 2));
    let params: Vec<Value> = names.iter().map(|t| json!({"type": t})).collect();
    assert_eq!(
        vec![None, Some(0), Some(1), Some(2)],
        integer_positions(&params, &sizes)
    );
}

/// `long double` is x87's, passed in memory: no vector register on either side, and no known
/// position after it. The control: `double`, a vector.
#[test]
fn a_long_double_is_not_a_vector() {
    use atlas_choices::names::{is_vector, passing, Passing};
    use atlas_external::freebsd_compare::{self, is_float, place, Place};
    let none = std::collections::BTreeMap::<String, u64>::new();
    assert!(!is_vector("long double"));
    assert!(!is_float("long double"));
    assert_eq!(None, passing("long double", &none));
    assert_eq!(Place::Unknown, place("long double"));
    assert_eq!(
        None,
        freebsd_compare::integer_index(["long double", "int"], 0)
    );

    assert!(is_vector("double"));
    assert_eq!(Some(Passing::Vector), passing("double", &none));
    assert_eq!(Place::Vector, place("double"));
    assert_eq!(
        Some(1),
        freebsd_compare::integer_index(["double", "int"], 0)
    );
}

/// ATL-5.7's open item, closed by atlas-format (decision-8): the measurements this file writes are
/// valid measured/ files, so a refusal planted against one is refused for what was planted and not
/// for a document no ingest could write. The control: one with a floor above its ceiling is refused.
#[test]
fn test_the_synthetic_measurements_are_valid() {
    use atlas_format::validate::check_value;
    let docs = [
        ("synthetic", synthetic()),
        ("exact_synthetic", exact_synthetic()),
        ("measured", measured()),
        ("synthetic_variadic", synthetic_variadic(true)),
        (
            "synthetic_with",
            synthetic_with(json!([store(0, 4, false), store(4, 12, true)])),
        ),
    ];
    for (name, doc) in &docs {
        assert_eq!(check_value(doc, false), Vec::new(), "{name}");
    }
    let mut bad = exact_synthetic();
    bad["functions"][PARAM_INIT]["arity"]["ceiling"]["value"] = json!(1);
    assert!(
        check_value(&bad, false)
            .iter()
            .any(|f| f.code == "floor-above-ceiling"),
        "{:?}",
        check_value(&bad, false)
    );
}

/// ATL-7.5: a measured record that does not read as its model is a fault naming the record, and
/// nothing else is checked against that measurement; it is never read as an empty record. The
/// control: the same measurement, well typed, has no such fault.
#[test]
fn a_measured_record_that_does_not_read_as_its_model_is_reported() {
    let names = synthetic_names(json!({}), json!({}));
    let good = synthetic();
    assert!(!codes(&names, &good).contains(&"unreadable-record"));
    let mut bad = good.clone();
    bad["functions"][PARAM_INIT]["widths"][0]["position"] = json!("zero");
    reject(
        &names,
        "unreadable-record",
        &bad,
        Some(&format!("measured.functions.{PARAM_INIT}")),
    );
    assert_eq!(codes(&names, &bad), ["unreadable-record"]);
}

// --- no wchar_t in Sony's API (ATL-43) -----------------------------------------------------------

/// The codes of the check of `doc` over the exact measurement, and where each wide-char refusal is.
fn wide_char_faults(doc: &Map<String, Value>) -> (Vec<Fault>, Vec<String>) {
    let faults = check(doc, &measured());
    let wide = faults
        .iter()
        .filter(|f| f.code == names::WIDE_CHAR_CODE)
        .map(|f| f.at.clone())
        .collect();
    (faults, wide)
}

fn entry_of<'d>(
    doc: &'d mut Map<String, Value>,
    section: &str,
    key: &str,
    name: &str,
) -> &'d mut Value {
    doc[section]
        .as_array_mut()
        .expect("the section")
        .iter_mut()
        .find(|e| e[key] == name)
        .expect("the entry")
}

/// A parameter, a return and a field spelled `char16_t`, Sony's 16-bit wide character, pass: the
/// check is clean. The control for every refusal below.
#[test]
fn char16_t_passes_where_wchar_t_is_refused() {
    let mut doc = real_names();
    entry_of(&mut doc, "functions", "function", "sceImeGetPanelSize")["params"][1]["type"] =
        json!("char16_t *");
    entry_of(&mut doc, "structures", "structure", "SceImeParam")["fields"][0]["type"] =
        json!("char16_t[2]");
    let (faults, wide) = wide_char_faults(&doc);
    assert!(faults.is_empty(), "{faults:#?}");
    assert!(wide.is_empty());
    assert_eq!(
        Some(2),
        type_size(
            "char16_t",
            &std::collections::BTreeMap::<String, u64>::new()
        )
    );
    assert_eq!(
        Some(92),
        type_size(
            "char16_t[46]",
            &std::collections::BTreeMap::<String, u64>::new()
        )
    );
}

/// `wchar_t` is refused in each position names/ spells a type in, however it is spelled, with the
/// hint char16_t; each against the same document with char16_t, which passes.
#[test]
fn wchar_t_is_refused_in_every_position() {
    type Plant = fn(&mut Map<String, Value>, &str);
    let positions: [(&str, Plant); 6] = [
        ("functions.sceImeGetPanelSize.params[1].type", |d, t| {
            entry_of(d, "functions", "function", "sceImeGetPanelSize")["params"][1]["type"] =
                json!(t);
        }),
        ("functions.sceImeParamInit.returns", |d, t| {
            entry_of(d, "functions", "function", "sceImeParamInit")["returns"] = json!(t);
        }),
        ("structures.SceImeParam.fields[0].type", |d, t| {
            entry_of(d, "structures", "structure", "SceImeParam")["fields"][0]["type"] = json!(t);
        }),
        ("objects[0].type", |d, t| {
            d.insert(
                "objects".into(),
                json!([{"nid": "f7uOxY9mM1U", "name": "buffer", "type": t,
                        "sources": [{"for": ["name", "type"], "kind": "reading",
                                     "image": "libSceIme.sprx", "at": "0x0"}]}]),
            );
        }),
        ("bindings[0].type", |d, t| {
            d.insert(
                "bindings".into(),
                json!([{"set": "SceImeChars", "type": t}]),
            );
        }),
        ("functions.sceImeOpen.params[0].type", |d, t| {
            entry_of(d, "functions", "function", "sceImeOpen")["params"][0]["type"] = json!(t);
        }),
    ];
    // Each spelling of wchar_t, and the same spelling with char16_t, its control.
    let spellings = [
        ("wchar_t", "char16_t"),
        ("const wchar_t *", "const char16_t *"),
        ("wchar_t[46]", "char16_t[46]"),
        ("wchar_t*", "char16_t*"),
        ("__wchar_t", "char16_t"),
        ("___wchar_t *", "char16_t *"),
        ("atomic_wchar_t", "char16_t"),
        ("void (*)(wchar_t, void *)", "void (*)(char16_t, void *)"),
    ];
    for (at, plant) in positions {
        for (spelling, control) in spellings {
            let mut doc = real_names();
            plant(&mut doc, spelling);
            let (faults, wide) = wide_char_faults(&doc);
            assert_eq!(
                vec![at.to_string()],
                wide,
                "{spelling} at {at}: {faults:#?}"
            );
            let fault = faults
                .iter()
                .find(|f| f.code == "wide-char-type")
                .expect("refused");
            assert!(
                fault.message.contains("char16_t")
                    && fault.message.contains("x86_64-scei-ps4")
                    && fault.message.contains(spelling),
                "{}",
                fault.message
            );
            // The same refusal at every edit, from the rules the session holds an edit to.
            assert!(names::document_faults(&doc, &Value::Null)
                .iter()
                .any(|f| f.code == "wide-char-type" && f.at == at));
            // The control: char16_t in its place is not refused.
            let mut doc = real_names();
            plant(&mut doc, control);
            let (faults, wide) = wide_char_faults(&doc);
            assert!(wide.is_empty(), "{spelling} at {at}: {faults:#?}");
        }
    }
}

/// atl-107.71: a function pointer with its signature is a parameter's and a return's type, held to
/// what the types it names are held to. The controls: a signature C has none of, and each type inside
/// that is refused on its own, are refused with the reason, at the type itself.
#[test]
fn a_function_pointer_is_a_type_of_a_prototype_and_its_signature_is_checked() {
    let mut exact = measured();
    let record = &mut exact["functions"][nid("sceImeClose")];
    record["return_use"] = Value::Null;
    record["returns"] = Value::Null;
    let with = |parameter: bool, ty: &str| {
        let mut doc = real_names();
        if parameter {
            entry_of(&mut doc, "functions", "function", "sceImeGetPanelSize")["params"][0]
                ["type"] = json!(ty);
        } else {
            entry_of(&mut doc, "functions", "function", "sceImeClose")["returns"] = json!(ty);
        }
        check(&doc, &exact)
    };
    for parameter in [true, false] {
        for ty in [
            "const void *",
            "void *(*)(void *)",
            "void (*)(void)",
            "void (**)(int32_t)",
            "int32_t (*)(const char *format, ...)",
            "void (*)(int32_t (*)(SceImeParam *, uint32_t[4]), void *)",
            "void (*(*)(int32_t))(struct stat *)",
        ] {
            let faults = with(parameter, ty);
            assert!(faults.is_empty(), "{ty}: {faults:#?}");
        }
        for (ty, code, said) in [
            ("void *(*)(void", "unknown-type", "`)` is missing"),
            ("void *(*)(void *", "unknown-type", "`)` is missing"),
            ("void (*)()", "unknown-type", "`(void)`"),
            ("void (*)(char *restrict)", "unknown-type", "no C++ keyword"),
            ("void (*[2])(int32_t)", "unknown-type", "`(**)`"),
            (
                "void (*)(SyntheticMissing *)",
                "undeclared-type",
                "`SyntheticMissing *`",
            ),
            (
                "SyntheticMissing (*)(void)",
                "undeclared-type",
                "`SyntheticMissing`",
            ),
            ("void (*)(void (*)(stat *))", "undeclared-type", "`stat *`"),
            ("void (*)(wchar_t)", "wide-char-type", "char16_t"),
            ("void (*)(int int)", "undeclared-type", "`int int`"),
        ] {
            let faults = with(parameter, ty);
            let at = if parameter {
                "params[0].type"
            } else {
                "returns"
            };
            assert!(
                faults
                    .iter()
                    .any(|f| f.code == code && f.at.ends_with(at) && f.message.contains(said)),
                "{ty}: {faults:#?}"
            );
        }
    }
}

/// atl-107.71: a prototype alone spells one. The controls are the test above's parameter and return.
#[test]
fn a_function_pointer_is_refused_as_a_field_an_object_and_a_bound_type() {
    let ty = "void (*)(int32_t)";
    let refused =
        |doc: &Map<String, Value>, at: &str| {
            let faults = check(doc, &measured());
            assert!(
                faults.iter().any(|f| f.at.starts_with(at)
                    && matches!(f.code, "undeclared-type" | "unknown-type")),
                "{at}: {faults:#?}"
            );
        };
    let mut doc = real_names();
    entry_of(&mut doc, "structures", "structure", "SceImeParam")["fields"][0]["type"] = json!(ty);
    refused(&doc, "structures.SceImeParam.fields[0]");
    let mut doc = real_names();
    doc.insert(
        "objects".into(),
        json!([{"nid": "f7uOxY9mM1U", "name": "buffer", "type": ty,
                "sources": [{"for": ["name", "type"], "kind": "reading",
                             "image": "libSceIme.sprx", "at": "0x0"}]}]),
    );
    refused(&doc, "objects");
}

/// A function pointer is passed as an address, so the arguments after it keep their places. The
/// control: a malformed one has no place.
#[test]
fn a_function_pointer_is_passed_in_an_integer_register() {
    let none = std::collections::BTreeMap::<String, u64>::new();
    for ty in ["void *(*)(void *)", "void (**)(int)"] {
        assert_eq!(Some(names::Passing::Integer), names::passing(ty, &none));
        assert_eq!(Some(8), names::prototype_type_size(ty, &none));
        assert_eq!(None, type_size(ty, &none));
    }
    assert_eq!(None, names::passing("void *(*)(void *", &none));
}

/// A function pointer is an address to the measurement: refused for an argument measured narrower than
/// one, and agreeing with a return measured as one. The controls: the same places with an integer,
/// and with a signature cut short, which is no address.
#[test]
fn a_function_pointer_is_held_to_the_measured_class_and_return_as_a_pointer_is() {
    let ty = "void *(*)(void *)";
    let class = |position: usize, ty: &str| {
        let mut params = json!([{"name": "param", "type": "SceImeParam *"},
                                {"name": "count", "type": "uint32_t"}]);
        params[position]["type"] = json!(ty);
        let doc = synthetic_names(
            json!([{"function": "sceImeParamInit", "returns": "void", "params": params}]),
            json!([]),
        );
        codes(&doc, &synthetic())
            .into_iter()
            .filter(|c| c.starts_with("type-"))
            .collect::<Vec<_>>()
    };
    assert_eq!(vec!["type-is-a-pointer"], class(1, ty));
    assert_eq!(Vec::<&str>::new(), class(1, "uint32_t"));
    assert_eq!(Vec::<&str>::new(), class(0, ty));
    assert_eq!(vec!["type-not-a-pointer"], class(0, "uint64_t"));

    let none = std::collections::BTreeMap::<String, u64>::new();
    let returned = |ty: &str| {
        let record = json!({"return_use": {"address": 3, "reads": {"64": 1}, "source": "a test"}});
        names::return_disagreement(&json!({"returns": ty}), &record, &none)
    };
    assert_eq!(None, returned(ty));
    assert_eq!(None, returned("void *"));
    for no in ["uint64_t", "void *(*)(void *"] {
        assert!(returned(no).is_some_and(|w| w.contains("is not a pointer")));
    }
}

/// The reason a signature is no type is the first thing said of it, and nothing suggests another
/// kind of type. The control: a type with no signature gets the general words.
#[test]
fn a_faulty_signature_says_its_reason_first() {
    for parameter in [true, false] {
        let said = |ty: &str| {
            let mut doc = real_names();
            if parameter {
                entry_of(&mut doc, "functions", "function", "sceImeGetPanelSize")["params"][0]
                    ["type"] = json!(ty);
            } else {
                entry_of(&mut doc, "functions", "function", "sceImeClose")["returns"] = json!(ty);
            }
            let faults = check(&doc, &measured());
            let fault = faults.iter().find(|f| f.code == "unknown-type");
            fault.expect(ty).message.clone()
        };
        let message = said("void (*)(int32_t[])");
        assert!(
            message.starts_with("\"void (*)(int32_t[])\" is no function pointer: "),
            "{message}"
        );
        assert!(message.ends_with("spell it `int32_t *`"), "{message}");
        assert!(!message.contains("a standard type"), "{message}");
        assert!(said("synthetic_missing").contains("not a type this tool can size"));
    }
}

/// A word is compared whole: an identifier that only contains wchar_t is not refused.
#[test]
fn a_word_that_contains_wchar_t_is_not_wchar_t() {
    for spelling in [
        "SceWchar_t *",
        "wchar_type *",
        "my_wchar_t_buffer *",
        "char16_t *",
    ] {
        assert!(!names::spells_wchar_t(spelling), "{spelling}");
    }
    for spelling in [
        "wchar_t",
        "const  wchar_t*",
        "wchar_t [2]",
        "unsigned (*)(wchar_t)",
    ] {
        assert!(names::spells_wchar_t(spelling), "{spelling}");
    }
}

/// Every name the pinned FreeBSD trees typedef from a wchar_t name is in WIDE_CHAR_NAMES, so a
/// typedef chain whose base is wchar_t is refused as wchar_t is. The control: the scan finds the
/// typedefs it is about (wchar_t's own among them), and the list short of one of them fails it.
#[test]
fn every_freebsd_typedef_of_wchar_t_is_refused() {
    let mut found = BTreeSet::new();
    for short in ["5ed7eb0d97ba", "4e26149e5c0c"] {
        let tree = support::tree(short);
        let root = tree.checkout().expect("the pinned tree");
        for dir in ["include", "sys/sys", "sys/amd64/include", "sys/x86/include"] {
            found.extend(wide_typedefs(&root.join(dir)));
        }
    }
    assert!(
        found.contains("wchar_t") && found.contains("atomic_wchar_t"),
        "{found:?}"
    );
    let missing: Vec<&String> = found
        .iter()
        .filter(|n| !names::WIDE_CHAR_NAMES.contains(&n.as_str()))
        .collect();
    assert!(
        missing.is_empty(),
        "typedefs of wchar_t the check does not refuse: {missing:?}"
    );
    let short: Vec<&str> = names::WIDE_CHAR_NAMES
        .iter()
        .copied()
        .filter(|n| *n != "atomic_wchar_t")
        .collect();
    assert!(found.iter().any(|n| !short.contains(&n.as_str())));
}

/// The name each `typedef` under `dir` declares whose text names a type of WIDE_CHAR_NAMES, or a
/// type the trees spell `int` for `___wchar_t`, repeated until nothing new is found.
fn wide_typedefs(dir: &std::path::Path) -> BTreeSet<String> {
    let mut texts = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "h") {
                texts.push(std::fs::read_to_string(&p).unwrap_or_default());
            }
        }
    }
    let typedefs: Vec<String> = texts
        .iter()
        .flat_map(|t| t.split(';'))
        .filter_map(|s| s.find("typedef").map(|i| s[i..].to_string()))
        .collect();
    let words = |s: &str| -> Vec<String> {
        s.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .filter(|w| !w.is_empty())
            .map(String::from)
            .collect()
    };
    let mut wide: BTreeSet<String> = ["wchar_t".to_string(), "___wchar_t".to_string()].into();
    let mut found = BTreeSet::new();
    loop {
        let before = found.len();
        for t in &typedefs {
            let w = words(t);
            // The name declared: `(*name)` for a function pointer, else the last word.
            let name = t
                .find("(*")
                .map(|i| words(&t[i + 2..]).into_iter().next())
                .unwrap_or_else(|| w.last().cloned());
            let Some(name) = name else { continue };
            if w.iter().any(|x| *x != name && wide.contains(x)) {
                found.insert(name.clone());
                wide.insert(name);
            }
        }
        if found.len() == before {
            break;
        }
    }
    found
}

// --- decision-18: a structure bound to what a function returns -------------------------------------

/// The synthetic measurement with a return layout of PARAM_INIT: 4 bytes written at +0 by two
/// functions and read at +4, as the globals scan records them (no value seen, `zero` null).
fn with_return_layout() -> Value {
    let mut doc = synthetic();
    let access = |offset: u64, access: &str| {
        json!({"offset": offset, "width": 4, "access": access, "zero": null,
               "evidence": "static", "at": "0x5a0", "function": "0x590", "method": "m",
               "task": "ATL-59.20"})
    };
    doc["structures"][format!("libSceIme:{PARAM_INIT}:ret")] = json!({
        "from": {"function_nid": PARAM_INIT, "ret": true},
        "handed_out": {"address": "0x1000", "at": "0x594", "function": "0x590",
                       "range": {"start": "0x1000", "end": "0x1008"},
                       "method": "m", "assumes": "a", "task": "ATL-59.20"},
        "accesses": [access(0, "write"), access(4, "write"), access(4, "read")],
        "write_extent": {"bytes": 8, "method": "m", "assumes": "a"},
        "access_extent": {"bytes": 8, "method": "m", "assumes": "a"},
        "holes": [],
        "not_established": {"fields_complete": "a"},
    });
    doc
}

/// A structure binds a return layout as it binds an argument's (decision-18) and is held to it by
/// the same rules: fields where an access began, its size the write extent. The controls: a field
/// where no access began, and a size the layout does not have, are refused as for an argument's.
#[test]
fn a_structure_bound_to_what_a_function_returns_is_held_to_its_layout() {
    let measured = with_return_layout();
    assert!(
        atlas_format::validate::check_value(&measured, false).is_empty(),
        "{:#?}",
        atlas_format::validate::check_value(&measured, false)
    );
    let entry = |fields: Value| {
        synthetic_names(
            json!([]),
            json!([{"id":"str_d75879bbdea2d31f3861ae462884dd6c4e6f814e0e24afd79a4bf9b1ba052c0a", "structure": "SceImeState", "measured": format!("libSceIme:{PARAM_INIT}:ret"),
                    "fields": fields}]),
        )
    };
    let field =
        |offset: u64, name: &str, ty: &str| json!({"offset": offset, "name": name, "type": ty});
    accept(
        &entry(json!([
            field(0, "first", "int32_t"),
            field(4, "second", "int32_t")
        ])),
        &measured,
    );
    reject(
        &entry(json!([
            field(0, "first", "int16_t"),
            field(2, "half", "int16_t"),
            field(4, "second", "int32_t")
        ])),
        "field-not-at-an-access-start",
        &measured,
        Some("structures.SceImeState.fields[1]"),
    );
    reject(
        &entry(json!([field(0, "first", "int32_t")])),
        "size-differs-from-the-measured-extent",
        &measured,
        Some("structures.SceImeState.fields"),
    );
}

/// Counts travel beside diagnostics; removing the contradictory bound removes the fault.
#[test]
fn argument_conflicts_carry_the_checker_inputs() {
    let mut doc = real_names();
    function(&mut doc, "sceImeGetPanelSize")["params"]
        .as_array_mut()
        .unwrap()
        .pop();
    let mut measurement = measured();
    let faults = check(&doc, &measurement);
    let fault = faults
        .iter()
        .find(|f| f.code == "fewer-than-the-floor")
        .expect("count fault");
    let facts = fault.arguments.as_ref().expect("typed counts");
    assert_eq!(
        (facts.class, facts.entered, facts.measured, facts.minimum),
        ("integer", 2, 3, true)
    );
    let nid = nid("sceImeGetPanelSize");
    measurement["functions"][&nid]["arity"]["floor"]["value"] = json!(2);
    assert!(!check(&doc, &measurement)
        .iter()
        .any(|f| f.code == "fewer-than-the-floor"));
    function(&mut doc, "sceImeGetPanelSize")["returns"] = json!("invalid synthetic type");
    let faults = check(&doc, &measurement);
    assert!(
        faults.iter().any(|f| f.arguments.is_none()),
        "fallback faults must remain untyped"
    );
}

/// Each calling-convention class uses its own bound; removing that bound removes its fault.
#[test]
fn count_facts_distinguish_integer_float_stack_and_caller_bounds() {
    for (class, key, minimum, code) in [
        ("integer", "arity", true, "fewer-than-the-floor"),
        ("float", "float_arity", true, "fewer-floats-than-the-floor"),
        ("stack", "stack_arity", true, "fewer-stack-than-the-floor"),
        ("integer", "arity", false, "more-than-the-ceiling"),
        (
            "float",
            "float_arity",
            false,
            "more-floats-than-the-ceiling",
        ),
        ("stack", "stack_arity", false, "more-stack-than-the-ceiling"),
    ] {
        let entered = if minimum { 1 } else { 2 };
        let bound = if minimum { 2 } else { 1 };
        let count = entered + if class == "stack" { 6 } else { 0 };
        let params: Vec<Value> = (0..count).map(|i| json!({"name": format!("p{i}"), "type": if class == "float" { "double" } else { "int" }})).collect();
        let mut doc = real_names();
        function(&mut doc, "sceImeGetPanelSize")["params"] = json!(params);
        let mut measurement = measured();
        let nid = nid("sceImeGetPanelSize");
        let side = if minimum { "floor" } else { "ceiling" };
        measurement["functions"][&nid][key][side] = json!({"value": bound});
        let faults = check(&doc, &measurement);
        let fault = faults
            .iter()
            .find(|f| f.code == code)
            .unwrap_or_else(|| panic!("{code}: {faults:?}"));
        let facts = fault.arguments.as_ref().expect("typed count facts");
        let ending = if minimum {
            format!("the function was seen using {}", facts.measured)
        } else {
            "no caller was seen passing more".into()
        };
        assert_eq!(
            fault.message,
            format!(
                "{} {} argument(s) declared where the measured {} {side} is {}: {ending}",
                facts.entered, facts.class, facts.class, facts.measured
            )
        );
        assert_eq!(
            (facts.class, facts.entered, facts.measured, facts.minimum),
            (class, entered, bound, minimum)
        );
        measurement["functions"][&nid][key][side]["value"] = json!(entered);
        assert!(
            !check(&doc, &measurement).iter().any(|f| f.code == code),
            "{code} control"
        );
    }
}

/// A chosen count outside a measured bound carries that bound, never an invented ceiling.
#[test]
fn a_chosen_count_conflict_keeps_its_measured_bound() {
    let mut doc = real_names();
    function(&mut doc, "sceImeGetPanelSize")["arity"] = json!({"value": 1});
    let measurement = measured();
    let faults = check(&doc, &measurement);
    let facts = faults
        .iter()
        .find(|f| f.code == "arity-outside-the-bounds")
        .and_then(|f| f.arguments.as_ref())
        .expect("chosen count below the floor");
    assert_eq!((facts.entered, facts.measured, facts.minimum), (1, 3, true));
    function(&mut doc, "sceImeGetPanelSize")["arity"]["value"] = json!(3);
    assert!(!check(&doc, &measurement)
        .iter()
        .any(|f| f.code == "arity-outside-the-bounds"));
    function(&mut doc, "sceImeGetPanelSize")["arity"]["value"] = json!(4);
    let faults = check(&doc, &measurement);
    let facts = faults
        .iter()
        .find(|f| f.code == "arity-outside-the-bounds")
        .and_then(|f| f.arguments.as_ref())
        .expect("chosen count above the ceiling");
    assert_eq!(
        (facts.entered, facts.measured, facts.minimum),
        (4, 3, false)
    );
    let mut measurement = measurement;
    measurement["functions"][nid("sceImeGetPanelSize")]["arity"]
        .as_object_mut()
        .unwrap()
        .remove("ceiling");
    function(&mut doc, "sceImeGetPanelSize")["arity"]["value"] = json!(7);
    let faults = check(&doc, &measurement);
    let fault = faults
        .iter()
        .find(|f| f.code == "arity-outside-the-bounds")
        .expect("the stack ceiling");
    // atl-107.57: seven are past the registers, so it is the measured stack ceiling, 0, it breaks.
    let facts = fault.arguments.as_ref().expect("the stack's bound");
    assert_eq!(
        (facts.class, facts.entered, facts.measured, facts.minimum),
        ("stack", 1, 0, false)
    );
    measurement["functions"][nid("sceImeGetPanelSize")]
        .as_object_mut()
        .unwrap()
        .remove("stack_arity");
    function(&mut doc, "sceImeGetPanelSize")["arity"]["value"] = json!(23);
    let faults = check(&doc, &measurement);
    let fault = faults
        .iter()
        .find(|f| f.code == "arity-outside-the-bounds")
        .expect("past what the measurement can see");
    assert!(
        fault.arguments.is_none(),
        "what the measurement can see is no measured caller ceiling"
    );
}

/// atl-107.1: both writing paths keep model provenance; each missing field is a control.
#[test]
fn model_reading_is_written_read_and_requires_address_and_instruction() {
    let text = "model-reading example/model libSceIme.sprx 0x10 mov eax, 1";
    let source = atlas_choices::names::parse_source(&["returns", "function"], text).unwrap();
    let doc = with_sources(json!([source.clone()]));
    accept(&doc, &measured());
    let written = atlas_choices::names::write(&doc, "");
    assert_eq!(read(&written).unwrap(), doc);
    assert_eq!(
        atlas_choices::names::describe_source(&source),
        format!("returns and function: {text}")
    );
    for key in ["model", "image", "at", "insn"] {
        for replacement in [None, Some(json!("")), Some(json!("  ")), Some(json!(42))] {
            let mut broken = source.clone();
            match replacement {
                Some(value) => {
                    broken[key] = value;
                }
                None => {
                    broken.as_object_mut().unwrap().remove(key);
                }
            }
            reject(
                &with_sources(json!([broken])),
                "bad-source",
                &measured(),
                None,
            );
        }
    }
    let mut broken = source;
    broken["at"] = json!("somewhere");
    reject(
        &with_sources(json!([broken])),
        "bad-source",
        &measured(),
        None,
    );
    for incomplete in [
        "model-reading example/model libSceIme.sprx",
        "model-reading example/model libSceIme.sprx 0x10",
    ] {
        assert!(atlas_choices::names::parse_source(&["returns"], incomplete).is_err());
    }
}

/// Publishing omits only a model's quotation; local evidence and stored sources keep it.
/// Controls remove each retained detail, restore the quotation, and use a person's reading.
#[test]
fn published_model_sources_keep_identity_without_the_instruction() {
    let source = json!({"for": ["name", "type"], "key": "synthetic:arg0",
        "kind": "model-reading", "model": "synthetic/model", "image": "synthetic.sprx",
        "at": "0x1040", "insn": "mov eax, 1", "note": "local note"});
    let expected =
        "name and type of synthetic:arg0: model-reading synthetic/model synthetic.sprx 0x1040";
    assert_eq!(names::describe_published_source(&source), expected);
    assert_eq!(
        names::describe_source(&source),
        format!("{expected} mov eax, 1")
    );
    let entry = json!({"sources": [source.clone()]});
    assert_eq!(names::describe_published_sources(&entry), [expected]);
    assert_eq!(
        names::describe_sources(&entry),
        [format!("{expected} mov eax, 1")]
    );
    for key in ["for", "key", "model", "image", "at"] {
        let mut missing = source.clone();
        missing.as_object_mut().unwrap().remove(key);
        assert_ne!(
            names::describe_published_source(&missing),
            expected,
            "{key}"
        );
    }
    let mut unquoted = source.clone();
    unquoted.as_object_mut().unwrap().remove("insn");
    assert_eq!(names::describe_source(&unquoted), expected);
    assert_ne!(
        names::describe_source(&source),
        names::describe_source(&unquoted)
    );
    assert_eq!(names::describe_published_source(&unquoted), expected);
    let person = json!({"for": ["type"], "kind": "reading", "image": "synthetic.sprx",
        "at": "0x1040", "corpus": "synthetic-corpus"});
    assert_eq!(
        names::describe_source(&person),
        "type: reading synthetic.sprx 0x1040 in corpus synthetic-corpus"
    );
    assert_eq!(
        names::describe_published_source(&person),
        names::describe_source(&person)
    );
}

#[test]
fn a_models_reading_can_back_prose_and_chosen_arity() {
    for (what, part, entry) in [
        (
            "function",
            "doc",
            json!({"doc": "A synthetic description."}),
        ),
        ("arity", "arity", json!({"value": 0})),
    ] {
        let source = atlas_choices::names::parse_source(
            &[part],
            "model-reading example/model synthetic.sprx 0x10 mov eax, 1",
        )
        .unwrap();
        let mut entry = entry.as_object().unwrap().clone();
        entry.insert("sources".into(), json!([source]));
        let faults = atlas_choices::names::source_faults("entry", what, &entry);
        assert!(faults.is_empty(), "{faults:?}");
        // Control: a measurement cannot supply prose or a chosen count.
        entry["sources"][0] =
            json!({"for": [part], "kind": "measurement", "fact": "an invented fact"});
        assert!(atlas_choices::names::source_faults("entry", what, &entry)
            .iter()
            .any(|f| f.code == "bad-source"));
    }
}

/// atl-107.75: a control character is refused in every type and name of names/, at either end of a
/// type too, where a trim would hide it. The control: the same file as it is written.
#[test]
fn a_control_character_is_refused_in_every_type_and_name() {
    let m = measured();
    let clean = Value::Object(real_names());
    let before = check(clean.as_object().expect("an object"), &m).len();
    let index = |section: &str, key: &str, name: &str| {
        clean[section]
            .as_array()
            .expect(section)
            .iter()
            .position(|e| e[key] == name)
            .expect(name)
    };
    let f = index("functions", "function", "sceImeGetPanelSize");
    let s = index("structures", "structure", "SceImeParam");
    let planted = |pointer: &str, text: &str| {
        let mut doc = clean.clone();
        *doc.pointer_mut(pointer).expect(pointer) = json!(text);
        check(doc.as_object().expect("an object"), &m)
    };
    for pointer in [
        format!("/functions/{f}/returns"),
        format!("/functions/{f}/params/0/type"),
        format!("/structures/{s}/fields/0/type"),
    ] {
        let ty = clean
            .pointer(&pointer)
            .and_then(Value::as_str)
            .expect("a type");
        assert_eq!(before, planted(&pointer, ty).len(), "{pointer}");
        for c in ['\n', '\r', '\t', '\u{3}', '\u{1b}', '\u{7f}', '\u{2028}'] {
            for spelling in [
                format!("{ty}{c}"),
                format!("{c}{ty}"),
                format!("{ty}{c}echo"),
            ] {
                let got = planted(&pointer, &spelling);
                assert!(
                    got.iter().any(|f| f.message.contains("control character")),
                    "{spelling:?} at {pointer}: {got:#?}"
                );
            }
        }
    }
    for pointer in [
        format!("/functions/{f}/function"),
        format!("/functions/{f}/params/0/name"),
        format!("/structures/{s}/structure"),
        format!("/structures/{s}/fields/0/name"),
    ] {
        for name in ["other\necho", "other\n", "\u{3}other", "two words"] {
            assert!(
                planted(&pointer, name)
                    .iter()
                    .any(|f| f.message.contains("identifier")),
                "{name:?} at {pointer}: {:#?}",
                planted(&pointer, name)
            );
        }
    }
}

/// atl-107.75: a type is its words, stars and `[N]`, as in annotations/: past them its text would be
/// a declaration of its own in a public header. The spelling's fault comes first, as the others of
/// such a type follow from it. The controls: the types a type is written with.
#[test]
fn a_type_that_holds_more_than_a_type_is_refused_first() {
    let m = exact_synthetic();
    let with = |ty: &str| {
        let mut doc = two_ints();
        doc["functions"][0]["params"][0]["type"] = json!(ty);
        check(&doc, &m)
    };
    for ty in [
        "int evil; int *",
        "int32_t = 1, x",
        "struct A \u{e9} *",
        "uint32_t [decomp]> x *",
        "int /* a */ *",
        "int32_t\n*",
    ] {
        let got = with(ty);
        let first = got.first().expect("refused");
        assert_eq!("undeclared-type", first.code, "{ty}: {got:#?}");
        assert!(first.at.ends_with("params[0].type"), "{ty}: {got:#?}");
        let same = got.iter().filter(|f| *f == first).count();
        assert_eq!(1, same, "said once: {got:#?}");
    }
    for ty in [
        "int32_t",
        "const void *",
        "const char *const *",
        "unsigned int",
    ] {
        let got = with(ty);
        assert!(
            !got.iter().any(|f| f.code == "undeclared-type"),
            "{ty}: {got:#?}"
        );
    }
    let mut doc = real_names();
    function(&mut doc, "sceImeClose")["returns"] = json!("int evil; int *");
    reject(&doc, "undeclared-type", &measured(), Some("returns"));
}

/// atl-107.75: the name of a set and the type of a binding are asked of the pinned headers by a
/// source clang reads: no line break of theirs reaches it, so whether a file exists is no part of an
/// answer, and nothing that is no name or no type is asked at all. The control: a type a header may
/// declare is asked for.
#[test]
fn no_text_of_a_set_or_a_binding_but_a_type_reaches_clang() {
    let document = |set: &str, ty: &str| {
        let source = |what: &str| json!([{"for": [what], "kind": "reading", "image": "libSceIme.sprx", "at": "0x10"}]);
        let mut doc = real_names();
        doc.insert(
            "constants".into(),
            json!([{"set": set, "kind": "enum",
                    "values": [{"value": 1, "name": "SCE_IME_SYNTHETIC",
                                "sources": source("name")}]}]),
        );
        doc.insert(
            "bindings".into(),
            json!([{"set": set, "type": ty, "sources": source("binding")}]),
        );
        doc
    };
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let marked = dir.join("marked.h");
    std::fs::write(&marked, "typedef int marked_t;\n").expect("written");
    let faults = |file: &std::path::Path| -> Vec<(String, &str)> {
        let include = format!("#include \"{}\"", file.display());
        let planted = |last| format!("int a;\n{include}\n{last}");
        let doc = document(&planted("typedef marked_t"), &planted("int marked_t"));
        let found = check(&doc, &measured()).into_iter();
        found.map(|f| (f.at, f.code)).collect()
    };
    let there = faults(&marked);
    assert!(there.iter().any(|(_, c)| *c == "bad-set"), "{there:#?}");
    assert_eq!(there, faults(&dir.join("absent.h")));

    let asked = |set: &str, ty: &str, planted: &str| {
        let headers = Asked::default();
        let doc = document(set, ty);
        atlas_choices::names::check_all(&doc, Some(&measured()), None, &[], &headers);
        let asked = headers.0.into_inner().expect("asked");
        asked.iter().any(|t| t == planted)
    };
    for planted in ["int a;\ntypedef b", "int a; typedef b"] {
        assert!(!asked(planted, "clockid_t", planted), "{planted:?}");
        assert!(!asked("own", planted, planted), "{planted:?}");
    }
    assert!(asked("own_t", "clockid_t", "own_t"));
    assert!(asked("own_t", "clockid_t", "clockid_t"));
}

/// Headers that declare every type, and keep what they were asked for.
#[derive(Default)]
struct Asked(std::sync::Mutex<Vec<String>>);

impl atlas_choices::names::HeaderMembers for Asked {
    fn member(&self, _: &str, _: &str) -> Result<atlas_choices::names::HeaderMember, String> {
        Err("none".into())
    }

    fn declares_type(&self, name: &str) -> bool {
        self.0.lock().expect("one thread").push(name.into());
        true
    }

    fn type_declaration(&self, name: &str) -> Result<String, String> {
        self.0.lock().expect("one thread").push(name.into());
        Ok(String::new())
    }
}
