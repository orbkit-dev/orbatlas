// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-161, decision-41: constant sets as the generator and the progress view see them. The gap
//! between what callers pass (ps4-abi ABI-160) and what a bound set names is shown by progress on the
//! argument, and a set reaches its header after the prototypes (decision-19). The sets' refusals and the gap itself are atlas-choices'
//! (its tests/constant_sets.rs). The measurement is tiny.c built with `TINY_CONSTANT_CALLER` as
//! ps4-abi ABI-160's ingest writes it (sceTinyClockGet's argument 0 passed 15 at two sites), written here in
//! measured/'s shape: the ingest is atlas-measure's (ATL-5.7).

mod ime;
mod support;

use std::collections::BTreeMap;

use atlas_choices::names;
use atlas_generate::progress::{self, Inputs};
use atlas_shared::nid;
use serde_json::{json, Map, Value};

const FREEBSD_11: &str = "5ed7eb0d97ba4436218e810f61bd059acba984c2";

/// sceTinyClockGet measured: two integer arguments, the first passed 15 by two 32-bit sites.
/// ⚠ Written here, never under measured/.
fn measured() -> Value {
    let site = |at: &str| json!({"caller": "tiny.oelf", "at": at, "bits": 32});
    json!({
        "schema": "ps4-abi/4",
        "library": "libSceTiny",
        "image": {"name": "libSceTiny.sprx", "source_path": "tests/synthetic/tiny.c",
                  "sha256": "7".repeat(64), "firmware": "n/a: built from tests/synthetic/tiny.c"},
        "functions": {
            nid("sceTinyClockGet"): {
                "nid": nid("sceTinyClockGet"), "library": "libSceTiny", "address": "0x1000",
                "call_constants": {"arguments": [
                    {"position": 0, "values": [{"value": "0xf", "sites": [site("0x2010"), site("0x2040")]}]}
                ]},
            },
        },
        "structures": {},
    })
}

fn source(what: &str) -> Value {
    json!({"for": [what], "kind": "freebsd", "commit": FREEBSD_11, "at": "sys/sys/time.h:401"})
}

/// A names file naming sceTinyClockGet, with the set `set` bound to its argument 0.
fn names_with(set: Value, binding: Value) -> Map<String, Value> {
    let text = "schema: \"ps4-abi-names/1\"\nlibrary: \"libSceTiny\"\n\nfunctions:\n- function: \
         \"sceTinyClockGet\"\n  returns: \"int32_t\"\n  params:\n  - {\"name\": \"clock\", \"type\": \
         \"int32_t\", \"sources\": [{\"for\": [\"name\", \"type\"], \"kind\": \"reading\", \"image\": \
         \"tiny.oelf\", \"at\": \"0x0\"}]}\n  - {\"name\": \"ts\", \"type\": \"void *\", \"sources\": \
         [{\"for\": [\"name\", \"type\"], \"kind\": \"reading\", \"image\": \"tiny.oelf\", \"at\": \
         \"0x0\"}]}\n  sources:\n  - {\"for\": [\"returns\"], \"kind\": \"reading\", \"image\": \
         \"tiny.oelf\", \"at\": \"0x0\"}\n";
    let mut doc = names::read(text).expect("a names file");
    doc.insert("constants".into(), json!([set]));
    doc.insert("bindings".into(), json!([binding]));
    doc
}

fn clock_set() -> Value {
    json!({"set": "clockid", "kind": "enum",
           "from": {"tree": "11", "header": "sys/sys/time.h", "prefix": "CLOCK_"}})
}

fn to_arg0(set: &str) -> Value {
    json!({"set": set, "function": "sceTinyClockGet", "param": 0, "sources": [source("binding")]})
}

