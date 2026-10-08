// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-5.6's first criterion: `ps4-abi check`'s verdicts on ps4-abi's committed names/ and
//! measured/ at b2e04c4 are this crate's, and its writer gives every committed names file back byte
//! for byte. Each library is checked as `ps4-abi check names/<lib>.yaml measured/<lib>.json` checks
//! it: with the console's run beside it (measured/hardware/<lib>.json) and every caller corpus
//! (measured/callers/<id>/<lib>.json), over the pinned FreeBSD trees. Today no file has a fault; each
//! check has a control that plants one and requires its code.
//!
//! What ps4-abi also prints for an entry marked ready, `ready-but-missing`, is the progress
//! checklist's (names::Readiness), which lives above this crate: never a fault, and not held here.

mod support;

use std::collections::BTreeSet;

use atlas_choices::names::{self, NotAssessed, Report};
use atlas_choices::{carry, see_also};
use serde_json::{json, Map, Value};

/// The libraries ps4-abi's names/ names at b2e04c4.
const LIBRARIES: &[&str] = &["libSceIme", "libSceRandom", "libkernel"];

/// What `ps4-abi check` (b2e04c4, measuring digest 559afa7d) printed pending for each file, as
/// (at, code): the bounds a fixed parameter list waits for. Every file was consistent: no fault.
/// ps4-abi also had libkernel's sceKernelRename wait for a float ceiling; since ATL-54 its arity chosen with
/// two sourced pointer parameters settles it (orbatlas decision-15), and nothing of libkernel waits.
const PENDING: &[(&str, &str, &str)] = &[
    (
        "libSceIme",
        "functions.sceImeOpen.params",
        "no-arity-ceiling",
    ),
    (
        "libSceIme",
        "functions.sceImeOpen.params",
        "no-float-ceiling",
    ),
    (
        "libSceIme",
        "functions.sceImeOpen.params",
        "no-stack-ceiling",
    ),
    (
        "libSceIme",
        "functions.sceImeGetPanelSize.params",
        "no-arity-ceiling",
    ),
    (
        "libSceIme",
        "functions.sceImeGetPanelSize.params",
        "no-float-ceiling",
    ),
    (
        "libSceIme",
        "functions.sceImeGetPanelSize.params",
        "no-stack-ceiling",
    ),
];

/// One library's inputs, as `ps4-abi check` reads them beside its measured file.
struct Inputs {
    names: Map<String, Value>,
    measured: Value,
    hardware: Option<Value>,
    corpora: Vec<Value>,
}

fn inputs(library: &str) -> Inputs {
    let names = names::read(&atlas_testkit::reference::text(&format!(
        "names/{library}.yaml"
    )))
    .unwrap_or_else(|e| panic!("{library}: {e}"));
    let measured = atlas_testkit::reference::json(&format!("measured/{library}.json"));
    let hardware_path = format!("measured/hardware/{library}.json");
    let hardware = atlas_testkit::reference::listed("measured/hardware")
        .contains(&hardware_path)
        .then(|| atlas_testkit::reference::json(&hardware_path));
    // Every measured/callers/<id>/<lib>.json, in path order (ps4-abi's corpora_beside).
    let mut paths: Vec<String> = atlas_testkit::reference::listed("measured/callers")
        .into_iter()
        .filter(|p| p.ends_with(&format!("/{library}.json")))
        .collect();
    paths.sort();
    let corpora = atlas_testkit::reference::texts(&paths)
        .into_values()
        .map(|t| serde_json::from_str(&t).expect("a corpus"))
        .collect();
    Inputs {
        names,
        measured,
        hardware,
        corpora,
    }
}

fn report(i: &Inputs) -> Report {
    names::report_all(
        &i.names,
        Some(&i.measured),
        i.hardware.as_ref(),
        &i.corpora,
        support::headers(),
        &NotAssessed,
    )
}

fn codes(r: &Report) -> BTreeSet<(String, &'static str)> {
    r.faults.iter().map(|f| (f.at.clone(), f.code)).collect()
}

