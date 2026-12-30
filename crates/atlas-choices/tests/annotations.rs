// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi decision-38, ABI-153: annotations/<platform>/<firmware>/<library>.yaml, read, written and
//! checked. Every refusal is planted in a file the check otherwise accepts, which is its control.
//! The label rules are ps4-abi ABI-76's, moved here from names/.

use std::sync::OnceLock;

mod support;

use atlas_choices::annotations::{self, check, read, write, Register, Storage};
use atlas_choices::stepped;
use serde_json::{json, Map, Value};

/// The measurement of libSceIme written by hand for the tests (atlas-testkit's
/// synthetic/libSceIme.measured.json, decision-22: no file of the reference data is read here).
fn measured() -> Value {
    let path = atlas_testkit::synthetic("libSceIme.measured.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).expect("JSON")
}

/// An address in libSceIme's image that no export has.
const UNEXPORTED: &str = "0x7ab0";

fn source(parts: &[&str]) -> Value {
    json!({"for": parts, "kind": "reading", "image": "libSceIme.sprx", "at": "0x7ab0"})
}

/// A file the check accepts: one unexported function, a stack local and a register local.
fn good() -> Map<String, Value> {
    let m = measured();
    let mut doc = annotations::empty(
        "libSceIme",
        m["image"]["source_path"].as_str().expect("a path"),
        m["image"]["sha256"].as_str().expect("a sha256"),
    );
    doc.insert(
        "functions".into(),
        json!([{"address": UNEXPORTED, "name": "ime_helper", "sources": [source(&["name"])]}]),
    );
    doc.insert(
        "locals".into(),
        json!([
            {"function": UNEXPORTED, "stack": "-0x40", "name": "session", "type": "void *",
             "sources": [source(&["name", "type"])]},
            {"function": UNEXPORTED, "register": "RAX", "at": "0x7ac3", "name": "rc",
             "sources": [source(&["name"])]}
        ]),
    );
    doc
}

fn codes(doc: &Map<String, Value>) -> Vec<(String, &'static str)> {
    check(doc, Some(&measured()))
        .faults
        .into_iter()
        .map(|f| (f.at, f.code))
        .collect()
}

#[test]
fn posix_annotation_fields_use_target_sizes_with_unknown_and_array_controls() {
    let doc = good();
    for (ty, size) in [("pid_t", 4), ("off_t", 8), ("mode_t", 2)] {
        assert_eq!(annotations::field_type_size(&doc, ty), Some(size));
        assert_eq!(
            annotations::field_type_size(&doc, &format!("const {ty}[3]")),
            Some(size * 3)
        );
    }
    assert_eq!(
        annotations::field_type_size(&doc, "synthetic_unknown_t"),
        None
    );
    assert_eq!(
        annotations::field_type_size(&doc, &format!("pid_t[{}]", u64::MAX)),
        None
    );
}

fn reject(doc: &Map<String, Value>, code: &str, at: &str) {
    let got = codes(doc);
    assert!(
        got.iter().any(|(a, c)| *c == code && a.contains(at)),
        "expected {code} at {at}, got {got:?}"
    );
}

fn entry<'d>(doc: &'d mut Map<String, Value>, section: &str, i: usize) -> &'d mut Value {
    &mut doc[section][i]
}

// An independently written, synthetic file in the existing format: its bytes must survive resave.
const PERSON_ONLY_FILE: &str = "\
# A person's names for libSynthetic's code, read in the decompiler. WRITTEN BY A PERSON.
# ⚠ They hold for the one image whose sha256 is below, and reach no header (decision-38).
# Keep this author's comment.