/// AC3: bound to the set FreeBSD's family gives, the 15 callers pass is named and progress shows
/// argument 0's values established; bound to a person's set without it, 15 is the gap progress
/// shows. The control: with no binding, progress says nothing of values.
#[test]
fn a_value_callers_pass_that_the_bound_set_does_not_name_is_a_gap_on_the_argument() {
    let m = measured();
    let element = |doc: &Map<String, Value>| {
        let lib = progress::library(&Inputs {
            measured: &m,
            corpora: &[],
            hardware: None,
            names: doc,
            known: &BTreeMap::new(),
            pages: &[],
            headers: support::pinned().headers(),
            others: &atlas_generate::flows::Nothing,
        });
        lib.entries
            .iter()
            .flat_map(|e| e.row.progress.elements.iter())
            .find(|e| e.what == "arg 0 values")
            .cloned()
    };
    let named = names_with(clock_set(), to_arg0("clockid"));
    assert!(element(&named).expect("shown").established);
    let own = json!({"set": "clockid", "kind": "enum",
                     "values": [{"value": 1, "name": "ONE", "sources": [source("value")]}]});
    let gapped = names_with(own, to_arg0("clockid"));
    let shown = element(&gapped).expect("progress shows the argument's values");
    assert!(!shown.established, "{shown:#?}");
    assert!(
        shown.methods_text().contains("15"),
        "{}",
        shown.methods_text()
    );
    let mut unbound = named.clone();
    unbound.insert("bindings".into(), json!([]));
    assert!(element(&unbound).is_none());
}

/// decision-19 (amending ps4-abi decision-41's AC5, where a set reached no header): libSceIme's
/// header from the test names document, over its measurement written for the tests (tests/ime),
/// gains a constants section after its prototypes, outside `extern "C"`: FreeBSD's CLOCK_* by
/// including `<sys/time.h>`, not copied, and the person's MINE_ONE as a `#define` with its source. Everything before it is the same byte for byte, and the
/// header compiles against the pinned tree with FreeBSD's names defined. The control: with no set
/// the header has no constants section, includes no FreeBSD header and copies no CLOCK_ name.
#[test]
fn a_constant_set_reaches_its_header_after_the_prototypes() {
    let measured = ime::measured();
    let doc = names::read(
        &std::fs::read_to_string(atlas_testkit::synthetic("libSceIme.names.yaml"))
            .expect("the test names document"),
    )
    .expect("reads");
    let header = |d: &Map<String, Value>| {
        atlas_generate::generate::header_text(
            "libSceIme",
            &measured,
            d,
            "names/libSceIme.yaml",
            "measured/libSceIme.json",
            &Default::default(),
            support::pinned().headers(),
        )
        .expect("generates")
    };
    let plain = header(&doc);
    let mut with = doc.clone();
    let mut clockid = clock_set();
    clockid["base"] = json!("int32_t");
    with.insert(
        "constants".into(),
        json!([clockid, {"set": "mine", "kind": "flags", "base": "uint32_t",
               "values": [{"value": 1, "name": "MINE_ONE", "sources": [source("value")]}]}]),
    );
    with.insert(
        "bindings".into(),
        json!([{"set": "clockid", "type": "int32_t", "sources": [source("binding")]}]),
    );
    let text = header(&with);
    let section = text.find("/* --- constants").expect("a constants section");
    let closed = text
        .find("#ifdef __cplusplus\n}\n#endif")
        .expect("extern \"C\" closed");
    assert!(
        closed < section,
        "after the prototypes, outside extern \"C\""
    );
    // decision-24: each set's typedef before the structures; nothing else before the constants
    // changes.
    let types = text.find("/* --- types").expect("a types section");
    let structures = text.find("/* --- structures").expect("structures");
    assert!(types < structures, "{text}");
    assert!(
        text[types..structures].contains("typedef int32_t clockid;\n")
            && text[types..structures].contains("typedef uint32_t mine;\n"),
        "{text}"
    );
    let cut = format!("{}{}", &text[..types], &text[structures..]);
    let closed_cut = cut
        .find("#ifdef __cplusplus\n}\n#endif")
        .expect("extern \"C\" closed");
    let closed_plain = plain
        .find("#ifdef __cplusplus\n}\n#endif")
        .expect("extern \"C\" closed");
    assert_eq!(
        plain[..closed_plain],
        cut[..closed_cut],
        "nothing before it changes"
    );
    let lines: Vec<&str> = text[section..].lines().collect();
    assert!(lines.contains(&"#include <sys/time.h>"), "{text}");
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("#define MINE_ONE 1 /* values[0] -- value: freebsd ")),
        "{text}"
    );
    assert!(
        !text.contains("#define CLOCK_"),
        "FreeBSD's names are not copied"
    );
    let mut files = BTreeMap::new();
    files.insert(
        "types.h".to_string(),
        atlas_generate::generate::TYPES_H.to_string(),
    );
    files.insert(
        "libSceIme.h".to_string(),
        format!("{text}_Static_assert(CLOCK_MONOTONIC == 4 && MINE_ONE == 1, \"named\");\n"),
    );
    let pinned = support::pinned();
    assert!(matches!(
        atlas_generate::compile::compile_alone(
            &pinned.bin,
            &files,
            "libSceIme.h",
            pinned.trees.first()
        ),
        Ok(Ok(_))
    ));
    // The control.
    assert!(!plain.contains("--- constants"));
    assert!(!plain.contains("--- types"));
    assert!(!plain.contains("#include <sys/"));
    let mut renamed = doc.clone();
    renamed["structures"][0]["fields"][0]["name"] = json!("renamed");
    assert_ne!(plain, header(&renamed));
}