/// Every committed file is consistent, and waits for exactly the bounds ps4-abi said. A file with
/// a see_also or a carry (libkernel since orbdata 45e6505, which ps4-abi's names/ had none of) has
/// them held to the pinned trees as `check` holds them, and none is a fault.
#[test]
fn every_committed_names_file_has_ps4_abis_verdict() {
    let listed: BTreeSet<String> = atlas_testkit::reference::listed("names")
        .into_iter()
        .filter(|p| p.ends_with(".yaml"))
        .collect();
    let want: BTreeSet<String> = LIBRARIES
        .iter()
        .map(|l| format!("names/{l}.yaml"))
        .collect();
    assert_eq!(
        want,
        listed,
        "names/ at {}",
        atlas_testkit::reference::commit()
    );
    for library in LIBRARIES {
        let i = inputs(library);
        assert!(!i.corpora.is_empty(), "{library}: its corpora");
        let r = report(&i);
        assert_eq!(Vec::<names::Fault>::new(), r.faults, "{library}");
        let pending: BTreeSet<(String, &str)> =
            r.pending.iter().map(|p| (p.at.clone(), p.code)).collect();
        let expected: BTreeSet<(String, &str)> = PENDING
            .iter()
            .filter(|(l, _, _)| l == library)
            .map(|(_, at, code)| (at.to_string(), *code))
            .collect();
        assert_eq!(expected, pending, "{library}");
        assert!(r.differs.is_empty(), "{library}: {:?}", r.differs);
        let docs = docs();
        if see_also::has_see_also(&i.names) {
            let declared = functions(&i.names);
            let found = see_also::see_also_faults(&i.names, &|n| declared.contains(n), &docs);
            assert_eq!(Vec::<names::Fault>::new(), found, "{library}: its see_also");
        }
        if carry::has_carry(&i.names) {
            let known = support::known_names(library, &i.measured);
            let found = carry::faults(
                &i.names,
                &i.measured,
                &|n| known.get(n).map(|k| k.name.clone()),
                &docs,
            );
            assert_eq!(Vec::<names::Fault>::new(), found, "{library}: its carry");
        }
    }
    assert!(
        inputs("libkernel").hardware.is_some(),
        "libkernel's console run"
    );
}

/// The controls: a fault planted in each input the check reads is reported with its code, in the
/// file, in the measurement, in a corpus and in the console's run.
#[test]
fn a_planted_fault_in_each_input_is_reported_with_its_code() {
    let has = |r: &Report, code: &str, at: &str| {
        codes(r)
            .iter()
            .any(|(a, c)| *c == code && a.starts_with(at))
    };
    // The file: a misspelled name hashes to no measured NID, and a wrong schema stops the check.
    let mut i = inputs("libSceIme");
    let entry = &mut i.names["functions"][0];
    let misspelled = entry["function"].as_str().expect("a name").to_lowercase();
    entry["function"] = json!(misspelled);
    assert!(
        has(&report(&i), "not-measured", "functions"),
        "{:?}",
        report(&i).faults
    );
    let mut i = inputs("libSceIme");
    i.names.insert("schema".into(), json!("ps4-abi-names/0"));
    assert!(has(&report(&i), "bad-schema-version", "schema"));
    // The measurement: another library's file.
    let mut i = inputs("libSceRandom");
    i.measured["library"] = json!("libSceNothing");
    assert!(has(&report(&i), "wrong-library", "library"));
    // A corpus measured against another image of the callee.
    let mut i = inputs("libSceIme");
    i.corpora[0]["callee"]["image_sha256"] = json!("0".repeat(64));
    assert!(
        has(&report(&i), "corpus-contradicts-measured", "callers/"),
        "{:?}",
        report(&i).faults
    );
    // The console's run: a structure it sized smaller than the image was seen writing.
    let mut i = inputs("libkernel");
    let hardware = i.hardware.as_mut().expect("libkernel's console run");
    let key = hardware["structures"]
        .as_object()
        .and_then(|s| {
            s.iter()
                .find(|(k, v)| {
                    v["size"]["bytes"].is_u64()
                        && i.measured["structures"][k.as_str()]["write_extent"]["bytes"].is_u64()
                })
                .map(|(k, _)| k.clone())
        })
        .expect("a structure both measured");
    hardware["structures"][&key]["size"]["bytes"] = json!(1);
    assert!(
        has(&report(&i), "hardware-contradicts-measured", "measured."),
        "{:?}",
        report(&i).faults
    );
    // A ready entry that contradicts: marked ready with a planted fault in it.
    let mut i = inputs("libSceRandom");
    let entry = i.names["functions"]
        .as_array_mut()
        .expect("functions")
        .iter_mut()
        .find(|f| f.get("ready").is_some())
        .expect("an entry marked ready");
    entry["returns"] = json!("SceNothingDeclared");
    assert!(
        has(&report(&i), "ready-with-a-contradiction", "functions."),
        "{:?}",
        report(&i).faults
    );
}

