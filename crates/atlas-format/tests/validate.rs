// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Perturb a valid measured/ file one way at a time and require the validator to refuse it — with
//! the code that names that fault and not some other one. ps4-abi ABI-2 AC5, ported in ps4-abi ABI-12.
//!
//! ⚠ The point is the pairing. A test that only checked "the good file passes" would pass against
//! a validator that accepts everything, and one that only checked "the bad file fails" would pass
//! against one that rejects everything. Both directions are asserted, and each rejection is matched
//! by its code. The names are the Python's, kept verbatim so `docs/ported-test-cases.md` can be
//! checked against this file mechanically (see `ported.rs`).

use std::path::PathBuf;

use atlas_format::validate::{check_file, check_value, is_under_measured, Fault};
use serde_json::{json, Value};

const FN: &str = "AAAAAAAAAAA";
const FN2: &str = "BBBBBBBBBBB";
const FN3: &str = "CCCCCCCCCCC";
const STRUCT: &str = "libSceExample:BBBBBBBBBBB:arg2";

/// ps4-abi's docs/measured-schema-example.json, the worked example, carried as test data.
fn example_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/measured-schema-example.json")
}

fn good() -> Value {
    let text = std::fs::read_to_string(example_path()).expect("the worked example is readable");
    serde_json::from_str(&text).expect("the worked example is JSON")
}

/// The document is refused, and refused for `code` at a path containing `at`.
#[track_caller]
fn reject(doc: &Value, code: &str, at: &str) {
    reject_as(doc, code, at, false);
}

#[track_caller]
fn reject_as(doc: &Value, code: &str, at: &str, under_measured: bool) {
    let faults = check_value(doc, under_measured);
    let matching: Vec<&Fault> = faults.iter().filter(|f| f.code == code).collect();
    assert!(!matching.is_empty(), "expected {code}, got {faults:#?}");
    assert!(
        matching.iter().any(|f| f.at.contains(at)),
        "{code} was reported at {:?}, not under {at}",
        matching.iter().map(|f| &f.at).collect::<Vec<_>>()
    );
}

#[track_caller]
fn accept(doc: &Value, under_measured: bool) {
    assert_eq!(Vec::<Fault>::new(), check_value(doc, under_measured));
}

fn remove(v: &mut Value, key: &str) -> Value {
    v.as_object_mut()
        .expect("an object")
        .remove(key)
        .unwrap_or_else(|| panic!("{key} was there to remove"))
}

// --- the controls: the suite fails if the validator turns into a rubber stamp either way ---------

/// The control for every rejection below. If this fails, none of them mean anything.
#[test]
fn test_the_worked_example_is_valid() {
    assert_eq!(Vec::<Fault>::new(), check_file(&example_path(), None));
}

#[test]
fn test_the_worked_example_declares_itself_an_example() {
    assert!(good().get("example").is_some());
}

/// A validator that rejected everything would pass the perturbation tests. This keeps only the
/// required keys and must still be accepted.
#[test]
fn test_a_minimal_file_with_no_functions_at_all_is_valid() {
    let mut doc = good();
    doc["functions"] = json!({});
    doc["structures"] = json!({});
    doc["pins"] = json!([]);
    accept(&doc, false);
}

/// Most of the surface will look like this for a long time: a floor from the callee and no caller
/// examined yet. It must not need a ceiling to be a legal record.
#[test]
fn test_a_function_with_a_floor_and_no_ceiling_is_valid() {
    let mut doc = good();
    let only = good()["functions"][FN2].clone();
    assert!(only["arity"].get("ceiling").is_none());
    doc["functions"] = json!({ FN2: only });
    doc["structures"] = json!({});
    accept(&doc, false);
}

// --- arity: the rule the schema exists for -------------------------------------------------------

#[test]
fn test_a_bare_number_is_refused() {
    let mut doc = good();
    doc["functions"][FN]["arity"] = json!(2);
    reject(&doc, "arity-collapsed", &format!("functions.{FN}.arity"));
}

/// The shape a writer reaches for when it has one number and does not want to say which side it
/// came from. It is the exact collapse ps4-abi decision-1 and this schema forbid.
#[test]
fn test_an_object_with_its_own_value_is_refused() {
    let mut doc = good();
    doc["functions"][FN]["arity"] =
        json!({"value": 2, "method": "sigprobe", "source": "a run", "assumes": "nothing"});
    reject(&doc, "arity-collapsed", &format!("functions.{FN}.arity"));
}

/// ps4-abi ABI-38: the vector registers' arity is held to the same rule. A floor with its provenance is
/// accepted; one bare number is the collapse, refused the same way.
#[test]
fn test_a_float_arity_is_a_floor_or_a_ceiling_too() {
    let mut doc = good();
    doc["functions"][FN]["float_arity"] = json!({"floor": {
        "value": 1, "source": "the callee", "assumes": "one path", "method": "a run"}});
    accept(&doc, false);
    doc["functions"][FN]["float_arity"] = json!(1);
    reject(
        &doc,
        "arity-collapsed",
        &format!("functions.{FN}.float_arity"),
    );
}

/// ps4-abi ABI-97: a floor above the ceiling in one record is a contradiction, for every kind of argument.
/// The control is the example's floor of 2 and ceiling of 3, and the two equal.
#[test]
fn a_floor_above_the_ceiling_is_refused() {
    let mut doc = good();
    accept(&doc, false);
    doc["functions"][FN]["arity"]["floor"]["value"] = json!(3);
    accept(&doc, false);
    doc["functions"][FN]["arity"]["floor"]["value"] = json!(4);
    reject(
        &doc,
        "floor-above-ceiling",
        &format!("functions.{FN}.arity"),
    );
    let mut doc = good();
    let fact = |value: u64| json!({"value": value, "source": "a test", "assumes": "one path", "method": "a run"});
    let mut ceiling = fact(0);
    ceiling["callers"] = doc["functions"][FN]["arity"]["ceiling"]["callers"].clone();
    doc["functions"][FN]["float_arity"] = json!({"floor": fact(0), "ceiling": ceiling});
    accept(&doc, false);
    doc["functions"][FN]["float_arity"]["floor"]["value"] = json!(1);
    reject(
        &doc,
        "floor-above-ceiling",
        &format!("functions.{FN}.float_arity"),
    );
}

/// ps4-abi ABI-144: a floor from a run that answered calls, above its callers' ceiling, is its own
/// contradiction, `answered-floor-above-ceiling`. The controls: the same floor at the ceiling is
/// accepted, and a plain floor above it is `floor-above-ceiling`; `answered_calls` without
/// `planted`, or naming a call `planted` does not, is refused.
#[test]
fn an_answered_floor_above_the_ceiling_is_its_own_contradiction() {
    let mut doc = good();
    let floor = &mut doc["functions"][FN]["arity"]["floor"];
    floor["value"] = json!(3);
    floor["planted"] =
        json!("the call at 0x10 to 0x20 answered, returning 0 without running, imports return 0");
    floor["answered_calls"] = json!([{"at": "0x10", "target": "0x20"}]);
    accept(&doc, false);
    let mut above = doc.clone();
    above["functions"][FN]["arity"]["floor"]["value"] = json!(4);
    reject(
        &above,
        "answered-floor-above-ceiling",
        &format!("functions.{FN}.arity"),
    );
    assert!(
        !check_value(&above, false)
            .iter()
            .any(|f| f.code == "floor-above-ceiling"),
        "one contradiction, under its own code"
    );
    let mut unnamed = doc.clone();
    unnamed["functions"][FN]["arity"]["floor"]["answered_calls"][0]["target"] = json!("0x30");
    reject(
        &unnamed,
        "bad-value",
        &format!("functions.{FN}.arity.floor.answered_calls[0]"),
    );
    let mut unplanted = doc;
    unplanted["functions"][FN]["arity"]["floor"]
        .as_object_mut()
        .expect("floor")
        .remove("planted");
    reject(
        &unplanted,
        "bad-value",
        &format!("functions.{FN}.arity.floor.answered_calls"),
    );
}

/// ps4-abi ABI-97: the extent is the furthest byte an access reached, so an access past it is refused. The
/// control is the example's last access, which ends exactly at the extent.
#[test]
fn an_access_past_the_extent_is_refused() {
    let mut doc = good();
    accept(&doc, false);
    doc["structures"][STRUCT]["access_extent"]["bytes"] = json!(23);
    reject(
        &doc,
        "access-past-the-extent",
        &format!("structures.{STRUCT}.accesses[3]"),
    );
    let mut doc = good();
    doc["structures"][STRUCT]["write_extent"]["bytes"] = json!(23);
    reject(
        &doc,
        "write-past-the-write-extent",
        &format!("structures.{STRUCT}.accesses[3]"),
    );
    // An offset and a width whose sum overflows is past any extent, and no panic.
    let mut doc = good();
    doc["structures"][STRUCT]["accesses"][3]["offset"] = json!(u64::MAX);
    reject(
        &doc,
        "access-past-the-extent",
        &format!("structures.{STRUCT}.accesses[3]"),
    );
}