/// ATL-90, AC2: a set reaches the decompiler as an enum of its base's size and the header as
/// decision-24 writes it, a typedef of its base and a `#define` per value, unchanged by it: the
/// header of names with sets of three bases holds each set's typedef and defines and no C enum,
/// the same each time (the header reads names/ alone, never what the decompiler is told). The
/// control: [`Told`] over the same names gives each set as an enum of its base's size.
#[test]
fn a_sets_enum_for_the_decompiler_leaves_its_header_a_typedef_and_defines() {
    use atlas_choices::described::{Told, TYPE_COMMAND};
    let measured = ime::measured();
    let mut doc = names::read(
        &std::fs::read_to_string(atlas_testkit::synthetic("libSceIme.names.yaml"))
            .expect("the test names document"),
    )
    .expect("reads");
    let value = |v: i64, n: &str| json!({"value": v, "name": n, "sources": [source("value")]});
    doc.insert(
        "constants".into(),
        json!([
            {"set": "SceTinyMode", "kind": "enum", "base": "uint16_t",
             "values": [value(1, "SCE_TINY_MODE_ONE"), value(2, "SCE_TINY_MODE_TWO")]},
            {"set": "SceTinyFlags", "kind": "flags", "base": "int64_t",
             "values": [value(1, "SCE_TINY_FLAG_A"), value(4, "SCE_TINY_FLAG_B")]},
            {"set": "SceTinyState", "kind": "enum", "base": "int32_t",
             "values": [value(0, "SCE_TINY_STATE_IDLE")]},
        ]),
    );
    let header = |d: &Map<String, Value>| {
        atlas_generate::generate::header_text(
            "libSceIme",
            &measured,
            d,
            "names/libSceIme.yaml",
            "measured/libSceIme.json",
            &Default::default(),
            support::pinned().headers(),
        )
        .expect("generates")
    };
    let text = header(&doc);
    for line in [
        "typedef uint16_t SceTinyMode;\n",
        "typedef int64_t SceTinyFlags;\n",
        "typedef int32_t SceTinyState;\n",
    ] {
        assert!(text.contains(line), "{line}{text}");
    }
    for name in [
        "SCE_TINY_MODE_ONE",
        "SCE_TINY_MODE_TWO",
        "SCE_TINY_FLAG_A",
        "SCE_TINY_FLAG_B",
        "SCE_TINY_STATE_IDLE",
    ] {
        assert!(text.contains(&format!("#define {name} ")), "{name}: {text}");
    }
    // No C enum: the kind of a set is named in a comment alone.
    assert!(!text.contains("enum ") && !text.contains("enum{"), "{text}");
    assert_eq!(text, header(&doc), "the same twice");

    let measured_lib = json!({});
    let told = Told::of(
        &[atlas_choices::described::Library {
            measured: &measured_lib,
            names: &doc,
        }],
        &support::pinned().families(),
    );
    for (name, size) in [("SceTinyMode", 2), ("SceTinyFlags", 8), ("SceTinyState", 4)] {
        let command = &told.enums.commands[name].0;
        assert!(
            command.starts_with(TYPE_COMMAND) && command.contains(&format!("size=\"{size}\"")),
            "{command}"
        );
    }
}