/// The pinned FreeBSD trees' pages, read as they are (`docs.live`), as `check` holds a carry to them.
fn docs() -> atlas_external::freebsd_doc::Docs {
    let trees = atlas_testkit::pins::trees::<atlas_external::Tree>();
    let descriptions = atlas_external::freebsd_doc::pinned_descriptions(&trees).expect("described");
    let mut docs = atlas_external::freebsd_doc::Docs::of(
        &trees,
        &descriptions,
        std::path::Path::new("the pinned trees"),
    )
    .expect("the pinned trees");
    docs.live = true;
    docs
}

/// The functions `names` names: what a see_also may name in section 3 beside a FreeBSD page.
fn functions(names: &Map<String, Value>) -> BTreeSet<String> {
    names["functions"]
        .as_array()
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .filter_map(|f| f["function"].as_str().map(str::to_string))
        .collect()
}

/// A see_also and a carry are held to the pinned trees when a file has one: the control for the
/// committed files' having no fault in theirs above. A page no tree has, and a function no header
/// declares, are refused.
#[test]
fn a_see_also_and_a_carry_are_checked_when_a_file_has_them() {
    let docs = docs();
    let mut i = inputs("libkernel");
    let entry = i.names["functions"]
        .as_array_mut()
        .expect("functions")
        .iter_mut()
        .find(|f| f["function"] == "sceKernelUnlink")
        .expect("sceKernelUnlink");
    entry["see_also"] = json!(["unlink(2)", "nosuchpage(2)"]);
    entry["freebsd_page"] = json!("nosuchpage(2)");
    assert!(see_also::has_see_also(&i.names) && carry::has_carry(&i.names));
    let declared: BTreeSet<&str> = BTreeSet::new();
    let found: Vec<(String, &str)> =
        see_also::see_also_faults(&i.names, &|n| declared.contains(n), &docs)
            .into_iter()
            .map(|f| (f.at, f.code))
            .collect();
    assert_eq!(
        vec![(
            "functions.sceKernelUnlink.see_also[1]".to_string(),
            "bad-see-also"
        )],
        found
    );
    let known = support::known_names("libkernel", &i.measured);
    let found: Vec<&str> = carry::faults(
        &i.names,
        &i.measured,
        &|n| known.get(n).map(|k| k.name.clone()),
        &docs,
    )
    .into_iter()
    .map(|f| f.code)
    .collect();
    assert_eq!(vec!["freebsd-page-not-pinned"], found);
}

/// The writer gives every committed names file back byte for byte, comments included; the control,
/// a file whose lines a person spaced otherwise, is not its writer's output.
#[test]
fn the_writer_gives_every_committed_file_back_byte_for_byte() {
    let paths: Vec<String> = LIBRARIES
        .iter()
        .map(|l| format!("names/{l}.yaml"))
        .collect();
    for (path, text) in atlas_testkit::reference::texts(&paths) {
        let (doc, comments) = names::read_commented(&text).unwrap_or_else(|e| panic!("{path}{e}"));
        assert_eq!(
            text,
            names::write_commented(&doc, &names::preamble(&text), &comments),
            "{path}"
        );
        assert_eq!(text, names::write(&doc, &names::preamble(&text)), "{path}");
        let spaced = text.replacen("\nfunctions:\n", "\nfunctions:\n\n", 1);
        assert_ne!(spaced, text, "{path}: the control changes the text");
        let (doc, comments) = names::read_commented(&spaced).expect("still reads");
        assert_ne!(
            spaced,
            names::write_commented(&doc, &names::preamble(&spaced), &comments),
            "{path}: a file not in the writer's form is not its output"
        );
    }
}