/// ps4-abi ABI-152: an image's global state. A record of two addresses validates; the controls are an
/// address taken with a width, a relocated access without its slot, an lea access without its lea,
/// addresses out of order, and a candidate of one address.
#[test]
fn a_global_state_record_is_held_to_its_shape() {
    let access = |access: &str, width: Value, via: &str| {
        let mut a = json!({"function": "0x10", "at": "0x14", "width": width,
                           "access": access, "via": via});
        if via == "relocated" {
            a["slot"] = json!("0x2000");
        }
        if via == "lea" {
            a["lea"] = json!("0x12");
        }
        a
    };
    let record = |first: Value, second: Value| {
        json!({
            "addresses": [
                {"address": "0x3000", "accesses": [first]},
                {"address": "0x3008", "accesses": [second]},
            ],
            "functions": {"0x10": ["libSceExample:AAAAAAAAAAA"]},
            "counts": {"functions_scanned": 1},
            "ranges_from": ".eh_frame_hdr",
            "candidates": {"ranges": [{"start": "0x3000", "end": "0x3010", "addresses": 2,
                                       "functions": ["0x10"]}],
                           "gap": 32, "method": "m", "assumes": "a"},
            "method": "m", "assumes": "a", "task": "ABI-152",
        })
    };
    let mut doc = good();
    doc["globals"] = record(
        access("read", json!(4), "rip"),
        access("write", json!(8), "relocated"),
    );
    accept(&doc, false);
    let mut wrong = doc.clone();
    wrong["globals"]["addresses"][0]["accesses"][0] = access("address", json!(4), "rip");
    reject(
        &wrong,
        "bad-value",
        "globals.addresses[0].accesses[0].width",
    );
    let mut wrong = doc.clone();
    wrong["globals"]["addresses"][1]["accesses"][0]
        .as_object_mut()
        .expect("an access")
        .remove("slot");
    reject(&wrong, "bad-value", "globals.addresses[1].accesses[0].slot");
    let mut wrong = doc.clone();
    wrong["globals"]["addresses"][1]["accesses"][0] = access("read", json!(4), "lea");
    wrong["globals"]["addresses"][1]["accesses"][0]
        .as_object_mut()
        .expect("an access")
        .remove("lea");
    reject(&wrong, "bad-value", "globals.addresses[1].accesses[0].lea");
    let mut wrong = doc.clone();
    wrong["globals"]["addresses"][1]["address"] = json!("0x2ff8");
    reject(&wrong, "not-sorted", "globals.addresses[1]");
    let mut wrong = doc.clone();
    wrong["globals"]["candidates"]["ranges"][0]["addresses"] = json!(1);
    reject(
        &wrong,
        "bad-value",
        "globals.candidates.ranges[0].addresses",
    );
}

/// ps4-abi ABI-151: a read past the writes extends the access extent and not the write extent, and each is
/// held to its own rule. The example's first read is moved to +24: the record with access_extent 32
/// validates, and the controls are each extent perturbed, and the access extent taken away.
#[test]
fn a_read_past_the_writes_is_an_access_extent_apart_from_the_write_extent() {
    let mut doc = good();
    let s = &mut doc["structures"][STRUCT];
    s["accesses"][0]["offset"] = json!(24);
    s["accesses"][0]["width"] = json!(8);
    s["access_extent"]["bytes"] = json!(32);
    // The first read covered +0..4, which the write at +0 still covers: no hole moves.
    accept(&doc, false);
    // The access extent is exactly the furthest access: 40 claims bytes nothing reached.
    let mut wrong = doc.clone();
    wrong["structures"][STRUCT]["access_extent"]["bytes"] = json!(40);
    reject(
        &wrong,
        "extent-past-the-accesses",
        &format!("structures.{STRUCT}.access_extent"),
    );
    // Nor is the access extent the write extent.
    let mut wrong = doc.clone();
    wrong["structures"][STRUCT]["access_extent"]["bytes"] = json!(24);
    reject(
        &wrong,
        "access-past-the-extent",
        &format!("structures.{STRUCT}.accesses[0]"),
    );
    let mut wrong = doc.clone();
    remove(&mut wrong["structures"][STRUCT], "access_extent");
    reject(
        &wrong,
        "access-extent-missing",
        &format!("structures.{STRUCT}.access_extent"),
    );
    // A write extent over a record that wrote nothing is refused; an access extent alone is not.
    let mut read_only = good();
    let s = &mut read_only["structures"][STRUCT];
    s["accesses"] = json!([s["accesses"][0].clone()]);
    s["access_extent"]["bytes"] = json!(4);
    s["holes"] = json!([]);
    remove(s, "write_extent");
    accept(&read_only, false);
    read_only["structures"][STRUCT]["write_extent"] =
        json!({"bytes": 4, "method": "m", "assumes": "a"});
    reject(
        &read_only,
        "extent-without-access",
        &format!("structures.{STRUCT}.write_extent"),
    );
}

#[test]
fn test_neither_a_floor_nor_a_ceiling_is_refused() {
    let mut doc = good();
    doc["functions"][FN]["arity"] = json!({});
    reject(&doc, "arity-collapsed", &format!("functions.{FN}.arity"));
}

#[test]
fn test_a_ceiling_carried_as_a_floor_and_nothing_else_still_needs_its_assumption() {
    let mut doc = good();
    remove(&mut doc["functions"][FN]["arity"]["ceiling"], "assumes");
    reject(
        &doc,
        "missing-assumes",
        &format!("functions.{FN}.arity.ceiling"),
    );
}

#[test]
fn test_a_floor_without_its_assumption_is_refused() {
    let mut doc = good();
    remove(&mut doc["functions"][FN]["arity"]["floor"], "assumes");
    reject(
        &doc,
        "missing-assumes",
        &format!("functions.{FN}.arity.floor"),
    );
}

/// Three callers agreeing is different evidence from one, so a ceiling says which call sites it
/// rests on — and every id it names has to be one a reader can look up.
#[test]
fn test_a_ceiling_citing_a_call_site_that_is_in_no_caller_is_refused() {
    let mut doc = good();
    doc["functions"][FN]["arity"]["ceiling"]["callers"] = json!(["some.sprx:fn_0:0x0"]);
    reject(
        &doc,
        "unknown-caller-id",
        &format!("functions.{FN}.arity.ceiling.callers"),
    );
}

#[test]
fn test_a_ceiling_resting_on_no_call_site_at_all_is_refused() {
    let mut doc = good();
    doc["functions"][FN]["arity"]["ceiling"]["callers"] = json!([]);
    reject(
        &doc,
        "empty-array",
        &format!("functions.{FN}.arity.ceiling.callers"),
    );
}

// --- silence must be declared (ps4-abi/2) ---------------------------------------------------------

#[test]
fn test_a_record_with_no_arity_and_no_word_about_it_is_refused() {
    let mut doc = good();
    remove(&mut doc["functions"][FN3]["not_established"], "arity");
    reject(&doc, "undeclared-silence", &format!("functions.{FN3}"));
}

/// The control. Without it the rule above could be passing because the validator rejects every
/// record that has no arity, which would force a floor of 0 to be invented.
#[test]
fn test_a_record_with_no_arity_that_declares_the_absence_is_accepted() {
    let mut doc = good();
    let only = good()["functions"][FN3].clone();
    assert!(only.get("arity").is_none());
    doc["functions"] = json!({ FN3: only });
    doc["structures"] = json!({});
    accept(&doc, false);
}

/// Not a validator rule — a floor of 0 is well formed. This asserts the example does not use one,
/// so the shape the schema recommends is the shape the document demonstrates.
#[test]
fn test_a_floor_of_zero_is_not_how_a_run_that_saw_nothing_is_recorded() {
    let doc = good();
    let floors: Vec<&Value> = doc["functions"]
        .as_object()
        .expect("functions")
        .values()
        .filter_map(|f| f.get("arity")?.get("floor")?.get("value"))
        .collect();
    assert!(!floors.is_empty(), "the example carries at least one floor");
    assert!(!floors.contains(&&json!(0)));
}

// --- every number carries the method that produced it ---------------------------------------------

#[test]
fn test_a_floor_with_no_method_is_refused() {
    let mut doc = good();
    remove(&mut doc["functions"][FN]["arity"]["floor"], "method");
    reject(
        &doc,
        "missing-method",
        &format!("functions.{FN}.arity.floor"),
    );
}

#[test]
fn test_a_width_with_no_method_is_refused() {
    let mut doc = good();
    remove(&mut doc["functions"][FN]["widths"][0], "method");
    reject(&doc, "missing-method", &format!("functions.{FN}.widths[0]"));
}

/// ⚠ The naive discriminator calls creat and nanosleep variadic. Which form produced the answer is
/// the difference between a measurement and a guess, so the string is required.
#[test]
fn test_a_variadic_verdict_with_no_method_is_refused() {
    let mut doc = good();
    remove(&mut doc["functions"][FN]["variadic"], "method");
    reject(&doc, "missing-method", &format!("functions.{FN}.variadic"));
}

#[test]
fn test_a_structure_size_with_no_method_is_refused() {
    let mut doc = good();
    remove(&mut doc["structures"][STRUCT]["write_extent"], "method");
    reject(
        &doc,
        "missing-method",
        &format!("structures.{STRUCT}.write_extent"),
    );
}

#[test]
fn test_a_structure_size_with_no_assumption_is_refused() {
    let mut doc = good();
    remove(&mut doc["structures"][STRUCT]["write_extent"], "assumes");
    reject(
        &doc,
        "missing-assumes",
        &format!("structures.{STRUCT}.write_extent"),
    );
}

#[test]
fn test_an_access_with_no_method_is_refused() {
    let mut doc = good();
    remove(&mut doc["structures"][STRUCT]["accesses"][1], "method");
    reject(
        &doc,
        "missing-method",
        &format!("structures.{STRUCT}.accesses[1]"),
    );
}

// --- accesses are accesses, and a hole is never padding -------------------------------------------