/// atl-107.75: what a source says of a constant goes into a comment of the header, which `*/` in it
/// does not end. The control: the same source without it, whose words are there as they are.
#[test]
fn a_source_ends_no_comment_of_the_header() {
    let measured = ime::measured();
    let line = |text: &str| {
        let mut doc = names::read(
            &std::fs::read_to_string(atlas_testkit::synthetic("libSceIme.names.yaml"))
                .expect("the test names document"),
        )
        .expect("reads");
        doc.insert(
            "constants".into(),
            json!([{"set": "mine", "kind": "flags", "base": "uint32_t",
                    "values": [{"value": 1, "name": "MINE_ONE", "sources": [
                        {"for": ["name"], "kind": "sony-string", "image": "libSceIme.sprx",
                         "at": "0x10", "text": text}]}]}]),
        );
        let header = atlas_generate::generate::header_text(
            "libSceIme",
            &measured,
            &doc,
            "names/libSceIme.yaml",
            "measured/libSceIme.json",
            &Default::default(),
            support::pinned().headers(),
        )
        .expect("generates");
        let line = header.lines().find(|l| l.starts_with("#define MINE_ONE"));
        line.expect("the constant").to_string()
    };
    let planted = line("before */ int evil; /* after");
    assert!(
        planted.contains("before * / int evil; /* after"),
        "{planted}"
    );
    assert_eq!(1, planted.matches("*/").count(), "{planted}");
    assert!(line("before after").contains("before after"));
}

/// atl-107.98: where the family gives a number two names, the type's page and the words of what a
/// function returns list both, the header's first one first. The control: the decompiler, which
/// takes one name for a number, is told the first alone.
#[test]
fn the_pages_list_a_second_name_after_the_first() {
    use atlas_choices::described::{Library, Told};
    let mut doc = names::read(
        &std::fs::read_to_string(atlas_testkit::synthetic("libSceIme.names.yaml"))
            .expect("the test names document"),
    )
    .expect("reads");
    doc.insert(
        "constants".into(),
        json!([{"set": "SceTinyMap", "kind": "flags", "base": "int32_t",
                "from": {"tree": "11", "header": "sys/sys/mman.h", "prefix": "MAP_"}}]),
    );
    doc["functions"][0]["returns"] = json!("SceTinyMap");
    let measured = ime::measured();
    let text = atlas_generate::generate::header_text(
        "libSceIme",
        &measured,
        &doc,
        "names/libSceIme.yaml",
        "measured/libSceIme.json",
        &Default::default(),
        support::pinned().headers(),
    )
    .expect("generates");
    let said = text.replace("\n *", "");
    let said = said.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        said.contains("MAP_SHARED, MAP_PRIVATE, MAP_COPY, "),
        "{text}"
    );

    let libraries = [Library {
        measured: &measured,
        names: &doc,
    }];
    let pages = atlas_generate::type_pages::pages(
        &libraries,
        &[(
            "SceTinyMap".into(),
            atlas_generate::type_pages::Use {
                what: "a test".into(),
                url: String::new(),
            },
        )],
        &BTreeMap::new(),
        support::pinned(),
    );
    let page = pages.iter().find(|p| p.name == "SceTinyMap").expect("page");
    let of_two = |values: &[(String, i64)]| -> Vec<String> {
        let two = values.iter().filter(|(_, v)| *v == 2);
        two.map(|(n, _)| n.clone()).collect()
    };
    assert_eq!(of_two(&page.values), ["MAP_PRIVATE", "MAP_COPY"]);
    let told = Told::of(&libraries, &support::pinned().families());
    assert_eq!(of_two(&told.enums.values["SceTinyMap"]), ["MAP_PRIVATE"]);
}

