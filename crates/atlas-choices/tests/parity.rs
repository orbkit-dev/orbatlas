// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-5.6's first criterion, held since decision-22 as rules over orbdata's HEAD, never as a
//! recording of its verdicts: every names file there is consistent as `check` checks it, and its
//! writer gives every one back byte for byte. Each library is checked as `atlas-cli check
//! names/<lib>.yaml measured/ps4/<lib>/` checks it: with the console's run beside it
//! (measured/ps4/hardware/<lib>.json) and every caller corpus (measured/ps4/callers/<id>/<lib>/), over
//! the pinned FreeBSD trees, a see_also and a carry held to them where a file has one. Each rule has
//! a control: a planted broken copy fails it. The verdicts on one file (what it waits for, which
//! code a planted fault gives) are held over the test names document and the measurement written
//! for it (atlas-testkit's synthetic libSceIme), never over a file of the reference.
//!
//! What ps4-abi also prints for an entry marked ready, `ready-but-missing`, is the progress
//! checklist's (names::Readiness), which lives above this crate: never a fault, and not held here.

mod support;

use std::collections::BTreeSet;

use atlas_choices::names::{self, NotAssessed, Report};
use atlas_choices::{carry, see_also};
use serde_json::{json, Map, Value};

/// One library's inputs, as `check` reads them beside its measured file.
#[derive(Clone)]
struct Inputs {
    library: String,
    names: Map<String, Value>,
    measured: Option<Value>,
    hardware: Option<Value>,
    corpora: Vec<Value>,
}

/// `library`'s inputs at orbdata's HEAD: its names file, and beside it what HEAD holds of its
/// measured file, its console's run and its corpora.
fn at_head(library: &str) -> Inputs {
    let names = names::read(&atlas_testkit::reference::text(&format!(
        "names/{library}.yaml"
    )))
    .unwrap_or_else(|e| panic!("{library}: {e}"));
    let json = |path: &str| {
        atlas_testkit::reference::file(path)
            .map(|b| serde_json::from_slice::<Value>(&b).unwrap_or_else(|e| panic!("{path}: {e}")))
    };
    // names/<lib>.yaml is PS4's, names/<p>/<lib>.yaml another platform's; measured/ holds every
    // platform's root, PS4's too (decision-26).
    let (platform, lib) = library.split_once('/').unwrap_or(("ps4", library));
    let root = atlas_testkit::reference::root()
        .join("measured")
        .join(platform);
    let measured = atlas_format::layout::has_library(&root, lib).then(|| {
        atlas_format::layout::read(&root, lib).unwrap_or_else(|e| panic!("{library}: {e}"))
    });
    let hardware = json(&format!("measured/{platform}/hardware/{lib}.json"));
    // Every measured/<p>/callers/<id>/<lib>/, in corpus order (ps4-abi's corpora_beside).
    let corpora = atlas_format::layout::corpora_of(&root, lib)
        .iter()
        .map(|id| {
            atlas_format::layout::read_corpus(&atlas_format::layout::corpus_dir(&root, id, lib))
                .expect("a corpus")
        })
        .collect();
    Inputs {
        library: library.into(),
        names,
        measured,
        hardware,
        corpora,
    }
}

/// The test names document over the measurement written for it, with no run and no corpus beside.
fn synthetic() -> Inputs {
    let text = std::fs::read_to_string(atlas_testkit::synthetic("libSceIme.names.yaml"))
        .expect("the test names document");
    let path = atlas_testkit::synthetic("libSceIme.measured.json");
    let measured =
        serde_json::from_str(&std::fs::read_to_string(&path).expect("read")).expect("JSON");
    Inputs {
        library: "libSceIme".into(),
        names: names::read(&text).expect("reads"),
        measured: Some(measured),
        hardware: None,
        corpora: Vec::new(),
    }
}

fn report(i: &Inputs) -> Report {
    names::report_all(
        &i.names,
        i.measured.as_ref(),
        i.hardware.as_ref(),
        &i.corpora,
        support::headers(),
        &NotAssessed,
    )
}