schema: \"orbatlas-annotations/1\"
library: \"libSynthetic\"
image: {\"path\":\"/synthetic/libSynthetic.sprx\",\"sha256\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\"}

functions:
- {\"address\":\"0x100\",\"name\":\"helper\",\"sources\":[{\"at\":\"0x100\",\"for\":[\"name\"],\"image\":\"libSynthetic.sprx\",\"kind\":\"reading\"}]}
";

fn header_model_source(model: &str) -> Value {
    json!({"for": ["name"], "kind": "model-reading", "model": model,
        "image": "libSynthetic.sprx", "at": "0x100", "insn": "ret"})
}

fn resave(text: &str) -> String {
    write(
        &read(text).expect("reads back"),
        &annotations::preamble(text),
    )
}

#[test]
fn person_only_header_resaves_byte_identically_with_a_model_control() {
    let mut doc = read(PERSON_ONLY_FILE).unwrap();
    assert!(check(&doc, None).faults.is_empty());
    assert_eq!(PERSON_ONLY_FILE, resave(PERSON_ONLY_FILE));
    // Taking away the person's source must take away the person-only claim, even on resave.
    doc["functions"][0]["sources"] = json!([header_model_source("example/model")]);
    let changed = write(&doc, &annotations::preamble(PERSON_ONLY_FILE));
    assert_ne!(PERSON_ONLY_FILE.lines().next(), changed.lines().next());
    assert!(!changed.contains("WRITTEN BY A PERSON."));
    assert_eq!(changed, resave(&changed));
}

#[test]
fn model_only_header_names_every_model_once_with_person_and_removed_model_controls() {
    let mut doc = read(PERSON_ONLY_FILE).unwrap();
    doc["functions"][0]["sources"] = json!([
        header_model_source("example/zeta"),
        header_model_source("example/alpha"),
        header_model_source("example/zeta")
    ]);
    let expected = "# Models' names for libSynthetic's code, read in the decompiler. WRITTEN BY MODELS: \"example/alpha\", \"example/zeta\".";
    let original = annotations::preamble(PERSON_ONLY_FILE);
    // A new save, a resave carrying the old person-only header, and a headerless file all use
    // the same writer. Custom comments and the exact-image warning survive the refresh.
    for preamble in [
        annotations::default_preamble("libSynthetic"),
        original,
        String::new(),
    ] {
        let text = write(&doc, &preamble);
        assert_eq!(Some(expected), text.lines().next());
        assert!(!text.contains("WRITTEN BY A PERSON"));
        assert!(text.contains("# ⚠ They hold for the one image whose sha256 is below"));
        assert_eq!(doc, read(&text).unwrap());
        assert_eq!(text, resave(&text));
    }
    let text = write(&doc, &annotations::preamble(PERSON_ONLY_FILE));
    assert!(text.contains("# Keep this author's comment.\n\n"));
    // Removing one model removes precisely its attribution; the other model remains named.
    doc["functions"][0]["sources"]
        .as_array_mut()
        .unwrap()
        .remove(1);
    let fewer = write(&doc, &annotations::preamble(&text));
    assert_ne!(Some(expected), fewer.lines().next());
    assert!(!annotations::preamble(&fewer).contains("example/alpha"));
    assert!(annotations::preamble(&fewer).contains("example/zeta"));
    // Replacing every model source by a person's source restores the legacy header.
    doc["functions"][0]["sources"] =
        read(PERSON_ONLY_FILE).unwrap()["functions"][0]["sources"].clone();
    assert_eq!(PERSON_ONLY_FILE, write(&doc, &annotations::preamble(&text)));
}

#[test]
fn mixed_header_names_person_and_model_with_each_author_removed_as_a_control() {
    let mut doc = read(PERSON_ONLY_FILE).unwrap();
    doc["functions"][0]["sources"]
        .as_array_mut()
        .unwrap()
        .push(header_model_source("example/model"));
    let text = write(&doc, &annotations::preamble(PERSON_ONLY_FILE));
    assert_eq!(Some("# A person's and models' names for libSynthetic's code, read in the decompiler. WRITTEN BY A PERSON AND MODELS: \"example/model\"."), text.lines().next());
    assert_eq!(doc, read(&text).unwrap());
    assert_eq!(text, resave(&text));
    // Each half of the mixed claim needs its own source, including within one entry.
    let mut person_only = doc.clone();
    person_only["functions"][0]["sources"]
        .as_array_mut()
        .unwrap()
        .pop();
    assert_eq!(
        PERSON_ONLY_FILE,
        write(&person_only, &annotations::preamble(&text))
    );
    doc["functions"][0]["sources"]
        .as_array_mut()
        .unwrap()
        .remove(0);
    let model_only = write(&doc, &annotations::preamble(&text));
    assert!(model_only.starts_with("# Models' names for libSynthetic's code,"));
    assert!(!model_only.contains("WRITTEN BY A PERSON"));
}

#[test]
fn header_counts_sources_in_every_annotation_section_and_structure_fields() {
    let model = header_model_source("example/model");
    // Each case has a single model source; the existing function is the person control.
    for (section, choice) in [
        (
            "functions",
            json!({"address": "0x200", "name": "second", "sources": [model.clone()]}),
        ),
        (
            "locals",
            json!({"function": "0x100", "stack": "-0x8", "name": "local", "sources": [model.clone()]}),
        ),
        (
            "globals",
            json!({"at": "0x300", "size": 8, "name": "global", "sources": [model.clone()]}),
        ),
        (
            "structures",
            json!({"id": format!("str_{}", "b".repeat(64)), "name": "State", "fields": [], "sources": [{"for": ["structure"], "kind": "model-reading", "model": "example/model", "image": "libSynthetic.sprx", "at": "0x100", "insn": "ret"}]}),
        ),
        (
            "structures",
            json!({"id": format!("str_{}", "b".repeat(64)), "name": "State", "fields": [{"offset": 0, "size": 8, "name": "field", "sources": [model.clone()]}], "sources": [{"for": ["structure"], "kind": "reading", "image": "libSynthetic.sprx", "at": "0x100"}]}),
        ),
        (
            "reading_open",
            json!({"function": "0x100", "item": "variable:unknown", "reason": "Needs a caller", "sources": [{"for": ["reason"], "kind": "model-reading", "model": "example/model", "image": "libSynthetic.sprx", "at": "0x100", "insn": "ret"}]}),
        ),
    ] {
        let mut doc = read(PERSON_ONLY_FILE).unwrap();
        if section == "functions" {
            doc[section].as_array_mut().unwrap().push(choice);
        } else {
            doc.insert(section.into(), json!([choice]));
        }
        let text = write(&doc, &annotations::preamble(PERSON_ONLY_FILE));
        assert!(
            text.contains("WRITTEN BY A PERSON AND MODELS: \"example/model\"."),
            "{section}: {text}"
        );
        assert_eq!(text, resave(&text));
        // Take away the one model-bearing entry (including its fields), keeping the person.
        if section == "functions" {
            doc[section].as_array_mut().unwrap().pop();
        } else {
            doc.remove(section);
        }
        assert_eq!(PERSON_ONLY_FILE, write(&doc, &annotations::preamble(&text)));
    }
}

#[test]
fn a_well_formed_file_is_accepted_and_rewrites_to_itself() {
    let doc = good();
    assert_eq!(Vec::<(String, &str)>::new(), codes(&doc));
    let text = write(&doc, &annotations::default_preamble("libSceIme"));
    let back = read(&text).expect("reads back");
    assert_eq!(codes(&doc), codes(&back));
    assert_eq!(text, write(&back, &annotations::preamble(&text)));
    let a = annotations::Annotations::of(&back);
    assert_eq!(Some(&"ime_helper".to_string()), a.labels.get(&0x7ab0));
    assert_eq!(
        vec![
            Storage::Register {
                register: Register::named("RAX").expect("RAX"),
                at: 0x7ac3
            },
            Storage::Stack { offset: -0x40 }
        ],
        {
            let mut s: Vec<Storage> = a.locals.iter().map(|l| l.storage).collect();
            s.sort();
            s
        }
    );
    // The controls: a line the reader does not know, a comment below the first key, an indented
    // key, each an error naming its line rather than a line skipped.
    for bad in [
        "functions:\n- address: \"0x7ab0\"\n",
        "functions:\n- {\"address\": \"0x7ab0\", \"name\": \"x\"}\n  note: \"n\"\n",
        "# a comment the save would drop\n",
    ] {
        let text = format!(
            "schema: \"{}\"\nlibrary: \"libSceIme\"\n{bad}",
            annotations::SCHEMA
        );
        assert!(read(&text).is_err(), "{text}");
    }
}

/// ps4-abi decision-38: the file is for one image; a sha256 or a path that is not the measured image's is
/// refused, and nothing of the file applies to an image it is not for.
#[test]
fn a_file_for_another_image_is_refused() {
    let mut doc = good();
    doc["image"]["sha256"] = json!("0".repeat(64));
    reject(&doc, "image-mismatch", "image.sha256");
    let sha = measured()["image"]["sha256"]
        .as_str()
        .expect("a sha")
        .to_string();
    let why = annotations::for_image(&doc, &sha).expect_err("refused");
    assert!(why.contains("is not this image's"), "{why}");
    assert!(annotations::for_image(&good(), &sha).is_ok(), "the control");

    let mut doc = good();
    doc["image"]["path"] = json!("/system/common/lib/libSceOther.sprx");
    reject(&doc, "image-mismatch", "image.path");
    let mut doc = good();
    doc["image"]["sha256"] = json!("ABC");
    reject(&doc, "bad-sha256", "image.sha256");
    let mut doc = good();
    doc["library"] = json!("libSceOther");
    reject(&doc, "wrong-library", "library");
}

/// ps4-abi ABI-76's rules, now annotations/'s.
#[test]
fn an_unexported_functions_name_is_held_to_the_label_rules() {
    let m = measured();
    let export = m["functions"]
        .as_object()
        .and_then(|f| f.values().next())
        .and_then(|r| r["address"].as_str())
        .expect("an export")
        .to_string();
    let mut doc = good();
    entry(&mut doc, "functions", 0)["address"] = json!(export);
    reject(&doc, "label-at-an-export", "functions[0]");

    let mut doc = good();
    entry(&mut doc, "functions", 0)
        .as_object_mut()
        .expect("an object")
        .remove("sources");
    reject(&doc, "missing-source", "functions[0]");
    let mut doc = good();
    entry(&mut doc, "functions", 0)["sources"] =
        json!([{"for": ["name"], "kind": "measurement", "fact": "a function start"}]);
    reject(&doc, "bad-source", "functions[0]");

    let mut doc = good();
    doc["functions"]
        .as_array_mut()
        .expect("a list")
        .push(json!({"address": "0x7AB0", "name": "two", "sources": [source(&["name"])]}));
    reject(&doc, "duplicate", "functions[1]");
    let mut doc = good();
    doc["functions"]
        .as_array_mut()
        .expect("a list")
        .push(json!({"address": "0x7ac0", "name": "ime_helper", "sources": [source(&["name"])]}));
    reject(&doc, "duplicate", "functions[1]");

    for name in ["two words", "1st", ""] {
        let mut doc = good();
        entry(&mut doc, "functions", 0)["name"] = json!(name);
        reject(&doc, "bad-name", "functions[0]");
    }
    for address in ["7ab0", "0x", "0xzz"] {
        let mut doc = good();
        entry(&mut doc, "functions", 0)["address"] = json!(address);
        reject(&doc, "bad-address", "functions[0]");
    }
    let mut doc = good();
    entry(&mut doc, "functions", 0)["type"] = json!("int");
    reject(&doc, "unknown-key", "functions[0].type");
}

#[test]
fn an_internal_description_is_text_backed_by_a_doc_kind() {
    let mut doc = good();
    doc["functions"][0]["doc"] = json!("Prepares the synthetic session");
    // A source for the name alone does not back the description.
    reject(&doc, "missing-source", "functions[0].sources");
    for kind in atlas_choices::names::DOC_KINDS {
        let mut described = doc.clone();
        let mut citation = json!({"for": ["doc"], "kind": kind});
        let required = atlas_choices::names::SOURCE_KINDS
            .iter()
            .find(|(k, _)| k == kind)
            .expect("a known kind")
            .1;
        for key in required {
            citation[key] = json!(match *key {
                "at" => "0x7ab0",
                "commit" => "0123456789abcdef",
                _ => "synthetic",
            });
        }
        described["functions"][0]["sources"]
            .as_array_mut()
            .expect("sources")
            .push(citation);
        assert!(
            codes(&described).is_empty(),
            "{kind}: {:?}",
            codes(&described)
        );
        let text = write(&described, "");
        let back = read(&text).expect("reads back");
        assert_eq!(described["functions"], back["functions"]);
        assert_eq!(text, write(&back, ""));
        let mut unnamed = described.clone();
        unnamed["functions"][0]
            .as_object_mut()
            .expect("entry")
            .remove("name");
        assert!(
            codes(&unnamed).is_empty(),
            "a description needs no chosen name"
        );
        let mut typed = unnamed.clone();
        typed["functions"][0]["returns"] = json!("void");
        reject(&typed, "bad-name", "functions[0]");
        unnamed["functions"][0]
            .as_object_mut()
            .expect("entry")
            .remove("doc");
        reject(&unnamed, "bad-name", "functions[0]");

        for bad in [json!(42), json!(""), json!("two\nlines"), json!("ends */")] {
            let mut broken = described.clone();
            broken["functions"][0]["doc"] = bad;
            reject(&broken, "bad-doc", "functions[0].doc");
        }
        for citation in [
            json!({"for": ["doc"], "kind": "measurement", "fact": "a start"}),
            json!({"for": ["doc"], "kind": "call-site", "image": "synthetic", "at": "0x7ab0"}),
            json!({"for": ["doc"], "kind": "argument-flow", "chain": "synthetic"}),
        ] {
            let mut broken = described.clone();
            broken["functions"][0]["sources"][1] = citation;
            reject(&broken, "bad-source", "functions[0].sources[1]");
            reject(&broken, "missing-source", "functions[0].sources");
        }
    }
}

/// A local is keyed by its function and its storage: a register from the instruction that first
/// writes it, or a stack offset from the frame; each refusal planted in the good file.
#[test]
fn a_local_is_keyed_by_its_storage_and_held_to_its_rules() {
    let plant = |key: &str, value: Value| {
        let mut doc = good();
        entry(&mut doc, "locals", 1)[key] = value;
        doc
    };
    reject(
        &plant("register", json!("XMM0")),
        "bad-storage",
        "locals[1]",
    );
    let mut doc = good();
    entry(&mut doc, "locals", 1)
        .as_object_mut()
        .expect("an object")
        .remove("at");
    reject(&doc, "bad-storage", "locals[1]");
    reject(&plant("stack", json!("-0x40")), "bad-storage", "locals[1]");
    let mut doc = good();
    entry(&mut doc, "locals", 0)["at"] = json!("0x7ac3");
    reject(&doc, "bad-storage", "locals[0]");
    let mut doc = good();
    entry(&mut doc, "locals", 0)["stack"] = json!("-40");
    reject(&doc, "bad-storage", "locals[0]");

    let mut doc = good();
    doc["locals"].as_array_mut().expect("a list").push(
        json!({"function": UNEXPORTED, "stack": "-0x40", "name": "again",
                     "sources": [source(&["name"])]}),
    );
    reject(&doc, "duplicate", "locals[2]");
    reject(&plant("name", json!("session")), "duplicate", "locals[1]");
    // The control: the same name in another function is another local.
    let mut doc = plant("name", json!("session"));
    entry(&mut doc, "locals", 1)["function"] = json!("0x7ac0");
    assert_eq!(Vec::<(String, &str)>::new(), codes(&doc));

    reject(
        &plant("type", json!("int; drop")),
        "bad-type",
        "locals[1].type",
    );
    reject(
        &plant("function", json!("7ab0")),
        "bad-address",
        "locals[1].function",
    );
    reject(&plant("name", json!("not ok")), "bad-name", "locals[1]");
    // A type needs a source as a name does.
    reject(
        &plant("type", json!("int32_t")),
        "missing-source",
        "locals[1]",
    );
    reject(
        &plant("offset", json!(8)),
        "unknown-key",
        "locals[1].offset",
    );
}

/// tiny.c's measurement as ps4-abi ABI-152's ingest writes its global state (tiny_state: a 4-byte write at
/// +0 and an 8-byte write at +8 by sceTinyStateSet, 4-byte reads at +0 and +4 by sceTinyStateGet),
/// written here in measured/'s shape so it is known by construction: the ingest is atlas-measure's
/// (ATL-5.7), which this crate may not depend on. ⚠ Written here, never under measured/.
fn tiny() -> &'static Value {
    static MEASURED: OnceLock<Value> = OnceLock::new();
    MEASURED.get_or_init(|| {
        let (set, get) = ("0x1010", "0x1040");
        let access = |width: u64, access: &str, at: &str| json!({"width": width, "access": access, "at": at});
        json!({
            "schema": "ps4-abi/4",
            "library": "libSceTiny",
            "image": {"name": "libSceTiny.sprx", "source_path": "/system/common/lib/libSceTiny.sprx",
                      "sha256": "7".repeat(64), "firmware": "1.00"},
            "functions": {
                atlas_shared::nid("sceTinyStateSet"): {"address": set},
                atlas_shared::nid("sceTinyStateGet"): {"address": get},
            },
            "structures": {},
            "globals": {
                "candidates": {"ranges": [{"start": "0x4000", "end": "0x4010", "functions": [set, get]},
                                          {"start": "0x4020", "end": "0x4030", "functions": [set]}]},
                "addresses": [
                    {"address": "0x4000", "accesses": [access(4, "write", "0x1014"), access(4, "read", "0x1044")]},
                    {"address": "0x4004", "accesses": [access(4, "read", "0x1048")]},
                    {"address": "0x4008", "accesses": [access(8, "write", "0x1018")]},
                    // ATL-40: a second tiny_state, written as the first by sceTinyStateSet.
                    {"address": "0x4020", "accesses": [access(4, "write", "0x1024")]},
                    {"address": "0x4028", "accesses": [access(8, "write", "0x1028")]},
                ],
            },
        })
    })
}

/// Where tiny_state is: the candidate range sceTinyStateSet and sceTinyStateGet share.
fn tiny_state() -> u64 {
    let m = tiny();
    let set = m["functions"][atlas_shared::nid("sceTinyStateSet")]["address"].clone();
    m["globals"]["candidates"]["ranges"]
        .as_array()
        .expect("candidates")
        .iter()
        .find(|r| r["functions"].as_array().is_some_and(|f| f.contains(&set)))
        .and_then(|r| r["start"].as_str())
        .and_then(atlas_choices::names::parse_address)
        .expect("tiny_state is a candidate range")
}

fn tiny_source(parts: &[&str]) -> Value {
    json!({"for": parts, "kind": "reading", "image": "libSceTiny.sprx", "at": "0x0"})
}

/// TinyState as tiny.c declares it: a (+0, 4), b (+4, 4), c (+8, 8); tiny_state an instance of it
/// (ATL-40).
fn tiny_doc() -> Map<String, Value> {
    let m = tiny();
    let mut doc = annotations::empty(
        "libSceTiny",
        m["image"]["source_path"].as_str().expect("a path"),
        m["image"]["sha256"].as_str().expect("a sha256"),
    );
    let field = |offset: u64, size: u64, name: &str| json!({"offset": offset, "size": size, "name": name, "sources": [tiny_source(&["name"])]});
    doc.insert(
        "structures".into(),
        json!([{"id":"str_2897d55d63a478d726cd54ba8d38364d15e1083b06f040f5bf6a0265e8866fb8", "name": "TinyState", "size": 16,
                "fields": [field(0, 4, "a"), field(4, 4, "b"), field(8, 8, "c")],
                "sources": [tiny_source(&["structure"])]}]),
    );
    doc.insert(
        "globals".into(),
        json!([{"name": "tiny_state", "type": "TinyState", "at": format!("{:#x}", tiny_state()),
                "sources": [tiny_source(&["name", "type"])]}]),
    );
    doc
}

/// tiny_doc with a second instance of TinyState at `at`.
fn two_instances(at: &str) -> Map<String, Value> {
    let mut d = tiny_doc();
    d["globals"]
        .as_array_mut()
        .expect("globals")
        .push(json!({"name": "tiny_other", "type": "TinyState", "at": at,
               "sources": [tiny_source(&["name", "type"])]}));
    d
}

fn tiny_codes(doc: &Map<String, Value>, measured: Option<&Value>) -> Vec<(String, &'static str)> {
    let report = check(doc, measured);
    assert!(
        report.pending.is_empty(),
        "nothing waits: {:?}",
        report.pending
    );
    report.faults.into_iter().map(|f| (f.at, f.code)).collect()
}

fn plant_global(edit: &dyn Fn(&mut Value)) -> Map<String, Value> {
    let mut d = tiny_doc();
    edit(&mut d["globals"][0]);
    d
}

fn plant_structure(edit: &dyn Fn(&mut Value)) -> Map<String, Value> {
    let mut d = tiny_doc();
    edit(&mut d["structures"][0]);
    d
}

fn refused_global(doc: &Map<String, Value>, code: &str, at: &str) {
    let got = tiny_codes(doc, Some(tiny()));
    assert!(
        got.iter().any(|(a, c)| *c == code && a.contains(at)),
        "expected {code} at {at}, got {got:?}"
    );
}

/// A global instance and its structure are checked for their shape (ATL-40); each refusal planted
/// in a file the check accepts.
#[test]
fn a_global_structure_is_checked_for_its_shape() {
    assert_eq!(
        Vec::<(String, &str)>::new(),
        tiny_codes(&tiny_doc(), Some(tiny()))
    );
    refused_global(
        &plant_structure(&|s| s["fields"][1]["offset"] = json!(2)),
        "overlap",
        "structures[0].fields[1]",
    );
    refused_global(
        &plant_structure(&|s| s["fields"][2]["size"] = json!(12)),
        "outside",
        "structures[0].fields[2]",
    );
    refused_global(
        &plant_structure(&|s| s["size"] = json!(0)),
        "bad-size",
        "structures[0].size",
    );
    refused_global(
        &plant_global(&|g| g["name"] = json!("a b")),
        "bad-name",
        "globals[0]",
    );
    refused_global(
        &plant_global(&|g| {
            g.as_object_mut().expect("an object").remove("sources");
        }),
        "missing-source",
        "globals[0]",
    );
    // An instance of a structure the file does not have, one with fields of its own, an array of
    // none.
    refused_global(
        &plant_global(&|g| g["type"] = json!("NoSuchState")),
        "unknown-structure",
        "globals[0].type",
    );
    refused_global(
        &plant_global(&|g| g["fields"] = json!([{"offset": 0, "size": 4, "name": "x"}])),
        "bad-entry",
        "globals[0].fields",
    );
    refused_global(
        &plant_global(&|g| g["count"] = json!(0)),
        "bad-size",
        "globals[0].count",
    );
    // `struct TinyState` names the same structure.
    assert_eq!(
        Vec::<(String, &str)>::new(),
        tiny_codes(
            &plant_global(&|g| g["type"] = json!("struct TinyState")),
            Some(tiny())
        )
    );
}

/// A structure a global points to may have no size yet (owner, 2026-10-16): its fields say how
/// far it reaches, and a variable typed a pointer to it reads it so. The controls: a size given
/// as 0 is still refused (`a_global_structure_is_checked_for_its_shape`), and an instance of a
/// structure with no size is refused, which covers its size.
#[test]
fn a_structure_a_global_points_to_needs_no_size() {
    let mut d = tiny_doc();
    d["structures"].as_array_mut().expect("structures").push(
        json!({"id":"str_bb4ee239898074d0c67f0d9b226b65e61563985dbf150da1dd74e72c278b8c38", "name": "TinyHandleState", "sources": [tiny_source(&["structure"])],
                     "fields": [{"offset": 8, "size": 8, "name": "count",
                                 "sources": [tiny_source(&["name"])]}]}),
    );
    assert_eq!(Vec::<(String, &str)>::new(), tiny_codes(&d, Some(tiny())));
    let a = annotations::Annotations::of(&d);
    let s = a.structure("TinyHandleState").expect("read");
    assert_eq!((16, false), (s.size, s.sized));
    assert!(a.pointing_to("TinyHandleState").is_empty());
    // The control: an instance of it covers a size it does not have.
    d["globals"][0]["type"] = json!("TinyHandleState");
    refused_global(&d, "bad-size", "globals[0].type");
}

/// ps4-abi ABI-153, ATL-40: an instance is held to the measured accesses of its range (ps4-abi
/// ABI-152) by the rules a layout of names/ is held to (ps4-abi decision-21), its structure's
/// fields to the accesses of every instance of it. tiny_state as tiny.c declares it is accepted;
/// each contradiction is planted in it, and taking the measurement away holds nothing.
#[test]
fn a_global_structure_is_held_to_the_measured_accesses_of_its_range() {
    // A field where no access to any instance began: `b` moved to +6 and made 2 bytes.
    refused_global(
        &plant_structure(&|s| {
            s["fields"][1]["offset"] = json!(6);
            s["fields"][1]["size"] = json!(2);
        }),
        "field-not-at-an-access-start",
        "structures[0].fields[1] (b)",
    );
    // An access across two fields: `a` split into two 2-byte fields, which the 4-byte write at +0
    // and the 4-byte read at +0 cross.
    let split = plant_structure(&|s| {
        s["fields"][0]["size"] = json!(2);
        let mut hi = s["fields"][0].clone();
        hi["offset"] = json!(2);
        hi["name"] = json!("a_hi");
        s["fields"].as_array_mut().expect("fields").insert(1, hi);
    });
    refused_global(&split, "access-across-fields", "globals[0].fields[0] (a)");
    // The 8-byte write at +8 runs past a structure of 12 bytes.
    refused_global(
        &plant_structure(&|s| {
            s["size"] = json!(12);
            s["fields"].as_array_mut().expect("fields").truncate(2);
        }),
        "access-across-the-range",
        "globals[0]",
    );
    // A range no access touches.
    let far = format!("{:#x}", tiny_state() + 0x1000);
    refused_global(
        &plant_global(&|g| g["at"] = json!(far)),
        "no-access-in-range",
        "globals[0]",
    );
    // The controls: with no measurement nothing is held, and the same plantings pass.
    assert_eq!(
        Vec::<(String, &str)>::new(),
        tiny_codes(&split, None)
            .into_iter()
            .filter(|(_, c)| !matches!(*c, "image-mismatch"))
            .collect::<Vec<_>>()
    );
    // A measurement whose accesses are taken away touches nothing: the good file is refused.
    let mut stripped = tiny().clone();
    stripped["globals"]["addresses"] = json!([]);
    let got = tiny_codes(&tiny_doc(), Some(&stripped));
    assert!(
        got.iter().any(|(_, c)| *c == "no-access-in-range"),
        "{got:?}"
    );
    // What the decompiler is given: the instance, its own name, and its structure's fields.
    let a = annotations::Annotations::of(&tiny_doc());
    let g = a
        .global_at(tiny_state() + 9)
        .expect("the structure over +9");
    assert_eq!(
        ("tiny_state", "TinyState", Some("c")),
        (
            g.name.as_str(),
            g.structure.as_str(),
            g.field_at(tiny_state() + 9).map(|f| f.name.as_str())
        )
    );
    assert!(a.global_at(tiny_state() + 16).is_none());
}

/// ATL-40: a structure is a type, and two globals are instances of it, each with its own name and
/// both with its fields; the second's accesses hold the structure too. The controls: an instance
/// placed where its type does not fit the accesses (four bytes on, the 8-byte write at 0x4028
/// crossing `b`) is refused, and so is a field that only the second instance's accesses would
/// not begin.
#[test]
fn two_instances_of_one_structure_each_have_its_fields() {
    let two = two_instances("0x4020");
    assert_eq!(Vec::<(String, &str)>::new(), tiny_codes(&two, Some(tiny())));
    let a = annotations::Annotations::of(&two);
    assert_eq!(1, a.structures.len());
    for (address, name, field) in [
        (tiny_state(), "tiny_state", "a"),
        (0x4029, "tiny_other", "c"),
    ] {
        let g = a.global_at(address).expect("an instance");
        assert_eq!(
            (name, "TinyState", 16, Some(field)),
            (
                g.name.as_str(),
                g.structure.as_str(),
                g.size,
                g.field_at(address).map(|f| f.name.as_str())
            )
        );
    }
    // The control: four bytes on, the type does not fit.
    let got = tiny_codes(&two_instances("0x4024"), Some(tiny()));
    assert!(
        got.iter()
            .any(|(a, c)| *c == "access-across-fields" && a.starts_with("globals[1]")),
        "{got:?}"
    );
    // An array of two from 0x4000 runs over the second range: its element 1 at 0x4010 holds no
    // access, and 0x4020 is past it; held as a whole, it is accepted, and each element has the
    // fields.
    let mut array = tiny_doc();
    array["globals"][0]["count"] = json!(2);
    assert_eq!(
        Vec::<(String, &str)>::new(),
        tiny_codes(&array, Some(tiny()))
    );
    let a = annotations::Annotations::of(&array);
    let g = a.global_at(0x4018).expect("the array's second element");
    assert_eq!(
        (32, 2, Some("c")),
        (g.size, g.count, g.field_at(0x4018).map(|f| f.name.as_str()))
    );
    // The control: an array of three overlaps nothing but its third element covers 0x4020, where
    // the second instance is.
    let mut three = two_instances("0x4020");
    three["globals"][0]["count"] = json!(3);
    assert!(tiny_codes(&three, Some(tiny()))
        .iter()
        .any(|(_, c)| *c == "overlap"));
}

/// ATL-40: today's inline form (a structure laid at its address with its own fields, its name the
/// variable's) reads as a structure and an instance of it with the same name, the sources moved
/// with them; written back, it is in the new form, and the check accepts it. A structure of that
/// name with another layout already in the file leaves the type named `<structure>_<at>`. The
/// control: an inline entry with no size is left as it is, and refused.
#[test]
fn todays_inline_form_reads_and_migrates() {
    let inline = |extra: &str| {
        format!(
            "schema: \"orbatlas-annotations/1\"\nlibrary: \"libSceTiny\"\nimage: \
             {{\"path\":\"/system/common/lib/libSceTiny.sprx\",\"sha256\":\"{}\"}}\n\nglobals:\n\
             - {{\"at\":\"0x4000\",\"fields\":[{{\"name\":\"a\",\"offset\":0,\"size\":4,\
             \"sources\":[{{\"at\":\"0x0\",\"for\":[\"name\"],\"image\":\"libSceTiny.sprx\",\
             \"kind\":\"reading\"}}]}}],\"size\":16,\"sources\":[{{\"at\":\"0x0\",\
             \"for\":[\"structure\"],\"image\":\"libSceTiny.sprx\",\"kind\":\"reading\"}}],\
             \"structure\":\"TinyState\"}}\n{extra}",
            "7".repeat(64)
        )
    };
    let doc = read(&inline("")).expect("today's form reads");
    assert_eq!(
        json!([{"name": "TinyState", "type": "TinyState", "at": "0x4000",
                "sources": [{"at": "0x0", "for": ["name", "type"], "image": "libSceTiny.sprx",
                             "kind": "reading"}]}]),
        doc["globals"]
    );
    assert_eq!(json!("TinyState"), doc["structures"][0]["name"]);
    assert_eq!(json!(16), doc["structures"][0]["size"]);
    assert_eq!(
        json!(["structure"]),
        doc["structures"][0]["sources"][0]["for"]
    );
    assert_eq!(Vec::<(String, &str)>::new(), tiny_codes(&doc, Some(tiny())));
    let a = annotations::Annotations::of(&doc);
    let g = a.global_at(0x4000).expect("the instance");
    assert_eq!(
        ("TinyState", "TinyState", Some("a")),
        (
            g.name.as_str(),
            g.structure.as_str(),
            g.field_at(0x4001).map(|f| f.name.as_str())
        )
    );
    // Written, it is the new form, and reads back as it is.
    let text = write(&doc, "");
    assert!(
        text.contains("\nstructures:\n") && !text.contains("\"structure\":"),
        "{text}"
    );
    assert_eq!(doc, read(&text).expect("reads back"));
    // A document that never came through `read` (a session's, a test's) is read as it migrates.
    let raw = {
        let mut d = Map::new();
        for line in inline("")
            .lines()
            .filter(|l| !l.starts_with('-') && l.contains(": "))
        {
            let (k, v) = line.split_once(": ").expect("a key");
            d.insert(k.into(), serde_json::from_str(v).expect("json"));
        }
        let entry = inline("")
            .lines()
            .find_map(|l| l.strip_prefix("- "))
            .map(|l| serde_json::from_str::<Value>(l).expect("json"))
            .expect("the entry");
        d.insert("globals".into(), json!([entry]));
        d
    };
    assert!(annotations::needs_migration(&raw));
    assert_eq!(a, annotations::Annotations::of(&raw));
    assert!(tiny_codes(&raw, Some(tiny())).is_empty());
    // A structure TinyState of another layout already there: the type is TinyState_4000.
    let taken = inline(
        "\nstructures:\n- {\"id\":\"str_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\",\"name\":\"TinyState\",\"size\":8,\"sources\":[{\"at\":\"0x0\",\
         \"for\":[\"structure\"],\"image\":\"libSceTiny.sprx\",\"kind\":\"reading\"}]}\n",
    );
    let doc = read(&taken).expect("reads");
    assert_eq!(json!("TinyState_4000"), doc["globals"][0]["type"]);
    assert_eq!(json!("TinyState"), doc["globals"][0]["name"]);
    // The control: an inline entry with no size is left as it is, and refused.
    let broken = inline("").replace("\"size\":16,", "");
    let doc = read(&broken).expect("reads");
    assert!(doc["globals"][0].get("structure").is_some());
    assert!(tiny_codes(&doc, Some(tiny()))
        .iter()
        .any(|(a, c)| *c == "bad-entry" && a == "globals[0]"));
}

/// A plain scalar global at tiny_state's first byte (ps4-abi ABI-136.9): keyed by `name`, no fields.
fn tiny_scalar_doc(size: u64) -> Map<String, Value> {
    let m = tiny();
    let mut doc = annotations::empty(
        "libSceTiny",
        m["image"]["source_path"].as_str().expect("a path"),
        m["image"]["sha256"].as_str().expect("a sha256"),
    );
    doc.insert(
        "globals".into(),
        json!([{"name": "gTinyStateStart", "at": format!("{:#x}", tiny_state()), "size": size,
                "sources": [tiny_source(&["name"])]}]),
    );
    doc
}

/// ps4-abi ABI-136.9: a plain scalar global. One value whose every access begins at its first byte is
/// accepted; an access beginning inside it makes it a structure, not a scalar; a structure and a
/// scalar key, or a scalar with fields, is refused. The control is the structure over the same
/// range, which a_global_structure_is_held... accepts.
#[test]
fn a_scalar_global_is_one_value_every_access_begins_at() {
    // tiny_state has a 4-byte access at +0; a scalar of 4 bytes holds only it.
    assert_eq!(
        Vec::<(String, &str)>::new(),
        tiny_codes(&tiny_scalar_doc(4), Some(tiny()))
    );
    // A scalar of 16 bytes would swallow the accesses at +4 and +8: it is a structure.
    let got = tiny_codes(&tiny_scalar_doc(16), Some(tiny()));
    assert!(
        got.iter().any(|(_, c)| *c == "access-inside-a-scalar"),
        "a scalar over accesses inside it is refused: {got:?}"
    );
    // Both keys, and a scalar with fields, are refused for their shape.
    let mut both = tiny_scalar_doc(4);
    both["globals"][0]["structure"] = json!("TinyState");
    assert!(tiny_codes(&both, Some(tiny()))
        .iter()
        .any(|(a, c)| *c == "bad-entry" && a == "globals[0]"));
    let mut with_fields = tiny_scalar_doc(4);
    with_fields["globals"][0]["fields"] = json!([{"offset": 0, "size": 4, "name": "x"}]);
    assert!(tiny_codes(&with_fields, Some(tiny()))
        .iter()
        .any(|(a, c)| *c == "bad-entry" && a == "globals[0].fields"));
    // What the decompiler reads: the scalar over its first byte, no field.
    let a = annotations::Annotations::of(&tiny_scalar_doc(4));
    let g = a.global_at(tiny_state()).expect("the scalar");
    assert!(g.scalar && g.structure == "gTinyStateStart" && g.fields.is_empty());
}

/// tiny's measurement with two pairs of byte flags of its own, written here in measured/'s shape:
/// at 0x4040 a byte read at +0 and one at +1; at 0x4050 the same and a 2-byte write at +0 too (one
/// store setting both).
fn byte_flags() -> Value {
    let mut m = tiny().clone();
    let access =
        |width: u64, access: &str, at: &str| json!({"width": width, "access": access, "at": at});
    let addresses = m["globals"]["addresses"].as_array_mut().expect("addresses");
    addresses.push(json!({"address": "0x4040", "accesses": [access(1, "read", "0x1060")]}));
    addresses.push(json!({"address": "0x4041", "accesses": [access(1, "read", "0x1064")]}));
    addresses.push(
        json!({"address": "0x4050", "accesses": [access(1, "read", "0x1070"),
                                                            access(2, "write", "0x1074")]}),
    );
    addresses.push(json!({"address": "0x4051", "accesses": [access(1, "read", "0x1078")]}));
    m
}

/// A scalar named `name` at `at` of `size` bytes, typed `ty`, in a file of tiny's.
fn typed_scalar_doc(at: &str, size: u64, ty: &str) -> Map<String, Value> {
    let mut doc = tiny_scalar_doc(1);
    doc["globals"][0] = json!({"name": "gFlag", "at": at, "size": size, "type": ty,
                               "sources": [tiny_source(&["name", "type"])]});
    doc
}

/// Synthetic accesses only. Replacing an array with a scalar of the same size is the removal
/// control for element semantics; planted bad widths, offsets and missing layouts prove refusals.
#[test]
fn array_globals_hold_accesses_in_elements_and_keep_scalars_strict() {
    let mut m = tiny().clone();
    let addresses = m["globals"]["addresses"].as_array_mut().unwrap();
    for (offset, width) in [(0, 1), (0x20, 1), (151, 1)] {
        addresses.push(json!({"address": format!("{:#x}", 0x5000 + offset),
            "accesses": [{"width": width, "access": "read", "at": "0x1060"}]}));
    }
    let bytes = typed_scalar_doc("0x5000", 152, "uint8_t [152]");
    assert!(check(&bytes, Some(&m)).faults.is_empty());
    let mut interior_only = m.clone();
    interior_only["globals"]["addresses"] = json!([
        {"address": "0x5020", "accesses": [{"width": 1, "access": "read", "at": "0x1060"}]}
    ]);
    assert!(
        check(&bytes, Some(&interior_only)).faults.is_empty(),
        "arrays need no measured access at their first byte"
    );
    let mut untouched = m.clone();
    untouched["globals"]["addresses"] = json!([]);
    assert!(check(&bytes, Some(&untouched))
        .faults
        .iter()
        .any(|f| f.code == "no-access-in-range"));
    let mut scalar = bytes.clone();
    scalar["globals"][0].as_object_mut().unwrap().remove("type");
    assert!(check(&scalar, Some(&m))
        .faults
        .iter()
        .any(|f| f.code == annotations::ACCESS_INSIDE_A_SCALAR));

    for (ty, offset, width) in [
        ("uint8_t [152]", 0x20, 8),
        ("uint32_t [38]", 2, 4),
        ("uint32_t [38]", 0x20, 8),
        ("uint32_t [38]", 0x20, 1),
        ("uint32_t [38]", 150, 4),
        ("UnknownElement [38]", 0x20, 4),
        ("uint8_t [0]", 0, 1),
    ] {
        let mut measured = tiny().clone();
        measured["globals"]["addresses"] = json!([
            {"address": format!("{:#x}", 0x5000 + offset),
             "accesses": [{"width": width, "access": "read", "at": "0x1064"}]}
        ]);
        let doc = typed_scalar_doc("0x5000", 152, ty);
        let got = check(&doc, Some(&measured));
        let fault = got
            .faults
            .iter()
            .find(|f| f.code == annotations::ACCESS_INSIDE_A_SCALAR)
            .unwrap_or_else(|| panic!("{ty}: {got:?}"));
        let element = ty.split(" [").next().unwrap();
        for text in [
            format!("{width}-byte read"),
            format!("offset {offset:+#x}"),
            element.into(),
            "structure".into(),
            "0x1064".into(),
        ] {
            assert!(fault.message.contains(&text), "{text}: {fault:?}");
        }
    }
    let mut words = tiny().clone();
    words["globals"]["addresses"] = json!([
        {"address": "0x5000", "accesses": [{"width": 4, "access": "read", "at": "0x1060"}]},
        {"address": "0x5008", "accesses": [{"width": 4, "access": "read", "at": "0x1064"}]},
        {"address": "0x5014", "accesses": [{"width": 4, "access": "read", "at": "0x1068"}]}
    ]);
    for ty in ["uint32_t [6]", "uint32_t [2][3]"] {
        let doc = typed_scalar_doc("0x5000", 24, ty);
        assert!(check(&doc, Some(&words)).faults.is_empty(), "{ty}");
    }
    let scalar = typed_scalar_doc("0x5000", 24, "UnknownScalar");
    assert!(check(&scalar, Some(&words))
        .faults
        .iter()
        .any(|f| f.code == annotations::ACCESS_INSIDE_A_SCALAR));
}

/// Address-taking has no measured width. It obeys the scalar's single-start rule
/// within each element; moving it inside an element is the rejection control.
#[test]
fn array_unknown_width_accesses_use_element_starts_with_misaligned_controls() {
    for (ty, size, offsets, misaligned) in [
        ("uint8_t [16]", 16, vec![0, 7, 15], vec![]),
        ("uint32_t [4]", 16, vec![0, 4, 12], vec![1, 2, 15]),
        ("uint32_t [2][2]", 16, vec![0, 4, 12], vec![1, 6, 15]),
    ] {
        let doc = typed_scalar_doc("0x5000", size, ty);
        for (offset, fits) in offsets
            .into_iter()
            .map(|o| (o, true))
            .chain(misaligned.into_iter().map(|o| (o, false)))
        {
            // Both absent and explicitly null widths represent address-taking.
            for width in [None, Some(Value::Null)] {
                let mut m = tiny().clone();
                let mut access = json!({"access": "address", "at": "0x1060"});
                if let Some(width) = width {
                    access["width"] = width;
                }
                m["globals"]["addresses"] = json!([
                    {"address": format!("{:#x}", 0x5000 + offset), "accesses": [access]}
                ]);
                let got = check(&doc, Some(&m));
                assert_eq!(got.faults.is_empty(), fits, "{ty} at +{offset}: {got:?}");
                if !fits {
                    assert!(got
                        .faults
                        .iter()
                        .any(|f| f.code == annotations::ACCESS_INSIDE_A_SCALAR));
                }
                // The scalar path uses precisely the same rule at its own start.
                let scalar = typed_scalar_doc("0x5000", 16, "UnknownScalar");
                let got = check(&scalar, Some(&m));
                assert_eq!(
                    got.faults.is_empty(),
                    offset == 0,
                    "scalar at +{offset}: {got:?}"
                );
            }
        }
    }
}

#[test]
fn structure_array_globals_require_a_known_field_in_one_element() {
    let mut doc = typed_scalar_doc("0x5000", 32, "struct TinyElement [2][2]");
    doc.insert(
        "structures".into(),
        json!([{
            "id": "str_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "name": "TinyElement", "size": 8,
            "fields": [{"offset": 0, "size": 4, "name": "first", "type": "uint32_t",
                        "sources": [tiny_source(&["name", "type"])]},
                       {"offset": 4, "size": 2, "name": "second", "type": "uint16_t",
                        "sources": [tiny_source(&["name", "type"])]}],
            "sources": [tiny_source(&["structure"])]
        }]),
    );
    let mut m = tiny().clone();
    let measurement = |offset: u64, width: Value| {
        json!([
            {"address": format!("{:#x}", 0x5000 + offset),
             "accesses": [{"width": width, "access": "read", "at": "0x1060"}]}
        ])
    };
    for ty in ["struct TinyElement [4]", "struct TinyElement [2][2]"] {
        doc["globals"][0]["type"] = json!(ty);
        for (offset, width) in [(0, 4), (12, 2), (24, 4)] {
            m["globals"]["addresses"] = measurement(offset, json!(width));
            let got = check(&doc, Some(&m));
            assert!(got.faults.is_empty(), "{ty}: {got:?}");
        }
        for offset in [0, 8, 24] {
            m["globals"]["addresses"] = measurement(offset, Value::Null);
            let got = check(&doc, Some(&m));
            assert!(got.faults.is_empty(), "address of {ty} element: {got:?}");
        }
        // A field crossing, padding, an element crossing, and an interior address refuse.
        for (offset, width) in [
            (2, json!(4)),
            (6, json!(1)),
            (7, json!(2)),
            (4, Value::Null),
            (6, Value::Null),
        ] {
            m["globals"]["addresses"] = measurement(offset, width);
            let got = check(&doc, Some(&m));
            assert!(
                got.faults
                    .iter()
                    .any(|f| f.code == annotations::ACCESS_INSIDE_A_SCALAR
                        && f.message.contains("struct TinyElement")),
                "{got:?}"
            );
        }
    }
    // Taking away the known layout or its explicit size proves no element start,
    // for either an address or a known-width field access.
    for (offset, width) in [(0, Value::Null), (12, json!(2))] {
        m["globals"]["addresses"] = measurement(offset, width);
        for remove in ["structures", "size"] {
            let mut broken = doc.clone();
            if remove == "structures" {
                broken.remove("structures");
            } else {
                broken["structures"][0]
                    .as_object_mut()
                    .unwrap()
                    .remove("size");
            }
            let got = check(&broken, Some(&m));
            assert!(
                got.faults
                    .iter()
                    .any(|f| f.code == annotations::ACCESS_INSIDE_A_SCALAR),
                "{got:?}"
            );
        }
    }
}

/// A scalar covers the bytes its type's size gives, not the range offered around it: a `uint8_t`
/// whose next byte is read on its own is one byte, the next left unnamed; a `uint16_t` there covers
/// both, and the read at +1 begins inside it. The controls: a `uint8_t` held to two bytes is
/// refused for its size, and a `uint8_t` where a 2-byte access begins is refused naming that
/// access, which no one-byte value holds.
#[test]
fn a_scalar_covers_the_bytes_its_type_gives() {
    let m = byte_flags();
    let codes = |doc: &Map<String, Value>| {
        let report = check(doc, Some(&m));
        report
            .faults
            .into_iter()
            .map(|f| (f.at, f.code, f.message))
            .collect::<Vec<_>>()
    };
    // uint8_t over its one byte: accepted, the read at +1 is the next byte's, unnamed.
    assert_eq!(
        Vec::<(String, &str, String)>::new(),
        codes(&typed_scalar_doc("0x4040", 1, "uint8_t"))
    );
    let a = annotations::Annotations::of(&typed_scalar_doc("0x4040", 1, "uint8_t"));
    assert!(a.global_at(0x4040).is_some() && a.global_at(0x4041).is_none());
    // Control: uint8_t held to the two bytes offered is refused for its size.
    let got = codes(&typed_scalar_doc("0x4040", 2, "uint8_t"));
    assert!(
        got.iter()
            .any(|(at, c, _)| *c == "bad-size" && at == "globals[0].type"),
        "{got:?}"
    );
    // uint16_t covers both bytes: the read at +1 begins inside it.
    let got = codes(&typed_scalar_doc("0x4040", 2, "uint16_t"));
    assert!(
        got.iter().all(|(_, c, _)| *c != "bad-size")
            && got
                .iter()
                .any(|(_, c, m)| *c == "access-inside-a-scalar" && m.contains("0x1064")),
        "{got:?}"
    );
    // Control: a uint8_t where a 2-byte write begins is refused, naming that write.
    let got = codes(&typed_scalar_doc("0x4050", 1, "uint8_t"));
    assert!(
        got.iter().any(|(_, c, m)| *c == "access-across-the-range"
            && m.contains("2-byte write")
            && m.contains("0x1074")
            && m.contains("is 1 byte")),
        "{got:?}"
    );
}

/// ATL-39: an unexported function's prototype rides on its entry: a return type and parameters,
/// each a type as names/ spells one and a C identifier, read back as the decompiler is told it.
/// Each refusal is planted in the file the check accepts, which is its control; and a prototype
/// in a file for another image applies no more than its names.
#[test]
fn an_unexported_function_s_prototype_is_read_and_checked() {
    let mut doc = good();
    entry(&mut doc, "functions", 0)["returns"] = json!("int32_t");
    entry(&mut doc, "functions", 0)["params"] =
        json!([{"name": "session", "type": "void *"}, {"name": "flags", "type": "uint32_t"}]);
    assert_eq!(Vec::<(String, &str)>::new(), codes(&doc));
    let text = write(&doc, &annotations::default_preamble("libSceIme"));
    let back = read(&text).expect("reads back");
    let a = annotations::Annotations::of(&back);
    let p = a.prototypes.get(&0x7ab0).expect("a prototype");
    assert_eq!(
        "int32_t ime_helper(void *session, uint32_t flags)",
        p.declared("ime_helper")
    );
    let void = annotations::Prototype {
        returns: "void".into(),
        params: vec![],
    };
    assert_eq!("void f(void)", void.declared("f"));
    // atl-107.71: a function pointer is declared around the name, its own and the function's.
    let callback = annotations::Prototype {
        returns: "void (*)(int)".into(),
        params: vec![("void *(*)(void *)".into(), "start".into())],
    };
    assert_eq!(
        "void (*f(void *(*start)(void *)))(int)",
        callback.declared("f")
    );
    // The control: an entry with a name alone has no prototype.
    assert!(annotations::Annotations::of(&good()).prototypes.is_empty());

    for (plant, code, at) in [
        (
            json!({"returns": "int ("}),
            "bad-type",
            "functions[0].returns",
        ),
        (
            json!({"params": [{"name": "x", "type": "int"}]}),
            "bad-entry",
            "functions[0].params",
        ),
        (
            json!({"returns": "int", "params": [{"name": "1x", "type": "int"}]}),
            "bad-name",
            "functions[0].params[0]",
        ),
        (
            json!({"returns": "int", "params": [{"name": "x", "type": "void"}]}),
            "bad-type",
            "functions[0].params[0].type",
        ),
        (
            json!({"returns": "int", "params": [{"name": "x", "type": "void (*)(int"}]}),
            "bad-type",
            "functions[0].params[0].type",
        ),
        (
            json!({"returns": "void (*)()"}),
            "bad-type",
            "functions[0].returns",
        ),
        (
            json!({"returns": "int", "params": [{"name": "x", "type": "int"}, {"name": "x", "type": "char *"}]}),
            "duplicate",
            "functions[0].params[1]",
        ),
        (
            json!({"returns": "int", "params": [{"name": "x", "type": "int", "doc": "d"}]}),
            "unknown-key",
            "functions[0].params[0].doc",
        ),
    ] {
        let mut bad = good();
        for (k, v) in plant.as_object().expect("an object") {
            entry(&mut bad, "functions", 0)[k] = v.clone();
        }
        reject(&bad, code, at);
    }

    // decision-38: another image's file applies nothing, a prototype no more than a name.
    doc["image"]["sha256"] = json!("0".repeat(64));
    let sha = measured()["image"]["sha256"]
        .as_str()
        .expect("a sha")
        .to_string();
    assert!(annotations::for_image(&doc, &sha).is_err());
}

/// ATL-44: a field's size follows its type, by the size the check holds a type to: a pointer 8,
/// `int` 4, `int [11]` 44, a structure of the file its own size, `struct` or not. The controls: a
/// type this tool cannot size gives none, and a structure the file does not have is unknown too.
#[test]
fn a_field_s_type_gives_its_size() {
    let doc = tiny_doc();
    let size = |t: &str| annotations::field_type_size(&doc, t);
    assert_eq!(Some(8), size("const char *"));
    assert_eq!(Some(4), size("int"));
    assert_eq!(Some(44), size("int [11]"));
    assert_eq!(Some(16), size("TinyState"));
    assert_eq!(Some(32), size("struct TinyState [2]"));
    assert_eq!(None, size("NoSuchState"));
    assert_eq!(None, size(""));
    // The check holds a field to the same size: int [11] over 8 bytes is refused, int over 4 not.
    let codes = |ty: &str| {
        tiny_codes(
            &plant_structure(&|s| s["fields"][0]["type"] = json!(ty)),
            Some(tiny()),
        )
    };
    assert!(codes("int [11]")
        .iter()
        .any(|(a, c)| *c == "bad-size" && a.contains("fields[0].type")));
    assert!(!codes("int").iter().any(|(_, c)| *c == "bad-size"));
    assert!(!codes("pid_t").iter().any(|(_, c)| *c == "bad-size"));
    for ty in ["off_t", "mode_t"] {
        assert!(
            codes(ty)
                .iter()
                .any(|(a, c)| *c == "bad-size" && a.contains("fields[0].type")),
            "{ty}"
        );
    }
}

/// ATL-45: several register definitions of one function may share a name (one variable a person
/// split out) when they share a type; a stack slot's ranges (`from`, `to`) name it between them,
/// read back as the local's range, the whole slot's entry beside them. Each planted against the
/// good file: two types under one name, a register's `from`, a range backwards or half-given, two
/// ranges of one slot overlapping, and a range sharing a register's name.
#[test]
fn a_split_shares_a_name_and_a_slot_is_named_by_its_ranges() {
    let with = |extra: Vec<Value>| {
        let mut doc = good();
        doc["locals"].as_array_mut().expect("a list").extend(extra);
        doc
    };
    let value = |at: &str, name: &str, ty: Option<&str>| {
        let mut v = json!({"function": UNEXPORTED, "register": "RAX", "at": at, "name": name,
                           "sources": [source(&["name", "type"])]});
        if let Some(t) = ty {
            v["type"] = json!(t);
        }
        v
    };
    let range = |from: &str, to: &str, name: &str| {
        json!({"function": UNEXPORTED, "stack": "-0x40", "from": from, "to": to, "name": name,
               "type": "uint64_t", "sources": [source(&["name", "type"])]})
    };
    // Shared by two definitions of one type: one variable.
    let doc = with(vec![
        value("0x7ad0", "progname", Some("const char *")),
        value("0x7ae0", "progname", Some("const char *")),
        range("0x7ab4", "0x7ac0", "mib_len"),
        range("0x7ac4", "0x7ad8", "dmem_info"),
    ]);
    assert_eq!(Vec::<(String, &str)>::new(), codes(&doc));
    let a = annotations::Annotations::of(&doc);
    let ranges: Vec<_> = a.locals.iter().filter_map(|l| l.range).collect();
    assert_eq!(vec![(0x7ab4, 0x7ac0), (0x7ac4, 0x7ad8)], ranges);
    let text = write(&doc, &annotations::default_preamble("libSceIme"));
    assert_eq!(codes(&doc), codes(&read(&text).expect("reads back")));

    reject(
        &with(vec![
            value("0x7ad0", "progname", Some("const char *")),
            value("0x7ae0", "progname", Some("int")),
        ]),
        "duplicate",
        "locals[3]",
    );
    let mut doc = with(vec![value("0x7ad0", "progname", None)]);
    entry(&mut doc, "locals", 2)["from"] = json!("0x7ad0");
    entry(&mut doc, "locals", 2)["to"] = json!("0x7ae0");
    reject(&doc, "bad-range", "locals[2]");
    reject(
        &with(vec![range("0x7ac0", "0x7ab4", "back")]),
        "bad-range",
        "locals[2]",
    );
    let mut doc = with(vec![range("0x7ab4", "0x7ac0", "half")]);
    entry(&mut doc, "locals", 2)
        .as_object_mut()
        .expect("an object")
        .remove("to");
    reject(&doc, "bad-range", "locals[2]");
    reject(
        &with(vec![
            range("0x7ab4", "0x7ac0", "mib_len"),
            range("0x7abc", "0x7ad8", "dmem_info"),
        ]),
        "overlap",
        "locals[3]",
    );
    reject(
        &with(vec![
            value("0x7ad0", "shared", None),
            range("0x7ab4", "0x7ac0", "shared"),
        ]),
        "duplicate",
        "locals[3]",
    );
}

/// Union overlap is explicit: removing kind restores the structure overlap check. Every other
/// planted error starts from the same accepted, wholly synthetic annotation.
#[test]
fn unions_have_zero_offsets_and_the_largest_members_size() {
    let mut doc = good();
    doc.remove("locals");
    doc.remove("functions");
    doc.insert("structures".into(), json!([{"id":"str_11009358995380489fb809bbfaeddf0fb6a495d3d1739d817d6b8c14bc6ade4b",
        "kind": "union", "name": "Scratch", "size": 32,
        "sources": [source(&["structure"])],
        "fields": [
            {"offset": 0, "size": 8, "name": "count", "type": "size_t", "sources": [source(&["name", "type"])]},
            {"offset": 0, "size": 32, "name": "path", "type": "char [32]", "sources": [source(&["name", "type"])]}
        ]
    }]));
    assert!(
        check(&doc, None).faults.is_empty(),
        "{:?}",
        check(&doc, None)
    );
    let a = annotations::Annotations::of(&doc);
    assert!(a.structures[0].union);
    assert_eq!(32, a.structures[0].size);
    assert_eq!(
        Some(32),
        annotations::field_type_size(&doc, "union Scratch")
    );
    assert_eq!(doc, read(&write(&doc, "")).expect("round trip"));
    let broken = |change: fn(&mut Value), code: &str| {
        let mut copy = doc.clone();
        change(&mut copy["structures"][0]);
        assert!(
            check(&copy, None).faults.iter().any(|f| f.code == code),
            "{}: {:?}",
            code,
            check(&copy, None)
        );
    };
    broken(
        |s| {
            s.as_object_mut().unwrap().remove("kind");
        },
        "overlap",
    );
    broken(|s| s["fields"][1]["offset"] = json!(1), "bad-offset");
    broken(|s| s["size"] = json!(40), "bad-size");
    broken(|s| s["fields"][1]["size"] = json!(31), "bad-size");
    broken(|s| s["fields"][1]["name"] = json!("count"), "duplicate");
    broken(|s| s["kind"] = json!("guess"), "bad-kind");
    broken(
        |s| {
            s["fields"][1].as_object_mut().unwrap().remove("sources");
        },
        "missing-source",
    );
}

/// A union's inferred extent sizes global instances and stack locals too. Without kind, the
/// overlapping alternatives are refused; an unknown union type is also refused.
#[test]
fn union_types_resolve_for_globals_and_locals() {
    let mut doc = good();
    doc.remove("functions");
    doc.insert("structures".into(), json!([{"id":"str_11009358995380489fb809bbfaeddf0fb6a495d3d1739d817d6b8c14bc6ade4b", "name": "Scratch", "kind": "union", "fields": [
        {"offset": 0, "size": 8, "name": "count", "type": "uint64_t", "sources": [source(&["name", "type"])]},
        {"offset": 0, "size": 32, "name": "path", "type": "char [32]", "sources": [source(&["name", "type"])]}
    ], "sources": [source(&["structure"])]}]));
    doc.insert("locals".into(), json!([{"function": "0x100", "stack": "-0x40", "name": "scratch", "type": "union Scratch", "sources": [source(&["name", "type"])]}]));
    doc.insert("globals".into(), json!([{"name": "global_scratch", "at": "0x200", "type": "union Scratch", "count": 2, "sources": [source(&["name", "type"])]}]));
    assert_eq!("Scratch", annotations::type_name("union Scratch"));
    assert!(
        check(&doc, None).faults.is_empty(),
        "{:?}",
        check(&doc, None)
    );
    let a = annotations::Annotations::of(&doc);
    assert_eq!(64, a.globals[0].size);
    assert_eq!(2, a.globals[0].count);
    assert_eq!(Some("union Scratch"), a.locals[0].ty.as_deref());
    doc["locals"][0]["type"] = json!("union Missing");
    assert!(check(&doc, None)
        .faults
        .iter()
        .any(|f| f.code == "unknown-structure"));
    doc["locals"][0]["type"] = json!("union Scratch");
    doc["structures"][0].as_object_mut().unwrap().remove("kind");
    assert!(check(&doc, None).faults.iter().any(|f| f.code == "overlap"));
}

/// An access may cross the end of a shorter alternative while remaining wholly inside the
/// union's largest member. Shrinking that member makes the same synthetic accesses fail.
#[test]
fn global_union_accesses_are_held_to_the_whole_union() {
    let mut doc = tiny_doc();
    doc["structures"][0] = json!({"id":"str_2897d55d63a478d726cd54ba8d38364d15e1083b06f040f5bf6a0265e8866fb8", "name": "TinyState", "kind": "union", "fields": [
        {"offset": 0, "size": 4, "name": "word", "type": "uint32_t", "sources": [tiny_source(&["name", "type"])]},
        {"offset": 0, "size": 16, "name": "bytes", "type": "uint8_t [16]", "sources": [tiny_source(&["name", "type"])]}
    ], "sources": [tiny_source(&["structure"])]});
    assert!(
        tiny_codes(&doc, Some(tiny())).is_empty(),
        "{:?}",
        tiny_codes(&doc, Some(tiny()))
    );
    doc["structures"][0]["fields"][1]["size"] = json!(12);
    doc["structures"][0]["fields"][1]["type"] = json!("uint8_t [12]");
    assert!(tiny_codes(&doc, Some(tiny()))
        .iter()
        .any(|(_, c)| *c == "access-across-the-range"));
}

#[test]
fn model_readings_in_annotations_round_trip_and_require_address_and_instruction() {
    let mut doc = good();
    for section in ["functions", "locals"] {
        for entry in doc[section].as_array_mut().unwrap() {
            for source in entry["sources"].as_array_mut().unwrap() {
                source["kind"] = json!("model-reading");
                source["model"] = json!("example/model");
                source["insn"] = json!("mov eax, 1");
            }
        }
    }
    assert!(codes(&doc).is_empty(), "{:?}", codes(&doc));
    let written = write(&doc, "");
    let reloaded = read(&written).unwrap();
    assert_eq!(write(&reloaded, ""), written);
    // The writer sorts locals by storage; compare entries by identity, not their position.
    for section in ["functions", "locals"] {
        let before = doc[section].as_array().unwrap();
        let after = reloaded[section].as_array().unwrap();
        assert_eq!(before.len(), after.len());
        assert!(before.iter().all(|entry| after.contains(entry)));
    }
    for section in ["functions", "locals"] {
        for key in ["model", "image", "at", "insn"] {
            for value in [None, Some(json!("")), Some(json!("  ")), Some(json!(42))] {
                let mut broken = doc.clone();
                let source = &mut broken[section][0]["sources"][0];
                match value {
                    None => {
                        source.as_object_mut().unwrap().remove(key);
                    }
                    Some(v) => {
                        source[key] = v;
                    }
                }
                reject(&broken, "bad-source", &format!("{section}[0].sources[0]"));
            }
        }
    }
}

/// Nothing holds a field of an image's own structure to a run, so none backs its type
/// (atl-107.94). The control is a reading in its place.
#[test]
fn no_run_backs_the_type_of_an_images_own_field() {
    let typed = |by: Value| {
        let mut doc = good();
        let read = json!({"for": ["structure", "name"], "kind": "reading", "image": "synthetic",
                          "at": "0x10"});
        doc.insert(
            "structures".into(),
            json!([{
            "id": format!("str_{}", "1".repeat(64)), "name": "SyntheticSlot", "size": 8,
            "sources": [read],
            "fields": [{"offset": 0, "size": 4, "name": "state", "type": "uint32_t",
                        "sources": [{"for": ["name"], "kind": "reading", "image": "synthetic",
                                     "at": "0x10"}, by]}]}]),
        );
        doc
    };
    let read = json!({"for": ["type"], "kind": "reading", "image": "synthetic", "at": "0x10"});
    assert!(
        codes(&typed(read.clone())).is_empty(),
        "{:?}",
        codes(&typed(read))
    );
    let run = json!({"for": ["type"], "kind": "model-run", "model": "synthetic/model",
                     "run": "no-such-run", "tag": "no-such-tag"});
    reject(
        &typed(run),
        "bad-source",
        "structures[0].fields[0].sources[1]",
    );
}

#[test]
fn reading_reasons_round_trip_and_require_an_identity_reason_and_source() {
    let mut d = good();
    d.insert("reading_open".into(), serde_json::json!([{
        "function": "0x10", "item": "variable:param_2", "reason": "Needs a caller",
        "sources": [{"for": ["reason"], "kind": "model-reading", "model": "synthetic/model", "image": "synthetic.sprx", "at": "0x10", "insn": "ret"}]
    }]));
    assert!(check(&d, None).faults.is_empty(), "{:?}", check(&d, None));
    let text = write(&d, "");
    let back = read(&text).unwrap();
    assert_eq!(back["reading_open"], d["reading_open"]);
    assert_eq!(write(&back, ""), text);
    for key in ["function", "item", "reason", "sources"] {
        let mut bad = d.clone();
        bad["reading_open"][0].as_object_mut().unwrap().remove(key);
        assert!(!check(&bad, None).faults.is_empty(), "missing {key}");
    }
    for reason in ["", "  ", "two\nlines"] {
        let mut bad = d.clone();
        bad["reading_open"][0]["reason"] = reason.into();
        assert!(!check(&bad, None).faults.is_empty(), "bad {reason:?}");
    }
    let mut duplicate = d.clone();
    let e = duplicate["reading_open"][0].clone();
    duplicate
        .get_mut("reading_open")
        .unwrap()
        .as_array_mut()
        .unwrap()
        .push(e);
    assert!(check(&duplicate, None)
        .faults
        .iter()
        .any(|f| f.code == "duplicate"));
}

#[test]
fn image_owned_documents_validate_for_every_library_with_base_and_foreign_image_controls() {
    let mut doc = good();
    doc.remove("library");
    let mut other = measured();
    other["library"] = json!("libSyntheticSecond");
    for measured in [measured(), other.clone()] {
        assert!(check(&doc, Some(&measured)).faults.is_empty());
    }
    let text = write(&doc, "");
    let back = read(&text).unwrap();
    assert_eq!(text, write(&back, ""));
    assert!(check(&back, Some(&other)).faults.is_empty());
    // Base files still name one library.
    assert!(check(&good(), Some(&other))
        .faults
        .iter()
        .any(|f| f.code == "wrong-library"));
    // An image-owned file still cannot cross image boundaries.
    other["image"]["source_path"] = json!("/synthetic/foreign.sprx");
    assert!(check(&doc, Some(&other))
        .faults
        .iter()
        .any(|f| f.code == "image-mismatch"));
    doc.insert("library".into(), json!(""));
    assert!(check(&doc, None).faults.iter().any(|f| f.at == "library"));
}

#[test]
fn reading_fingerprints_are_optional_but_hold_the_c_type_and_first_use() {
    let mut doc = good();
    doc.insert(
        "reading_open".into(),
        json!([{
            "function":"0x10", "item":"variable:uVar1", "reason":"Needs a caller",
            "fingerprint":{"type":"uint32_t *", "first_use":"0x20"},
            "sources":[{"for":["reason"],"kind":"reading","image":"synthetic.sprx","at":"0x10"}]
        }]),
    );
    assert!(check(&doc, None).faults.is_empty());
    assert_eq!(
        read(&write(&doc, "")).unwrap()["reading_open"],
        doc["reading_open"]
    );
    // Each malformed field is rejected against the same valid entry above.
    for fingerprint in [
        json!(null),
        json!(false),
        json!({"type":null,"first_use":"0x20"}),
        json!({"type":" ","first_use":"0x20"}),
        json!({"type":"two\nlines","first_use":"0x20"}),
        json!({"type":42,"first_use":"0x20"}),
        json!({"type":"uint32_t","first_use":"not an address"}),
        json!({"type":"uint32_t","first_use":32}),
        json!({"type":"uint32_t","first_use":"0x20","extra":true}),
    ] {
        let mut bad = doc.clone();
        bad["reading_open"][0]["fingerprint"] = fingerprint.clone();
        assert!(!check(&bad, None).faults.is_empty(), "{fingerprint}");
    }
    // A part the C did not give is absent, never invented.
    for fingerprint in [
        json!({}),
        json!({"type":"uint32_t"}),
        json!({"first_use":"0x20"}),
    ] {
        let mut partial = doc.clone();
        partial["reading_open"][0]["fingerprint"] = fingerprint.clone();
        assert!(check(&partial, None).faults.is_empty(), "{fingerprint}");
    }
    let mut stable = doc.clone();
    stable["reading_open"][0]["item"] = json!("local:register:RAX:0x10");
    assert!(!check(&stable, None).faults.is_empty());
    // Legacy variable entries and stable storage keys remain valid without a fingerprint.
    for mut valid in [doc, stable] {
        valid["reading_open"][0]
            .as_object_mut()
            .unwrap()
            .remove("fingerprint");
        assert!(check(&valid, None).faults.is_empty());
    }
}

/// atl-107.75: what annotations/ says goes to the decompiler's console, which reads a command a
/// line. A control character is refused in every type and every name of a file, at either end of it
/// too, and the fault says why. The controls: each spelling with a space in its place, or without it,
/// is accepted.
#[test]
fn a_control_character_is_refused_in_every_type_and_name() {
    let mut whole = tiny_doc();
    whole.insert(
        "functions".into(),
        json!([{"address": "0x7f0", "name": "tiny_helper", "returns": "void *",
                "params": [{"name": "state", "type": "void *"}],
                "sources": [tiny_source(&["name", "returns", "params"])]}]),
    );
    whole.insert(
        "locals".into(),
        json!([{"function": "0x7f0", "stack": "-0x40", "name": "slot", "type": "void *",
                "sources": [tiny_source(&["name", "type"])]}]),
    );
    whole["structures"][0]["fields"][2]["type"] = json!("void *");
    whole["structures"][0]["fields"][2]["sources"] = json!([tiny_source(&["name", "type"])]);
    let faults = |doc: &Map<String, Value>| check(doc, None).faults;
    assert!(faults(&whole).is_empty(), "{:#?}", faults(&whole));
    let planted = |pointer: &str, text: &str| {
        let mut doc = Value::Object(whole.clone());
        *doc.pointer_mut(pointer).expect(pointer) = json!(text);
        faults(doc.as_object().expect("an object"))
    };
    for (pointer, at) in [
        ("/functions/0/returns", "functions[0].returns"),
        ("/functions/0/params/0/type", "functions[0].params[0].type"),
        ("/locals/0/type", "locals[0].type"),
        ("/globals/0/type", "globals[0].type"),
        (
            "/structures/0/fields/2/type",
            "structures[0].fields[2].type",
        ),
    ] {
        let ty = Value::Object(whole.clone());
        let ty = ty.pointer(pointer).and_then(Value::as_str).expect(pointer);
        for c in [
            '\n', '\r', '\t', '\u{3}', '\u{1b}', '\u{7f}', '\u{85}', '\u{2028}',
        ] {
            for spelling in [
                format!("{ty}{c}"),
                format!("{c}{ty}"),
                format!("{ty}{c}echo"),
            ] {
                let got = planted(pointer, &spelling);
                assert!(
                    got.iter().any(|f| f.code == "bad-type"
                        && f.at == at
                        && f.message.contains("control character")),
                    "{spelling:?} at {at}: {got:#?}"
                );
            }
        }
        // The control: a space is no fault.
        assert_eq!(0, planted(pointer, &format!("{ty} ")).len(), "{at}");
    }
    for (pointer, at) in [
        ("/functions/0/name", "functions[0]"),
        ("/functions/0/params/0/name", "functions[0].params[0]"),
        ("/locals/0/name", "locals[0]"),
        ("/globals/0/name", "globals[0]"),
        ("/structures/0/name", "structures[0]"),
        ("/structures/0/fields/2/name", "structures[0].fields[2]"),
    ] {
        for name in ["other\necho", "other\n", "\u{3}other", "two words", "a;b"] {
            let got = planted(pointer, name);
            assert!(
                got.iter()
                    .any(|f| f.code == "bad-name" && f.at.starts_with(at)),
                "{name:?} at {at}: {got:#?}"
            );
        }
    }
}

/// atl-107.75: a file no check has passed still gives what is well named; an entry whose name is no
/// C identifier is left out and said, its characters escaped. The control: the same file as it is.
#[test]
fn an_entry_with_a_bad_name_is_left_out_and_said() {
    let doc = good();
    let a = annotations::Annotations::of(&doc);
    assert!(a.misnamed.is_empty(), "{:?}", a.misnamed);
    assert_eq!((1, 2), (a.labels.len(), a.locals.len()));

    let mut bad = doc;
    entry(&mut bad, "functions", 0)["name"] = json!("ime\necho");
    entry(&mut bad, "locals", 0)["name"] = json!("a b");
    let a = annotations::Annotations::of(&bad);
    assert_eq!((0, 1), (a.labels.len(), a.locals.len()));
    assert_eq!(2, a.misnamed.len(), "{:?}", a.misnamed);
    assert!(
        a.misnamed[0].contains("0x7ab0") && a.misnamed[0].contains("\"ime\\necho\""),
        "{:?}",
        a.misnamed
    );
    assert!(a.misnamed.iter().all(|m| !m.contains(char::is_control)));
}

/// atl-107.48: an array the code reaches only by an index, `tiny_state` made four `TinyState`:
/// measured/ holds the taken address alone, and what its elements are comes of the indexed accesses
/// of any function of the image.
fn indexed_codes(
    count: u64,
    indexed: impl Fn(u64) -> Vec<stepped::Access>,
) -> Vec<(String, &'static str)> {
    let at = tiny_state();
    let mut measured = tiny().clone();
    measured["globals"]["addresses"] = json!([{
        "address": format!("{at:#x}"),
        "accesses": [{"access": "address", "at": "0x40", "function": "0x40", "via": "rip",
                      "width": null}],
    }]);
    let mut doc = tiny_doc();
    doc["globals"] = json!([doc["globals"][0]]);
    doc["globals"][0]["count"] = json!(count);
    let all = indexed(at);
    let read = |range: std::ops::Range<u64>| {
        let inside = all.iter().filter(|a| range.contains(&a.address));
        inside.cloned().collect::<Vec<_>>()
    };
    let report = annotations::check_with(&doc, Some(&measured), &stepped::Stepped::Read(&read));
    assert!(report.pending.is_empty(), "{:?}", report.pending);
    // Without the image nothing is contradicted, and each field but the first, at the address taken, is said to wait.
    let unread = stepped::Stepped::Unread("synthetic: no store");
    let unread = annotations::check_with(&doc, Some(&measured), &unread);
    if count > 1 {
        assert_eq!(unread.faults, []);
        assert_eq!(unread.pending.len(), 2);
        assert!(unread
            .pending
            .iter()
            .all(|p| p.message.contains("synthetic: no store")));
    } else {
        assert_eq!((unread.faults.len(), unread.pending.len()), (2, 0));
    }
    report.faults.into_iter().map(|f| (f.at, f.code)).collect()
}

fn stepping(
    address: u64,
    function: u64,
    access: &'static str,
    width: u64,
    step: u64,
) -> stepped::Access {
    stepped::Access {
        address,
        at: function + 8,
        function,
        access,
        width: Some(width),
        fill: None,
        piece: false,
        through: Vec::new(),
        steps: vec![stepped::Step {
            bytes: step,
            bound: None,
        }],
    }
}

#[test]
fn an_array_is_held_to_the_accesses_that_step_by_its_element() {
    // A writer and two readers, each a function of its own.
    let fields = |at: u64, step| {
        vec![
            stepping(at, 0x100, "write", 4, step),
            stepping(at + 4, 0x200, "read", 4, step),
            stepping(at + 8, 0x300, "read", 8, step),
        ]
    };
    let codes = |got: &[(String, &'static str)]| got.iter().map(|(_, c)| *c).collect::<Vec<_>>();
    assert_eq!(indexed_codes(4, |at| fields(at, 16)), []);
    // The controls. No access in the range but the address taken: no field begins at one.
    let none = indexed_codes(4, |_| Vec::new());
    assert_eq!(codes(&none), ["field-not-at-an-access-start"; 2]);
    // An access outside the range is none in it.
    let outside = indexed_codes(4, |at| fields(at + 0x100, 16));
    assert_eq!(codes(&outside), ["field-not-at-an-access-start"; 2]);
    // One reader less, and its field alone has nothing.
    let less = indexed_codes(4, |at| fields(at, 16)[..2].to_vec());
    assert_eq!(codes(&less), ["field-not-at-an-access-start"]);
    assert!(less[0].0.contains("(c)"), "{less:?}");
    // Steps of another size support nothing, and are said.
    let other = indexed_codes(4, |at| fields(at, 24));
    assert!(
        codes(&other).contains(&annotations::STEP_NOT_THE_ELEMENT),
        "{other:?}"
    );
    assert!(codes(&other).contains(&"field-not-at-an-access-start"));
    // One structure is no array: an index is no evidence of it.
    let one = indexed_codes(1, |at| fields(at, 16));
    assert_eq!(codes(&one), ["field-not-at-an-access-start"; 2]);
}

#[test]
fn an_indexed_access_crosses_no_field_and_no_element() {
    let with = |offset: u64, width| {
        move |at: u64| {
            vec![
                stepping(at, 0x100, "write", 4, 16),
                stepping(at + 4, 0x200, "read", 4, 16),
                stepping(at + 8, 0x300, "read", 8, 16),
                stepping(at + offset, 0x400, "write", width, 16),
            ]
        }
    };
    let across = indexed_codes(4, with(0, 8));
    assert!(
        across.iter().all(|(_, c)| *c == "access-across-fields"),
        "{across:?}"
    );
    assert_eq!(across.len(), 2);
    // A clear of the whole element crosses nothing, and begins no field (decision-21); a store of
    // anything else as wide, the control, crosses all three.
    for (fill, crossed) in [(Some(0), 0), (Some(0xff), 0), (None, 3)] {
        let all = |at: u64| {
            let mut all = with(0, 16)(at);
            all[3].fill = fill;
            all
        };
        assert_eq!(indexed_codes(4, all).len(), crossed);
        // Without the reader of `c`, the clear alone does not begin it.
        let alone = indexed_codes(4, |at| {
            vec![stepped::Access {
                fill: Some(0),
                ..stepping(at + 4, 0x400, "write", 12, 16)
            }]
        });
        assert_eq!(alone.len(), 2, "{alone:?}");
    }
    // A store of zero wider than 8 bytes is a clear whatever field it cuts, as in names/; of another
    // byte, the control, it crosses the field at 8.
    let cut = |fill| {
        move |at: u64| {
            let mut all = with(0, 12)(at);
            all[3].fill = Some(fill);
            all
        }
    };
    assert_eq!(indexed_codes(4, cut(0)), []);
    assert_ne!(indexed_codes(4, cut(0xff)), []);
    // One byte repeated over the fields at 0 and 4 is a clear there, and as wide as the field at 8 it
    // begins that one: the rule of names/ (atl-107.84).
    let repeated = |offset| {
        move |at: u64| {
            let mut all = with(offset, 8)(at);
            all[3].fill = Some(0xff);
            all
        }
    };
    assert_eq!(indexed_codes(4, repeated(0)), []);
    let only = |at: u64| repeated(8)(at)[3..].to_vec();
    let began = indexed_codes(4, only);
    assert!(began.iter().all(|(place, _)| !place.contains("(c)")));
    assert_eq!(began.len(), 1, "{began:?}");
    // A piece of a copy begins none, and crosses a boundary as any access does.
    let piece = |offset, width| {
        move |at: u64| {
            let mut all = with(offset, width)(at);
            all[3].piece = true;
            all
        }
    };
    let only = |at: u64| piece(8, 8)(at)[3..].to_vec();
    let begun = |at: u64| with(8, 8)(at)[3..].to_vec();
    assert_eq!(indexed_codes(4, only).len(), 2);
    assert_eq!(indexed_codes(4, begun).len(), 1);
    assert_eq!(indexed_codes(4, piece(8, 8)), []);
    let across = indexed_codes(4, piece(0, 8));
    assert!(across.iter().all(|(_, c)| *c == "access-across-fields"));
    assert_eq!(across.len(), 2);
    let edge = indexed_codes(4, with(12, 8));
    assert_eq!(edge.len(), 1);
    assert_eq!(edge[0].1, "access-across-the-range");
    // The control: whole in a field, and in a later element.
    assert_eq!(indexed_codes(4, with(16 + 8, 8)), []);
}
