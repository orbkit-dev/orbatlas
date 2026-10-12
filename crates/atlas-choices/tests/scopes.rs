// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! names/ across versions (ps4-abi ABI-117, decision-29 §2, §2b): `when` variants over a synthetic second
//! firmware (tiny.c built twice, -DTINY_VERSIONS) and over the synthetic SDK gates of ps4-abi ABI-112
//! (sceTinySdkGate: 592 below 0x05000000, 659 and a floor of 2 from it); and a PS5 entry's
//! `from: "ps4"` over a synthetic PS5 root, the same builds again.
//!
//! The two measurements are recorded (tests/recorded/tiny-9.00.json, tiny-11.00.json): ps4-abi's
//! ingest (f6c51e4, measuring digest 559afa7d) over atlas-testkit's tiny.c built with
//! `-DTINY_VERSIONS` (9.00, exporting sceTinyGrows) and with `-DTINY_VERSIONS -DTINY_VERSIONS_NEWER`
//! (11.00, and sceTinyAddedLater), `--source-path tests/synthetic/tiny.c`, cut to those functions
//! and their layouts. The ingest is atlas-measure's (ATL-5.7), which this crate may not depend on;
//! ATL-5.7 holds its own ingest to them. Every refusal is paired with the accepted entry that
//! differs from it in the one thing it tests.

mod support;

use atlas_choices::names::{self, Fault, NotAssessed, Report};
use atlas_choices::scopes;
use serde_json::{Map, Value};

use support::headers;

const LIBRARY: &str = "libSceTiny";
const GROWS: &str = "sceTinyGrows";
const GATE: &str = "sceTinySdkGate";

/// The older build (sceTinyGrows: 3 arguments, no sceTinyAddedLater) as 9.00, and the newer (4, and
/// the extra export) as 11.00.
fn docs() -> &'static (Value, Value) {
    static DOCS: std::sync::OnceLock<(Value, Value)> = std::sync::OnceLock::new();
    DOCS.get_or_init(|| {
        let read = |text: &str| serde_json::from_str(text).expect("recorded JSON");
        (
            read(include_str!("recorded/tiny-9.00.json")),
            read(include_str!("recorded/tiny-11.00.json")),
        )
    })
}

/// A function entry of `params` parameters (integers, then pointers from the third, as sceTinyGrows
/// and sceTinySdkGate use them), under `when` if given, in the file's own line format.
fn entry(name: &str, params: Option<usize>, when: Option<&str>) -> String {
    let mut text = format!("- function: \"{name}\"\n");
    if let Some(w) = when {
        text.push_str(&format!("  when: {w}\n"));
    }
    text.push_str("  returns: \"int32_t\"\n");
    if let Some(n) = params.filter(|n| *n > 0) {
        text.push_str("  params:\n");
        for i in 0..n {
            let ty = if (name == GATE && i == 1) || (name != GATE && i >= 2) {
                "int32_t *"
            } else {
                "int32_t"
            };
            text.push_str(&format!(
                "  - {{\"type\": \"{ty}\", \"sources\": [{{\"for\": [\"type\"], \"kind\": \
                 \"measurement\", \"fact\": \"widths[{i}]\"}}]}}\n"
            ));
        }
    }
    text.push_str(
        "  sources:\n  - {\"for\": [\"returns\"], \"kind\": \"measurement\", \"fact\": \"returns: \
         a 32-bit write to eax\"}\n",
    );
    text
}

/// A names document of `entries`, through the strict reader: the two new keys are lines it reads.
fn doc(entries: &[String]) -> Map<String, Value> {
    let text = format!(
        "schema: \"ps4-abi-names/1\"\nlibrary: \"{LIBRARY}\"\n\nfunctions:\n{}",
        entries.concat()
    );
    names::read(&text).unwrap_or_else(|e| panic!("{e}\n{text}"))
}

/// The check over the two roots: 11.00 declared, 9.00 older.
fn over_both(names: &Map<String, Value>) -> Report {
    let (older, newer) = docs();
    scopes::report_versions(
        names,
        Some(newer),
        None,
        &[],
        &[("9.00".into(), older.clone())],
        headers(),
        &NotAssessed,
    )
}