fn codes(r: &Report) -> BTreeSet<(String, &'static str)> {
    r.faults.iter().map(|f| (f.at.clone(), f.code)).collect()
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

/// Everything `check` finds wrong in `i`: each fault and each difference, and each fault of its
/// see_also and its carry where it has one, as `library: at code`.
fn wrong(i: &Inputs, docs: &atlas_external::freebsd_doc::Docs) -> Vec<String> {
    let l = &i.library;
    let r = report(i);
    let mut out: Vec<String> = r
        .faults
        .iter()
        .map(|f| format!("{l}: {} {}", f.at, f.code))
        .collect();
    out.extend(r.differs.iter().map(|d| format!("{l}: differs {d:?}")));
    if see_also::has_see_also(&i.names) {
        let declared = functions(&i.names);
        let found = see_also::see_also_faults(&i.names, &|n| declared.contains(n), docs);
        out.extend(found.iter().map(|f| format!("{l}: {} {}", f.at, f.code)));
    }
    if carry::has_carry(&i.names) {
        let measured = i.measured.clone().unwrap_or(Value::Null);
        let known = support::known_names(l, &measured);
        let found = carry::faults(
            &i.names,
            &measured,
            &|n| known.get(n).map(|k| k.name.clone()),
            docs,
        );
        out.extend(found.iter().map(|f| format!("{l}: {} {}", f.at, f.code)));
    }
    out
}

/// The libraries orbdata's HEAD has a names file of.
fn libraries_at_head() -> Vec<String> {
    let listed: Vec<String> = atlas_testkit::reference::listed("names")
        .into_iter()
        .filter_map(|p| {
            p.strip_prefix("names/")
                .and_then(|p| p.strip_suffix(".yaml"))
                .map(str::to_string)
        })
        .collect();
    assert!(!listed.is_empty(), "names/ holds no file");
    listed
}

/// A rule over orbdata's HEAD (decision-22): every names file is consistent with what is measured
/// beside it, its corpora and its console's run, its see_also and its carry with the pinned trees:
/// no fault and nothing differs. The control, a planted broken copy: one file of HEAD's with a
/// schema no reader reads, and the test names document with a misspelled function, are refused.
#[test]
fn every_names_file_at_head_is_consistent() {
    let docs = docs();
    let all: Vec<Inputs> = libraries_at_head().iter().map(|l| at_head(l)).collect();
    let found: Vec<String> = all.iter().flat_map(|i| wrong(i, &docs)).collect();
    assert_eq!(found, Vec::<String>::new());

    let mut planted = all[0].clone();
    planted
        .names
        .insert("schema".into(), json!("ps4-abi-names/0"));
    let found = wrong(&planted, &docs);
    assert!(
        found
            .iter()
            .any(|w| w.ends_with("schema bad-schema-version")),
        "{found:?}"
    );
    let mut misspelled = synthetic();
    assert_eq!(wrong(&misspelled, &docs), Vec::<String>::new());
    misspelled.names["functions"][0]["function"] = json!("sceimeparaminit");
    assert!(!wrong(&misspelled, &docs).is_empty());
}

/// What `check` waits for over the test names document: with no ceiling measured, each fixed list
/// rests on floors alone (ps4-abi ABI-97, option D), and waits for the three ceilings; sceImeClose
/// names no parameter and waits for nothing. Nothing is a fault.
#[test]
fn the_test_names_document_waits_for_exactly_its_ceilings() {
    let r = report(&synthetic());
    assert_eq!(Vec::<names::Fault>::new(), r.faults);
    let pending: BTreeSet<(String, &str)> =
        r.pending.iter().map(|p| (p.at.clone(), p.code)).collect();
    let mut expected = BTreeSet::new();
    for function in ["sceImeParamInit", "sceImeOpen", "sceImeGetPanelSize"] {
        for code in ["no-arity-ceiling", "no-float-ceiling", "no-stack-ceiling"] {
            expected.insert((format!("functions.{function}.params"), code));
        }
    }
    assert_eq!(expected, pending);
}

/// The controls: a fault planted in each input the check reads is reported with its code, in the
/// file, in the measurement and in a corpus; a ready entry that contradicts is its own fault. (One in
/// the console's run is hardware.rs's.)
#[test]
fn a_planted_fault_in_each_input_is_reported_with_its_code() {
    let has = |r: &Report, code: &str, at: &str| {
        codes(r)
            .iter()
            .any(|(a, c)| *c == code && a.starts_with(at))
    };
    // The file: a misspelled name hashes to no measured NID, and a wrong schema stops the check.
    let mut i = synthetic();
    let entry = &mut i.names["functions"][0];
    let misspelled = entry["function"].as_str().expect("a name").to_lowercase();
    entry["function"] = json!(misspelled);
    assert!(
        has(&report(&i), "not-measured", "functions"),
        "{:?}",
        report(&i).faults
    );
    let mut i = synthetic();
    i.names.insert("schema".into(), json!("ps4-abi-names/0"));
    assert!(has(&report(&i), "bad-schema-version", "schema"));
    // The measurement: another library's file.
    let mut i = synthetic();
    i.measured.as_mut().expect("measured")["library"] = json!("libSceNothing");
    assert!(has(&report(&i), "wrong-library", "library"));
    // A corpus measured against another image of the callee; the control, one measured against
    // this image, is no fault.
    let corpus = |sha: &str| {
        json!({"library": "libSceIme", "corpus": {"id": "some-corpus"},
               "callee": {"image_sha256": sha}, "functions": {}})
    };
    let mut i = synthetic();
    let sha = i.measured.as_ref().expect("measured")["image"]["sha256"]
        .as_str()
        .expect("a sha256")
        .to_string();
    i.corpora = vec![corpus(&sha)];
    assert!(
        !has(&report(&i), "corpus-contradicts-measured", "callers/"),
        "{:?}",
        report(&i).faults
    );
    i.corpora = vec![corpus(&"0".repeat(64))];
    assert!(
        has(&report(&i), "corpus-contradicts-measured", "callers/"),
        "{:?}",
        report(&i).faults
    );
    // A ready entry that contradicts: marked ready with a planted fault in it.
    let mut i = synthetic();
    let entry = &mut i.names["functions"][0];
    entry["ready"] = json!(true);
    entry["returns"] = json!("SceNothingDeclared");
    assert!(
        has(&report(&i), "ready-with-a-contradiction", "functions."),
        "{:?}",
        report(&i).faults
    );
}

/// A see_also and a carry are held to the pinned trees when a file has one: the control for the
/// rule's holding them above. A page no tree has, and a function no header declares, are refused.
/// The entry is written here: libkernel's sceKernelUnlink, a parameter from syscalls.master.
#[test]
fn a_see_also_and_a_carry_are_checked_when_a_file_has_them() {
    let docs = docs();
    let doc = json!({"schema": names::SCHEMA, "library": "libkernel", "structures": [],
        "functions": [{"function": "sceKernelUnlink", "returns": "int",
            "params": [{"name": "path", "type": "char *", "sources": [{"for": ["name", "type"],
                "kind": "freebsd", "commit": "5ed7eb0d97ba", "at": "sys/kern/syscalls.master:78"}]}],
            "sources": [{"for": ["returns"], "kind": "freebsd", "commit": "5ed7eb0d97ba",
                "at": "sys/kern/syscalls.master:78"}],
            "see_also": ["unlink(2)", "nosuchpage(2)"], "freebsd_page": "nosuchpage(2)"}]});
    let names_doc = doc.as_object().expect("an object").clone();
    assert!(see_also::has_see_also(&names_doc) && carry::has_carry(&names_doc));
    let declared: BTreeSet<&str> = BTreeSet::new();
    let found: Vec<(String, &str)> =
        see_also::see_also_faults(&names_doc, &|n| declared.contains(n), &docs)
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
    let found: Vec<&str> = carry::faults(&names_doc, &json!({"functions": {}}), &|_| None, &docs)
        .into_iter()
        .map(|f| f.code)
        .collect();
    assert_eq!(vec!["freebsd-page-not-pinned"], found);
}

/// A rule over orbdata's HEAD: the writer gives every names file back byte for byte, comments
/// included; the control, the test names document with its lines spaced otherwise, is not its
/// writer's output.
#[test]
fn the_writer_gives_every_committed_file_back_byte_for_byte() {
    let paths: Vec<String> = libraries_at_head()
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
    }
    let text = std::fs::read_to_string(atlas_testkit::synthetic("libSceIme.names.yaml"))
        .expect("the test names document");
    let spaced = text.replacen("\nfunctions:\n", "\nfunctions:\n\n", 1);
    assert_ne!(spaced, text, "the control changes the text");
    let (doc, comments) = names::read_commented(&spaced).expect("still reads");
    assert_ne!(
        spaced,
        names::write_commented(&doc, &names::preamble(&spaced), &comments),
        "a file not in the writer's form is not its output"
    );
}