#[test]
fn test_a_key_called_padding_is_refused() {
    let mut doc = good();
    let hole = &mut doc["structures"][STRUCT]["holes"][0];
    let note = remove(hole, "note");
    hole["padding"] = note;
    reject(
        &doc,
        "padding-named",
        &format!("structures.{STRUCT}.holes[0].padding"),
    );
}

#[test]
fn test_a_value_that_is_just_the_word_padding_is_refused() {
    let mut doc = good();
    doc["structures"][STRUCT]["holes"][0]["note"] = json!("padding");
    reject(
        &doc,
        "padding-named",
        &format!("structures.{STRUCT}.holes[0].note"),
    );
}

/// Not only inside holes: a writer that learned it could not say padding there would try the
/// structure record, so the rule is over the whole document.
#[test]
fn test_a_padding_key_anywhere_in_the_file_is_refused() {
    let mut doc = good();
    doc["structures"][STRUCT]["not_established"]["padding"] = json!("unknown");
    reject(
        &doc,
        "padding-named",
        &format!("structures.{STRUCT}.not_established.padding"),
    );
}

/// ⚠ The negative control on the rule above, and it matters as much as the rule. Banning the
/// substring would ban the honest sentence.
#[test]
#[allow(non_snake_case)]
fn test_a_note_that_says_a_hole_MAY_be_padding_is_accepted() {
    let mut doc = good();
    doc["structures"][STRUCT]["holes"][0]["note"] = json!(
        "untouched. It may be padding, or a field this call had no value for, and nothing in this \
         method can tell those apart"
    );
    accept(&doc, false);
}

#[test]
fn test_an_access_must_say_whether_it_read_or_wrote() {
    let mut doc = good();
    doc["structures"][STRUCT]["accesses"][0]["access"] = json!("touched");
    reject(
        &doc,
        "bad-value",
        &format!("structures.{STRUCT}.accesses[0].access"),
    );
}

/// sigprobe reports a size read out of the instruction stream separately from one it watched
/// happen, and says the two must never be merged. Required field, not a convention.
#[test]
fn test_an_access_must_say_whether_it_was_watched_or_read_out_of_the_instructions() {
    let mut doc = good();
    remove(&mut doc["structures"][STRUCT]["accesses"][0], "evidence");
    reject(
        &doc,
        "missing-key",
        &format!("structures.{STRUCT}.accesses[0].evidence"),
    );
}

#[test]
fn test_a_write_may_not_leave_out_whether_it_stored_zero() {
    let mut doc = good();
    let write = doc["structures"][STRUCT]["accesses"]
        .as_array_mut()
        .expect("accesses")
        .iter_mut()
        .find(|a| a["access"] == "write")
        .expect("the example has a write");
    write["zero"] = Value::Null;
    reject(&doc, "bad-value", &format!("structures.{STRUCT}.accesses"));
}

/// The control on the rule above: null is legal for a read and only for a read.
#[test]
fn test_a_read_may_say_null_because_it_stored_nothing() {
    let doc = good();
    assert!(doc["structures"][STRUCT]["accesses"]
        .as_array()
        .expect("accesses")
        .iter()
        .any(|a| a["access"] == "read" && a["zero"].is_null()));
    accept(&doc, false);
}

#[test]
fn test_a_class_that_is_not_one_of_the_four_is_refused() {
    let mut doc = good();
    doc["functions"][FN]["classes"][0]["class"] = json!("SceImeDialogParam *");
    reject(
        &doc,
        "bad-value",
        &format!("functions.{FN}.classes[0].class"),
    );
}

#[test]
fn test_the_previous_versions_spelling_of_the_image_path_is_refused() {
    let mut doc = good();
    let path = remove(&mut doc["image"], "source_path");
    doc["image"]["console_path"] = path;
    reject(&doc, "unknown-key", "image.console_path");
}

/// An unrolled memset is fourteen stores of zero, and a run that cannot say whether the value was
/// zero cannot tell that from fourteen real field writes.
#[test]
fn test_an_access_must_say_whether_the_value_stored_was_zero() {
    let mut doc = good();
    remove(&mut doc["structures"][STRUCT]["accesses"][0], "zero");
    reject(
        &doc,
        "missing-key",
        &format!("structures.{STRUCT}.accesses[0].zero"),
    );
}

// --- what a run did not see -----------------------------------------------------------------------

#[test]
fn test_a_function_with_no_not_established_is_refused() {
    let mut doc = good();
    remove(&mut doc["functions"][FN], "not_established");
    reject(
        &doc,
        "missing-key",
        &format!("functions.{FN}.not_established"),
    );
}

#[test]
fn test_an_empty_not_established_is_refused() {
    let mut doc = good();
    doc["functions"][FN]["not_established"] = json!({});
    reject(
        &doc,
        "empty-not-established",
        &format!("functions.{FN}.not_established"),
    );
}

#[test]
fn test_an_import_return_mode_that_is_not_one_of_the_two_is_refused() {
    let mut doc = good();
    doc["functions"][FN]["assumptions"]["import_call_returns"] = json!("whatever_it_was");
    reject(
        &doc,
        "bad-value",
        &format!("functions.{FN}.assumptions.import_call_returns"),
    );
}

/// A later call in a caller is downstream of the import-return choice; the first is immune to it by
/// construction. A file that does not say which cannot be audited for that.
#[test]
fn test_a_function_that_does_not_say_whether_a_ceiling_came_from_a_first_call_is_refused() {
    let mut doc = good();
    remove(
        &mut doc["functions"][FN]["assumptions"],
        "ceiling_from_first_call",
    );
    reject(&doc, "missing-key", &format!("functions.{FN}.assumptions"));
}

/// ps4-abi ABI-100: a caller class may name the callee's class it contradicts, and only one it does. The
/// control is the same entry naming the other class, which is accepted.
#[test]
fn test_a_caller_class_names_only_a_callee_class_it_contradicts() {
    let mut doc = good();
    doc["functions"][FN]["caller_classes"] = json!([{"position": 0, "class": "pointer",
        "sites": 1, "source": "a test", "method": "a test", "assumes": "a test",
        "task": "ABI-41", "callee_class": "int"}]);
    accept(&doc, false);
    doc["functions"][FN]["caller_classes"][0]["callee_class"] = json!("pointer");
    reject(
        &doc,
        "bad-value",
        &format!("functions.{FN}.caller_classes[0].callee_class"),
    );
}

// --- the file's own provenance --------------------------------------------------------------------

#[test]
fn test_an_image_with_no_sha256_is_refused() {
    let mut doc = good();
    remove(&mut doc["image"], "sha256");
    reject(&doc, "missing-key", "image.sha256");
}

#[test]
fn test_an_image_with_no_firmware_is_refused() {
    let mut doc = good();
    remove(&mut doc["image"], "firmware");
    reject(&doc, "missing-key", "image.firmware");
}

#[test]
fn test_a_sha256_that_is_not_a_sha256_is_refused() {
    let mut doc = good();
    doc["image"]["sha256"] = json!("deadbeef");
    reject(&doc, "bad-format", "image.sha256");
}

#[test]
fn test_a_file_naming_no_tool_is_refused() {
    let mut doc = good();
    doc["tools"] = json!([]);
    reject(&doc, "empty-array", "tools");
}

#[test]
fn test_a_tool_with_no_revision_is_refused() {
    let mut doc = good();
    remove(&mut doc["tools"][1], "revision");
    reject(&doc, "missing-key", "tools[1]");
}

#[test]
fn test_an_unknown_schema_version_is_refused() {
    let mut doc = good();
    doc["schema"] = json!("ps4-abi/5");
    reject(&doc, "bad-schema-version", "schema");
    // And the version before this one: /4 dropped three keys a /3 reader requires of a caller
    // (ps4-abi ABI-96).
    doc["schema"] = json!("ps4-abi/3");
    reject(&doc, "bad-schema-version", "schema");
}

// --- ps4-abi ABI-96: a caller is its id, and a syscall carries no `moved` ---------------------------------

/// A caller's image, function and address are its id's parts, and the keys that repeated them are
/// refused; so is `syscalls[].moved`. The controls: the example, which carries neither, passes, and an
/// id that is not `<image>:fn_<hex>:0x<hex>` is refused, since nothing else says where the call is.
#[test]
fn a_caller_is_its_id_and_a_syscall_says_nothing_of_moves() {
    let doc = good();
    accept(&doc, false);
    for (key, value) in [
        ("image", json!("libSceExampleClient.sprx")),
        ("function", json!("fn_3120")),
        ("at", json!("0x3141")),
    ] {
        let mut old = doc.clone();
        old["functions"][FN]["callers"][0][key] = value;
        reject(&old, "unknown-key", "callers[0]");
    }
    for id in [
        "libSceExampleClient.sprx:fn_3120",
        "libSceExampleClient.sprx:3120:0x3141",
        ":fn_3120:0x3141",
        "libSceExampleClient.sprx:fn_3120:3141",
    ] {
        let mut bad = doc.clone();
        bad["functions"][FN]["callers"][0]["id"] = json!(id);
        reject(&bad, "bad-value", "callers[0].id");
    }
    let mut syscall = with_wrapper(true, json!([]), true);
    accept(&syscall, false);
    syscall["functions"][FN2]["syscalls"][0]["moved"] = json!(false);
    reject(&syscall, "unknown-key", "syscalls[0]");
}

/// ps4-abi/1 required `arity` and spelled the image's path `console_path`. A reader of /2 that
/// accepted a /1 file would silently apply the wrong rules to it.
#[test]
fn test_the_previous_schema_version_is_refused_rather_than_read_hopefully() {
    let mut doc = good();
    doc["schema"] = json!("ps4-abi/1");
    reject(&doc, "bad-schema-version", "schema");
}

