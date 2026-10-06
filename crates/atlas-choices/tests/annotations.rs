// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi decision-38, ABI-153: annotations/<platform>/<firmware>/<library>.yaml, read, written and
//! checked. Every refusal is planted in a file the check otherwise accepts, which is its control.
//! The label rules are ps4-abi ABI-76's, moved here from names/.

use std::sync::OnceLock;

mod support;

use atlas_choices::annotations::{self, check, read, write, Register, Storage};
use serde_json::{json, Map, Value};

fn measured() -> Value {
    atlas_testkit::reference::json("measured/libSceIme.json")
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
                "candidates": {"ranges": [{"start": "0x4000", "end": "0x4010", "functions": [set, get]}]},
                "addresses": [
                    {"address": "0x4000", "accesses": [access(4, "write", "0x1014"), access(4, "read", "0x1044")]},
                    {"address": "0x4004", "accesses": [access(4, "read", "0x1048")]},
                    {"address": "0x4008", "accesses": [access(8, "write", "0x1018")]},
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

/// tiny_state named as tiny.c declares it: a (+0, 4), b (+4, 4), c (+8, 8).
fn tiny_doc() -> Map<String, Value> {
    let m = tiny();
    let mut doc = annotations::empty(
        "libSceTiny",
        m["image"]["source_path"].as_str().expect("a path"),
        m["image"]["sha256"].as_str().expect("a sha256"),
    );
    let field = |offset: u64, size: u64, name: &str| json!({"offset": offset, "size": size, "name": name, "sources": [tiny_source(&["name"])]});
    doc.insert(
        "globals".into(),
        json!([{"structure": "TinyState", "at": format!("{:#x}", tiny_state()), "size": 16,
                "fields": [field(0, 4, "a"), field(4, 4, "b"), field(8, 8, "c")],
                "sources": [tiny_source(&["structure"])]}]),
    );
    doc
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

fn refused_global(doc: &Map<String, Value>, code: &str, at: &str) {
    let got = tiny_codes(doc, Some(tiny()));
    assert!(
        got.iter().any(|(a, c)| *c == code && a.contains(at)),
        "expected {code} at {at}, got {got:?}"
    );
}

/// A global structure is checked for its own shape; each refusal planted in a file the check
/// accepts.
#[test]
fn a_global_structure_is_checked_for_its_shape() {
    assert_eq!(
        Vec::<(String, &str)>::new(),
        tiny_codes(&tiny_doc(), Some(tiny()))
    );
    refused_global(
        &plant_global(&|g| g["fields"][1]["offset"] = json!(2)),
        "overlap",
        "globals[0].fields[1]",
    );
    refused_global(
        &plant_global(&|g| g["fields"][2]["size"] = json!(12)),
        "outside",
        "globals[0].fields[2]",
    );
    refused_global(
        &plant_global(&|g| g["size"] = json!(0)),
        "bad-size",
        "globals[0].size",
    );
    refused_global(
        &plant_global(&|g| g["structure"] = json!("a b")),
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
}

/// ps4-abi ABI-153: a global structure is held to the measured accesses of its range (ps4-abi ABI-152) by the
/// rules a layout of names/ is held to (ps4-abi decision-21). tiny_state named as tiny.c declares it is
/// accepted; each contradiction is planted in it, and taking the measurement away holds nothing.
#[test]
fn a_global_structure_is_held_to_the_measured_accesses_of_its_range() {
    // A field where no access began: `b` moved to +6 and made 2 bytes (still inside its bytes).
    refused_global(
        &plant_global(&|g| {
            g["fields"][1]["offset"] = json!(6);
            g["fields"][1]["size"] = json!(2);
        }),
        "field-not-at-an-access-start",
        "globals[0].fields[1] (b)",
    );
    // An access across two fields: `a` split into two 2-byte fields, which the 4-byte write at +0
    // and the 4-byte read at +0 cross.
    let split = plant_global(&|g| {
        g["fields"][0]["size"] = json!(2);
        let mut hi = g["fields"][0].clone();
        hi["offset"] = json!(2);
        hi["name"] = json!("a_hi");
        g["fields"].as_array_mut().expect("fields").insert(1, hi);
    });
    refused_global(&split, "access-across-fields", "globals[0].fields[0] (a)");
    // The 8-byte write at +8 runs past a range of 12 bytes.
    refused_global(
        &plant_global(&|g| {
            g["size"] = json!(12);
            g["fields"].as_array_mut().expect("fields").truncate(2);
        }),
        "access-across-the-range",
        "globals[0]",
    );
    // A range no access touches.
    let far = format!("{:#x}", tiny_state() + 0x1000);
    refused_global(
        &plant_global(&|g| {
            g["at"] = json!(far);
            g["fields"] = json!([]);
        }),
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
    // What the decompiler is given: the structure and its fields, read from the file.
    let a = annotations::Annotations::of(&tiny_doc());
    let g = a
        .global_at(tiny_state() + 9)
        .expect("the structure over +9");
    assert_eq!(
        ("TinyState", Some("c")),
        (
            g.structure.as_str(),
            g.field_at(tiny_state() + 9).map(|f| f.name.as_str())
        )
    );
    assert!(a.global_at(tiny_state() + 16).is_none());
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