/// atl-107.93: a value whose name is a constant of the system's files says in its header that the
/// constant gave the name, and the number there where it is another; the evidence of the page of a
/// function that takes or returns the set lists it too. The controls: a value with no such source,
/// the same number, and a function that has nothing to do with the set.
#[test]
fn a_name_from_the_systems_files_is_said_in_the_header_and_the_evidence() {
    let read = json!({"for": ["value"], "kind": "reading", "image": "tiny.oelf", "at": "0x10"});
    let constant_of = |there: &str, integer: &str| {
        json!({"for": ["name"], "kind": "sony-constant", "image": "system/common/lib/Sce.Tiny.dll.sprx",
               "platform": "ps4", "firmware": "11.00", "type": "Sce.Tiny.Keys", "field": "Cross",
               "value": there, "integer": integer, "model": "synthetic/model"})
    };
    let constant = |there: &str| constant_of(there, "int32_t");
    let set = json!({"set": "SceTinyKey", "kind": "enum", "base": "int32_t", "values": [
        {"value": 1, "name": "SCE_TINY_KEY_PLAIN", "sources": [source("value")]},
        {"value": 64, "name": "SCE_TINY_KEY_SAME", "sources": [read, constant("0x40")]},
        {"value": 0x4000, "name": "SCE_TINY_KEY_CROSS", "note": "The file counts its own bits.",
         "sources": [read, constant("0x80")]},
        {"value": 255, "name": "SCE_TINY_KEY_ANY", "note": "The file has it signed.",
         "sources": [read, constant_of("0xFF", "int8_t")]},
    ]});
    let doc = names_with(set, to_arg0("SceTinyKey"));
    let header = atlas_generate::generate::header_text(
        "libSceTiny",
        &measured(),
        &doc,
        "names/libSceTiny.yaml",
        "measured/libSceTiny.json",
        &Default::default(),
        support::pinned().headers(),
    )
    .expect("generates");
    let line = |name: &str| {
        let wanted = format!("#define {name} ");
        let found = header.lines().find(|l| l.starts_with(&wanted));
        found.unwrap_or_else(|| panic!("{name} in {header}"))
    };
    let signed = "Sony's number there: -1 (0xFF as int8_t)";
    assert!(line("SCE_TINY_KEY_ANY").contains(signed), "{header}");
    let other = "Sony's number there: 0x80";
    assert!(line("SCE_TINY_KEY_CROSS").contains(other), "{header}");
    assert!(
        line("SCE_TINY_KEY_CROSS").contains("spelling ours"),
        "{header}"
    );
    assert!(
        !line("SCE_TINY_KEY_SAME").contains("number there"),
        "{header}"
    );
    assert!(
        line("SCE_TINY_KEY_SAME").contains("sony-constant"),
        "{header}"
    );
    assert!(
        !line("SCE_TINY_KEY_PLAIN").contains("sony-constant"),
        "{header}"
    );

    let said = |entry: &Value| atlas_generate::generate::constant_evidence(&doc, entry);
    let bound = said(&doc["functions"][0]);
    assert_eq!(bound.len(), 3, "{bound:?}");
    assert!(
        bound[0].starts_with("SCE_TINY_KEY_SAME (64), a value of SceTinyKey: "),
        "{bound:?}"
    );
    assert!(
        bound[1].contains("SCE_TINY_KEY_CROSS (0x4000)") && bound[1].contains(other),
        "{bound:?}"
    );
    let typed = |of: &str| json!({"function": "sceTinyOther", "returns": of, "params": []});
    assert_eq!(said(&typed("SceTinyKey")), bound);
    assert_eq!(said(&typed("int32_t")), Vec::<String>::new());
    assert_eq!(said(&Value::Null), Vec::<String>::new());
}