/// Not a general dislike of metadata: a `generated_at` makes two runs over one input produce
/// different bytes, which is the property that lets a reviewer rerun and diff (ps4-abi ABI-1 AC2). The
/// strict unknown-key rule is what enforces it.
#[test]
fn test_a_timestamp_is_refused_because_it_would_break_reproducibility() {
    let mut doc = good();
    doc["generated_at"] = json!("2026-09-24T12:00:00Z");
    reject(&doc, "unknown-key", "generated_at");
}

/// `example` is how a hand-written illustration says it is not a measurement. Under measured/ that
/// is a contradiction: a file there is a tool's output or it is nothing.
#[test]
fn test_an_example_file_may_not_live_under_measured() {
    reject_as(&good(), "example-in-measured", "example", true);
}

/// The control for the test above — otherwise it could be passing for any other reason.
#[test]
fn test_the_worked_example_would_pass_if_it_were_not_marked_as_an_example() {
    let mut doc = good();
    remove(&mut doc, "example");
    accept(&doc, true);
}

// --- beyond the Python: recorded measurements ------------------------------------------------------

/// The measurements atlas-choices' tests read (tests/recorded/tiny-*.json, ps4-abi's ingest over
/// tiny.c at digest 559afa7d) are valid, judged as files under measured/; ps4-abi's committed
/// measured/ is judged by `measure --all --check` (atlas-cli's store test), regenerated. The control: one of them with a floor
/// planted above its ceiling is refused.
#[test]
fn the_recorded_measurements_are_valid() {
    for text in [
        include_str!("../../atlas-choices/tests/recorded/tiny-9.00.json"),
        include_str!("../../atlas-choices/tests/recorded/tiny-11.00.json"),
    ] {
        let doc: Value = serde_json::from_str(text).expect("JSON");
        assert_eq!(Vec::<Fault>::new(), check_value(&doc, true));
        // The worked example's ceiling, below a recorded floor of 2.
        let mut bad = doc.clone();
        let nid = bad["functions"]
            .as_object()
            .and_then(|f| f.iter().find(|(_, r)| r["arity"]["floor"]["value"] == 2))
            .map(|(nid, _)| nid.clone())
            .expect("a function with a floor of 2");
        let mut ceiling = good()["functions"][FN]["arity"]["ceiling"].clone();
        ceiling["value"] = json!(1);
        bad["functions"][&nid]["arity"]["ceiling"] = ceiling;
        reject_as(
            &bad,
            "floor-above-ceiling",
            &format!("functions.{nid}.arity"),
            true,
        );
    }
}

/// The control on the path rule: the worked example does not live under measured/, so the
/// default judges it as an illustration and lets `example` stand.
#[test]
fn the_worked_example_is_not_judged_as_a_measured_file() {
    assert!(!is_under_measured(&example_path()));
}