fn codes(faults: &[Fault]) -> Vec<&'static str> {
    faults.iter().map(|f| f.code).collect()
}

fn has(report: &Report, code: &str) -> bool {
    report.faults.iter().any(|f| f.code == code)
}

// --- AC1: a when variant over a second root, and each refusal with its control -----------------------

#[test]
fn a_firmware_variant_is_accepted_and_held_to_the_root_it_covers() {
    let accepted = doc(&[
        entry(GROWS, Some(4), None),
        entry(GROWS, Some(3), Some(r#"{"firmware": ["9.00"]}"#)),
    ]);
    let report = over_both(&accepted);
    assert!(report.faults.is_empty(), "{:?}", report.faults);
    assert!(report.differs.is_empty(), "{:?}", report.differs);

    // The variant is held to 9.00's floor of 3, and refused there, not merely pending.
    let refused = doc(&[
        entry(GROWS, Some(4), None),
        entry(GROWS, Some(2), Some(r#"{"firmware": ["9.00"]}"#)),
    ]);
    let report = over_both(&refused);
    let f = report
        .faults
        .iter()
        .find(|f| f.message.starts_with("firmware 9.00: "))
        .unwrap_or_else(|| panic!("{:?}", report.faults));
    assert_eq!(format!("functions.{GROWS}.params"), f.at, "{f:?}");
    assert!(report.differs.is_empty(), "{:?}", report.differs);

    // The same two parameters unscoped are held to the declared 11.00 and refused as today.
    let unscoped = doc(&[entry(GROWS, Some(2), None)]);
    assert!(!over_both(&unscoped).faults.is_empty());
}

#[test]
fn a_firmware_no_root_measured_is_refused() {
    let refused = doc(&[
        entry(GROWS, Some(4), None),
        entry(GROWS, Some(3), Some(r#"{"firmware": ["10.00"]}"#)),
    ]);
    let report = over_both(&refused);
    assert!(
        has(&report, "when-firmware-not-measured"),
        "{:?}",
        report.faults
    );
    // The control: 9.00, which a root measured.
    let accepted = doc(&[
        entry(GROWS, Some(4), None),
        entry(GROWS, Some(3), Some(r#"{"firmware": ["9.00"]}"#)),
    ]);
    assert!(over_both(&accepted).faults.is_empty());
    // And with one root, 9.00 is no measured root's either.
    let (_, newer) = docs();
    let alone = support::report(&accepted, Some(newer), None, &[]);
    assert!(
        alone
            .faults
            .iter()
            .any(|f| f.code == "when-firmware-not-measured"),
        "{:?}",
        alone.faults
    );
}

#[test]
fn an_sdk_bound_that_is_no_gates_threshold_is_refused() {
    let with = |bound: &str| {
        doc(&[
            entry(GATE, Some(2), None),
            entry(
                GATE,
                None,
                Some(&format!(
                    r#"{{"sdk": {{"from": null, "below": "{bound}"}}}}"#
                )),
            ),
        ])
    };
    let report = over_both(&with("0x06000000"));
    let f = report
        .faults
        .iter()
        .find(|f| f.code == "when-sdk-not-a-gate")
        .unwrap_or_else(|| panic!("{:?}", report.faults));
    assert!(
        f.message.contains("its run's gates cut at 0x05000000"),
        "{f:?}"
    );
    // The control: the gate's own threshold.
    let report = over_both(&with("0x05000000"));
    assert!(report.faults.is_empty(), "{:?}", report.faults);
    // A function with no gate on its run has no SDK bound to name.
    let gateless = doc(&[
        entry(GROWS, Some(4), None),
        entry(GROWS, Some(4), Some(r#"{"sdk": {"below": "0x05000000"}}"#)),
    ]);
    let report = over_both(&gateless);
    let f = report
        .faults
        .iter()
        .find(|f| f.code == "when-sdk-not-a-gate")
        .unwrap_or_else(|| panic!("{:?}", report.faults));
    assert!(
        f.message.contains("no gate is measured on its run"),
        "{f:?}"
    );
}

#[test]
fn overlapping_scopes_are_refused() {
    let refused = doc(&[
        entry(GROWS, Some(4), None),
        entry(GROWS, Some(3), Some(r#"{"firmware": ["9.00"]}"#)),
        entry(GROWS, Some(4), Some(r#"{"firmware": ["9.00", "11.00"]}"#)),
    ]);
    assert!(has(&over_both(&refused), "overlapping-scopes"));
    // A firmware and an SDK scope overlap where both cover a version: 9.00 below 0x05000000.
    let crossed = doc(&[
        entry(GATE, Some(2), None),
        entry(GATE, Some(2), Some(r#"{"firmware": ["9.00"]}"#)),
        entry(GATE, None, Some(r#"{"sdk": {"below": "0x05000000"}}"#)),
    ]);
    assert!(has(&over_both(&crossed), "overlapping-scopes"));
    // The control: two scopes with no version in common.
    let accepted = doc(&[
        entry(GROWS, Some(3), Some(r#"{"firmware": ["9.00"]}"#)),
        entry(GROWS, Some(4), Some(r#"{"firmware": ["11.00"]}"#)),
    ]);
    let report = over_both(&accepted);
    assert!(report.faults.is_empty(), "{:?}", report.faults);
}

#[test]
fn two_unscoped_entries_are_refused() {
    let refused = doc(&[entry(GROWS, Some(4), None), entry(GROWS, Some(4), None)]);
    let report = over_both(&refused);
    assert!(has(&report, "unscoped-twice"), "{:?}", report.faults);
    // The control: one unscoped, one scoped.
    let accepted = doc(&[
        entry(GROWS, Some(4), None),
        entry(GROWS, Some(3), Some(r#"{"firmware": ["9.00"]}"#)),
    ]);
    assert!(!has(&over_both(&accepted), "unscoped-twice"));
}

#[test]
fn a_when_over_facts_every_version_agrees_on_is_refused() {
    // sceTinySdkGate is the same code in both builds: its arms differ, and 9.00's arms are 11.00's.
    let refused = doc(&[
        entry(GATE, Some(2), None),
        entry(GATE, Some(2), Some(r#"{"firmware": ["9.00"]}"#)),
    ]);
    let report = over_both(&refused);
    assert!(
        has(&report, "when-over-agreeing-facts"),
        "{:?}",
        report.faults
    );
    // With one root, any firmware variant is over one version, which agrees with itself.
    let (_, newer) = docs();
    let one = doc(&[
        entry(GROWS, Some(4), None),
        entry(GROWS, Some(4), Some(r#"{"firmware": ["11.00"]}"#)),
    ]);
    assert!(support::report(&one, Some(newer), None, &[])
        .faults
        .iter()
        .any(|f| f.code == "when-over-agreeing-facts"));
    // The controls: a firmware whose facts differ (sceTinyGrows at 9.00), and an SDK arm whose facts
    // differ (sceTinySdkGate below 0x05000000).
    let accepted = doc(&[
        entry(GROWS, Some(4), None),
        entry(GROWS, Some(3), Some(r#"{"firmware": ["9.00"]}"#)),
        entry(GATE, Some(2), None),
        entry(GATE, None, Some(r#"{"sdk": {"below": "0x05000000"}}"#)),
    ]);
    let report = over_both(&accepted);
    assert!(report.faults.is_empty(), "{:?}", report.faults);
}

#[test]
fn a_malformed_when_is_refused() {
    for when in [
        r#"{"firmware": []}"#,
        r#"{"firmware": ["latest"]}"#,
        r#"{"sdk": {"from": "0x5000000"}}"#,
        r#"{"sdk": {"from": "0x05000000", "below": "0x05000000"}}"#,
        r#"{"sdk": {}}"#,
        r#"{"platform": "ps4"}"#,
    ] {
        let d = doc(&[entry(GATE, Some(2), None), entry(GATE, None, Some(when))]);
        assert_eq!(vec!["bad-when"], codes(&over_both(&d).faults), "{when}");
    }
}

// --- the SDK arms: a variant per arm, and the unscoped entry pending on the other arm --------------

/// The newer build's document with sceTinySdkGate's lower arm given a floor of `floor`: a planted
/// arm fact, since tiny.c's lower arm reads no argument.
fn with_lower_floor(floor: u64) -> Value {
    let (_, newer) = docs();
    let mut doc = newer.clone();
    let arms = doc["functions"][atlas_shared::nid(GATE)]["sdk_gates"]["arms"]
        .as_array_mut()
        .expect("arms");
    assert_eq!(Some("0x05000000"), arms[0]["sdk"]["below"].as_str());
    arms[0]["floor"] = Value::from(floor);
    doc
}

#[test]
fn each_sdk_arm_holds_the_entry_that_covers_it() {
    let planted = with_lower_floor(3);
    let check = |names: &Map<String, Value>| {
        scopes::report_versions(
            names,
            Some(&planted),
            None,
            &[],
            &[],
            headers(),
            &NotAssessed,
        )
    };
    // The unscoped entry fits the declared arm (floor 2) and not the lower one (floor 3): pending.
    let unscoped = doc(&[entry(GATE, Some(2), None)]);
    let report = check(&unscoped);
    assert!(report.faults.is_empty(), "{:?}", report.faults);
    assert!(
        report
            .differs
            .iter()
            .any(|d| d.code == "differs-in-older-version"
                && d.message
                    .starts_with("firmware 11.00, sdk below 0x05000000: ")),
        "{:?}",
        report.differs
    );
    // A variant for the lower arm is held to it: refused with 2, accepted with 3.
    let refused = doc(&[
        entry(GATE, Some(2), None),
        entry(GATE, Some(2), Some(r#"{"sdk": {"below": "0x05000000"}}"#)),
    ]);
    let report = check(&refused);
    assert!(
        report.faults.iter().any(|f| f
            .message
            .starts_with("firmware 11.00, sdk below 0x05000000: ")),
        "{:?}",
        report.faults
    );
    let accepted = doc(&[
        entry(GATE, Some(2), None),
        entry(GATE, Some(3), Some(r#"{"sdk": {"below": "0x05000000"}}"#)),
    ]);
    let report = check(&accepted);
    assert!(report.faults.is_empty(), "{:?}", report.faults);
    assert!(report.differs.is_empty(), "{:?}", report.differs);
}

// --- AC3: today's files pass unchanged --------------------------------------------------------------

/// `doc` as a second, synthetic root at 9.00: the reference's facts, its image said to be 9.00.
fn as_older(doc: &Value) -> Value {
    let mut d = doc.clone();
    d["image"]["firmware"] = Value::from("9.00");
    d
}

/// What is wrong with `text`, a names file, over `measured` and over it again as a second root at
/// 9.00: it does not come back byte for byte, or a fault is reported over one root or two, or the
/// two disagree in what differs.
fn not_unchanged(text: &str, measured: &Value) -> Vec<String> {
    let mut wrong = Vec::new();
    let (names_doc, comments) = names::read_commented(text).expect("reads");
    // Byte for byte: the reader and the writer with the two new keys give the file back.
    if text != names::write_commented(&names_doc, &names::preamble(text), &comments) {
        wrong.push("not written back byte for byte".to_string());
    }
    let one = support::report(&names_doc, Some(measured), None, &[]);
    wrong.extend(
        one.faults
            .iter()
            .map(|f| format!("one root: {} {}", f.at, f.code)),
    );
    let two = scopes::report_versions(
        &names_doc,
        Some(measured),
        None,
        &[],
        &[("9.00".into(), as_older(measured))],
        headers(),
        &NotAssessed,
    );
    wrong.extend(
        two.faults
            .iter()
            .map(|f| format!("two roots: {} {}", f.at, f.code)),
    );
    if one.differs != two.differs {
        wrong.push("one root and two differ in what differs".to_string());
    }
    wrong
}

/// A rule over orbdata's HEAD (decision-22): every names file whose library has a measured file
/// passes unchanged against one root and two.
#[test]
fn todays_names_files_pass_unchanged_against_one_root_and_two() {
    let paths: Vec<String> = atlas_testkit::reference::listed("names")
        .into_iter()
        .filter(|p| p.ends_with(".yaml"))
        .collect();
    let mut seen = 0;
    for (path, text) in atlas_testkit::reference::texts(&paths) {
        let library = path.trim_start_matches("names/").trim_end_matches(".yaml");
        let Some(measured) = atlas_testkit::reference::file(&format!("measured/{library}.json"))
        else {
            continue;
        };
        let measured: Value = serde_json::from_slice(&measured).expect("JSON");
        seen += 1;
        assert_eq!(
            not_unchanged(&text, &measured),
            Vec::<String>::new(),
            "{path}"
        );
    }
    assert!(seen > 0, "no names file of a measured library");
}

/// The controls, over the test names document and the measurement written for it (atlas-testkit's
/// synthetic libSceIme): it passes; a when in it over the one root is refused; and a file the
/// writer would write otherwise is named.
#[test]
fn control_a_when_over_one_root_and_a_file_not_written_back_are_refused() {
    let text = std::fs::read_to_string(atlas_testkit::synthetic("libSceIme.names.yaml"))
        .expect("the test names document");
    let path = atlas_testkit::synthetic("libSceIme.measured.json");
    let measured: Value =
        serde_json::from_str(&std::fs::read_to_string(&path).expect("read")).expect("JSON");
    assert_eq!(not_unchanged(&text, &measured), Vec::<String>::new());
    let (names_doc, _) = names::read_commented(&text).expect("reads");
    let mut scoped = names_doc.clone();
    let mut variant = scoped["functions"][0].clone();
    variant["when"] = serde_json::json!({"firmware": ["11.00"]});
    scoped["functions"]
        .as_array_mut()
        .expect("functions")
        .push(variant);
    assert!(support::report(&scoped, Some(&measured), None, &[])
        .faults
        .iter()
        .any(|f| f.code == "when-over-agreeing-facts"));
    let unwritten = text.replacen("\n\nfunctions:", "\nfunctions:", 1);
    assert_ne!(unwritten, text, "the plant took");
    assert_eq!(
        not_unchanged(&unwritten, &measured),
        ["not written back byte for byte"]
    );
}

// --- AC2: PS5's from: "ps4" ---------------------------------------------------------------------------

/// A PS5 entry for sceTinyGrows, with `from` if given and nothing else of its own but a note.
fn ps5_entry(from: Option<&str>) -> String {
    let mut t = format!("- function: \"{GROWS}\"\n");
    if let Some(f) = from {
        t.push_str(&format!("  from: \"{f}\"\n"));
    }
    t.push_str("  note: \"the PS5 entry\"\n");
    t
}

#[test]
fn from_ps4_is_held_to_the_ps5_measurement() {
    let (older, newer) = docs();
    let ps5 = doc(&[ps5_entry(Some("ps4"))]);
    // Accepted: the PS4 entry's four parameters fit the PS5 build's floor of 4.
    let ps4 = doc(&[entry(GROWS, Some(4), None)]);
    let report = scopes::report_ps5(&ps5, &ps4, newer, newer, &[], headers(), &NotAssessed);
    assert!(report.faults.is_empty(), "{:?}", report.faults);
    // Refused: the PS4 entry has three, for a PS4 build of 3, and the PS5 build reads four.
    let ps4 = doc(&[entry(GROWS, Some(3), None)]);
    let report = scopes::report_ps5(&ps5, &ps4, older, newer, &[], headers(), &NotAssessed);
    let f = report
        .faults
        .iter()
        .find(|f| f.at.starts_with(&format!("functions.{GROWS}")))
        .unwrap_or_else(|| panic!("{:?}", report.faults));
    assert!(
        f.message.contains("ps4 9.00 measures arity floor 3")
            && f.message.contains("ps5 11.00 measures arity floor 4"),
        "{f:?}"
    );
}

#[test]
fn a_ps5_entry_without_from_inherits_nothing() {
    let (_, newer) = docs();
    let ps4 = doc(&[entry(GROWS, Some(4), None)]);
    let ps5 = doc(&[ps5_entry(None)]);
    let (filled, faults, inherited) = scopes::inherit(&ps5, &ps4);
    assert!(faults.is_empty() && inherited.is_empty());
    assert!(filled["functions"][0].get("params").is_none());
    let report = scopes::report_ps5(&ps5, &ps4, newer, newer, &[], headers(), &NotAssessed);
    assert!(has(&report, "missing-returns"), "{:?}", report.faults);
    // The control: with from, the same entry takes the PS4 entry's return type and parameters.
    let (filled, _, inherited) = scopes::inherit(&doc(&[ps5_entry(Some("ps4"))]), &ps4);
    assert_eq!(1, inherited.len());
    assert_eq!(
        4,
        filled["functions"][0]["params"]
            .as_array()
            .expect("params")
            .len()
    );
    assert_eq!("the PS5 entry", filled["functions"][0]["note"]);
}

#[test]
fn a_from_that_is_not_ps4_or_names_nothing_or_sits_in_a_ps4_file_is_refused() {
    let (_, newer) = docs();
    let ps4 = doc(&[entry(GROWS, Some(4), None)]);
    let report = scopes::report_ps5(
        &doc(&[ps5_entry(Some("ps5"))]),
        &ps4,
        newer,
        newer,
        &[],
        headers(),
        &NotAssessed,
    );
    assert!(has(&report, "bad-from"), "{:?}", report.faults);
    let empty = doc(&[]);
    let report = scopes::report_ps5(
        &doc(&[ps5_entry(Some("ps4"))]),
        &empty,
        newer,
        newer,
        &[],
        headers(),
        &NotAssessed,
    );
    assert!(has(&report, "from-nothing"), "{:?}", report.faults);
    // A PS4 file has no PS4 entry to take from: its from names the other platform (ATL-66.7).
    let report = support::report(&doc(&[taken(Some("ps4"))]), Some(newer), None, &[]);
    assert!(has(&report, "bad-from"), "{:?}", report.faults);
    // The control: the PS4 file without it.
    let report = support::report(&ps4, Some(newer), None, &[]);
    assert!(report.faults.is_empty(), "{:?}", report.faults);
}

/// sceTinyGrows' PS4 entry of four parameters, with `from` if given (ATL-66.7: an entry taken
/// from the other platform records it, its content its own).
fn taken(from: Option<&str>) -> String {
    let mut text = entry(GROWS, Some(4), None);
    if let Some(f) = from {
        text.insert_str(
            text.find('\n').expect("a line") + 1,
            &format!("  from: \"{f}\"\n"),
        );
    }
    text
}

#[test]
fn a_ps4_entry_taken_from_ps5_records_it_and_is_held_to_ps4_s_measurement() {
    let (_, newer) = docs();
    // ATL-66.7: from: "ps5" in a PS4 file is the record of a take, refused by nothing.
    let report = support::report(&doc(&[taken(Some("ps5"))]), Some(newer), None, &[]);
    assert!(report.faults.is_empty(), "{:?}", report.faults);
    // Control: a platform that is none, and the file's own, are refused.
    for from in ["ps3", "ps4"] {
        let report = support::report(&doc(&[taken(Some(from))]), Some(newer), None, &[]);
        assert!(has(&report, "bad-from"), "{from}: {:?}", report.faults);
    }
}

#[test]
fn a_ps5_entry_taken_from_ps4_whole_passes_the_ps5_check_with_no_ps4_file() {
    let (_, newer) = docs();
    let mut ps5 = newer.clone();
    ps5["image"]["platform"] = "ps5".into();
    // ATL-66.7: a take writes the entry whole, so a PS5 session's check, which reads no PS4 file,
    // holds it as it is.
    let report = support::report(&doc(&[taken(Some("ps4"))]), Some(&ps5), None, &[]);
    assert!(report.faults.is_empty(), "{:?}", report.faults);
    // Control: from naming PS5 itself is refused there.
    let report = support::report(&doc(&[taken(Some("ps5"))]), Some(&ps5), None, &[]);
    assert!(has(&report, "bad-from"), "{:?}", report.faults);
}