#[test]
fn a_file_that_is_not_json_is_one_unreadable_fault() {
    let dir = std::env::temp_dir().join(format!("ps4-abi-validate-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let path = dir.join("bad.json");
    std::fs::write(&path, "{not json").expect("write");
    let faults = check_file(&path, None);
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(1, faults.len(), "{faults:?}");
    assert_eq!("unreadable", faults[0].code);
}

/// Found by the port: the Python read `"callers": null` as an absent key and accepted it. An
/// optional key is either absent or of its type; a null in its place is a writer's fault.
#[test]
fn a_null_in_place_of_callers_is_refused_where_the_python_accepted_it() {
    let mut doc = good();
    doc["functions"][FN2]["callers"] = Value::Null;
    reject(&doc, "bad-type", &format!("functions.{FN2}.callers"));
}

// --- forwarders (ps4-abi ABI-71) ---------------------------------------------------------------------------

fn with_forwarder(shape: &str) -> Value {
    let mut doc = good();
    doc["functions"][FN2]["forwarder"] = json!({"callee": "0x7770", "callee_nid": FN3,
        "shape": shape, "returns": "nothing: ud2 follows the call", "method": "read",
        "assumes": "the code is this function's", "task": "ABI-71"});
    doc["functions"][FN2]["classes"] = json!([{"position": 0, "class": "pointer", "method": "a run",
        "task": "ABI-71", "via": "forwarder: the class CCCCCCCCCCC measured"}]);
    doc
}

/// The control: a forwarder of a known shape, with a class taken `via` it, is accepted.
#[test]
fn a_forwarder_is_accepted() {
    accept(&with_forwarder("call-ud2"), false);
    accept(&with_forwarder("errno-return"), false);
}

#[test]
fn a_forwarder_of_another_shape_is_refused() {
    reject(
        &with_forwarder("call-twice"),
        "bad-value",
        "forwarder.shape",
    );
}

#[test]
fn a_forwarder_that_is_also_the_errno_template_is_refused() {
    let mut doc = with_forwarder("tail-jmp");
    doc["functions"][FN2]["errno_wrapper"] = errno_wrapper("__error");
    reject(&doc, "both-wrapper-and-forwarder", "forwarder");
}

/// An errno-wrapper record whose failure path calls the export named `errno_function`.
fn errno_wrapper(errno_function: &str) -> Value {
    json!({"callee": "0x7770", "callee_nid": null, "errno_function": "0x2c70",
        "errno_function_nid": atlas_shared::nid(errno_function),
        "error": "0x80020000 | errno", "success": "0", "method": "read",
        "assumes": "the code is this function's", "task": "ABI-43"})
}

/// ps4-abi ABI-92: the template's failure path calls __error, by NID, and the record says so.
#[test]
fn an_errno_wrapper_calling_error_is_accepted() {
    let mut doc = good();
    doc["functions"][FN2]["errno_wrapper"] = errno_wrapper("__error");
    accept(&doc, false);
}

/// The controls: another function on the failure path, and none recorded, are refused.
#[test]
fn an_errno_wrapper_calling_another_function_or_none_named_is_refused() {
    let mut doc = good();
    doc["functions"][FN2]["errno_wrapper"] = errno_wrapper("__errno");
    reject(
        &doc,
        "not-errno-function",
        "errno_wrapper.errno_function_nid",
    );
    remove(
        &mut doc["functions"][FN2]["errno_wrapper"],
        "errno_function_nid",
    );
    reject(&doc, "missing-key", "errno_wrapper");
}

// --- stub calls (ps4-abi ABI-85) ---------------------------------------------------------------------------

fn with_stub_calls(unchanged: Value) -> Value {
    let mut doc = good();
    doc["functions"][FN2]["stub_calls"] = json!({"calls": [{"at": "0x2c8bd", "stub": "0x1cd0",
        "stub_nid": null, "nr": 592, "unchanged": unchanged}], "method": "read",
        "assumes": "the code is this function's", "task": "ABI-85"});
    doc
}

/// The control: registers named once each, in order, are accepted.
#[test]
fn stub_calls_are_accepted() {
    accept(&with_stub_calls(json!(["rdi", "rsi", "rdx"])), false);
    accept(&with_stub_calls(json!([])), false);
}

#[test]
fn a_stub_call_naming_a_register_twice_out_of_order_or_not_an_argument_is_refused() {
    for bad in [
        json!(["rdi", "rdi"]),
        json!(["rsi", "rdi"]),
        json!(["rax"]),
        json!("rdi"),
    ] {
        reject(
            &with_stub_calls(bad),
            "bad-registers",
            "stub_calls.calls[0].unchanged",
        );
    }
}

#[test]
fn stub_calls_without_a_call_or_a_method_are_refused() {
    let mut doc = with_stub_calls(json!([]));
    doc["functions"][FN2]["stub_calls"]["calls"] = json!([]);
    reject(&doc, "empty-array", "stub_calls.calls");
    let mut doc = with_stub_calls(json!([]));
    doc["functions"][FN2]["stub_calls"]
        .as_object_mut()
        .expect("an object")
        .remove("method");
    reject(&doc, "missing-method", "stub_calls.method");
}

// --- a PS5 export's syscall stub (ATL-68) --------------------------------------------------------

fn with_syscall_stub(nr: Value) -> Value {
    let mut doc = good();
    doc["functions"][FN2]["syscall_stub"] = json!({"nr": nr, "method": "read",
        "assumes": "entered at its address", "task": "ATL-68"});
    doc
}

/// The control: a number from 0 to the largest positive imm32 is accepted.
#[test]
fn a_syscall_stubs_number_is_accepted() {
    for nr in [json!(0), json!(0x14), json!(0x7fff_ffff_u64)] {
        accept(&with_syscall_stub(nr), false);
    }
}

/// What mov rax, imm32 cannot put in rax, a number that is no integer, a name or an arity beside
/// the number, and a stub with no number are refused.
#[test]
fn a_syscall_stub_that_is_no_number_or_says_more_is_refused() {
    reject(
        &with_syscall_stub(json!(0x8000_0000_u64)),
        "bad-syscall-number",
        "syscall_stub.nr",
    );
    reject(
        &with_syscall_stub(json!("0x14")),
        "bad-type",
        "syscall_stub.nr",
    );
    reject(
        &with_syscall_stub(json!(-1)),
        "bad-value",
        "syscall_stub.nr",
    );
    for extra in ["name", "kernel_arity"] {
        let mut doc = with_syscall_stub(json!(0x14));
        doc["functions"][FN2]["syscall_stub"][extra] = json!("x");
        reject(&doc, "unknown-key", "syscall_stub");
    }
    let mut doc = with_syscall_stub(json!(0x14));
    remove(&mut doc["functions"][FN2]["syscall_stub"], "nr");
    reject(&doc, "missing-key", "syscall_stub");
}

// --- SDK gates (ps4-abi ABI-112) ---------------------------------------------------------------------------

fn with_sdk_gates() -> Value {
    let mut doc = good();
    let arm = |from: Value, below: Value, planted: &str, stub: u64| {
        json!({"sdk": {"from": from, "below": below}, "planted": planted, "floor": null,
               "syscalls": [], "stub_calls": [stub], "end": "fault at 0x0"})
    };
    doc["functions"][FN2]["sdk_gates"] = json!({
        "gates": [{"in": "0x2c7b0", "call": "0x2c7cc", "callee": "0x1a920",
                   "callee_nid": "WB66evu8bsU", "at": "0x2c7f3", "branch": "0x2c7fa",
                   "condition": "jb", "constant": "0x05000000", "threshold": "0x05000000",
                   "substituted": [{"at": "0x2c7d5", "value": "0x00000000"}]}],
        "arms": [arm(Value::Null, json!("0x05000000"), "0x04ffffff", 592),
                 arm(json!("0x05000000"), Value::Null, "0x05000000", 659)],
        "differs": ["stub_calls"],
        "declared": {"from": "0x05000000", "below": null},
        "method": "read", "arms_method": "run per arm", "assumes": "the code is this function's",
        "task": "ABI-112"});
    doc["functions"][FN2]["assumptions"]["compiled_sdk_version"] = json!("0x05000000");
    doc
}

/// ATL-60.1: how a gate's function is reached, `own` in the record's function and every other way
/// in another. Each control breaks one rule of it and is refused; a gate written before ATL-60.1,
/// with no `reached`, is still read.
#[test]
fn an_sdk_gates_reached_is_accepted_and_a_broken_one_refused() {
    let with = |reached: Value, own: bool| {
        let mut doc = with_sdk_gates();
        let address = doc["functions"][FN2]["address"].clone();
        let gate = &mut doc["functions"][FN2]["sdk_gates"]["gates"][0];
        gate["in"] = if own { address } else { json!("0x9990") };
        gate["reached"] = reached;
        doc
    };
    accept(
        &with(json!({"how": "own", "depth": 0, "from": null}), true),
        false,
    );
    accept(
        &with(json!({"how": "call", "depth": 2, "from": "0x2c7d0"}), false),
        false,
    );
    accept(
        &with(
            json!({"how": "tail_jump", "depth": 0, "from": "0x2c7d0"}),
            false,
        ),
        false,
    );
    let at = "sdk_gates.gates[0].reached";
    for (reached, own) in [
        // own, but the gate lies in another function
        (json!({"how": "own", "depth": 0, "from": null}), false),
        // own, deeper than the record's own code
        (json!({"how": "own", "depth": 1, "from": null}), true),
        // a call into the record's own function
        (json!({"how": "call", "depth": 1, "from": "0x2c7d0"}), true),
        // a call that adds no call
        (json!({"how": "call", "depth": 0, "from": "0x2c7d0"}), false),
        // a tail jump from no instruction
        (json!({"how": "tail_jump", "depth": 0, "from": null}), false),
    ] {
        reject(&with(reached.clone(), own), "bad-reached", at);
    }
    reject(
        &with(json!({"how": "jump", "depth": 0, "from": "0x2c7d0"}), false),
        "bad-value",
        "sdk_gates.gates[0].reached.how",
    );
}

/// ps4-abi ABI-125: an arm whose floor only a use through memory gave says which arguments. The controls:
/// an argument at or above the arm's floor, and an empty list, are refused.
#[test]
fn an_arms_floor_through_memory_is_accepted_and_a_broken_one_refused() {
    let mut doc = with_sdk_gates();
    doc["functions"][FN2]["sdk_gates"]["arms"][1]["floor"] = json!(1);
    doc["functions"][FN2]["sdk_gates"]["arms"][0]["floor"] = json!(1);
    doc["functions"][FN2]["sdk_gates"]["arms"][1]["floor_through_memory"] = json!([0]);
    accept(&doc, false);
    let at = "sdk_gates.arms[1].floor_through_memory";
    let mut high = doc.clone();
    high["functions"][FN2]["sdk_gates"]["arms"][1]["floor_through_memory"] = json!([1]);
    reject(&high, "bad-value", at);
    let mut empty = doc.clone();
    empty["functions"][FN2]["sdk_gates"]["arms"][1]["floor_through_memory"] = json!([]);
    reject(&empty, "bad-value", at);
}

/// The control: a gate whose arms tile the values at its threshold is accepted.
#[test]
fn sdk_gates_are_accepted() {
    accept(&with_sdk_gates(), false);
}

#[test]
fn an_sdk_gate_whose_threshold_is_not_its_compares_cut_is_refused() {
    let mut doc = with_sdk_gates();
    doc["functions"][FN2]["sdk_gates"]["gates"][0]["condition"] = json!("ja");
    reject(&doc, "bad-threshold", "sdk_gates.gates[0].threshold");
    let mut doc = with_sdk_gates();
    doc["functions"][FN2]["sdk_gates"]["gates"][0]["constant"] = json!("0x5000000");
    reject(&doc, "bad-format", "sdk_gates.gates[0].constant");
}

#[test]
fn arms_that_do_not_tile_the_values_are_refused() {
    let mut doc = with_sdk_gates();
    doc["functions"][FN2]["sdk_gates"]["arms"][1]["sdk"]["from"] = json!("0x05000001");
    doc["functions"][FN2]["sdk_gates"]["arms"][1]["planted"] = json!("0x05000001");
    reject(&doc, "arms-do-not-tile", "sdk_gates.arms");
    let mut doc = with_sdk_gates();
    doc["functions"][FN2]["sdk_gates"]["arms"][0]["planted"] = json!("0x05000000");
    reject(&doc, "planted-outside-arm", "sdk_gates.arms[0].planted");
}

/// A fact that differs between the arms is named, and the declared arm is the newest.
#[test]
fn a_hidden_difference_or_an_older_declared_arm_is_refused() {
    let mut doc = with_sdk_gates();
    doc["functions"][FN2]["sdk_gates"]["differs"] = json!([]);
    reject(&doc, "differs-mismatch", "sdk_gates.differs");
    let mut doc = with_sdk_gates();
    doc["functions"][FN2]["sdk_gates"]["declared"] = json!({"from": null, "below": "0x05000000"});
    reject(&doc, "declared-not-newest", "sdk_gates.declared");
    let mut doc = with_sdk_gates();
    doc["functions"][FN2]["assumptions"]["compiled_sdk_version"] = json!("0x04ffffff");
    reject(
        &doc,
        "sdk-not-declared-arm",
        "assumptions.compiled_sdk_version",
    );
    let mut doc = good();
    doc["functions"][FN2]["assumptions"]["compiled_sdk_version"] = json!("0x05000000");
    reject(&doc, "sdk-without-gate", "assumptions.compiled_sdk_version");
}

// --- the thin-wrapper verdict (ps4-abi ABI-5) --------------------------------------------------------------

fn with_wrapper(value: bool, failing: Value, passthrough: bool) -> Value {
    let mut doc = good();
    doc["functions"][FN2]["syscalls"] = json!([{"nr": 188, "at": "0x1a30", "kernel_arity": 2,
        "method": "sigprobe", "task": "ABI-5"}]);
    doc["functions"][FN2]["wrapper"] = json!({"value": value, "syscall": 188, "one_syscall": true,
        "passthrough": passthrough, "floor_equals_arity": true, "failing": failing,
        "assumes": "FreeBSD's arity is the kernel's", "method": "ABI-5 filter", "task": "ABI-5"});
    doc
}

/// The control: a verdict that agrees with its conditions, either way, is accepted.
#[test]
fn a_wrapper_verdict_that_agrees_with_its_conditions_is_accepted() {
    accept(&with_wrapper(true, json!([]), true), false);
    accept(
        &with_wrapper(false, json!(["moves an argument"]), false),
        false,
    );
}

#[test]
fn a_wrapper_verdict_true_with_a_failing_condition_is_refused() {
    reject(
        &with_wrapper(true, json!([]), false),
        "wrapper-verdict-contradicts-its-conditions",
        "wrapper.value",
    );
}

#[test]
fn a_wrapper_verdict_false_with_no_reason_is_refused() {
    reject(
        &with_wrapper(false, json!([]), false),
        "wrapper-verdict-contradicts-its-conditions",
        "wrapper.value",
    );
}

#[test]
fn a_wrapper_verdict_with_no_syscalls_under_it_is_refused() {
    let mut doc = with_wrapper(true, json!([]), true);
    remove(&mut doc["functions"][FN2], "syscalls");
    reject(&doc, "wrapper-without-syscalls", "wrapper");
}

#[test]
fn a_wrapper_verdict_with_no_assumption_is_refused() {
    let mut doc = with_wrapper(true, json!([]), true);
    remove(&mut doc["functions"][FN2]["wrapper"], "assumes");
    reject(&doc, "missing-assumes", "wrapper");
}

/// ps4-abi decision-7's per-site readings are optional keys of a caller, and typed.
#[test]
fn a_callers_ceiling_readings_are_accepted_and_typed() {
    let mut doc = good();
    let caller = &mut doc["functions"][FN]["callers"][0];
    caller["sound_ceiling"] = json!(3);
    caller["if_nothing_forwarded"] = json!(2);
    caller["modes_agree"] = json!(true);
    caller["accepted"] = json!(true);
    accept(&doc, false);
    doc["functions"][FN]["callers"][0]["accepted"] = json!("yes");
    reject(&doc, "bad-type", "callers[0].accepted");
}

// --- ps4-abi ABI-24: what callers wrote -------------------------------------------------------------------

fn with_caller_writes() -> Value {
    let mut doc = good();
    doc["structures"][STRUCT]["caller_writes"] = json!({
        "sites": 2,
        "writes": [{"offset": 0, "width": 1, "sites": 2, "values": ["11"]},
                   {"offset": 8, "width": 8, "sites": 1, "values": ["0038103900000000"], "import_value": true}],
        "method": "each caller run to its call site",
        "assumes": "what a caller wrote is what it passes",
        "task": "ABI-24",
    });
    doc
}

#[test]
fn test_caller_writes_are_valid_and_their_counts_are_checked() {
    accept(&with_caller_writes(), false);
    let mut doc = with_caller_writes();
    doc["structures"][STRUCT]["caller_writes"]["writes"][0]["sites"] = json!(3);
    reject(&doc, "bad-value", "caller_writes.writes[0].sites");
    let mut doc = with_caller_writes();
    doc["structures"][STRUCT]["caller_writes"]["writes"][0]["size"] = json!(4);
    reject(&doc, "unknown-key", "caller_writes.writes[0]");
    let mut doc = with_caller_writes();
    remove(&mut doc["structures"][STRUCT]["caller_writes"], "assumes");
    reject(&doc, "missing-assumes", "caller_writes.assumes");
}

#[test]
fn test_arg_writers_name_an_instruction_a_callee_or_an_emulated_call() {
    let mut doc = good();
    let writers = json!([
        {"by": "instruction", "at": "0x3130", "bits": 32, "source_bits": 8},
        {"by": "callee", "call_at": "0x3128"},
        {"by": "emulated_call"},
        null, null, null
    ]);
    doc["functions"][FN]["callers"][0]["arg_writers"] = writers.clone();
    accept(&doc, false);
    let mut bad = doc.clone();
    bad["functions"][FN]["callers"][0]["arg_writers"][0]["by"] = json!("guess");
    reject(&bad, "bad-value", "arg_writers[0]");
    let mut bad = doc.clone();
    bad["functions"][FN]["callers"][0]["arg_writers"][0]["bits"] = json!(4);
    reject(&bad, "bad-value", "arg_writers[0].bits");
    let mut bad = doc;
    bad["functions"][FN]["callers"][0]["arg_writers"] = json!([null]);
    reject(&bad, "bad-value", "arg_writers");
}

// --- returns (ps4-abi ABI-18): a width from an instruction, and never a type ------------------------------

const FN3_RETURN: &str = "functions.CCCCCCCCCCC.returns[0]";

/// The control for the refusals below: the example's two returns — a 32-bit write, and a callee's
/// value passed through — are accepted, and so is every other kind.
#[test]
fn test_every_kind_of_return_is_accepted() {
    let doc = good();
    assert_eq!(doc["functions"][FN3]["returns"][0]["bits"], 32);
    assert_eq!(doc["functions"][FN2]["returns"][0]["by"], "callee");
    let mut all = doc.clone();
    let base = doc["functions"][FN3]["returns"][0].clone();
    let mut kinds = Vec::new();
    for (by, extra) in [
        (
            "instruction",
            json!({"at": "0x3406", "bits": 64, "source_bits": 32}),
        ),
        ("none", json!({})),
        ("emulated_call", json!({"call_at": "0x3402"})),
        ("syscall", json!({"at": "0x3404"})),
    ] {
        let mut r = base.clone();
        for key in ["at", "bits", "source_bits"] {
            r.as_object_mut().unwrap().remove(key);
        }
        r["by"] = json!(by);
        for (k, v) in extra.as_object().unwrap() {
            r[k] = v.clone();
        }
        kinds.push(r);
    }
    all["functions"][FN3]["returns"] = Value::Array(kinds);
    accept(&all, false);
}

#[test]
fn test_a_return_that_claims_a_type_is_refused() {
    for key in ["signed", "pointer", "type"] {
        let mut doc = good();
        doc["functions"][FN3]["returns"][0][key] = json!(true);
        reject(&doc, "unknown-key", &format!("{FN3_RETURN}.{key}"));
    }
}

/// A value a callee left in rax was not written by the function: no width is measured for it.
#[test]
fn test_a_width_on_a_passed_through_value_is_refused() {
    let mut doc = good();
    doc["functions"][FN2]["returns"][0]["bits"] = json!(32);
    reject(&doc, "unknown-key", "functions.BBBBBBBBBBB.returns[0].bits");
}

#[test]
fn test_a_return_width_no_register_has_is_refused() {
    let mut doc = good();
    doc["functions"][FN3]["returns"][0]["bits"] = json!(48);
    reject(&doc, "bad-return-width", &format!("{FN3_RETURN}.bits"));
    let mut doc = good();
    doc["functions"][FN3]["returns"][0]["source_bits"] = json!(32);
    reject(
        &doc,
        "bad-return-width",
        &format!("{FN3_RETURN}.source_bits"),
    );
}

#[test]
fn test_a_return_without_its_method_or_assumption_is_refused() {
    let mut doc = good();
    remove(&mut doc["functions"][FN3]["returns"][0], "method");
    reject(&doc, "missing-method", &format!("{FN3_RETURN}.method"));
    let mut doc = good();
    remove(&mut doc["functions"][FN3]["returns"][0], "assumes");
    reject(&doc, "missing-assumes", &format!("{FN3_RETURN}.assumes"));
}

#[test]
fn test_a_return_by_an_unknown_writer_or_an_empty_list_is_refused() {
    let mut doc = good();
    doc["functions"][FN3]["returns"][0]["by"] = json!("guess");
    reject(&doc, "bad-value", &format!("{FN3_RETURN}.by"));
    let mut doc = good();
    doc["functions"][FN3]["returns"] = json!([]);
    reject(&doc, "empty-array", "functions.CCCCCCCCCCC.returns");
    let mut doc = good();
    doc["functions"][FN3]["returns"][0]["import_value"] = json!("no");
    reject(&doc, "bad-type", &format!("{FN3_RETURN}.import_value"));
    let mut doc = good();
    remove(&mut doc["functions"][FN3]["returns"][0], "import_value");
    reject(&doc, "missing-key", &format!("{FN3_RETURN}.import_value"));
}

// --- ps4-abi ABI-28: what callers do with the return value ---------------------------------------------

fn with_return_use() -> Value {
    let mut doc = good();
    doc["functions"][FN]["return_use"] = json!({
        "sites": 4, "reads": {"32": 2, "64": 1}, "widest_read": 64, "address": 0,
        "sign_extended": 1, "zero_extended": 0, "overwritten": 1, "returned": 0, "call_before": 0,
        "source": "4 call site(s)", "method": "m", "assumes": "a", "task": "ABI-28",
    });
    doc
}

#[test]
fn test_return_use_is_counts_never_a_type() {
    accept(&with_return_use(), false);
    let mut doc = with_return_use();
    doc["functions"][FN]["return_use"]["signed"] = json!(true);
    reject(&doc, "unknown-key", "return_use");
    let mut doc = with_return_use();
    doc["functions"][FN]["return_use"]["type"] = json!("int32_t");
    reject(&doc, "unknown-key", "return_use");
    let mut doc = with_return_use();
    doc["functions"][FN]["return_use"]["sites"] = json!(5);
    reject(&doc, "bad-value", "return_use.sites");
    let mut doc = with_return_use();
    doc["functions"][FN]["return_use"]["widest_read"] = json!(32);
    reject(&doc, "bad-value", "return_use.widest_read");
    let mut doc = with_return_use();
    doc["functions"][FN]["return_use"]["reads"]["24"] = json!(0);
    reject(&doc, "bad-value", "return_use.reads");
}

// --- ps4-abi ABI-17: a pointer accessed below itself ------------------------------------------------------

fn with_below_pointer() -> Value {
    let mut doc = good();
    doc["structures"]["libSceExample:AAAAAAAAAAA:arg1"] = json!({
        "from": {"function_nid": "AAAAAAAAAAA", "arg": 1},
        "kind": "below_pointer",
        "accesses": [{"offset": -8, "width": 8, "access": "write", "zero": false,
                      "evidence": "observed", "method": "m", "at": "0x496"}],
        "holes": [],
        "not_established": {"size": "accessed below the pointer"},
    });
    doc
}

#[test]
fn test_a_below_pointer_record_keeps_its_signed_offsets_and_no_size() {
    accept(&with_below_pointer(), false);
    const K: &str = "libSceExample:AAAAAAAAAAA:arg1";
    let mut doc = with_below_pointer();
    doc["structures"][K]["write_extent"] = json!({"bytes": 8, "method": "m", "assumes": "a"});
    reject(&doc, "size-below-pointer", "write_extent");
    let mut doc = with_below_pointer();
    doc["structures"][K]["accesses"][0]["offset"] = json!(0);
    reject(&doc, "below-pointer-without-cause", "kind");
    let mut doc = with_below_pointer();
    doc["structures"][K]["kind"] = json!("stack_top");
    reject(&doc, "bad-value", "kind");
    // The control: without the kind, a negative offset is refused as it always was.
    let mut doc = with_below_pointer();
    doc["structures"][K]
        .as_object_mut()
        .expect("record")
        .remove("kind");
    reject(&doc, "bad-value", "offset");
}

// --- ps4-abi ABI-30: a floor from another path ------------------------------------------------------------

#[test]
fn test_a_floor_from_another_path_names_its_run_and_exceeds_the_ordinary_one() {
    let mut doc = good();
    let floor = &mut doc["functions"][FN]["arity"]["floor"];
    floor["planted"] = json!("arg0=0, imports return 0");
    let value = floor["value"].as_u64().expect("a floor");
    floor["ordinary_run"] = json!(value.saturating_sub(1));
    accept(&doc, false);
    let mut bad = doc.clone();
    bad["functions"][FN]["arity"]["floor"]["ordinary_run"] = json!(value);
    reject(&bad, "bad-value", "floor.ordinary_run");
    let mut bad = doc.clone();
    bad["functions"][FN]["arity"]["floor"]["planted"] = json!("");
    reject(&bad, "bad-value", "floor.planted");
    let mut bad = doc;
    bad["functions"][FN]["arity"]["floor"]
        .as_object_mut()
        .expect("floor")
        .remove("planted");
    reject(&bad, "bad-value", "floor.ordinary_run");
}

// --- ps4-abi ABI-77: where a field's contents go -----------------------------------------------------------

const LAYOUT: &str = "libSceExample:BBBBBBBBBBB:arg2";

fn with_field_facts() -> Value {
    let mut doc = good();
    let s = &mut doc["structures"][LAYOUT];
    s["field_flows"] = json!({"edges": [
        {"offset": 4, "width": 4, "bits": 32, "read_at": "0x1a0", "at": "0x1b0",
         "to": "internal", "callee_position": 0, "target": "0x2000", "nids": ["AAAAAAAAAAA"]},
        {"offset": 8, "width": 8, "bits": 64, "read_at": "0x1a4", "at": "0x1c0",
         "to": "syscall", "nr": 5, "callee_position": 1}],
        "method": "m", "assumes": "a", "task": "ABI-77"});
    s["field_logs"] = json!({"logs": [
        {"offset": 4, "width": 4, "bits": 32, "read_at": "0x1a0", "at": "0x1a8",
         "string": "mode=%d", "string_position": 0, "value_position": 1, "word": "mode"}],
        "method": "m", "assumes": "a", "task": "ABI-77"});
    doc
}

/// A layout's field flows and logs are accepted as measured. The controls: a name on an edge, a
/// destination that is none of the three, and a log with no word key are each refused.
#[test]
fn test_field_flows_and_logs_are_accepted_and_a_name_among_them_is_not() {
    accept(&with_field_facts(), false);

    let mut named = with_field_facts();
    named["structures"][LAYOUT]["field_flows"]["edges"][0]["name"] = json!("mode");
    reject(&named, "unknown-key", "field_flows.edges[0].name");

    let mut elsewhere = with_field_facts();
    elsewhere["structures"][LAYOUT]["field_flows"]["edges"][0]["to"] = json!("somewhere");
    reject(&elsewhere, "bad-value", "field_flows.edges[0].to");

    let mut wordless = with_field_facts();
    remove(
        &mut wordless["structures"][LAYOUT]["field_logs"]["logs"][0],
        "word",
    );
    reject(&wordless, "missing-key", "field_logs.logs[0]");
}

/// ps4-abi ABI-89: FN2's floor of 3, of which its own code gives 1 and syscall 136 the rest, corroborated
/// by an export named `mkdir` that issues 136 and nothing else.
fn with_kernel_table() -> Value {
    let mut doc = good();
    let mkdir = atlas_shared::nid("mkdir");
    doc["functions"][FN2]["arity"]["floor"]["kernel_table"] = json!({
        "own_floor": 1, "method": "m", "assumes": "a", "task": "ABI-89",
        "syscalls": [{"nr": 136, "kernel_arity": 3, "arguments": [1, 2],
                      "freebsd_name": "mkdir", "corroborated_by": mkdir}]});
    let mut stub = doc["functions"][FN3].clone();
    stub["nid"] = json!(mkdir);
    stub["syscalls"] = json!([{"nr": 136, "at": "0x10", "kernel_arity": 3,
                               "method": "m"}]);
    doc["functions"][&mkdir] = stub;
    doc
}

/// ps4-abi ABI-125: FN2's floor of 3, of which uses in registers give 1 and arguments 1 and 2, stored into
/// a stack object whose address a syscall received, the rest.
fn with_through_memory() -> Value {
    let mut doc = good();
    let to = json!({"syscall": 240, "at": "0x273a"});
    doc["functions"][FN2]["arity"]["floor"]["through_memory"] = json!({
        "register_floor": 1, "method": "m", "assumes": "a", "task": "ABI-125",
        "arguments": [
            {"argument": 1, "uses": [{"offset": 0, "position": 0, "bits": 32,
                                      "store_at": "0x14ae3", "to": to}]},
            {"argument": 2, "uses": [{"offset": 8, "position": 0, "bits": 64,
                                      "store_at": "0x14ae8",
                                      "to": {"call": "0x14af3", "target": null}}]}]});
    doc
}

/// A floor's through_memory is accepted. The controls: arguments that reach above the floor, an
/// argument below register_floor, a receiver that is neither a call nor a syscall, and a position
/// past r9 are each refused.
#[test]
fn a_through_memory_floor_is_accepted_and_each_broken_one_is_refused() {
    accept(&with_through_memory(), false);
    let at = "arity.floor.through_memory";

    let mut over = with_through_memory();
    over["functions"][FN2]["arity"]["floor"]["through_memory"]["arguments"][1]["argument"] =
        json!(3);
    reject(&over, "bad-value", at);

    let mut below = with_through_memory();
    below["functions"][FN2]["arity"]["floor"]["through_memory"]["register_floor"] = json!(2);
    reject(&below, "bad-value", &format!("{at}.arguments[0].argument"));

    let mut nobody = with_through_memory();
    nobody["functions"][FN2]["arity"]["floor"]["through_memory"]["arguments"][0]["uses"][0]["to"] =
        json!({"import": 3});
    reject(
        &nobody,
        "bad-type",
        &format!("{at}.arguments[0].uses[0].to"),
    );

    let mut far = with_through_memory();
    far["functions"][FN2]["arity"]["floor"]["through_memory"]["arguments"][0]["uses"][0]
        ["position"] = json!(6);
    reject(
        &far,
        "bad-value",
        &format!("{at}.arguments[0].uses[0].position"),
    );

    // Nothing above register_floor: there is no part of the floor for it to explain.
    let mut empty = with_through_memory();
    empty["functions"][FN2]["arity"]["floor"]["through_memory"]["register_floor"] = json!(3);
    reject(&empty, "bad-value", at);
}

/// ps4-abi ABI-130: FN2's floor of 3, of which the other uses in registers give 1 and arguments 1 and 2, read
/// as an operand, the rest.
fn with_through_operands() -> Value {
    let mut doc = good();
    doc["functions"][FN2]["arity"]["floor"]["through_operands"] = json!({
        "other_floor": 1, "method": "m", "assumes": "a", "task": "ABI-130",
        "arguments": [
            {"argument": 1, "at": "0x14bff", "bits": 32, "copied_at": "0x14bfd"},
            {"argument": 2, "at": "0x14c10", "bits": 64, "copied_at": null}]});
    doc
}

/// A floor's through_operands is accepted. The controls: an argument above the floor, one below
/// other_floor, a width no register has, and nothing above other_floor are each refused.
#[test]
fn a_through_operands_floor_is_accepted_and_each_broken_one_is_refused() {
    accept(&with_through_operands(), false);
    let at = "arity.floor.through_operands";

    let mut over = with_through_operands();
    over["functions"][FN2]["arity"]["floor"]["through_operands"]["arguments"][1]["argument"] =
        json!(3);
    reject(&over, "bad-value", at);

    let mut below = with_through_operands();
    below["functions"][FN2]["arity"]["floor"]["through_operands"]["other_floor"] = json!(2);
    reject(&below, "bad-value", &format!("{at}.arguments[0].argument"));

    let mut odd = with_through_operands();
    odd["functions"][FN2]["arity"]["floor"]["through_operands"]["arguments"][0]["bits"] = json!(12);
    reject(&odd, "bad-value", &format!("{at}.arguments[0].bits"));

    let mut empty = with_through_operands();
    empty["functions"][FN2]["arity"]["floor"]["through_operands"]["other_floor"] = json!(3);
    reject(&empty, "bad-value", at);
}

/// An errno conversion read through the export named `errno_function` (ps4-abi ABI-130).
fn errno_conversion(errno_function: &str) -> Value {
    json!({"errno_function": "0x2c70", "errno_function_nid": atlas_shared::nid(errno_function),
        "call": "0x14c49", "read": "0x14c4e", "convert": "0x14c50", "ret": "0x14c70",
        "error": "0x80020000 | errno", "method": "read", "assumes": "a path", "task": "ABI-130"})
}

/// ps4-abi ABI-130: an errno conversion through __error is accepted. The controls: through another
/// function, and beside the errno-wrapper template or an errno-return forwarder, which already say
/// so, it is refused.
#[test]
fn an_errno_conversion_is_accepted_and_its_controls_refused() {
    let mut doc = good();
    doc["functions"][FN2]["errno_conversion"] = errno_conversion("__error");
    accept(&doc, false);

    let mut other = good();
    other["functions"][FN2]["errno_conversion"] = errno_conversion("__errno");
    reject(
        &other,
        "not-errno-function",
        "errno_conversion.errno_function_nid",
    );

    let mut both = good();
    both["functions"][FN2]["errno_conversion"] = errno_conversion("__error");
    both["functions"][FN2]["errno_wrapper"] = errno_wrapper("__error");
    reject(&both, "bad-value", "errno_conversion");

    let mut forwarded = with_forwarder("errno-return");
    forwarded["functions"][FN2]["errno_conversion"] = errno_conversion("__error");
    reject(&forwarded, "bad-value", "errno_conversion");
}

/// A floor's kernel_table is accepted as measured. The controls: a corroborating export that also
/// issues another number, a NID that is no form of FreeBSD's name, and arguments that do not reach
/// the floor are each refused.
#[test]
fn a_kernel_table_is_accepted_and_each_broken_corroboration_is_refused() {
    accept(&with_kernel_table(), false);
    let mkdir = atlas_shared::nid("mkdir");
    let at = "arity.floor.kernel_table";

    let mut two = with_kernel_table();
    two["functions"][&mkdir]["syscalls"]
        .as_array_mut()
        .expect("syscalls")
        .push(json!({"nr": 4, "at": "0x20", "kernel_arity": 3, "method": "m"}));
    reject(&two, "uncorroborated", at);

    let mut renamed = with_kernel_table();
    renamed["functions"][FN2]["arity"]["floor"]["kernel_table"]["syscalls"][0]["freebsd_name"] =
        json!("bindat");
    reject(&renamed, "uncorroborated", at);

    let mut short = with_kernel_table();
    short["functions"][FN2]["arity"]["floor"]["kernel_table"]["syscalls"][0]["arguments"] =
        json!([1]);
    reject(&short, "bad-value", at);
}

// --- decision-18: what a function hands out -------------------------------------------------------

const RET: &str = "libSceExample:CCCCCCCCCCC:ret";

/// A return layout is of `ret: true`, keyed `:ret`, and says where the pointer points; its writes'
/// zero is null, as the scan reads no value. Each part taken away or contradicted is refused; the
/// control is the worked example, which holds one and is accepted.
#[test]
fn a_return_layout_says_where_its_pointer_points() {
    accept(&good(), false);
    let mut doc = good();
    remove(&mut doc["structures"][RET], "handed_out");
    reject(&doc, "missing-key", "handed_out");
    let mut doc = good();
    doc["structures"][STRUCT]["handed_out"] = good()["structures"][RET]["handed_out"].clone();
    reject(&doc, "handed-out-not-returned", "handed_out");
    let mut doc = good();
    doc["structures"][RET]["from"]["arg"] = json!(0);
    reject(&doc, "bad-from", "from");
    let mut doc = good();
    remove(&mut doc["structures"][RET]["from"], "ret");
    reject(&doc, "bad-from", "from");
    let mut doc = good();
    let record = remove(&mut doc["structures"], RET);
    doc["structures"]["libSceExample:CCCCCCCCCCC:arg0"] = record;
    reject(&doc, "key-not-the-layout", "CCCCCCCCCCC:arg0");
    let mut doc = good();
    doc["structures"][RET]["handed_out"]["address"] = json!("0x10030");
    reject(&doc, "handed-out-outside-its-range", "handed_out.range");
    let mut doc = good();
    doc["structures"][RET]["kind"] = json!("below_pointer");
    reject(&doc, "not-of-a-return", "kind");
    // A write's unknown zero is a return layout's alone: an argument's write must say.
    let mut doc = good();
    let i = doc["structures"][STRUCT]["accesses"]
        .as_array()
        .and_then(|a| a.iter().position(|a| a["access"] == "write"))
        .expect("the example's layout has a write");
    doc["structures"][STRUCT]["accesses"][i]["zero"] = json!(null);
    reject(&doc, "bad-value", "zero");
}

/// An argument's layout keyed by another argument is refused too; the control: its own key.
#[test]
fn a_layout_is_keyed_by_what_it_is_of() {
    let mut doc = good();
    let record = remove(&mut doc["structures"], STRUCT);
    doc["structures"]["libSceExample:BBBBBBBBBBB:arg1"] = record.clone();
    reject(&doc, "key-not-the-layout", "BBBBBBBBBBB:arg1");
    let mut doc = good();
    remove(&mut doc["structures"], STRUCT);
    doc["structures"][STRUCT] = record;
    accept(&doc, false);
}

// --- ATL-59.24: the data objects a library exports ---------------------------------------------

/// An exported object has its address and its size with how it was measured, or says why it has
/// none. The control: a file with both kinds is accepted; each broken one is refused.
#[test]
fn an_exported_object_has_its_size_or_says_why_not() {
    let mut doc = good();
    doc["objects"] = json!({
        "DDDDDDDDDDD": {"address": "0x10018",
                        "size": {"bytes": 4, "method": "st_size", "assumes": "the linker's"},
                        "not_established": {"type": "a size, not a type"}},
        "EEEEEEEEEEE": {"address": "0x10020",
                        "not_established": {"size": "st_size 0", "type": "a size, not a type"}},
    });
    accept(&doc, false);
    let mut bad = doc.clone();
    remove(
        &mut bad["objects"]["EEEEEEEEEEE"]["not_established"],
        "size",
    );
    reject(&bad, "object-size-unaccounted", "objects.EEEEEEEEEEE");
    let mut bad = doc.clone();
    bad["objects"]["DDDDDDDDDDD"]["size"]["bytes"] = json!(0);
    reject(&bad, "bad-value", "objects.DDDDDDDDDDD.size.bytes");
    let mut bad = doc;
    remove(&mut bad["objects"]["DDDDDDDDDDD"]["size"], "method");
    reject(&bad, "missing-method", "objects.DDDDDDDDDDD.size");
}

// --- ATL-86: the values a result takes -----------------------------------------------------------

fn with_values() -> Value {
    let mut doc = good();
    doc["functions"][FN]["returned_values"] = json!({
        "exits": [
            {"at": "0x2650", "in": "0x2370", "value": "0xffffffea", "signed": -22, "bits": 32,
             "set_at": "0x2646"},
            {"at": "0x2660", "in": "0x2370", "none": "call", "set_at": "0x2655"},
            {"at": "0x2670", "in": "0x2370", "none": "jump_out", "to": "0x9000"},
            {"at": "0x2680", "in": "0x2370", "none": "entry"},
        ],
        "method": "m", "assumes": "a", "task": "ATL-86",
    });
    doc["functions"][FN]["callers"][0]["result_compared"] = json!({
        "compared": [{"at": "0x3146", "register": "rax", "bits": 32, "value": "0x1", "signed": 1,
                      "offset": "0x0",
                      "jump": {"at": "0x3149", "condition": "je", "target": "0x3130"}}],
        "ends": [{"end": "call", "at": "0x3141"}, {"end": "path_ends"}],
        "complete": true,
    });
    doc["functions"][FN]["result_compares"] = json!({
        "sites": 2, "unread": 0, "compared": 1, "switch": 0, "incomplete": 0,
        "values": [{"value": "0x1", "signed": 1, "bits": 32, "sites": 1}],
        "source": "2 call site(s)", "method": "m", "assumes": "a", "task": "ATL-86",
    });
    doc
}

/// ATL-86: a way out has its constant or says why none, never both; the constant's signed reading
/// agrees with its bits; a compare's jump and ends are named; no count exceeds its sites. Each
/// rejection's control is the accepted document.
#[test]
fn the_values_a_result_takes_are_values_and_where_never_a_meaning() {
    accept(&with_values(), false);
    let exit = |doc: &mut Value, i: usize, k: &str, v: Value| {
        doc["functions"][FN]["returned_values"]["exits"][i][k] = v;
    };
    let mut doc = with_values();
    exit(&mut doc, 0, "none", json!("call"));
    reject(&doc, "bad-value", "returned_values.exits[0]");
    let mut doc = with_values();
    exit(&mut doc, 0, "signed", json!(4294967274i64));
    reject(&doc, "bad-value", "returned_values.exits[0].signed");
    let mut doc = with_values();
    exit(&mut doc, 0, "bits", json!(24));
    reject(&doc, "bad-value", "returned_values.exits[0].bits");
    let mut doc = with_values();
    exit(&mut doc, 1, "none", json!("unknown"));
    reject(&doc, "bad-value", "returned_values.exits[1]");
    let mut doc = with_values();
    exit(&mut doc, 3, "set_at", json!("0x1"));
    reject(&doc, "bad-value", "returned_values.exits[3].set_at");
    let mut doc = with_values();
    exit(&mut doc, 0, "meaning", json!("EINVAL"));
    reject(&doc, "unknown-key", "returned_values.exits[0]");
    let mut doc = with_values();
    doc["functions"][FN]["callers"][0]["result_compared"]["compared"][0]["jump"]["condition"] =
        json!("jz");
    reject(
        &doc,
        "bad-value",
        "result_compared.compared[0].jump.condition",
    );
    let mut doc = with_values();
    doc["functions"][FN]["callers"][0]["result_compared"]["ends"][1]["at"] = json!("0x1");
    reject(&doc, "bad-value", "result_compared.ends[1].at");
    let mut doc = with_values();
    doc["functions"][FN]["callers"][0]["result_compared"]["ends"] = json!([]);
    reject(&doc, "empty-array", "result_compared.ends");
    let mut doc = with_values();
    doc["functions"][FN]["result_compares"]["values"][0]["sites"] = json!(2);
    reject(&doc, "bad-value", "result_compares.values[0].sites");
    let mut doc = with_values();
    doc["functions"][FN]["result_compares"]["compared"] = json!(3);
    reject(&doc, "bad-value", "result_compares.compared");
}
